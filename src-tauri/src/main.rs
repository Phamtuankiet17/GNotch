#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod media;
mod proxy;
mod win;

use serde::Serialize;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Copy, Debug, PartialEq)]
struct DesiredBounds {
    width: f64,
    height: f64,
    top_gap: f64,
    right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PhysicalRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Default)]
struct BoundsTracker {
    desired: Option<DesiredBounds>,
    applied: Option<PhysicalRect>,
    work_area: Option<(i32, i32, i32, i32)>,
}

fn bounds_tracker() -> &'static Mutex<BoundsTracker> {
    static TRACKER: OnceLock<Mutex<BoundsTracker>> = OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(BoundsTracker::default()))
}

/// Compute exact physical window bounds anchored flush to the primary monitor's left/right edge.
fn compute_bounds(
    work_x: i32,
    work_y: i32,
    work_w: i32,
    work_h: i32,
    scale: f64,
    desired: DesiredBounds,
) -> (PhysicalRect, f64) {
    let s = if scale.is_finite() && scale > 0.1 { scale } else { 1.0 };
    let logical_work_h = (work_h as f64 / s).max(80.0);
    let logical_work_w = (work_w as f64 / s).max(16.0);
    let safe_w = if desired.width.is_finite() {
        desired.width.clamp(16.0, 900.0).min(logical_work_w)
    } else {
        74.0
    };
    let safe_h = if desired.height.is_finite() {
        desired.height.max(40.0)
    } else {
        174.0
    };
    let safe_top = if desired.top_gap.is_finite() { desired.top_gap } else { 16.0 };
    let lh = safe_h.min((logical_work_h - 16.0).max(80.0));
    let clamped_top = safe_top.clamp(0.0, (logical_work_h - lh).max(0.0));
    // Ceil physical dimensions so fractional DPI (125%, 150%, 175%) never clips 1px off the UI.
    let pw = (safe_w * s).ceil().max(1.0) as i32;
    let ph = (lh * s).ceil().max(1.0) as i32;
    let x = if desired.right {
        work_x + work_w - pw
    } else {
        work_x
    };
    let max_y = work_y + (work_h - ph).max(0);
    let y = (work_y + (clamped_top * s).round() as i32).clamp(work_y, max_y);
    (PhysicalRect { x, y, width: pw, height: ph }, clamped_top)
}

fn apply_bounds(window: &WebviewWindow, desired: DesiredBounds) -> Result<f64, String> {
    let m = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let wa = m.work_area();
    let mut work = (
        wa.position.x,
        wa.position.y,
        wa.size.width as i32,
        wa.size.height as i32,
    );
    let (mut rect, mut clamped_top) =
        compute_bounds(work.0, work.1, work.2, work.3, m.scale_factor(), desired);

    let hwnd = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    let was_visible = window.is_visible().unwrap_or(false);

    if hwnd != 0 {
        // Move + resize + keep topmost in one atomic Win32 call so collapsing on a monitor edge
        // never briefly straddles an adjacent monitor with a different DPI.
        win::set_window_bounds(hwnd, rect.x, rect.y, rect.width, rect.height, was_visible);
        if !was_visible {
            window.show().map_err(|e| e.to_string())?;
            win::keep_on_top(hwnd);
        }
        // If crossing from another monitor triggered a synchronous WM_DPICHANGED override,
        // re-apply once now that the window's DPI has settled on the target monitor.
        let target = (rect.x, rect.y, rect.width, rect.height);
        if win::window_rect(hwnd) != Some(target) {
            if let Ok(Some(m2)) = window.primary_monitor() {
                let wa2 = m2.work_area();
                work = (
                    wa2.position.x,
                    wa2.position.y,
                    wa2.size.width as i32,
                    wa2.size.height as i32,
                );
                let (r2, top2) =
                    compute_bounds(work.0, work.1, work.2, work.3, m2.scale_factor(), desired);
                rect = r2;
                clamped_top = top2;
            }
            win::set_window_bounds(hwnd, rect.x, rect.y, rect.width, rect.height, true);
        }
        // If the WebView2 child container drifted out of sync with the outer window (e.g. after a
        // fullscreen game DPI/resolution switch), force Wry to re-sync controller bounds.
        let final_target = (rect.x, rect.y, rect.width, rect.height);
        if let Some(child_rect) = win::child_window_rect(hwnd) {
            if child_rect != final_target {
                win::notify_size(hwnd, rect.width, rect.height);
            }
        }
    } else {
        window
            .set_position(PhysicalPosition::new(rect.x, rect.y))
            .map_err(|e| e.to_string())?;
        window
            .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
            .map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
    }

    if let Ok(mut guard) = bounds_tracker().lock() {
        guard.desired = Some(DesiredBounds {
            top_gap: clamped_top,
            ..desired
        });
        guard.applied = Some(rect);
        guard.work_area = Some(work);
    }
    Ok(clamped_top)
}

/// Re-anchor the window if DPI, monitor geometry, or a fullscreen game shifted/clipped it.
fn reapply_bounds_if_drifted(window: &WebviewWindow) {
    let desired = bounds_tracker().lock().ok().and_then(|g| g.desired);
    let Some(d) = desired else { return };
    let Ok(Some(m)) = window.primary_monitor() else { return };
    let wa = m.work_area();
    let work = (
        wa.position.x,
        wa.position.y,
        wa.size.width as i32,
        wa.size.height as i32,
    );
    let (expected, _) = compute_bounds(work.0, work.1, work.2, work.3, m.scale_factor(), d);
    let hwnd = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    let target = (expected.x, expected.y, expected.width, expected.height);
    let child_ok = win::child_window_rect(hwnd).map(|r| r == target).unwrap_or(true);
    if hwnd != 0 && win::window_rect(hwnd) == Some(target) && child_ok {
        if let Ok(mut guard) = bounds_tracker().lock() {
            guard.applied = Some(expected);
            guard.work_area = Some(work);
        }
        return;
    }
    let _ = apply_bounds(window, d);
}

#[tauri::command]
fn set_bounds(
    window: WebviewWindow,
    width: f64,
    height: f64,
    top_gap: f64,
    right: bool,
) -> Result<f64, String> {
    apply_bounds(
        &window,
        DesiredBounds {
            width,
            height,
            top_gap,
            right,
        },
    )
}

#[tauri::command]
fn set_y(window: WebviewWindow, top_gap: f64) -> Result<f64, String> {
    if let Some(mut d) = bounds_tracker().lock().ok().and_then(|g| g.desired) {
        d.top_gap = top_gap;
        return apply_bounds(&window, d);
    }
    let m = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let s = m.scale_factor();
    let wa = m.work_area();
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let sz = window.outer_size().map_err(|e| e.to_string())?;
    let max_top = ((wa.size.height as f64 - sz.height as f64) / s).max(0.0);
    let safe_top = if top_gap.is_finite() { top_gap } else { 16.0 };
    let clamped = safe_top.clamp(0.0, max_top);
    let y = wa.position.y + (clamped * s).round() as i32;
    window.set_position(PhysicalPosition::new(pos.x, y)).map_err(|e| e.to_string())?;
    Ok(clamped)
}

#[tauri::command]
fn list_windows() -> Vec<win::WinInfo> {
    win::list_windows()
}

#[tauri::command]
fn activate_window(window: WebviewWindow, hwnd: isize) {
    let self_hwnd = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    win::toggle_window(hwnd, self_hwnd);
    if self_hwnd != 0 {
        win::keep_on_top(self_hwnd);
    }
}

#[tauri::command]
async fn list_browser_tabs(hwnd: isize) -> Vec<win::BrowserTab> {
    tauri::async_runtime::spawn_blocking(move || win::list_browser_tabs(hwnd))
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn select_browser_tab(window: WebviewWindow, hwnd: isize, index: usize) {
    let _ = tauri::async_runtime::spawn_blocking(move || win::select_browser_tab(hwnd, index)).await;
    if let Ok(self_hwnd) = window.hwnd() {
        win::keep_on_top(self_hwnd.0 as isize);
    }
}

#[tauri::command]
fn get_display_status() -> Option<win::DisplayStatus> {
    // None on transient failures (e.g. mid hot-plug) so the UI keeps its last known state.
    win::display_status()
}

#[tauri::command]
fn audio_outputs() -> win::AudioDevices {
    win::list_audio_outputs()
}

#[tauri::command]
async fn install_vbcable() -> Result<String, String> {
    let setup = tauri::async_runtime::spawn_blocking(media::prepare_vbcable_installer)
        .await
        .map_err(|e| e.to_string())??;
    win::launch_elevated(&setup)?;
    Ok("launched".into())
}

#[tauri::command]
fn set_display_mode(mode: String) -> Result<(), String> {
    let flag = match mode.as_str() {
        "internal" => "/internal",
        "external" => "/external",
        "extend" => "/extend",
        "clone" => "/clone",
        _ => return Err("Invalid display mode".into()),
    };
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = std::path::PathBuf::from(sys_root).join(r"System32\DisplaySwitch.exe");
    std::process::Command::new(exe)
        .arg(flag)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to switch display: {e}"))
}

#[tauri::command]
fn quit(app: AppHandle) {
    win::release_single_instance();
    app.exit(0)
}

#[derive(Serialize)]
struct LocalTrack {
    path: String,
    name: String,
}

fn walk(dir: &Path, depth: u8, q: &str, out: &mut Vec<LocalTrack>, visited: &mut usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if out.len() >= 50 || *visited >= 2000 {
            return;
        }
        *visited += 1;
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, q, out, visited);
            }
            continue;
        }
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(), "mp3" | "m4a" | "flac" | "ogg" | "wav" | "opus" | "aac") {
            continue;
        }
        let name = p.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        if name.to_lowercase().contains(q) {
            out.push(LocalTrack { path: p.to_string_lossy().into_owned(), name });
        }
    }
}

/// Cap untrusted search text so a huge paste can't bloat requests or process args.
fn clamp_query(q: &str) -> String {
    q.trim().chars().take(200).collect()
}

/// shortcut: rescans the Music folder on every search (capped at 2000 entries, off the UI thread).
#[tauri::command]
async fn search_local(app: AppHandle, query: String) -> Vec<LocalTrack> {
    let q = clamp_query(&query).to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let Ok(dir) = app.path().audio_dir() else {
        return Vec::new();
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        let mut visited = 0usize;
        walk(&dir, 4, &q, &mut out, &mut visited);
        out
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn system_media_info() -> Option<media::SysMedia> {
    tauri::async_runtime::spawn_blocking(media::system_media_info).await.ok().flatten()
}

#[tauri::command]
async fn system_media_cmd(cmd: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || media::system_media_cmd(&cmd))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn yt_available(app: AppHandle) -> bool {
    let dir = app.path().app_data_dir().ok();
    tauri::async_runtime::spawn_blocking(move || media::find_ytdlp(dir.as_deref()).is_some())
        .await
        .unwrap_or(false)
}

#[tauri::command]
async fn yt_search(app: AppHandle, query: String) -> Result<Vec<media::YtTrack>, String> {
    let dir = app.path().app_data_dir().ok();
    let query = clamp_query(&query);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || media::yt_search(&query, dir.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn yt_discover() -> Result<Vec<media::YtTrack>, String> {
    tauri::async_runtime::spawn_blocking(media::yt_discover)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn yt_stream(app: AppHandle, id: String, force_ytdlp: Option<bool>) -> Result<String, String> {
    let dir = app.path().app_data_dir().ok();
    let force = force_ytdlp.unwrap_or(false);
    let url = tauri::async_runtime::spawn_blocking(move || media::yt_stream(&id, dir.as_deref(), force))
        .await
        .map_err(|e| e.to_string())??;
    proxy::register(url)
}

#[tauri::command]
fn proxy_audio_url(url: String) -> Result<String, String> {
    proxy::register(url)
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<String, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok("up_to_date".into());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    win::release_single_instance();
    app.restart();
}

/// Clean up unused Edge WebView2 component/shader/oversized HTTP caches before WebView2 starts.
/// Never touches `Default\Local Storage`, so settings, queue, favorites, and playlists stay intact.
fn prune_webview_bloat() {
    let Ok(local) = std::env::var("LOCALAPPDATA") else { return };
    let eb = std::path::PathBuf::from(local).join(r"com.gnotch.app\EBWebView");
    if !eb.is_dir() {
        return;
    }
    for rel in [
        "Subresource Filter",
        "component_crx_cache",
        "Speech Recognition",
        "hyphen-data",
        "GrShaderCache",
        "ShaderCache",
        "GraphiteDawnCache",
        r"Default\GPUCache",
        r"Default\DawnWebGPUCache",
        r"Default\DawnGraphiteCache",
        r"Default\Code Cache",
    ] {
        let p = eb.join(rel);
        if p.is_dir() {
            let _ = std::fs::remove_dir_all(&p);
        }
    }
    // Clear oversized HTTP cache (e.g. old cached audio streams) once if it grew past 5 MB.
    let cache = eb.join(r"Default\Cache");
    if dir_size_bytes(&cache) > 5 * 1024 * 1024 {
        let _ = std::fs::remove_dir_all(&cache);
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut sum = 0u64;
    for e in rd.flatten() {
        let p = e.path();
        if let Ok(m) = e.metadata() {
            sum = sum.saturating_add(if m.is_dir() { dir_size_bytes(&p) } else { m.len() });
        }
    }
    sum
}

fn main() {
    if !win::acquire_single_instance() {
        return;
    }
    prune_webview_bloat();
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            set_bounds,
            set_y,
            list_windows,
            activate_window,
            list_browser_tabs,
            select_browser_tab,
            get_display_status,
            set_display_mode,
            audio_outputs,
            install_vbcable,
            search_local,
            system_media_info,
            system_media_cmd,
            yt_available,
            yt_search,
            yt_discover,
            yt_stream,
            proxy_audio_url,
            app_version,
            check_update,
            quit
        ])
        .setup(|app| {
            proxy::start();
            // Release builds: enable autostart on first run, warm up yt-dlp, and auto-update in background.
            #[cfg(not(debug_assertions))]
            {
                let is_dev_target = std::env::current_exe()
                    .map(|p| p.to_string_lossy().to_lowercase().contains(r"\target\release\"))
                    .unwrap_or(false);

                if !is_dev_target {
                    use tauri_plugin_autostart::ManagerExt;
                    let first = app.path().app_data_dir()?.join(".first-run-done");
                    if !first.exists() {
                        let _ = app.autolaunch().enable();
                        let _ = std::fs::create_dir_all(first.parent().unwrap());
                        let _ = std::fs::write(&first, "");
                    }
                }

                // Warm fast direct YouTube visitorData and IP country region in background (0ms search latency).
                std::thread::spawn(|| {
                    let _ = media::warm_visitor_id();
                    let _ = media::detect_user_region();
                });

                if !is_dev_target {
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let mut wait_secs = 6u64;
                        loop {
                            let secs = wait_secs;
                            let _ = tauri::async_runtime::spawn_blocking(move || {
                                std::thread::sleep(std::time::Duration::from_secs(secs));
                            })
                            .await;
                            wait_secs = 600; // re-check silently every 10 minutes while running
                            if let Ok(updater) = handle.updater() {
                                if let Ok(Some(update)) = updater.check().await {
                                    if update.download_and_install(|_, _| {}, || {}).await.is_ok() {
                                        win::release_single_instance();
                                        handle.restart();
                                    }
                                }
                            }
                        }
                    });
                }
            }

            let quit = MenuItem::with_id(app, "quit", "Quit GNotch", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("GNotch")
                .menu(&menu)
                .on_menu_event(|app, e| {
                    if e.id.as_ref() == "quit" {
                        win::release_single_instance();
                        app.exit(0)
                    }
                })
                .build(app)?;

            // Always stay on top of every other window without stealing focus.
            let w = app.get_webview_window("main").unwrap();
            let self_hwnd = w.hwnd().map(|h| h.0 as isize).unwrap_or(0);
            if self_hwnd != 0 {
                let w_ev = w.clone();
                let app_win_ev = app.handle().clone();
                w.on_window_event(move |ev| match ev {
                    tauri::WindowEvent::Focused(false) => {
                        if let Ok(h) = w_ev.hwnd() {
                            win::keep_on_top(h.0 as isize);
                        }
                    }
                    tauri::WindowEvent::ScaleFactorChanged { .. } => {
                        let w_re = w_ev.clone();
                        let _ = app_win_ev.run_on_main_thread(move || {
                            reapply_bounds_if_drifted(&w_re);
                        });
                    }
                    _ => {}
                });
                let app_ev = app.handle().clone();
                let w_bg = w.clone();
                std::thread::spawn(move || {
                    let mut last_disp: Option<(bool, String)> = None;
                    let mut tick: u8 = 0;
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(1000));
                        let (expected_rect, expected_wa) = bounds_tracker()
                            .lock()
                            .ok()
                            .map(|g| (g.applied, g.work_area))
                            .unwrap_or((None, None));
                        if let Some(exp) = expected_rect {
                            win::keep_on_top(self_hwnd);
                            let live_rect = win::window_rect(self_hwnd);
                            let live_child = win::child_window_rect(self_hwnd);
                            let live_wa = win::primary_work_area();
                            let exp_tuple = (exp.x, exp.y, exp.width, exp.height);
                            let rect_drifted = live_rect.map(|r| r != exp_tuple).unwrap_or(false)
                                || live_child.map(|r| r != exp_tuple).unwrap_or(false);
                            let wa_changed = live_wa.is_some() && live_wa != expected_wa;
                            if rect_drifted || wa_changed {
                                let w_re = w_bg.clone();
                                let _ = app_ev.run_on_main_thread(move || {
                                    reapply_bounds_if_drifted(&w_re);
                                });
                            }
                        }
                        tick = tick.wrapping_add(1);
                        if tick.is_multiple_of(2) {
                            if let Some(st) = win::display_status() {
                                let key = (st.connected >= 2, st.mode.clone());
                                if last_disp.as_ref() != Some(&key) {
                                    last_disp = Some(key);
                                    let _ = app_ev.emit("display-changed", &st);
                                }
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running GNotch");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_query_trims_and_caps_unicode() {
        assert_eq!(clamp_query("  sơn tùng  "), "sơn tùng");
        assert_eq!(clamp_query("   "), "");
        let huge = "á".repeat(500);
        assert_eq!(clamp_query(&huge).chars().count(), 200);
    }

    #[test]
    fn walk_filters_audio_and_handles_missing_dir() {
        let mut out = Vec::new();
        let mut visited = 0;
        walk(Path::new(r"C:\nonexistent_gnotch_test_dir_12345"), 4, "x", &mut out, &mut visited);
        assert!(out.is_empty());

        let tmp = std::env::temp_dir().join("gnotch_walk_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Chill Song.mp3"), b"").unwrap();
        std::fs::write(tmp.join("Chill Note.txt"), b"").unwrap();
        std::fs::write(tmp.join("Other.flac"), b"").unwrap();

        walk(&tmp, 2, "chill", &mut out, &mut visited);
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "Chill Song");
    }

    #[test]
    fn compute_bounds_stays_flush_to_right_edge_across_dpi_and_resolutions() {
        for &(work_w, work_h, scale) in &[
            (1920, 1040, 1.0),
            (1920, 1030, 1.25),
            (2560, 1392, 1.5),
            (3840, 2100, 1.75),
            (1280, 720, 1.0),
        ] {
            let d = DesiredBounds {
                width: 26.0,
                height: 206.0,
                top_gap: 33.0,
                right: true,
            };
            let (r, top) = compute_bounds(0, 0, work_w, work_h, scale, d);
            // Exact right-edge alignment: never leaves a gap on the right side of the monitor
            assert_eq!(r.x + r.width, work_w, "right gap at {work_w}x{work_h}@{scale}");
            // Physical size must never round down below requested logical size * scale
            assert!((r.width as f64) >= d.width * scale);
            assert!((r.height as f64) >= d.height * scale);
            assert!(r.y + r.height <= work_h);
            assert!((top - 33.0).abs() < 1e-6);

            // Bottom-clamped position must stay inside work_h even at fractional DPI
            let d_bot = DesiredBounds { top_gap: 9999.0, ..d };
            let (r_bot, _) = compute_bounds(0, 0, work_w, work_h, scale, d_bot);
            assert!(r_bot.y + r_bot.height <= work_h);
        }

        // Resolution drop (e.g. fullscreen game switching 2560x1440 -> 1280x720) clamps top_gap cleanly
        let d_low = DesiredBounds {
            width: 26.0,
            height: 206.0,
            top_gap: 900.0,
            right: true,
        };
        let (r_low, top_low) = compute_bounds(0, 0, 1280, 720, 1.0, d_low);
        assert_eq!(r_low.x + r_low.width, 1280);
        assert_eq!(r_low.y + r_low.height, 720);
        assert_eq!(top_low, 514.0);
    }

    #[test]
    fn primary_work_area_returns_positive_dimensions() {
        if let Some((_, _, w, h)) = win::primary_work_area() {
            assert!(w > 0 && h > 0);
        }
    }
}
