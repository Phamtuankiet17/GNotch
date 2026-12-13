// Windows SMTC (control Spotify/browsers playing on this PC) + optional YouTube via yt-dlp.
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
    if let Some(dir) = data_dir {
        let local_bin = dir.join("yt-dlp.exe");
        if local_bin.is_file() {
            return Some(local_bin);
        }
    }
    if Command::new("yt-dlp")
        .arg("--version")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from("yt-dlp"));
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
    let status = Command::new("curl.exe")
        .args(["-fsSL", "--retry", "2", "-o"])
        .arg(&part)
        .arg(YTDLP_URL)
        .creation_flags(CREATE_NO_WINDOW)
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

pub fn yt_search(query: &str, data_dir: Option<&Path>) -> Result<Vec<YtTrack>, String> {
    let bin = ensure_ytdlp(data_dir)?;
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let out = Command::new(bin)
        .args([
            "--flat-playlist",
            "--dump-json",
            "--no-warnings",
            "--skip-download",
            "--no-playlist",
            &format!("ytsearch10:{q}"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !out.status.success() {
        return Err("YouTube search failed".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut tracks = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("is_live").and_then(|x| x.as_bool()) == Some(true) {
            continue;
        }
        let Some(id) = v.get("id").and_then(|x| x.as_str()) else { continue };
        if !valid_yt_id(id) {
            continue;
        }
        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if title.is_empty() {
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

pub fn yt_stream(id: &str, data_dir: Option<&Path>) -> Result<String, String> {
    if !valid_yt_id(id) {
        return Err("Invalid YouTube ID".into());
    }
    let bin = ensure_ytdlp(data_dir)?;
    let out = Command::new(bin)
        .args([
            "-f",
            "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio",
            "-g",
            "--no-warnings",
            "--no-playlist",
            &format!("https://www.youtube.com/watch?v={id}"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !out.status.success() {
        return Err("Could not get audio stream from YouTube".into());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let url = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("https://") || l.starts_with("http://"))
        .ok_or("No audio URL returned")?;
    Ok(url.to_string())
}
