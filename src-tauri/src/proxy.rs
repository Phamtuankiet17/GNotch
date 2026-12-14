// Token-gated localhost audio proxy that adds CORS headers + preserves HTTP Range seeking
// so WebView2's Web Audio API DSP chain can process cross-origin streams (YouTube, Audius, Archive).
//
// Security: tokens are unguessable (128-bit), only the GNotch webview origin gets CORS access,
// only public https targets can be proxied (no SSRF into localhost / LAN), and slow clients time out.
use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct Store {
    map: HashMap<String, String>,
    order: VecDeque<String>,
}

static PORT: OnceLock<u16> = OnceLock::new();
static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static SEQ: AtomicU64 = AtomicU64::new(1);

const ALLOWED_ORIGINS: &[&str] = &["http://tauri.localhost", "https://tauri.localhost"];

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| {
        Mutex::new(Store {
            map: HashMap::new(),
            order: VecDeque::new(),
        })
    })
}

/// True only for https URLs whose host is a public name/IP (blocks localhost, LAN, link-local).
pub fn is_public_https(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    if u.scheme() != "https" {
        return false;
    }
    let Some(host) = u.host_str() else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                let o = v4.octets();
                !(v4.is_private()
                    || v4.is_loopback()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || o[0] == 0
                    || (o[0] == 100 && (64..128).contains(&o[1])))
            }
            IpAddr::V6(v6) => {
                let s0 = v6.segments()[0];
                !(v6.is_loopback()
                    || v6.is_unspecified()
                    || (s0 & 0xfe00) == 0xfc00
                    || (s0 & 0xffc0) == 0xfe80
                    || v6.to_ipv4_mapped().is_some())
            }
        };
    }
    !(host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".lan")
        || !host.contains('.'))
}

fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/135.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                if a.previous().len() >= 5 {
                    a.error("too many redirects")
                } else if is_public_https(a.url().as_str()) {
                    a.follow()
                } else {
                    a.stop()
                }
            }))
            .build()
            .expect("http client")
    })
}

/// 128-bit unguessable token. std's RandomState is keyed from OS randomness per process,
/// so SipHash outputs are unpredictable to other local processes / websites.
fn random_token() -> String {
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(SEQ.fetch_add(1, Ordering::Relaxed));
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

pub fn start() {
    if PORT.get().is_some() {
        return;
    }
    let Ok(std_listener) = std::net::TcpListener::bind("127.0.0.1:0") else { return };
    let Ok(addr) = std_listener.local_addr() else { return };
    std_listener.set_nonblocking(true).ok();
    let _ = PORT.set(addr.port());

    tauri::async_runtime::spawn(async move {
        let Ok(listener) = TcpListener::from_std(std_listener) else { return };
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            tauri::async_runtime::spawn(async move {
                let _ = handle(stream).await;
            });
        }
    });
}

/// Registers a public https audio URL and returns a local CORS-enabled streaming URL.
pub fn register(url: String) -> Result<String, String> {
    if !is_public_https(&url) {
        return Err("Blocked audio URL".into());
    }
    let Some(&port) = PORT.get() else {
        return Ok(url);
    };
    let token = random_token();
    if let Ok(mut s) = store().lock() {
        if s.order.len() >= 64 {
            if let Some(old) = s.order.pop_front() {
                s.map.remove(&old);
            }
        }
        s.map.insert(token.clone(), url);
        s.order.push_back(token.clone());
    }
    Ok(format!("http://127.0.0.1:{port}/s/{token}"))
}

fn header<'a>(req: &'a str, name: &str) -> Option<&'a str> {
    req.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

async fn handle(mut sock: TcpStream) -> Result<(), ()> {
    let mut buf = [0u8; 4096];
    let n = match tokio::time::timeout(Duration::from_secs(10), sock.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => return Ok(()),
    };
    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    // Only the GNotch webview may read responses cross-origin; other websites are refused.
    let origin = header(&req, "origin");
    let cors = match origin {
        Some(o) if ALLOWED_ORIGINS.contains(&o) => format!("Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\n"),
        Some(_) => {
            let _ = sock.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n").await;
            return Ok(());
        }
        None => String::new(),
    };

    if method == "OPTIONS" {
        let resp = format!("HTTP/1.1 204 No Content\r\n{cors}Access-Control-Allow-Methods: GET, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n");
        let _ = sock.write_all(resp.as_bytes()).await;
        return Ok(());
    }
    if method != "GET" {
        let _ = sock.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n").await;
        return Ok(());
    }

    let token = path.strip_prefix("/s/").unwrap_or("").split('?').next().unwrap_or("");
    let target = store().lock().ok().and_then(|s| s.map.get(token).cloned());
    let Some(target) = target else {
        let resp = format!("HTTP/1.1 404 Not Found\r\n{cors}Connection: close\r\n\r\n");
        let _ = sock.write_all(resp.as_bytes()).await;
        return Ok(());
    };

    let mut req_builder = client().get(&target);
    if let Some(r) = header(&req, "range").filter(|r| r.len() < 64 && r.starts_with("bytes=")) {
        req_builder = req_builder.header("Range", r);
    }
    let resp = match req_builder.send().await {
        Ok(r) => r,
        Err(_) => {
            let resp = format!("HTTP/1.1 502 Bad Gateway\r\n{cors}Connection: close\r\n\r\n");
            let _ = sock.write_all(resp.as_bytes()).await;
            return Ok(());
        }
    };

    let status = resp.status();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n{cors}Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        status.as_u16(),
        status.canonical_reason().unwrap_or("OK")
    );
    for name in ["content-type", "content-length", "content-range"] {
        if let Some(v) = resp.headers().get(name).and_then(|v| v.to_str().ok()) {
            head.push_str(&format!("{name}: {v}\r\n"));
        }
    }
    head.push_str("\r\n");
    sock.write_all(head.as_bytes()).await.map_err(|_| ())?;

    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|_| ())?;
        sock.write_all(&bytes).await.map_err(|_| ())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_public_https_audio_hosts() {
        assert!(is_public_https("https://rr3---sn-8qj-nbo6.googlevideo.com/videoplayback?x=1"));
        assert!(is_public_https("https://archive.org/download/a/b.mp3"));
        assert!(is_public_https("https://discoveryprovider.audius.co/v1/tracks/1/stream"));
        assert!(is_public_https("https://8.8.8.8/x"));
    }

    #[test]
    fn blocks_ssrf_targets() {
        for u in [
            "http://archive.org/a.mp3",
            "file:///C:/Windows/win.ini",
            "https://localhost/x",
            "https://127.0.0.1/x",
            "https://10.0.0.5/x",
            "https://192.168.1.1/admin",
            "https://172.16.0.1/",
            "https://169.254.169.254/latest/meta-data",
            "https://[::1]/x",
            "https://[fd00::1]/x",
            "https://[::ffff:127.0.0.1]/x",
            "https://0.0.0.0/x",
            "https://100.64.0.1/x",
            "https://router/x",
            "https://printer.local/x",
            "not a url",
        ] {
            assert!(!is_public_https(u), "should block {u}");
        }
    }

    #[test]
    fn tokens_are_long_and_unique() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn register_rejects_blocked_urls() {
        assert!(register("http://192.168.1.1/".into()).is_err());
        assert!(register("https://archive.org/download/x/y.mp3".into()).is_ok());
    }

    #[test]
    fn header_lookup_is_case_insensitive() {
        let req = "GET /s/abc HTTP/1.1\r\nHost: x\r\nORIGIN: http://tauri.localhost\r\nrange: bytes=0-\r\n\r\n";
        assert_eq!(header(req, "origin"), Some("http://tauri.localhost"));
        assert_eq!(header(req, "Range"), Some("bytes=0-"));
        assert_eq!(header(req, "cookie"), None);
    }

    #[test]
    fn proxy_enforces_cors_methods_and_404() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let send = |raw: &'static str| async move {
                let server = tokio::spawn(async move {
                    let (sock, _) = listener.accept().await.unwrap();
                    let _ = handle(sock).await;
                    listener
                });
                let mut cli = TcpStream::connect(addr).await.unwrap();
                cli.write_all(raw.as_bytes()).await.unwrap();
                let mut buf = Vec::new();
                cli.read_to_end(&mut buf).await.unwrap();
                let listener = server.await.unwrap();
                (String::from_utf8_lossy(&buf).into_owned(), listener)
            };

            // 1) Cross-origin attacker website is refused with 403
            let (r1, l) = send("GET /s/fake HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\n\r\n").await;
            assert!(r1.starts_with("HTTP/1.1 403"), "got: {r1}");

            // 2) Unknown token from GNotch webview returns 404 + exact ACAO
            let send2 = |listener: TcpListener, raw: &'static str| async move {
                let server = tokio::spawn(async move {
                    let (sock, _) = listener.accept().await.unwrap();
                    let _ = handle(sock).await;
                    listener
                });
                let mut cli = TcpStream::connect(addr).await.unwrap();
                cli.write_all(raw.as_bytes()).await.unwrap();
                let mut buf = Vec::new();
                cli.read_to_end(&mut buf).await.unwrap();
                let listener = server.await.unwrap();
                (String::from_utf8_lossy(&buf).into_owned(), listener)
            };
            let (r2, l) = send2(l, "GET /s/unknown HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://tauri.localhost\r\n\r\n").await;
            assert!(r2.starts_with("HTTP/1.1 404"), "got: {r2}");
            assert!(r2.contains("Access-Control-Allow-Origin: http://tauri.localhost"), "got: {r2}");

            // 3) POST is rejected with 405
            let (r3, l) = send2(l, "POST /s/unknown HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://tauri.localhost\r\n\r\n").await;
            assert!(r3.starts_with("HTTP/1.1 405"), "got: {r3}");

            // 4) OPTIONS preflight succeeds with 204
            let (r4, _) = send2(l, "OPTIONS /s/unknown HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://tauri.localhost\r\n\r\n").await;
            assert!(r4.starts_with("HTTP/1.1 204"), "got: {r4}");
        });
    }
}
