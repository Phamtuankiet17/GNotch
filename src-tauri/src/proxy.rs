// Token-gated localhost audio proxy that adds CORS headers + preserves HTTP Range seeking
// so WebView2's Web Audio API DSP chain can process cross-origin streams (YouTube, Audius, Archive).
use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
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

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| {
        Mutex::new(Store {
            map: HashMap::new(),
            order: VecDeque::new(),
        })
    })
}

fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/135.0.0.0 Safari/537.36")
            .build()
            .expect("http client")
    })
}

pub fn start() {
    if PORT.get().is_some() {
        return;
    }
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind audio proxy");
    let port = std_listener.local_addr().unwrap().port();
    std_listener.set_nonblocking(true).ok();
    let _ = PORT.set(port);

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

/// Registers an allowlisted remote audio URL and returns a local CORS-enabled streaming URL.
pub fn register(url: String) -> String {
    let Some(&port) = PORT.get() else {
        return url;
    };
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let token = format!("t{id:x}");
    if let Ok(mut s) = store().lock() {
        if s.order.len() >= 64 {
            if let Some(old) = s.order.pop_front() {
                s.map.remove(&old);
            }
        }
        s.map.insert(token.clone(), url);
        s.order.push_back(token.clone());
    }
    format!("http://127.0.0.1:{port}/s/{token}")
}

async fn handle(mut sock: TcpStream) -> Result<(), ()> {
    let mut buf = [0u8; 4096];
    let n = sock.read(&mut buf).await.map_err(|_| ())?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n";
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
        let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n").await;
        return Ok(());
    };

    let range = lines
        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string());

    let mut req_builder = client().get(&target);
    if let Some(r) = range {
        req_builder = req_builder.header("Range", r);
    }
    let resp = match req_builder.send().await {
        Ok(r) => r,
        Err(_) => {
            let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n").await;
            return Ok(());
        }
    };

    let status = resp.status();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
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
