// Windows SMTC (control Spotify/browsers playing on this PC) + optional YouTube via yt-dlp.
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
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
    lower.contains("notch-win") || lower.contains("notchwin")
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

pub fn find_ytdlp() -> Option<PathBuf> {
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

fn valid_yt_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 16
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn yt_search(query: &str) -> Result<Vec<YtTrack>, String> {
    let bin = find_ytdlp().ok_or("yt-dlp not installed (run: winget install yt-dlp.yt-dlp)")?;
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

pub fn yt_stream(id: &str) -> Result<String, String> {
    if !valid_yt_id(id) {
        return Err("Invalid YouTube ID".into());
    }
    let bin = find_ytdlp().ok_or("yt-dlp not installed")?;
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
