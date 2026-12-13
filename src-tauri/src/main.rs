#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod media;
mod proxy;
mod win;

use serde::Serialize;
use std::path::Path;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;

#[tauri::command]
fn set_bounds(
    window: WebviewWindow,
    width: f64,
    height: f64,
    top_gap: f64,
    right: bool,
) -> Result<f64, String> {
    let m = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let s = m.scale_factor();
    let wa = m.work_area();
    let work_h = wa.size.height as f64 / s;
    let lh = height.min((work_h - 16.0).max(80.0));
    let clamped_top = top_gap.clamp(0.0, (work_h - lh).max(0.0));
    let (pw, ph) = ((width * s).round() as i32, (lh * s).round() as i32);
    let x = if right { wa.position.x + wa.size.width as i32 - pw } else { wa.position.x };
    let y = wa.position.y + (clamped_top * s).round() as i32;
    window.set_size(PhysicalSize::new(pw as u32, ph as u32)).map_err(|e| e.to_string())?;
    window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    if let Ok(hwnd) = window.hwnd() {
        win::keep_on_top(hwnd.0 as isize);
    }
    Ok(clamped_top)
}

#[tauri::command]
fn set_y(window: WebviewWindow, top_gap: f64) -> Result<f64, String> {
    let m = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let s = m.scale_factor();
    let wa = m.work_area();
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let sz = window.outer_size().map_err(|e| e.to_string())?;
    let max_top = ((wa.size.height as f64 - sz.height as f64) / s).max(0.0);
    let clamped = top_gap.clamp(0.0, max_top);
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
fn launch(path: String) -> Result<(), String> {
    // explorer handles .exe and .lnk the same way a double-click does
    std::process::Command::new("explorer").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0)
}

#[derive(Serialize)]
struct LocalTrack {
    path: String,
    name: String,
}

fn walk(dir: &Path, depth: u8, q: &str, out: &mut Vec<LocalTrack>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if out.len() >= 50 {
            return;
        }
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, q, out);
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

/// shortcut: rescans the Music folder on every search; add an index if libraries get huge.
#[tauri::command]
fn search_local(app: AppHandle, query: String) -> Vec<LocalTrack> {
    let mut out = Vec::new();
    if let Ok(dir) = app.path().audio_dir() {
        walk(&dir, 4, &query.to_lowercase(), &mut out);
    }
    out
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
    tauri::async_runtime::spawn_blocking(move || media::yt_search(&query, dir.as_deref()))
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
    Ok(proxy::register(url))
}

#[tauri::command]
fn proxy_audio_url(url: String) -> Result<String, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Invalid audio URL".into());
    }
    Ok(proxy::register(url))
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
    app.restart();
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            set_bounds,
            set_y,
            list_windows,
            activate_window,
            list_browser_tabs,
            select_browser_tab,
            launch,
            search_local,
            system_media_info,
            system_media_cmd,
            yt_available,
            yt_search,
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

                let data_dir = app.path().app_data_dir().ok();
                std::thread::spawn(move || {
                    let _ = media::warm_visitor_id();
                    let _ = media::ensure_ytdlp(data_dir.as_deref());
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
                        app.exit(0)
                    }
                })
                .build(app)?;

            // Always stay on top of every other window without stealing focus.
            let w = app.get_webview_window("main").unwrap();
            let self_hwnd = w.hwnd().map(|h| h.0 as isize).unwrap_or(0);
            if self_hwnd != 0 {
                win::keep_on_top(self_hwnd);
                let w_ev = w.clone();
                w.on_window_event(move |ev| {
                    if matches!(ev, tauri::WindowEvent::Focused(false)) {
                        if let Ok(h) = w_ev.hwnd() {
                            win::keep_on_top(h.0 as isize);
                        }
                    }
                });
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                    win::keep_on_top(self_hwnd);
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running GNotch");
}
