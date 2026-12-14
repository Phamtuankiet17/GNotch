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

fn is_non_music_title(title: &str) -> bool {
    let t = title.to_lowercase();
    const BLOCK: &[&str] = &[
        "review", "reaction", "react ", "phản ứng", "phân tích", "bình luận",
        "giải thích", "interview", "phỏng vấn", "podcast", "vlog", "unboxing",
        "trailer", "teaser", "behind the scenes", "hậu trường", "tutorial",
        "hướng dẫn", "gameplay", "highlights", "tin tức", "drama", "full movie",
        "phim ", "tập ", "episode", "making of", "documentary", "#shorts", "leak)",
    ];
    BLOCK.iter().any(|w| t.contains(w))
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

/// Normalize song titles so studio YTM tracks match their official YouTube video equivalents.
fn norm_title(s: &str) -> String {
    let mut cleaned = String::with_capacity(s.len());
    let mut depth = 0u8;
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth = depth.saturating_add(1),
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => {
                if ch.is_alphanumeric() || ch.is_whitespace() {
                    for lc in ch.to_lowercase() {
                        cleaned.push(lc);
                    }
                } else {
                    cleaned.push(' ');
                }
            }
            _ => {}
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn post_json(url: &str, origin: &str, payload: &str, timeout_secs: u64) -> Result<Vec<u8>, String> {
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

    let body = post_json(YTM_SEARCH_URL, "https://music.youtube.com", &payload, 10)?;
    let root: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "Invalid YouTube Music response")?;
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
                });
            }
        }
    }
    Ok(tracks)
}

/// Fetch fresh music releases (uploaded this year) matching the user's query with real publish age.
fn yt_recent_music(query: &str, limit: usize) -> Result<Vec<YtTrack>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20260101.00.00",
                "hl": "en",
                "gl": "VN"
            }
        },
        "query": format!("{query} official audio"),
        "params": YT_THIS_YEAR_VIDEO_PARAM
    })
    .to_string();

    let body = post_json(YT_SEARCH_URL, "https://www.youtube.com", &payload, 6)?;
    let root: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "Bad JSON")?;
    let sections = root
        .pointer("/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    let Some(sections) = sections else {
        return Ok(Vec::new());
    };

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
            let dur_str = v.pointer("/lengthText/simpleText").and_then(|x| x.as_str()).unwrap_or("");
            let Some(dur) = parse_duration_secs(dur_str) else { continue };
            if !(45..=900).contains(&dur) {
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
            let artist = v
                .pointer("/ownerText/runs/0/text")
                .and_then(|x| x.as_str())
                .unwrap_or("YouTube")
                .trim()
                .to_string();
            if !out.iter().any(|t: &YtTrack| t.id == id) {
                out.push(YtTrack {
                    id: id.to_string(),
                    title,
                    artist,
                    cover: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                    plays,
                    age_days: Some(age),
                    bucket: "new".into(),
                });
            }
        }
    }
    Ok(out)
}

/// Arrange search matches into Trending (highest popularity & query match) first,
/// followed by New Releases (newest uploaded tracks matching the query).
fn rank_trending_then_new(query: &str, mut songs: Vec<YtTrack>, recent: Vec<YtTrack>) -> Vec<YtTrack> {
    let qn = norm_title(query);
    let mut extras = Vec::new();

    // Enrich clean YTM studio tracks with release age from recent matches instead of duplicating.
    for r in recent {
        let rn = norm_title(&r.title);
        if let Some(existing) = songs.iter_mut().find(|s| {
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
        } else {
            extras.push(r);
        }
    }

    let title_hit = |t: &YtTrack| -> bool {
        if qn.len() < 2 {
            return false;
        }
        let tn = norm_title(&t.title);
        tn == qn || tn.contains(&qn)
    };

    // Split into Trending (top hits / direct title matches) and New Releases (recent <= 365 days).
    let mut trending: Vec<YtTrack> = Vec::new();
    let mut new_rel: Vec<YtTrack> = Vec::new();

    // Sort studio tracks by exact title match first, then highest play count (most trending first).
    songs.sort_by(|a, b| {
        title_hit(b)
            .cmp(&title_hit(a))
            .then_with(|| b.plays.cmp(&a.plays))
    });

    // Reserve recent non-exact-title studio tracks (when enough top hits exist) for New Releases,
    // while keeping top mega-hits and exact song title matches right in Trending.
    let top_plays = songs.first().map(|s| s.plays).unwrap_or(0);
    for mut s in songs {
        let is_fresh = s.age_days.is_some_and(|d| d <= 365);
        let is_exact = title_hit(&s);
        let is_top_hit = top_plays > 0 && s.plays >= top_plays / 3;
        if is_fresh && !is_exact && !is_top_hit && trending.len() >= 3 {
            s.bucket = "new".into();
            new_rel.push(s);
        } else if trending.len() < 8 {
            s.bucket = "trending".into();
            trending.push(s);
        } else if is_fresh {
            s.bucket = "new".into();
            new_rel.push(s);
        } else {
            s.bucket = "trending".into();
            trending.push(s);
        }
    }

    for mut r in extras {
        if new_rel.len() >= 6 {
            break;
        }
        r.bucket = "new".into();
        new_rel.push(r);
    }

    // New Releases sorted newest first, then by views.
    new_rel.sort_by(|a, b| {
        a.age_days
            .unwrap_or(999)
            .cmp(&b.age_days.unwrap_or(999))
            .then_with(|| b.plays.cmp(&a.plays))
    });

    trending.extend(new_rel);
    trending
}

/// Live Trending + New Releases recommendations from YouTube Music Explore (for empty search state).
pub fn yt_discover() -> Result<Vec<YtTrack>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260101.01.00",
                "hl": "en",
                "gl": "VN"
            }
        },
        "browseId": "FEmusic_explore"
    })
    .to_string();

    let body = post_json(YTM_BROWSE_URL, "https://music.youtube.com", &payload, 8)?;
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
    // Run studio Songs lookup + this-year New Releases lookup in parallel so search stays fast.
    let (songs_res, recent_res) = std::thread::scope(|s| {
        let h_songs = s.spawn(|| ytm_query(q, YTM_SONGS_PARAM, 14, false));
        let h_recent = s.spawn(|| yt_recent_music(q, 6));
        (
            h_songs.join().unwrap_or_else(|_| Err("Songs thread failed".into())),
            h_recent.join().unwrap_or_else(|_| Ok(Vec::new())),
        )
    });

    if let Ok(mut songs) = songs_res {
        // Supplement with filtered YouTube Music Videos only when few official songs match (covers/remixes).
        if songs.len() < 4 {
            if let Ok(vids) = ytm_query(q, YTM_VIDEOS_PARAM, 8, true) {
                for v in vids {
                    if songs.len() >= 14 {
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
            return Ok(rank_trending_then_new(q, songs, recent));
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
        let plays = v.get("view_count").and_then(|x| x.as_u64()).unwrap_or(0);
        tracks.push(YtTrack {
            cover: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
            id: id.to_string(),
            title,
            artist,
            plays,
            age_days: None,
            bucket: "trending".into(),
        });
    }
    tracks.sort_by_key(|t| std::cmp::Reverse(t.plays));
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
    fn ranks_trending_first_then_new_releases() {
        let mk = |id: &str, title: &str, plays: u64, age: Option<u32>| YtTrack {
            id: id.into(),
            title: title.into(),
            artist: "Artist".into(),
            cover: String::new(),
            plays,
            age_days: age,
            bucket: String::new(),
        };
        let songs = vec![
            mk("s1", "Brand New Single", 10_000_000, None),
            mk("s2", "Mega Hit", 490_000_000, None),
            mk("s3", "Classic Hit", 300_000_000, None),
            mk("s4", "Popular Track", 200_000_000, None),
        ];
        let recent = vec![
            mk("v1", "Artist - Brand New Single (Official Audio)", 10_000_000, Some(10)),
            mk("v2", "Artist - Fresh Drop (Official Audio)", 2_000_000, Some(3)),
        ];
        let ranked = rank_trending_then_new("artist", songs, recent);
        assert_eq!(ranked[0].id, "s2"); // 490M trending first
        assert_eq!(ranked[0].bucket, "trending");
        assert_eq!(ranked[1].id, "s3"); // 300M second
        assert_eq!(ranked[2].id, "s4"); // 200M third
        // New releases right after trending, newest first (3 days before 10 days), deduplicated!
        let new_ids: Vec<&str> = ranked.iter().filter(|t| t.bucket == "new").map(|t| t.id.as_str()).collect();
        assert_eq!(new_ids, vec!["v2", "s1"]);
    }
}
