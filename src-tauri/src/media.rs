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

#[derive(Serialize, Clone)]
pub struct YtTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub plays: u64,
    pub age_days: Option<u32>,
    pub bucket: String,
    pub score: i32,
    pub is_local: bool,
}

const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const VBCABLE_URL: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";

/// Download official signed VB-Cable driver pack via HTTPS and extract to a temp folder.
pub fn prepare_vbcable_installer() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("gnotch-vbcable");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create temp folder: {e}"))?;
    let zip = dir.join("vbcable.zip");
    let status = curl()
        .args(["-fsSL", "--retry", "2", "--connect-timeout", "10", "--max-time", "90", "-o"])
        .arg(&zip)
        .arg(VBCABLE_URL)
        .status()
        .map_err(|e| format!("Failed to download VB-Cable: {e}"))?;
    if !status.success() {
        return Err("Failed to download official VB-Cable package".into());
    }
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let tar_ok = Command::new(PathBuf::from(sys_root).join(r"System32\tar.exe"))
        .args(["-xf"])
        .arg(&zip)
        .arg("-C")
        .arg(&dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&zip);
    if !tar_ok {
        return Err("Failed to extract VB-Cable package".into());
    }
    let setup = dir.join("VBCABLE_Setup_x64.exe");
    if !setup.is_file() {
        return Err("VBCABLE_Setup_x64.exe missing from archive".into());
    }
    Ok(setup)
}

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
const YTM_BROWSE_URL: &str = "https://music.youtube.com/youtubei/v1/browse";
const YT_SEARCH_URL: &str = "https://www.youtube.com/youtubei/v1/search";
// YouTube Music filter params: Songs tab & Music Videos tab.
const YTM_SONGS_PARAM: &str = "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D";
const YTM_VIDEOS_PARAM: &str = "EgWKAQIQAWoKEAMQBBAJEAoQBQ%3D%3D";
// YouTube filter param: Videos uploaded this year (sorted by relevance).
const YT_THIS_YEAR_VIDEO_PARAM: &str = "EgQIBRAB";

fn region_cache() -> &'static Mutex<Option<String>> {
    static REGION: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    REGION.get_or_init(|| Mutex::new(None))
}

fn valid_country_code(code: &str) -> Option<String> {
    let trimmed = code.trim().to_ascii_uppercase();
    if trimmed.len() == 2 && trimmed.bytes().all(|b| b.is_ascii_uppercase()) {
        Some(trimmed)
    } else {
        None
    }
}

fn parse_country_from_json(raw: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(raw).ok()?;
    for key in ["country", "country_code", "countryCode"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            if let Some(cc) = valid_country_code(s) {
                return Some(cc);
            }
        }
    }
    None
}

fn fetch_ip_country(url: &str) -> Option<String> {
    let out = curl()
        .args(["-fsSL", "--connect-timeout", "3", "--max-time", "4", url])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_country_from_json(&out.stdout)
}

/// Detect the user's 2-letter ISO country code from their public IP once per session.
/// Falls back cleanly to "US" when offline so search never stalls.
pub fn detect_user_region() -> String {
    if let Ok(c) = region_cache().lock() {
        if let Some(code) = c.as_ref() {
            return code.clone();
        }
    }
    let detected = fetch_ip_country("https://api.country.is/")
        .or_else(|| fetch_ip_country("https://ipwho.is/?fields=success,country_code"));
    if let Some(code) = detected {
        if let Ok(mut c) = region_cache().lock() {
            *c = Some(code.clone());
        }
        return code;
    }
    "US".into()
}

fn country_accept_language(gl: &str) -> &'static str {
    match gl {
        "VN" => "vi-VN,vi;q=0.9,en;q=0.7",
        "JP" => "ja-JP,ja;q=0.9,en;q=0.7",
        "KR" => "ko-KR,ko;q=0.9,en;q=0.7",
        "TH" => "th-TH,th;q=0.9,en;q=0.7",
        "ID" => "id-ID,id;q=0.9,en;q=0.7",
        "CN" => "zh-CN,zh;q=0.9,en;q=0.7",
        "TW" | "HK" => "zh-TW,zh;q=0.9,en;q=0.7",
        "FR" => "fr-FR,fr;q=0.9,en;q=0.7",
        "DE" | "AT" | "CH" => "de-DE,de;q=0.9,en;q=0.7",
        "ES" | "MX" | "AR" | "CO" | "CL" => "es-ES,es;q=0.9,en;q=0.7",
        "BR" | "PT" => "pt-BR,pt;q=0.9,en;q=0.7",
        "IT" => "it-IT,it;q=0.9,en;q=0.7",
        "RU" => "ru-RU,ru;q=0.9,en;q=0.7",
        "TR" => "tr-TR,tr;q=0.9,en;q=0.7",
        "IN" => "hi-IN,hi;q=0.9,en;q=0.8",
        "PH" => "tl-PH,en-PH;q=0.9,en;q=0.8",
        _ => "en-US,en;q=0.9",
    }
}

/// Fold diacritics (Vietnamese + common Latin accents) into plain lowercase ASCII/Unicode tokens
/// so "son tung" matches "Sơn Tùng M-TP" and "noi nay co anh" matches "Nơi Này Có Anh".
fn fold_char(ch: char) -> char {
    match ch {
        'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ'
        | 'ẳ' | 'ẵ' | 'ä' | 'å' | 'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã' | 'Â' | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ'
        | 'Ẫ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ' | 'Ä' | 'Å' => 'a',
        'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' | 'ë' | 'È' | 'É' | 'Ẹ'
        | 'Ẻ' | 'Ẽ' | 'Ê' | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ' | 'Ë' => 'e',
        'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'î' | 'ï' | 'ı' | 'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ' | 'Î' | 'Ï'
        | 'İ' => 'i',
        'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ'
        | 'ở' | 'ỡ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ' | 'Ô' | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ'
        | 'Ỗ' | 'Ơ' | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ' | 'Ö' | 'Ø' => 'o',
        'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' | 'û' | 'ü' | 'Ù' | 'Ú'
        | 'Ụ' | 'Ủ' | 'Ũ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ' | 'Û' | 'Ü' => 'u',
        'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'ÿ' | 'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ' | 'Ÿ' => 'y',
        'đ' | 'Đ' => 'd',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        'ş' | 'Ş' => 's',
        'ğ' | 'Ğ' => 'g',
        'ł' | 'Ł' => 'l',
        _ => ch,
    }
}

fn fold_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let fc = fold_char(ch);
        if fc.is_alphanumeric() {
            for lc in fc.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_vietnamese_diacritic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            'ă' | 'Ă' | 'â' | 'Â' | 'đ' | 'Đ' | 'ê' | 'Ê' | 'ô' | 'Ô' | 'ơ' | 'Ơ' | 'ư' | 'Ư'
                | 'ạ' | 'Ạ' | 'ả' | 'Ả' | 'ấ' | 'Ấ' | 'ầ' | 'Ầ' | 'ẩ' | 'Ẩ' | 'ẫ' | 'Ẫ' | 'ậ' | 'Ậ'
                | 'ắ' | 'Ắ' | 'ằ' | 'Ằ' | 'ẳ' | 'Ẳ' | 'ẵ' | 'Ẵ' | 'ặ' | 'Ặ' | 'ẹ' | 'Ẹ' | 'ẻ' | 'Ẻ'
                | 'ẽ' | 'Ẽ' | 'ế' | 'Ế' | 'ề' | 'Ề' | 'ể' | 'Ể' | 'ễ' | 'Ễ' | 'ệ' | 'Ệ' | 'ỉ' | 'Ỉ'
                | 'ị' | 'Ị' | 'ọ' | 'Ọ' | 'ỏ' | 'Ỏ' | 'ố' | 'Ố' | 'ồ' | 'Ồ' | 'ổ' | 'Ổ' | 'ỗ' | 'Ỗ'
                | 'ộ' | 'Ộ' | 'ớ' | 'Ớ' | 'ờ' | 'Ờ' | 'ở' | 'Ở' | 'ỡ' | 'Ỡ' | 'ợ' | 'Ợ' | 'ụ' | 'Ụ'
                | 'ủ' | 'Ủ' | 'ứ' | 'Ứ' | 'ừ' | 'Ừ' | 'ử' | 'Ử' | 'ữ' | 'Ữ' | 'ự' | 'Ự' | 'ỳ' | 'Ỳ'
                | 'ỵ' | 'Ỵ' | 'ỷ' | 'Ỷ' | 'ỹ' | 'Ỹ'
        )
    })
}

fn text_matches_country_script(s: &str, gl: &str) -> bool {
    match gl {
        "VN" => has_vietnamese_diacritic(s),
        "JP" => s.chars().any(|c| matches!(c as u32, 0x3040..=0x30FF | 0x4E00..=0x9FFF)),
        "KR" => s.chars().any(|c| matches!(c as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF)),
        "TH" => s.chars().any(|c| matches!(c as u32, 0x0E00..=0x0E7F)),
        "CN" | "TW" | "HK" => s.chars().any(|c| matches!(c as u32, 0x4E00..=0x9FFF)),
        "RU" => s.chars().any(|c| matches!(c as u32, 0x0400..=0x04FF)),
        "IN" => s.chars().any(|c| matches!(c as u32, 0x0900..=0x0D7F)),
        "ES" | "MX" | "AR" | "CO" | "CL" => s.chars().any(|c| matches!(c, 'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'ü' | '¡' | '¿')),
        "BR" | "PT" => s.chars().any(|c| matches!(c, 'ã' | 'Ã' | 'õ' | 'Õ' | 'ç' | 'Ç' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'â' | 'ê')),
        "FR" => s.chars().any(|c| matches!(c, 'é' | 'è' | 'ê' | 'ë' | 'à' | 'â' | 'ç' | 'ù' | 'û' | 'ô' | 'œ')),
        "DE" | "AT" | "CH" => s.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß' | 'Ä' | 'Ö' | 'Ü')),
        "TR" => s.chars().any(|c| matches!(c, 'ğ' | 'Ğ' | 'ı' | 'İ' | 'ş' | 'Ş' | 'ç' | 'ö' | 'ü')),
        _ => false,
    }
}

fn query_matches_country(query: &str, gl: &str) -> bool {
    if text_matches_country_script(query, gl) {
        return true;
    }
    let folded = fold_text(query);
    let toks: Vec<&str> = folded.split_whitespace().collect();
    if toks.is_empty() {
        return false;
    }
    match gl {
        "VN" => {
            const VN_STRONG: &[&str] = &[
                "nhac", "vpop", "vinahouse", "bolero", "viet", "vietnam", "sontung", "hieuthuhai",
                "tlinh", "denvau", "quynh", "phuc", "minzy", "soobin", "datkaa", "binz", "karik",
                "rhymastic", "justatee", "obito", "buitruonglinh", "khong", "nhung", "thuong",
                "nguoi", "chuyen", "buon", "quen", "khoc", "tinh", "chung", "ngay", "troi",
                "trai", "hien", "muon", "chay", "khuc", "tuyen", "lien",
            ];
            const VN_COMMON: &[&str] = &[
                "anh", "em", "yeu", "nho", "mua", "dem", "mot", "hai", "ba", "cua", "tai", "noi",
                "nay", "co", "di", "ve", "ra", "vao", "lam", "tim", "dau", "sao", "con", "roi",
                "het", "khi", "nao", "bao", "gio", "ben", "xa", "gan", "hoa", "no", "mau", "pho",
                "xuan", "ha", "thu", "dong", "son", "tung", "den", "vau", "vu", "mck", "tre",
                "xua", "cu", "moi", "hay", "nhat", "ban", "hat", "bai", "ca", "khuc", "chi",
                "minh", "ta", "ai", "do", "se", "cho", "doi", "tay", "nhau", "duoc", "mat",
                "nham", "mo", "giac", "mong", "dep", "lang", "tham", "sai", "gon", "hanoi",
            ];
            if toks.iter().any(|t| VN_STRONG.contains(t)) {
                return true;
            }
            let hits = toks.iter().filter(|t| VN_COMMON.contains(t)).count();
            // Single unambiguous Vietnamese word ("em", "anh", "yeu", "nho") or >=2 Vietnamese tokens.
            (toks.len() == 1 && matches!(toks[0], "em" | "anh" | "yeu" | "nho" | "buon" | "mua" | "tinh" | "mck" | "vu"))
                || hits >= 2
                || (toks.len() >= 2 && hits * 2 >= toks.len())
        }
        "JP" => toks.iter().any(|t| matches!(*t, "jpop" | "anime" | "vocaloid" | "citypop" | "utaite")),
        "KR" => toks.iter().any(|t| matches!(*t, "kpop" | "kdrama" | "trot")),
        "TH" => toks.iter().any(|t| matches!(*t, "tpop" | "thai" | "lukthung")),
        "ID" => {
            const ID_WORDS: &[&str] = &["lagu", "musik", "dangdut", "koplo", "galau", "cinta", "rindu", "indo", "aku", "kamu", "hati"];
            toks.iter().any(|t| ID_WORDS.contains(t))
        }
        "IN" => toks.iter().any(|t| matches!(*t, "bollywood" | "hindi" | "punjabi" | "tamil" | "telugu" | "desi" | "bhojpuri")),
        "ES" | "MX" | "AR" | "CO" | "CL" => toks.iter().any(|t| matches!(*t, "musica" | "reggaeton" | "bachata" | "cumbia" | "corridos" | "salsa")),
        "BR" | "PT" => toks.iter().any(|t| matches!(*t, "sertanejo" | "pagode" | "forro" | "mpb" | "funk" | "bossa")),
        "FR" => toks.iter().any(|t| matches!(*t, "chanson" | "musique" | "francais")),
        "DE" | "AT" | "CH" => toks.iter().any(|t| matches!(*t, "deutschrap" | "schlager" | "musik")),
        "TR" => toks.iter().any(|t| matches!(*t, "turkce" | "sarki" | "arabesk")),
        _ => false,
    }
}

fn wants_long_mix(query: &str) -> bool {
    let f = fold_text(query);
    const MIX_HINTS: &[&str] = &[
        "playlist", "mix", "nonstop", "lien khuc", "lk ", "tuyen tap", "full album",
        "medley", "mashup", "lofi", "nhac tre", "nhac buon", "nhac chill", "nhac remix",
        "nhac vang", "bolero", "top 10", "top 20", "top 30", "1 hour", "1 gio",
    ];
    MIX_HINTS.iter().any(|k| f.contains(k))
}

fn is_non_music_title(title: &str) -> bool {
    let t = title.to_lowercase();
    let f = fold_text(title);
    const BLOCK_RAW: &[&str] = &[
        "review", "reaction", "react ", "phản ứng", "phân tích", "bình luận",
        "giải thích", "interview", "phỏng vấn", "podcast", "vlog", "unboxing",
        "trailer", "teaser", "behind the scenes", "hậu trường", "tutorial",
        "hướng dẫn", "gameplay", "highlights", "tin tức", "drama", "full movie",
        "phim ", "tập ", "episode", "making of", "documentary", "#shorts", "leak)",
        "bóc phốt", "scandal", "gây sốt mxh", "hết thời", "cột mốc này", "blv ",
        "talkshow", "tóm tắt", "bất ngờ xuất hiện", "nhận xét", "đánh giá",
        "e! news", "entertainment tonight", "tmz", "access hollywood", "inside edition",
        "paparazzi", "red carpet", "gossip", "breaking news", "stuns in",
        "birthday outing", "christmas party", "khiến fan", "ai cũng hóng",
    ];
    const BLOCK_FOLD: &[&str] = &[
        "reaction", "review", "podcast", "interview", "vlog", "gameplay", "unboxing",
        "gay sot", "het thoi", "cot moc", "boc phot", "tin tuc", "binh luan",
        "phan tich", "phan ung", "hau truong", "huong dan", "phong van", "talkshow",
        "entertainment tonight", "e news", "tmz", "paparazzi", "gossip",
        "ai cung hong", "khien fan", "showbiz", "sao viet", "kenh14", "saostar",
        "yan news", "cong dong mang", "netizen", "bat ngo", "tiet lo",
    ];
    BLOCK_RAW.iter().any(|w| t.contains(w)) || BLOCK_FOLD.iter().any(|w| f.contains(w))
}

fn looks_like_music_video(title: &str, artist: &str) -> bool {
    let f = fold_text(&format!("{title} {artist}"));
    const MUSIC_HINTS: &[&str] = &[
        "official music video", "official video", "official audio", "official mv",
        "lyric video", "lyrics", "visualizer", "audio", "music video", "music", "mv",
        "prod", "ft ", "feat", "remix", "cover", "acoustic", "live session", "studio",
        "nhac", "ca khuc", "bai hat", "rap", "ballad", "lofi", "bolero", "nonstop",
        "vevo", "records", "topic", "song", "album", "ost", "soundtrack",
    ];
    MUSIC_HINTS.iter().any(|h| f.contains(h))
}

/// Parse human count strings like "1.9B plays", "490M views", "245K plays", "12,345 views".
fn parse_count(raw: &str) -> u64 {
    for tok in raw.split_whitespace() {
        let clean = tok.replace(',', "");
        if clean.is_empty() || !clean.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        let last = clean.as_bytes()[clean.len() - 1].to_ascii_uppercase();
        let (num_str, mult) = match last {
            b'B' => (&clean[..clean.len() - 1], 1_000_000_000.0),
            b'M' => (&clean[..clean.len() - 1], 1_000_000.0),
            b'K' => (&clean[..clean.len() - 1], 1_000.0),
            _ => (clean.as_str(), 1.0),
        };
        if let Ok(v) = num_str.parse::<f64>() {
            if v.is_finite() && v >= 0.0 {
                return (v * mult).round() as u64;
            }
        }
    }
    0
}

/// Parse relative publish time like "3 days ago", "2 weeks ago", "1 month ago" into days.
fn parse_age_days(raw: &str) -> Option<u32> {
    let lower = raw.to_lowercase();
    let mut num: Option<u32> = None;
    for tok in lower.split_whitespace() {
        if let Ok(n) = tok.parse::<u32>() {
            num = Some(n);
            continue;
        }
        if let Some(n) = num {
            if tok.starts_with("minute") || tok.starts_with("hour") || tok.starts_with("second") {
                return Some(0);
            }
            if tok.starts_with("day") {
                return Some(n);
            }
            if tok.starts_with("week") {
                return Some(n.saturating_mul(7));
            }
            if tok.starts_with("month") {
                return Some(n.saturating_mul(30));
            }
            if tok.starts_with("year") {
                return Some(n.saturating_mul(365));
            }
        }
    }
    None
}

/// Parse "2:53" or "1:02:10" into total seconds.
fn parse_duration_secs(raw: &str) -> Option<u32> {
    let parts: Vec<u32> = raw.trim().split(':').map(|p| p.parse::<u32>().ok()).collect::<Option<_>>()?;
    match parts.as_slice() {
        [m, s] => Some(m * 60 + s),
        [h, m, s] => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// Normalize song titles (diacritic-folded, brackets removed) so studio YTM tracks match
/// their official YouTube video equivalents cleanly.
fn norm_title(s: &str) -> String {
    let mut cleaned = String::with_capacity(s.len());
    let mut depth = 0u8;
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth = depth.saturating_add(1),
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    fold_text(&cleaned)
}

fn post_json(url: &str, origin: &str, accept_lang: &str, payload: &str, timeout_secs: u64) -> Result<Vec<u8>, String> {
    let mut child = curl()
        .args([
            "-fsSL",
            "--max-time",
            &timeout_secs.to_string(),
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json; charset=utf-8",
            "-H",
            &format!("Origin: {origin}"),
            "-H",
            &format!("Accept-Language: {accept_lang}"),
            "--data-binary",
            "@-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Request failed: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("Request error: {e}"))?;
    if !out.status.success() {
        return Err("Upstream HTTP error".into());
    }
    Ok(out.stdout)
}

fn ytm_query(query: &str, gl: &str, params: &str, limit: usize, filter_titles: bool, allow_long: bool) -> Result<Vec<YtTrack>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260101.01.00",
                "hl": "en",
                "gl": gl
            }
        },
        "query": query,
        "params": params
    })
    .to_string();

    let body = post_json(YTM_SEARCH_URL, "https://music.youtube.com", country_accept_language(gl), &payload, 10)?;
    let root: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "Invalid YouTube Music response")?;
    let shelves = root
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    let Some(shelves) = shelves else {
        return Ok(Vec::new());
    };

    let max_dur = if allow_long { 7200 } else { 780 };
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
            let col1_runs = m
                .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")
                .and_then(|v| v.as_array());
            let artist = col1_runs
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

            // Skip long multi-song compilations/playlists unless the user asked for a mix/playlist.
            if let Some(runs) = col1_runs {
                let dur = runs
                    .iter()
                    .filter_map(|r| r.get("text").and_then(|x| x.as_str()))
                    .filter_map(parse_duration_secs)
                    .next_back();
                if let Some(d) = dur {
                    if d < 35 || d > max_dur {
                        continue;
                    }
                }
            }

            // Parse play/view count from flexColumns[2] ("490M plays") or col1 tail ("10M views").
            let col2_text = m
                .pointer("/flexColumns/2/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mut plays = parse_count(col2_text);
            if plays == 0 {
                if let Some(runs) = col1_runs {
                    for r in runs {
                        let txt = r.get("text").and_then(|x| x.as_str()).unwrap_or("");
                        if txt.contains("play") || txt.contains("view") {
                            plays = parse_count(txt);
                            break;
                        }
                    }
                }
            }

            let cover = m
                .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.last())
                .and_then(|t| t.get("url"))
                .and_then(|u| u.as_str())
                .map(|u| u.replace("w60-h60", "w300-h300").replace("w120-h120", "w300-h300"))
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));

            if !tracks.iter().any(|t: &YtTrack| t.id == id) {
                tracks.push(YtTrack {
                    id: id.to_string(),
                    title,
                    artist,
                    cover,
                    plays,
                    age_days: None,
                    bucket: String::new(),
                    score: 0,
                    is_local: false,
                });
            }
        }
    }
    Ok(tracks)
}

/// Fetch fresh music releases (uploaded this year) matching the user's exact query in their IP region.
/// Never appends English-only suffixes so Vietnamese / Japanese / Korean / local MVs surface cleanly.
fn yt_recent_music(query: &str, gl: &str, limit: usize, allow_long: bool) -> Result<Vec<YtTrack>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20260101.00.00",
                "hl": "en",
                "gl": gl
            }
        },
        "query": query,
        "params": YT_THIS_YEAR_VIDEO_PARAM
    })
    .to_string();

    let body = post_json(YT_SEARCH_URL, "https://www.youtube.com", country_accept_language(gl), &payload, 6)?;
    let root: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "Bad JSON")?;
    let sections = root
        .pointer("/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    let Some(sections) = sections else {
        return Ok(Vec::new());
    };

    let max_dur = if allow_long { 7200 } else { 720 };
    let mut out = Vec::new();
    for sec in sections {
        let Some(items) = sec.pointer("/itemSectionRenderer/contents").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in items {
            if out.len() >= limit {
                break;
            }
            let Some(v) = item.get("videoRenderer") else { continue };
            let id = v.get("videoId").and_then(|x| x.as_str()).unwrap_or("");
            if !valid_yt_id(id) {
                continue;
            }
            let title = v
                .pointer("/title/runs/0/text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() || is_non_music_title(&title) {
                continue;
            }
            let artist = v
                .pointer("/ownerText/runs/0/text")
                .and_then(|x| x.as_str())
                .unwrap_or("YouTube")
                .trim()
                .to_string();
            if is_non_music_title(&artist) {
                continue;
            }
            if !allow_long {
                let tf = fold_text(&title);
                if tf.contains("playlist") || tf.contains("tuyen tap") || tf.contains("full album") {
                    continue;
                }
            }
            let dur_str = v.pointer("/lengthText/simpleText").and_then(|x| x.as_str()).unwrap_or("");
            let Some(dur) = parse_duration_secs(dur_str) else { continue };
            if dur < 45 || dur > max_dur {
                continue;
            }
            let pub_str = v.pointer("/publishedTimeText/simpleText").and_then(|x| x.as_str()).unwrap_or("");
            let Some(age) = parse_age_days(pub_str) else { continue };
            if age > 365 {
                continue;
            }
            let views_str = v
                .pointer("/shortViewCountText/simpleText")
                .or_else(|| v.pointer("/viewCountText/simpleText"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let plays = parse_count(views_str);
            if !out.iter().any(|t: &YtTrack| t.id == id) {
                out.push(YtTrack {
                    id: id.to_string(),
                    title,
                    artist,
                    cover: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                    plays,
                    age_days: Some(age),
                    bucket: String::new(),
                    score: 0,
                    is_local: false,
                });
            }
        }
    }
    Ok(out)
}

fn track_is_local_country(t: &YtTrack, qf: &str, gl: &str, local_query: bool) -> bool {
    if text_matches_country_script(&t.title, gl) || text_matches_country_script(&t.artist, gl) {
        return true;
    }
    if local_query && !qf.is_empty() {
        let af = fold_text(&t.artist);
        let tf = fold_text(&t.title);
        // Catch local artists releasing English-titled tracks (e.g. "HIEUTHUHAI - Exit Sign", "MONO - Waiting For You").
        if af == qf || (qf.len() >= 3 && af.contains(qf)) || (af.len() >= 3 && qf.contains(&af)) {
            return true;
        }
        let qtoks: Vec<&str> = qf.split_whitespace().collect();
        if qtoks.len() >= 2 && qtoks.iter().all(|tok| tf.contains(tok) || af.contains(tok)) {
            return true;
        }
    }
    false
}

/// Rank YouTube Music + recent YouTube releases like YouTube's search engine:
/// 1) Country-local priority when the query matches the user's IP country/language.
/// 2) Most relevant AND newest tracks first, cascading cleanly to classics and less relevant matches at the bottom.
fn rank_youtube_results(
    query: &str,
    gl: &str,
    songs: Vec<YtTrack>,
    recent: Vec<YtTrack>,
) -> Vec<YtTrack> {
    let qf = fold_text(query);
    let qtoks: Vec<&str> = qf.split_whitespace().collect();

    // Detect whether this query belongs to the user's IP country via either the query itself
    // or consensus of YouTube's top regional results (catches ASCII local artist names like "mck", "hieuthuhai").
    let top_script_hits = songs
        .iter()
        .take(5)
        .chain(recent.iter().take(3))
        .filter(|t| text_matches_country_script(&t.title, gl) || text_matches_country_script(&t.artist, gl))
        .count();
    let local_mode = query_matches_country(query, gl) || top_script_hits >= 2;

    // Candidate = (track, yt_rank, is_studio_ytm)
    let mut pool: Vec<(YtTrack, usize, bool)> = songs
        .into_iter()
        .enumerate()
        .map(|(i, t)| (t, i, true))
        .collect();

    // Merge recent YouTube releases: enrich matching clean YTM studio tracks with exact publish age,
    // and add brand-new MVs/singles not yet in YTM Songs (only if they look like genuine music).
    for (ri, r) in recent.into_iter().enumerate() {
        let rn = norm_title(&r.title);
        if let Some((existing, _, _)) = pool.iter_mut().find(|(s, _, _)| {
            if s.id == r.id {
                return true;
            }
            let sn = norm_title(&s.title);
            !sn.is_empty() && sn.len() >= 3 && (rn == sn || rn.contains(&sn) || sn.contains(&rn))
        }) {
            if existing.age_days.is_none_or(|cur| r.age_days.unwrap_or(999) < cur) {
                existing.age_days = r.age_days;
            }
            if r.plays > existing.plays {
                existing.plays = r.plays;
            }
        } else if looks_like_music_video(&r.title, &r.artist) {
            pool.push((r, ri, false));
        }
    }

    let mut scored: Vec<(YtTrack, i32)> = pool
        .into_iter()
        .map(|(mut t, yt_rank, is_studio)| {
            let tf = norm_title(&t.title);
            let tf_full = fold_text(&t.title);
            let af = fold_text(&t.artist);
            let combined = format!("{tf_full} {af}");

            // A. Query relevance (dominant signal, diacritic-insensitive across title + artist).
            let mut rel: f64 = 0.0;
            let exact_title = !qf.is_empty() && (tf == qf || tf_full == qf);
            let exact_artist = !qf.is_empty()
                && (af == qf
                    || (qf.len() >= 3 && af.starts_with(&qf))
                    || (qtoks.len() >= 2 && af.contains(&qf)));
            let title_contains = qf.len() >= 2 && (tf.contains(&qf) || tf_full.contains(&qf));
            let artist_contains = qf.len() >= 2 && af.contains(&qf);

            if exact_title {
                rel += 125.0;
            } else if exact_artist {
                rel += 108.0;
            } else if title_contains {
                rel += 96.0;
            } else if artist_contains {
                rel += 88.0;
            }

            let matched_toks = qtoks
                .iter()
                .filter(|tok| combined.split_whitespace().any(|w| w == **tok || (tok.len() >= 3 && w.starts_with(**tok))))
                .count();
            let ratio = if qtoks.is_empty() { 0.0 } else { matched_toks as f64 / qtoks.len() as f64 };
            rel += ratio * 70.0;

            if !qtoks.is_empty() && matched_toks == 0 && !title_contains && !artist_contains {
                rel -= 120.0;
            } else if qtoks.len() >= 2 && ratio < 0.5 && !title_contains && !artist_contains {
                rel -= 65.0;
            }

            // Preserve YouTube's own relevance order signal.
            let rank_bonus = if is_studio {
                (40i32 - (yt_rank as i32) * 3).max(0) as f64
            } else {
                (32i32 - (yt_rank as i32) * 3).max(0) as f64
            };
            rel += rank_bonus;

            // B. Recency boost: newest relevant tracks always rise to the top!
            let recency: f64 = if rel >= 55.0 {
                match t.age_days {
                    Some(d) if d <= 14 => 64.0,
                    Some(d) if d <= 45 => 52.0,
                    Some(d) if d <= 120 => 40.0,
                    Some(d) if d <= 240 => 28.0,
                    Some(d) if d <= 365 => 18.0,
                    Some(d) if d <= 730 => 8.0,
                    _ => 0.0,
                }
            } else {
                0.0
            };

            // C. Logarithmic popularity (keeps big hits strong without letting 10-year-old hits crush new drops).
            let pop = if t.plays > 0 { ((t.plays as f64) + 1.0).log10() * 4.5 } else { 0.0 };

            // D. IP Country match boost / foreign noise suppression when query is local to user's country.
            let is_local = track_is_local_country(&t, &qf, gl, local_mode);
            t.is_local = is_local;
            let geo_bonus = if local_mode {
                if is_local { 55.0 } else { -95.0 }
            } else {
                0.0
            };

            let studio_bonus = if is_studio { 22.0 } else { 0.0 };
            let total = (rel + recency + pop + geo_bonus + studio_bonus).round() as i32;
            t.score = total;
            t.bucket.clear();
            (t, total)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.age_days.unwrap_or(9999).cmp(&b.0.age_days.unwrap_or(9999)))
            .then_with(|| b.0.plays.cmp(&a.0.plays))
    });

    // When searching in the user's own country language and enough local results exist,
    // keep local-country music cleanly ahead and drop unrelated foreign noise.
    if local_mode {
        let local_count = scored.iter().filter(|(t, s)| t.is_local && *s >= 40).count();
        if local_count >= 5 {
            scored.retain(|(t, s)| t.is_local || *s >= 140);
        }
    }

    scored.into_iter().take(18).map(|(t, _)| t).collect()
}

/// Live Trending + New Releases recommendations from YouTube Music Explore localized to user's IP country.
pub fn yt_discover() -> Result<Vec<YtTrack>, String> {
    let gl = detect_user_region();
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260101.01.00",
                "hl": "en",
                "gl": gl
            }
        },
        "browseId": "FEmusic_explore"
    })
    .to_string();

    let body = post_json(YTM_BROWSE_URL, "https://music.youtube.com", country_accept_language(&gl), &payload, 8)?;
    let root: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "Bad Explore JSON")?;
    let shelves = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    let Some(shelves) = shelves else {
        return Ok(Vec::new());
    };

    let mut trending = Vec::new();
    let mut new_rel = Vec::new();
    for sh in shelves {
        let Some(c) = sh.get("musicCarouselShelfRenderer") else { continue };
        let heading = c
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title/runs")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                    .collect::<String>()
            })
            .unwrap_or_default()
            .to_lowercase();
        let is_trending = heading.contains("trending");
        let is_new = heading.contains("new");
        if !is_trending && !is_new {
            continue;
        }
        let Some(contents) = c.get("contents").and_then(|v| v.as_array()) else { continue };
        for it in contents {
            if let Some(m) = it.get("musicResponsiveListItemRenderer") {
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
                if title.is_empty() || is_non_music_title(&title) {
                    continue;
                }
                let col1 = m
                    .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")
                    .and_then(|v| v.as_array());
                let artist = col1
                    .and_then(|runs| runs.first())
                    .and_then(|r| r.get("text"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("YouTube Music")
                    .trim()
                    .to_string();
                let plays = col1
                    .map(|runs| {
                        runs.iter()
                            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                            .find(|s| s.contains("view") || s.contains("play"))
                            .map(parse_count)
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                let cover = m
                    .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.last())
                    .and_then(|t| t.get("url"))
                    .and_then(|u| u.as_str())
                    .map(|u| u.replace("w60-h60", "w300-h300").replace("w120-h120", "w300-h300"))
                    .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
                let track = YtTrack {
                    id: id.to_string(),
                    title,
                    artist,
                    cover,
                    plays,
                    age_days: is_new.then_some(7),
                    bucket: if is_trending { "trending" } else { "new" }.into(),
                    score: 0,
                    is_local: true,
                };
                if is_trending && trending.len() < 8 && !trending.iter().any(|x: &YtTrack| x.id == id) {
                    trending.push(track);
                } else if is_new && new_rel.len() < 8 && !new_rel.iter().any(|x: &YtTrack| x.id == id) {
                    new_rel.push(track);
                }
            } else if let Some(m) = it.get("musicTwoRowItemRenderer") {
                let id = m
                    .pointer("/navigationEndpoint/watchEndpoint/videoId")
                    .or_else(|| m.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !valid_yt_id(id) {
                    continue;
                }
                let title = m
                    .pointer("/title/runs/0/text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if title.is_empty() || is_non_music_title(&title) {
                    continue;
                }
                let sub = m.pointer("/subtitle/runs").and_then(|v| v.as_array());
                let artist = sub
                    .and_then(|runs| runs.first())
                    .and_then(|r| r.get("text"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("YouTube Music")
                    .trim()
                    .to_string();
                let plays = sub
                    .map(|runs| {
                        runs.iter()
                            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                            .find(|s| s.contains("view") || s.contains("play"))
                            .map(parse_count)
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                let cover = m
                    .pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.last())
                    .and_then(|t| t.get("url"))
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
                let track = YtTrack {
                    id: id.to_string(),
                    title,
                    artist,
                    cover,
                    plays,
                    age_days: is_new.then_some(7),
                    bucket: if is_trending { "trending" } else { "new" }.into(),
                    score: 0,
                    is_local: true,
                };
                if is_trending && trending.len() < 8 && !trending.iter().any(|x: &YtTrack| x.id == id) {
                    trending.push(track);
                } else if is_new && new_rel.len() < 8 && !new_rel.iter().any(|x: &YtTrack| x.id == id) {
                    new_rel.push(track);
                }
            }
        }
    }

    trending.sort_by_key(|t| std::cmp::Reverse(t.plays));
    new_rel.retain(|r| !trending.iter().any(|t| t.id == r.id));
    new_rel.sort_by_key(|t| std::cmp::Reverse(t.plays));
    trending.extend(new_rel);
    Ok(trending)
}

pub fn yt_search(query: &str, data_dir: Option<&Path>) -> Result<Vec<YtTrack>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let gl = detect_user_region();
    let allow_long = wants_long_mix(q);

    // Run studio Songs lookup + this-year regional releases lookup in parallel so search stays fast.
    let (songs_res, recent_res) = std::thread::scope(|s| {
        let gl_ref = gl.as_str();
        let h_songs = s.spawn(move || ytm_query(q, gl_ref, YTM_SONGS_PARAM, 16, true, allow_long));
        let h_recent = s.spawn(move || yt_recent_music(q, gl_ref, 12, allow_long));
        (
            h_songs.join().unwrap_or_else(|_| Err("Songs thread failed".into())),
            h_recent.join().unwrap_or_else(|_| Ok(Vec::new())),
        )
    });

    if let Ok(mut songs) = songs_res {
        // Supplement with filtered YouTube Music Videos when few official studio songs match (covers/remixes/viral MVs).
        if songs.len() < 6 {
            if let Ok(vids) = ytm_query(q, &gl, YTM_VIDEOS_PARAM, 10, true, allow_long) {
                for v in vids {
                    if songs.len() >= 16 {
                        break;
                    }
                    if !songs.iter().any(|t| t.id == v.id) {
                        songs.push(v);
                    }
                }
            }
        }
        let recent = recent_res.unwrap_or_default();
        if !songs.is_empty() || !recent.is_empty() {
            return Ok(rank_youtube_results(q, &gl, songs, recent));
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
        &format!("ytsearch12:{q}"),
    ]);
    let stdout = output_with_timeout(cmd, 30).map_err(|_| "YouTube search failed".to_string())?;
    let text = String::from_utf8_lossy(&stdout);
    let max_dur = if allow_long { 7200.0 } else { 780.0 };
    let mut tracks = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("is_live").and_then(|x| x.as_bool()) == Some(true) {
            continue;
        }
        let dur = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(180.0);
        if !(45.0..=max_dur).contains(&dur) {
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
        let plays = v.get("view_count").and_then(|x| x.as_u64()).unwrap_or(0);
        tracks.push(YtTrack {
            cover: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
            id: id.to_string(),
            title,
            artist,
            plays,
            age_days: None,
            bucket: String::new(),
            score: 0,
            is_local: false,
        });
    }
    Ok(rank_youtube_results(q, &gl, tracks, Vec::new()))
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

    #[test]
    fn count_age_and_duration_parsers() {
        assert_eq!(parse_count("1.9B plays"), 1_900_000_000);
        assert_eq!(parse_count("490M views"), 490_000_000);
        assert_eq!(parse_count("245K plays"), 245_000);
        assert_eq!(parse_count("12,345 views"), 12_345);
        assert_eq!(parse_count("no numbers"), 0);

        assert_eq!(parse_age_days("Streamed 5 hours ago"), Some(0));
        assert_eq!(parse_age_days("10 days ago"), Some(10));
        assert_eq!(parse_age_days("3 weeks ago"), Some(21));
        assert_eq!(parse_age_days("2 months ago"), Some(60));
        assert_eq!(parse_age_days("1 year ago"), Some(365));
        assert_eq!(parse_age_days(""), None);

        assert_eq!(parse_duration_secs("2:53"), Some(173));
        assert_eq!(parse_duration_secs("1:02:10"), Some(3730));
        assert_eq!(parse_duration_secs("bad"), None);
    }

    #[test]
    fn country_json_and_query_detection() {
        assert_eq!(parse_country_from_json(br#"{"ip":"1.2.3.4","country":"vn"}"#).as_deref(), Some("VN"));
        assert_eq!(parse_country_from_json(br#"{"success":true,"country_code":"JP"}"#).as_deref(), Some("JP"));
        assert_eq!(parse_country_from_json(br#"{"country":"INVALID"}"#), None);

        assert_eq!(fold_text("Sơn Tùng M-TP"), "son tung m tp");
        assert_eq!(fold_text("Đừng Làm Trái Tim Anh Đau"), "dung lam trai tim anh dau");

        assert!(query_matches_country("sơn tùng", "VN"));
        assert!(query_matches_country("son tung", "VN"));
        assert!(query_matches_country("nhac tre", "VN"));
        assert!(query_matches_country("em", "VN"));
        assert!(!query_matches_country("taylor swift", "VN"));
        assert!(!query_matches_country("eminem", "VN"));
        assert!(query_matches_country("夜に駆ける", "JP"));
        assert!(query_matches_country("아이유", "KR"));
    }

    #[test]
    fn ranks_newest_relevant_and_local_country_first() {
        let mk = |id: &str, title: &str, artist: &str, plays: u64, age: Option<u32>| YtTrack {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            cover: String::new(),
            plays,
            age_days: age,
            bucket: String::new(),
            score: 0,
            is_local: false,
        };
        let songs = vec![
            mk("old1", "Nơi Này Có Anh", "Sơn Tùng M-TP", 490_000_000, None),
            mk("new1", "SUPERCAR", "Sơn Tùng M-TP", 10_000_000, None),
            mk("old2", "Âm Thầm Bên Em", "Sơn Tùng M-TP", 206_000_000, None),
            mk("mid1", "Come My Way", "Sơn Tùng M-TP & Tyga", 48_000_000, None),
            mk("old3", "Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP", 157_000_000, None),
            mk("for1", "Random Foreign Mega Hit", "Foreign Star", 900_000_000, None),
        ];
        let recent = vec![
            mk("mv1", "SON TUNG M-TP | SUPERCAR | OFFICIAL MUSIC VIDEO", "Sơn Tùng M-TP Official", 10_000_000, Some(11)),
            mk("mv2", "SON TUNG M-TP x TYGA | COME MY WAY | OFFICIAL MUSIC VIDEO", "Sơn Tùng M-TP Official", 45_000_000, Some(180)),
        ];
        let ranked = rank_youtube_results("son tung", "VN", songs, recent);
        // Newest + relevant (SUPERCAR, 11 days) #1, recent hit (Come My Way, 180d) #2, classic mega-hit #3!
        assert_eq!(ranked[0].id, "new1");
        assert_eq!(ranked[1].id, "mid1");
        assert_eq!(ranked[2].id, "old1");
        // Unrelated foreign song (900M plays!) is filtered out for VN-local query!
        assert!(!ranked.iter().any(|t| t.id == "for1"));

        // Exact song title search puts that exact song at #1 even without Vietnamese diacritics!
        let exact = rank_youtube_results(
            "noi nay co anh",
            "VN",
            vec![
                mk("new1", "SUPERCAR", "Sơn Tùng M-TP", 10_000_000, Some(11)),
                mk("old1", "Nơi Này Có Anh", "Sơn Tùng M-TP", 490_000_000, None),
            ],
            Vec::new(),
        );
        assert_eq!(exact[0].id, "old1");
    }

    #[test]
    #[ignore]
    fn live_search_smoke() {
        let gl = detect_user_region();
        println!("Detected IP region: {gl}");
        for q in ["son tung", "hieuthuhai", "noi nay co anh", "em", "nhac tre", "taylor swift"] {
            let res = yt_search(q, None).expect("live search");
            println!("\n=== LIVE QUERY: '{q}' ({} results) ===", res.len());
            for (i, t) in res.iter().take(6).enumerate() {
                println!(
                    "  #{} [score={} local={} age={:?} plays={}] {} — {}",
                    i + 1, t.score, t.is_local, t.age_days, t.plays, t.title, t.artist
                );
            }
            assert!(!res.is_empty(), "empty results for {q}");
        }
    }
}
