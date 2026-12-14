// Windows SMTC (control Spotify/browsers playing on this PC) + optional YouTube via yt-dlp.
use serde::Serialize;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Absolute path to Windows' built-in curl so a planted curl.exe elsewhere on PATH can't hijack it.
fn curl() -> Command {
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut c = Command::new(PathBuf::from(sys_root).join(r"System32\curl.exe"));
    c.args(["--proto", "=https", "--proto-redir", "=https"]);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Run a command, capturing stdout, but kill it if it hangs longer than `secs`.
fn output_with_timeout(mut cmd: Command, secs: u64) -> Result<Vec<u8>, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start process: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("No stdout")?;
    let reader = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stdout.read_to_end(&mut v);
        v
    });
    let deadline = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                // Kill the whole tree: yt-dlp.exe (PyInstaller) spawns a child that would keep
                // the stdout pipe open, so killing only the parent still hangs.
                let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                let _ = Command::new(PathBuf::from(sys_root).join(r"System32\taskkill.exe"))
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                let _ = child.kill();
                let _ = child.wait();
                drop(reader); // don't block on a pipe a stray grandchild may still hold
                return Err("Process timed out".into());
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    if !status.success() {
        return Err("Process failed".into());
    }
    Ok(out)
}

/* ---------- Windows SMTC (system media controller) ---------- */

#[derive(Serialize)]
pub struct SysMedia {
    title: String,
    artist: String,
    app: String,
    playing: bool,
}

fn is_self_app(id: &str) -> bool {
    let lower = id.to_lowercase();
    lower.contains("gnotch") || lower.contains("notch-win") || lower.contains("notchwin")
}

fn pretty_app_name(id: &str) -> String {
    let lower = id.to_lowercase();
    if lower.contains("spotify") { return "Spotify".into(); }
    if lower.contains("chrome") { return "Chrome".into(); }
    if lower.contains("msedge") || lower.contains("edge") { return "Edge".into(); }
    if lower.contains("firefox") { return "Firefox".into(); }
    if lower.contains("brave") { return "Brave".into(); }
    if lower.contains("opera") { return "Opera".into(); }
    if lower.contains("vlc") { return "VLC".into(); }
    if lower.contains("applemusic") || lower.contains("itunes") { return "Apple Music".into(); }
    id.split(['!', '.', '\\', '/'])
        .find(|s| !s.is_empty())
        .unwrap_or("Media")
        .to_string()
}

fn pick_external_session() -> Option<GlobalSystemMediaTransportControlsSession> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;

    if let Ok(cur) = mgr.GetCurrentSession() {
        let id = cur.SourceAppUserModelId().unwrap_or_default().to_string();
        if !is_self_app(&id) {
            return Some(cur);
        }
    }

    let sessions = mgr.GetSessions().ok()?;
    let mut fallback = None;
    for i in 0..sessions.Size().unwrap_or(0) {
        let Ok(s) = sessions.GetAt(i) else { continue };
        let id = s.SourceAppUserModelId().unwrap_or_default().to_string();
        if is_self_app(&id) {
            continue;
        }
        let playing = s
            .GetPlaybackInfo()
            .ok()
            .and_then(|p| p.PlaybackStatus().ok())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);
        if playing {
            return Some(s);
        }
        if fallback.is_none() {
            fallback = Some(s);
        }
    }
    fallback
}

pub fn system_media_info() -> Option<SysMedia> {
    let s = pick_external_session()?;
    let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().unwrap_or_default().to_string();
    if title.trim().is_empty() {
        return None;
    }
    let artist = props.Artist().unwrap_or_default().to_string();
    let app = pretty_app_name(&s.SourceAppUserModelId().unwrap_or_default().to_string());
    let playing = s
        .GetPlaybackInfo()
        .ok()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    Some(SysMedia { title, artist, app, playing })
}

pub fn system_media_cmd(cmd: &str) -> Result<(), String> {
    let s = pick_external_session().ok_or("No active media app")?;
    let op = match cmd {
        "toggle" => s.TryTogglePlayPauseAsync(),
        "next" => s.TrySkipNextAsync(),
        "prev" => s.TrySkipPreviousAsync(),
        _ => return Err("Invalid command".into()),
    }
    .map_err(|e| e.to_string())?;
    let _ = op.get();
    Ok(())
}

/* ---------- Optional YouTube source via yt-dlp ---------- */

#[derive(Serialize)]
pub struct YtTrack {
    id: String,
    title: String,
    artist: String,
    cover: String,
}

const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

fn dl_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn find_ytdlp(data_dir: Option<&Path>) -> Option<PathBuf> {
    // Only trust explicit absolute locations (never bare "yt-dlp" from CWD/untrusted PATH).
    if let Some(dir) = data_dir {
        let local_bin = dir.join("yt-dlp.exe");
        if local_bin.is_file() {
            return Some(local_bin);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let winget = PathBuf::from(&local).join(r"Microsoft\WinGet");
        candidates.push(winget.join(r"Links\yt-dlp.exe"));
        if let Ok(rd) = std::fs::read_dir(winget.join("Packages")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().to_lowercase().starts_with("yt-dlp") {
                    candidates.push(e.path().join("yt-dlp.exe"));
                }
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join(r"scoop\shims\yt-dlp.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Returns an existing yt-dlp binary or downloads the official release into app_data_dir once.
pub fn ensure_ytdlp(data_dir: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(bin) = find_ytdlp(data_dir) {
        return Ok(bin);
    }
    let dir = data_dir.ok_or("No app data directory for yt-dlp")?;
    let _guard = dl_lock().lock().map_err(|_| "yt-dlp download lock error")?;
    if let Some(bin) = find_ytdlp(Some(dir)) {
        return Ok(bin);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create app folder: {e}"))?;
    let dest = dir.join("yt-dlp.exe");
    let part = dir.join("yt-dlp.exe.part");
    let status = curl()
        .args(["-fsSL", "--retry", "2", "--connect-timeout", "10", "--max-time", "180", "-o"])
        .arg(&part)
        .arg(YTDLP_URL)
        .status()
        .map_err(|e| format!("Failed to download yt-dlp: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        return Err("Failed to auto-download yt-dlp".into());
    }
    std::fs::rename(&part, &dest).map_err(|e| format!("Failed to save yt-dlp: {e}"))?;
    Ok(dest)
}

fn valid_yt_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 16
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

const YTM_SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search";
// YouTube Music filter params: Songs tab & Music Videos tab.
const YTM_SONGS_PARAM: &str = "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D";
const YTM_VIDEOS_PARAM: &str = "EgWKAQIQAWoKEAMQBBAJEAoQBQ%3D%3D";

fn is_non_music_title(title: &str) -> bool {
    let t = title.to_lowercase();
    const BLOCK: &[&str] = &[
        "review", "reaction", "react ", "phản ứng", "phân tích", "bình luận",
        "giải thích", "interview", "phỏng vấn", "podcast", "vlog", "unboxing",
        "trailer", "teaser", "behind the scenes", "hậu trường", "tutorial",
        "hướng dẫn", "gameplay", "highlights", "tin tức", "drama", "full movie",
        "phim ", "tập ", "episode", "making of", "documentary",
    ];
    BLOCK.iter().any(|w| t.contains(w))
}

fn ytm_query(query: &str, params: &str, limit: usize, filter_titles: bool) -> Result<Vec<YtTrack>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260101.01.00",
                "hl": "en",
                "gl": "VN"
            }
        },
        "query": query,
        "params": params
    })
    .to_string();

    let mut child = curl()
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json; charset=utf-8",
            "-H",
            "Origin: https://music.youtube.com",
            "--data-binary",
            "@-",
            YTM_SEARCH_URL,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to search YouTube Music: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("YouTube Music search error: {e}"))?;
    if !out.status.success() {
        return Err("YouTube Music search failed".into());
    }

    let root: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|_| "Invalid YouTube Music response")?;
    let shelves = root
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    let Some(shelves) = shelves else {
        return Ok(Vec::new());
    };

    let mut tracks = Vec::new();
    for shelf in shelves {
        let Some(items) = shelf.pointer("/musicShelfRenderer/contents").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in items {
            if tracks.len() >= limit {
                break;
            }
            let Some(m) = item.get("musicResponsiveListItemRenderer") else { continue };
            let id = m
                .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
                .or_else(|| m.pointer("/playlistItemData/videoId"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !valid_yt_id(id) {
                continue;
            }
            let title = m
                .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() || (filter_titles && is_non_music_title(&title)) {
                continue;
            }
            let artist = m
                .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")
                .and_then(|v| v.as_array())
                .map(|runs| {
                    let mut s = String::new();
                    for r in runs {
                        let txt = r.get("text").and_then(|x| x.as_str()).unwrap_or("");
                        if txt.contains('•') {
                            break;
                        }
                        s.push_str(txt);
                    }
                    s.trim().to_string()
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "YouTube Music".into());

            let cover = m
                .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.last())
                .and_then(|t| t.get("url"))
                .and_then(|u| u.as_str())
                .map(|u| u.replace("w60-h60", "w300-h300").replace("w120-h120", "w300-h300"))
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));

            if !tracks.iter().any(|t: &YtTrack| t.id == id) {
                tracks.push(YtTrack { id: id.to_string(), title, artist, cover });
            }
        }
    }
    Ok(tracks)
}

pub fn yt_search(query: &str, data_dir: Option<&Path>) -> Result<Vec<YtTrack>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    // Primary: YouTube Music Songs-only shelf (pure studio tracks, zero reviews/reactions/vlogs).
    if let Ok(mut songs) = ytm_query(q, YTM_SONGS_PARAM, 12, false) {
        // Supplement with filtered YouTube Music Videos only when few official songs match (covers/remixes).
        if songs.len() < 4 {
            if let Ok(vids) = ytm_query(q, YTM_VIDEOS_PARAM, 8, true) {
                for v in vids {
                    if songs.len() >= 12 {
                        break;
                    }
                    if !songs.iter().any(|t| t.id == v.id) {
                        songs.push(v);
                    }
                }
            }
        }
        if !songs.is_empty() {
            return Ok(songs);
        }
    }

    // Fallback: yt-dlp filtered search if YouTube Music API is unreachable.
    let bin = ensure_ytdlp(data_dir)?;
    let mut cmd = Command::new(bin);
    cmd.args([
        "--ignore-config",
        "--flat-playlist",
        "--dump-json",
        "--no-warnings",
        "--skip-download",
        "--no-playlist",
        "--",
        &format!("ytsearch12:{q} official audio"),
    ]);
    let stdout = output_with_timeout(cmd, 30).map_err(|_| "YouTube search failed".to_string())?;
    let text = String::from_utf8_lossy(&stdout);
    let mut tracks = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("is_live").and_then(|x| x.as_bool()) == Some(true) {
            continue;
        }
        let dur = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(180.0);
        if !(45.0..=900.0).contains(&dur) {
            continue;
        }
        let Some(id) = v.get("id").and_then(|x| x.as_str()) else { continue };
        if !valid_yt_id(id) {
            continue;
        }
        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if title.is_empty() || is_non_music_title(&title) {
            continue;
        }
        let artist = v
            .get("channel")
            .or_else(|| v.get("uploader"))
            .and_then(|x| x.as_str())
            .unwrap_or("YouTube")
            .to_string();
        tracks.push(YtTrack {
            cover: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
            id: id.to_string(),
            title,
            artist,
        });
    }
    Ok(tracks)
}

const YT_PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const YT_VISION_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

fn visitor_cache() -> &'static Mutex<Option<String>> {
    static VISITOR: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    VISITOR.get_or_init(|| Mutex::new(None))
}

fn extract_visitor_id(raw: &str) -> Option<String> {
    let mut rest = raw;
    while let Some(idx) = rest.find("\"Cg") {
        let after = &rest[idx + 1..];
        let Some(end) = after.find('"') else { break };
        let cand = &after[..end];
        if cand.len() >= 20
            && cand
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'%'))
        {
            return Some(cand.to_string());
        }
        rest = &after[end..];
    }
    None
}

pub fn warm_visitor_id() -> Option<String> {
    if let Ok(c) = visitor_cache().lock() {
        if let Some(v) = c.as_ref() {
            return Some(v.clone());
        }
    }
    let out = curl()
        .args(["-fsSL", "--max-time", "6", "-A", YT_VISION_UA, "https://www.youtube.com/sw.js_data"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let vid = extract_visitor_id(&raw)?;
    if let Ok(mut c) = visitor_cache().lock() {
        *c = Some(vid.clone());
    }
    Some(vid)
}

/// Fast direct audio URL lookup (~110-160ms vs ~3.6s for spawning yt-dlp).
/// Uses the same VISIONOS 1.02 client yt-dlp uses so HTML5 Range: bytes=0- returns HTTP 206.
fn yt_fast_stream(id: &str) -> Result<String, String> {
    let vid = warm_visitor_id().ok_or("No visitorData")?;
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": "1.02",
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": YT_VISION_UA,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "timeZone": "UTC",
                "utcOffsetMinutes": 0,
                "visitorData": vid
            }
        },
        "videoId": id,
        "playbackContext": {
            "contentPlaybackContext": { "html5Preference": "HTML5_PREF_WANTS" }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    })
    .to_string();

    let mut child = curl()
        .args([
            "-fsSL",
            "--max-time",
            "6",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("User-Agent: {YT_VISION_UA}"),
            "-H",
            "X-Youtube-Client-Name: 101",
            "-H",
            "X-Youtube-Client-Version: 1.02",
            "-H",
            "Origin: https://www.youtube.com",
            "-H",
            &format!("X-Goog-Visitor-Id: {vid}"),
            "--data-binary",
            "@-",
            YT_PLAYER_URL,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Fast stream failed: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Fast stream HTTP error".into());
    }
    let root: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Bad JSON")?;
    let Some(formats) = root
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array())
    else {
        // Clear cached visitorData in case it expired.
        if let Ok(mut c) = visitor_cache().lock() {
            *c = None;
        }
        return Err("No adaptiveFormats".into());
    };

    // Prefer Opus (itag 251, ~146-160 kbps) for cleaner highs/bass, fallback to AAC MP4 (itag 140).
    let best = formats
        .iter()
        .filter_map(|f| {
            let mime = f.get("mimeType")?.as_str()?;
            let url = f.get("url")?.as_str()?;
            if !mime.starts_with("audio/") || !url.starts_with("https://") {
                return None;
            }
            let pref = if mime.contains("opus") {
                2u8
            } else if mime.contains("mp4a") {
                1u8
            } else {
                return None;
            };
            let br = f.get("bitrate").and_then(|b| b.as_u64()).unwrap_or(0);
            Some((pref, br, url))
        })
        .max_by_key(|(pref, br, _)| (*pref, *br))
        .ok_or("No direct audio URL")?;

    Ok(best.2.to_string())
}

pub fn yt_stream(id: &str, data_dir: Option<&Path>, force_ytdlp: bool) -> Result<String, String> {
    if !valid_yt_id(id) {
        return Err("Invalid YouTube ID".into());
    }
    if !force_ytdlp {
        if let Ok(url) = yt_fast_stream(id) {
            return Ok(url);
        }
    }
    let bin = ensure_ytdlp(data_dir)?;
    let mut cmd = Command::new(bin);
    cmd.args([
        "--ignore-config",
        "-f",
        "bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio",
        "-g",
        "--no-warnings",
        "--no-playlist",
        "--",
        &format!("https://www.youtube.com/watch?v={id}"),
    ]);
    let stdout = output_with_timeout(cmd, 30)
        .map_err(|_| "Could not get audio stream from YouTube".to_string())?;
    let stdout = String::from_utf8_lossy(&stdout);
    let url = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("https://"))
        .ok_or("No audio URL returned")?;
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yt_id_validation() {
        assert!(valid_yt_id("dQw4w9WgXcQ"));
        assert!(valid_yt_id("-abc_DEF123"));
        for bad in ["", "abc def", "a&b=c", "../../etc", "x\"y", "aaaaaaaaaaaaaaaaa", "id;calc", "đây"] {
            assert!(!valid_yt_id(bad), "should reject {bad:?}");
        }
    }

    #[test]
    fn non_music_titles_are_filtered() {
        assert!(is_non_music_title("Sơn Tùng M-TP REACTION video"));
        assert!(is_non_music_title("Album review: Midnights"));
        assert!(is_non_music_title("Hậu trường MV"));
        assert!(!is_non_music_title("Chúng Ta Của Hiện Tại (Official Audio)"));
        assert!(!is_non_music_title("Shape of You"));
    }

    #[test]
    fn visitor_id_extraction() {
        let raw = r#"[["x","CgtabcdefGHIJKLMNOPQRSTUV%3D%3D",1]]"#;
        assert_eq!(extract_visitor_id(raw).as_deref(), Some("CgtabcdefGHIJKLMNOPQRSTUV%3D%3D"));
        assert_eq!(extract_visitor_id(r#""Cg<script>""#), None);
        assert_eq!(extract_visitor_id(""), None);
    }

    #[test]
    fn timeout_kills_hanging_process() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "ping -n 6 127.0.0.1 >NUL"]);
        let t = Instant::now();
        assert!(output_with_timeout(cmd, 1).is_err());
        assert!(t.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn timeout_returns_output() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo hello"]);
        let out = output_with_timeout(cmd, 5).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("hello"));
    }
}
