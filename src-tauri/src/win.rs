// Win32 helpers: list/activate top-level windows with icons, detect fullscreen apps.
use base64::Engine;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::core::{w, PCWSTR, PWSTR, VARIANT};
use windows::Win32::Devices::Display::{
    GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TOPOLOGY_CLONE, DISPLAYCONFIG_TOPOLOGY_EXTEND,
    DISPLAYCONFIG_TOPOLOGY_EXTERNAL, DISPLAYCONFIG_TOPOLOGY_ID, DISPLAYCONFIG_TOPOLOGY_INTERNAL,
    QDC_ALL_PATHS, QDC_DATABASE_CURRENT,
};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS,
    HANDLE, HWND, LPARAM, POINT, RECT, TRUE, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::Media::Audio::{waveOutGetDevCapsW, waveOutGetNumDevs, WAVEOUTCAPSW};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, ReleaseMutex, WaitForSingleObject,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationElementArray,
    IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern, TreeScope_Children,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_InvokePatternId,
    UIA_SelectionItemPatternId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
};
use windows::Win32::UI::Shell::{ExtractIconExW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Serialize)]
pub struct WinInfo {
    hwnd: isize,
    title: String,
    exe: String,
    icon: Option<String>,
    is_browser: bool,
}

#[derive(Serialize)]
pub struct BrowserTab {
    index: usize,
    title: String,
    active: bool,
}

fn is_browser_exe(exe: &str) -> bool {
    matches!(
        exe.to_lowercase().as_str(),
        "chrome"
            | "msedge"
            | "brave"
            | "firefox"
            | "opera"
            | "vivaldi"
            | "browser"
            | "arc"
            | "chromium"
            | "thorium"
            | "zen"
            | "floorp"
            | "waterfox"
    )
}

fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn exe_path_and_name(pid: u32) -> (String, String) {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), String::new());
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return (String::new(), String::new());
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        (path, name)
    }
}

unsafe fn draw_icon_bgra(hicon: HICON, size: i32, flags: DI_FLAGS) -> Option<Vec<u8>> {
    let hdc = CreateCompatibleDC(None);
    if hdc.is_invalid() {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(hdc);
        return None;
    };
    let len = (size * size * 4) as usize;
    std::ptr::write_bytes(bits as *mut u8, 0, len);
    let old = SelectObject(hdc, HGDIOBJ(hbmp.0));
    let ok = DrawIconEx(hdc, 0, 0, hicon, size, size, 0, None, flags).is_ok();
    let mut out = vec![0u8; len];
    if ok {
        std::ptr::copy_nonoverlapping(bits as *const u8, out.as_mut_ptr(), len);
    }
    SelectObject(hdc, old);
    let _ = DeleteObject(HGDIOBJ(hbmp.0));
    let _ = DeleteDC(hdc);
    ok.then_some(out)
}

unsafe fn hicon_to_data_url(hicon: HICON) -> Option<String> {
    const SZ: i32 = 32;
    let mut bgra = draw_icon_bgra(hicon, SZ, DI_NORMAL)?;
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    if !has_alpha {
        // Legacy icon without an alpha channel: derive alpha from the monochrome mask.
        if let Some(mask) = draw_icon_bgra(hicon, SZ, DI_MASK) {
            for (px, m) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(mask.as_chunks::<4>().0) {
                px[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
    }
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2); // BGRA -> RGBA
    }
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, SZ as u32, SZ as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&bgra).ok()?;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

unsafe fn window_icon(hwnd: HWND, exe_path: &str) -> Option<String> {
    let key = format!("{}:{exe_path}", hwnd.0 as isize);
    if let Ok(c) = icon_cache().lock() {
        if let Some(hit) = c.get(&key) {
            return hit.clone();
        }
    }

    let mut owned = false;
    let mut hicon = HICON::default();

    for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut res: usize = 0;
        let ok = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(kind as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            40,
            Some(&mut res),
        );
        if ok.0 != 0 && res != 0 {
            hicon = HICON(res as *mut c_void);
            break;
        }
    }
    if hicon.is_invalid() {
        let cls = GetClassLongPtrW(hwnd, GCLP_HICON);
        if cls != 0 {
            hicon = HICON(cls as *mut c_void);
        }
    }
    if hicon.is_invalid() && !exe_path.is_empty() {
        let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut large = HICON::default();
        if ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut large), None, 1) > 0
            && !large.is_invalid()
        {
            hicon = large;
            owned = true;
        }
    }

    let url = if !hicon.is_invalid() {
        hicon_to_data_url(hicon)
    } else {
        None
    };
    if owned {
        let _ = DestroyIcon(hicon);
    }

    if let Ok(mut c) = icon_cache().lock() {
        if c.len() > 64 {
            c.clear();
        }
        c.insert(key, url.clone());
    }
    url
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let out = &mut *(lp.0 as *mut Vec<WinInfo>);
    if !IsWindowVisible(hwnd).as_bool() {
        return TRUE;
    }
    if GetWindow(hwnd, GW_OWNER).map(|h| !h.is_invalid()).unwrap_or(false) {
        return TRUE;
    }
    if (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0 {
        return TRUE;
    }
    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
    if cloaked != 0 {
        return TRUE;
    }
    let mut buf = [0u16; 512];
    let n = GetWindowTextW(hwnd, &mut buf);
    if n <= 0 {
        return TRUE;
    }
    let title = String::from_utf16_lossy(&buf[..n as usize]);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() || title == "Program Manager" {
        return TRUE;
    }
    let (exe_path, exe) = exe_path_and_name(pid);
    let icon = window_icon(hwnd, &exe_path);
    let is_browser = is_browser_exe(&exe);
    out.push(WinInfo { hwnd: hwnd.0 as isize, title, exe, icon, is_browser });
    TRUE
}

pub fn list_windows() -> Vec<WinInfo> {
    let mut out: Vec<WinInfo> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

pub fn activate(hwnd: isize) {
    let h = HWND(hwnd as *mut c_void);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

unsafe fn is_frontmost_normal_window(target: HWND, self_hwnd: HWND) -> bool {
    if IsIconic(target).as_bool() || !IsWindowVisible(target).as_bool() {
        return false;
    }
    let mut cur = GetTopWindow(None).unwrap_or_default();
    while !cur.is_invalid() {
        if cur == target {
            return true;
        }
        if cur != self_hwnd && IsWindowVisible(cur).as_bool() {
            let ex = GetWindowLongW(cur, GWL_EXSTYLE) as u32;
            let is_topmost = (ex & WS_EX_TOPMOST.0) != 0;
            let is_tool = (ex & WS_EX_TOOLWINDOW.0) != 0;
            let has_owner = GetWindow(cur, GW_OWNER).map(|h| !h.is_invalid()).unwrap_or(false);
            if !is_topmost && !is_tool && !has_owner && !IsIconic(cur).as_bool() {
                let mut cloaked: u32 = 0;
                let _ = DwmGetWindowAttribute(cur, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
                if cloaked == 0 && GetWindowTextLengthW(cur) > 0 {
                    return false;
                }
            }
        }
        cur = GetWindow(cur, GW_HWNDNEXT).unwrap_or_default();
    }
    false
}

/// 1st click: restore/bring window to front. 2nd click while already frontmost: minimize it.
pub fn toggle_window(hwnd: isize, self_hwnd: isize) {
    let h = HWND(hwnd as *mut c_void);
    let me = HWND(self_hwnd as *mut c_void);
    unsafe {
        if is_frontmost_normal_window(h, me) {
            let _ = ShowWindow(h, SW_MINIMIZE);
        } else {
            activate(hwnd);
        }
    }
}

/// Strip noisy Chromium accessibility suffixes like " - Memory usage - 245 MB".
fn clean_tab_title(raw: &str) -> String {
    let mut s = raw.trim();
    for marker in [" - High memory usage", " - Memory usage"] {
        if let Some(i) = s.find(marker) {
            s = s[..i].trim_end();
        }
    }
    s.to_string()
}

unsafe fn find_tab_elements(
    uia: &IUIAutomation,
    hwnd: isize,
) -> Option<IUIAutomationElementArray> {
    let root: IUIAutomationElement = uia.ElementFromHandle(HWND(hwnd as *mut c_void)).ok()?;
    let tab_item_cond = uia
        .CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TabItemControlTypeId.0),
        )
        .ok()?;

    // Fast path: locate the Tab strip container first so we skip walking the webpage DOM.
    if let Ok(tab_strip_cond) = uia.CreatePropertyCondition(
        UIA_ControlTypePropertyId,
        &VARIANT::from(UIA_TabControlTypeId.0),
    ) {
        if let Ok(strip) = root.FindFirst(TreeScope_Descendants, &tab_strip_cond) {
            if let Ok(arr) = strip.FindAll(TreeScope_Children, &tab_item_cond) {
                if arr.Length().unwrap_or(0) > 0 {
                    return Some(arr);
                }
            }
            if let Ok(arr) = strip.FindAll(TreeScope_Descendants, &tab_item_cond) {
                if arr.Length().unwrap_or(0) > 0 {
                    return Some(arr);
                }
            }
        }
    }
    root.FindAll(TreeScope_Descendants, &tab_item_cond).ok()
}

pub fn list_browser_tabs(hwnd: isize) -> Vec<BrowserTab> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let res = (|| -> Option<Vec<BrowserTab>> {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let arr = find_tab_elements(&uia, hwnd)?;
            let len = arr.Length().ok()?;
            let mut tabs = Vec::with_capacity(len as usize);
            for i in 0..len {
                let Ok(el) = arr.GetElement(i) else { continue };
                let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                let title = clean_tab_title(&name);
                if title.is_empty() {
                    continue;
                }
                let active = el
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                    .ok()
                    .and_then(|p| p.CurrentIsSelected().ok())
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                tabs.push(BrowserTab { index: i as usize, title, active });
            }
            Some(tabs)
        })()
        .unwrap_or_default();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

pub fn select_browser_tab(hwnd: isize, index: usize) {
    activate(hwnd);
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let _ = (|| -> Option<()> {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let arr = find_tab_elements(&uia, hwnd)?;
            let el = arr.GetElement(index as i32).ok()?;
            if let Ok(sel) =
                el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            {
                let _ = sel.Select();
            } else if let Ok(inv) =
                el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                let _ = inv.Invoke();
            }
            Some(())
        })();
        if com_ok {
            CoUninitialize();
        }
    }
}

/// Re-assert topmost Z-order without stealing keyboard focus from the active app.
pub fn keep_on_top(hwnd: isize) {
    let h = HWND(hwnd as *mut c_void);
    unsafe {
        let _ = SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Atomically move, resize, and keep topmost in a single Win32 call so shrinking on a
/// monitor edge in mixed-DPI setups never straddles an adjacent monitor and triggers a
/// spurious WM_DPICHANGED rescale.
pub fn set_window_bounds(hwnd: isize, x: i32, y: i32, w: i32, h: i32, show: bool) -> bool {
    let h_wnd = HWND(hwnd as *mut c_void);
    let flags = if show {
        SWP_NOACTIVATE | SWP_SHOWWINDOW
    } else {
        SWP_NOACTIVATE
    };
    unsafe { SetWindowPos(h_wnd, HWND_TOPMOST, x, y, w, h, flags).is_ok() }
}

/// Read the window's live physical outer rect as `(x, y, width, height)`.
pub fn window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let h_wnd = HWND(hwnd as *mut c_void);
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(h_wnd, &mut r).is_ok() {
            Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
        } else {
            None
        }
    }
}

/// Read the WebView child window's live physical rect (WRY_WEBVIEW) to catch child/parent
/// viewport desyncs after DPI or fullscreen display transitions.
pub fn child_window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let h_wnd = HWND(hwnd as *mut c_void);
    unsafe {
        let child = GetWindow(h_wnd, GW_CHILD).ok()?;
        if child.0.is_null() {
            return None;
        }
        let mut r = RECT::default();
        if GetWindowRect(child, &mut r).is_ok() {
            Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
        } else {
            None
        }
    }
}

/// Force Tao/Wry's WM_SIZE handler to re-sync the WebView2 controller bounds to `(w, h)`.
pub fn notify_size(hwnd: isize, w: i32, h: i32) {
    let h_wnd = HWND(hwnd as *mut c_void);
    let lparam = ((h as usize & 0xFFFF) << 16) | (w as usize & 0xFFFF);
    unsafe {
        let _ = SendMessageW(h_wnd, WM_SIZE, WPARAM(SIZE_RESTORED as usize), LPARAM(lparam as isize));
    }
}

/// Read the primary monitor's live physical work area as `(x, y, width, height)`.
pub fn primary_work_area() -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hm.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hm, &mut info).as_bool() {
            let w = info.rcWork;
            Some((w.left, w.top, w.right - w.left, w.bottom - w.top))
        } else {
            None
        }
    }
}

#[derive(Serialize, Clone)]
pub struct DisplayStatus {
    pub connected: usize,
    pub mode: String,
}

/// Count physically connected monitors (even if disabled in "Screen 1 only" mode)
/// and read the current Windows display topology.
pub fn display_status() -> Option<DisplayStatus> {
    unsafe {
        let mut n_paths = 0u32;
        let mut n_modes = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut n_paths, &mut n_modes) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modes as usize];
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut n_paths,
            paths.as_mut_ptr(),
            &mut n_modes,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut targets: HashSet<(i32, u32, u32)> = HashSet::new();
        for p in &paths[..n_paths as usize] {
            if p.targetInfo.targetAvailable.as_bool() {
                targets.insert((
                    p.targetInfo.adapterId.HighPart,
                    p.targetInfo.adapterId.LowPart,
                    p.targetInfo.id,
                ));
            }
        }
        if targets.is_empty() {
            return None;
        }

        let mut mode = String::new();
        let mut c_paths = 0u32;
        let mut c_modes = 0u32;
        if GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut c_paths, &mut c_modes)
            == ERROR_SUCCESS
        {
            let mut cp = vec![DISPLAYCONFIG_PATH_INFO::default(); c_paths as usize];
            let mut cm = vec![DISPLAYCONFIG_MODE_INFO::default(); c_modes as usize];
            let mut topo = DISPLAYCONFIG_TOPOLOGY_ID::default();
            if QueryDisplayConfig(
                QDC_DATABASE_CURRENT,
                &mut c_paths,
                cp.as_mut_ptr(),
                &mut c_modes,
                cm.as_mut_ptr(),
                Some(&mut topo),
            ) == ERROR_SUCCESS
            {
                mode = match topo {
                    DISPLAYCONFIG_TOPOLOGY_INTERNAL => "internal",
                    DISPLAYCONFIG_TOPOLOGY_EXTERNAL => "external",
                    DISPLAYCONFIG_TOPOLOGY_EXTEND => "extend",
                    DISPLAYCONFIG_TOPOLOGY_CLONE => "clone",
                    _ => "",
                }
                .to_string();
            }
        }

        Some(DisplayStatus { connected: targets.len(), mode })
    }
}

#[derive(Serialize)]
pub struct AudioDevices {
    pub outputs: Vec<String>,
    pub has_virtual_cable: bool,
    pub virtual_name: Option<String>,
}

pub fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("cable input")
        || lower.contains("vb-audio")
        || lower.contains("voicemeeter")
        || lower.contains("virtual audio")
        || lower.contains("hi-fi cable")
        || lower.contains("sonar - mic")
        || lower.contains("virtual cable")
}

/// Enumerate active Windows audio playback endpoints without triggering browser mic permissions.
pub fn list_audio_outputs() -> AudioDevices {
    let mut outputs = Vec::new();
    unsafe {
        let count = waveOutGetNumDevs();
        for i in 0..count {
            let mut caps = WAVEOUTCAPSW::default();
            if waveOutGetDevCapsW(
                i as usize,
                &mut caps,
                std::mem::size_of::<WAVEOUTCAPSW>() as u32,
            ) == 0
            {
                let pname = caps.szPname;
                let end = pname.iter().position(|&c| c == 0).unwrap_or(pname.len());
                let name = String::from_utf16_lossy(&pname[..end]).trim().to_string();
                if !name.is_empty() && !outputs.contains(&name) {
                    outputs.push(name);
                }
            }
        }
    }
    let virtual_name = outputs.iter().find(|n| is_virtual_cable_name(n)).cloned();
    AudioDevices {
        has_virtual_cable: virtual_name.is_some(),
        virtual_name,
        outputs,
    }
}

/// Launch a trusted local installer with standard Windows UAC elevation.
pub fn launch_elevated(path: &std::path::Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("Installer executable not found".into());
    }
    let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let dir_wide: Option<Vec<u16>> = path.parent().map(|p| {
        p.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect()
    });
    let dir_ptr = dir_wide.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null());
    let h = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            dir_ptr,
            SW_SHOWNORMAL,
        )
    };
    if (h.0 as isize) <= 32 {
        return Err("Installer launch was cancelled or failed".into());
    }
    Ok(())
}

const SINGLE_INSTANCE_MUTEX: &str = r"Local\GNotch_SingleInstance_Mutex_v1";
static INSTANCE_LOCK: Mutex<Option<isize>> = Mutex::new(None);

fn try_acquire_named_mutex(name: &str, wait_ms: u32) -> Option<HANDLE> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        match CreateMutexW(None, true, PCWSTR(wide.as_ptr())) {
            Ok(h) => {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(h);
                }
                // Wait briefly in case the previous instance is exiting (e.g. auto-update restart).
                let wait = WaitForSingleObject(h, wait_ms);
                if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
                    Some(h)
                } else {
                    let _ = CloseHandle(h);
                    None
                }
            }
            Err(e) => {
                // Another instance running under a different elevation level already owns this mutex.
                if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
                    None
                } else {
                    Some(HANDLE(std::ptr::null_mut()))
                }
            }
        }
    }
}

fn release_named_mutex(h: HANDLE) {
    if !h.is_invalid() && !h.0.is_null() {
        unsafe {
            let _ = ReleaseMutex(h);
            let _ = CloseHandle(h);
        }
    }
}

/// Atomically claim GNotch's per-session Win32 single-instance mutex.
/// Returns `false` if another GNotch process is already running (from any path or simultaneous launch).
pub fn acquire_single_instance() -> bool {
    let Ok(mut slot) = INSTANCE_LOCK.lock() else { return true };
    if slot.is_some() {
        return true;
    }
    if let Some(h) = try_acquire_named_mutex(SINGLE_INSTANCE_MUTEX, 1000) {
        *slot = Some(h.0 as isize);
        true
    } else {
        false
    }
}

/// Release the single-instance mutex before clean exit or updater restart so the new process takes over immediately.
pub fn release_single_instance() {
    if let Ok(mut slot) = INSTANCE_LOCK.lock() {
        if let Some(raw) = slot.take() {
            release_named_mutex(HANDLE(raw as *mut c_void));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_blocks_concurrent_launches() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Barrier,
        };
        let name = format!(r"Local\GNotch_Test_Race_{}", std::process::id());
        let threads = 8;
        let start_barrier = Arc::new(Barrier::new(threads));
        let done_barrier = Arc::new(Barrier::new(threads));
        let winners = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..threads {
            let n = name.clone();
            let sb = Arc::clone(&start_barrier);
            let db = Arc::clone(&done_barrier);
            let w = Arc::clone(&winners);
            handles.push(std::thread::spawn(move || {
                sb.wait();
                let lock = try_acquire_named_mutex(&n, 80);
                if lock.is_some() {
                    w.fetch_add(1, Ordering::SeqCst);
                }
                // Keep lock held until all racing threads finish their attempt.
                db.wait();
                if let Some(h) = lock {
                    release_named_mutex(h);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(winners.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn single_instance_allows_handoff_on_restart() {
        let name = format!(r"Local\GNotch_Test_Handoff_{}", std::process::id());
        let first = try_acquire_named_mutex(&name, 50).expect("first acquires");
        let n2 = name.clone();
        let t = std::thread::spawn(move || {
            let second = try_acquire_named_mutex(&n2, 1000);
            let acquired = second.is_some();
            if let Some(h) = second {
                release_named_mutex(h);
            }
            acquired
        });
        std::thread::sleep(std::time::Duration::from_millis(80));
        release_named_mutex(first);
        assert!(t.join().unwrap(), "restarted instance must acquire once previous exits");
    }

    #[test]
    fn tab_title_cleanup() {
        assert_eq!(clean_tab_title("YouTube - Memory usage - 245 MB"), "YouTube");
        assert_eq!(clean_tab_title("  Gmail - High memory usage - 1.2 GB "), "Gmail");
        assert_eq!(clean_tab_title("GitHub"), "GitHub");
        assert_eq!(clean_tab_title(""), "");
    }

    #[test]
    fn browser_detection() {
        assert!(is_browser_exe("chrome"));
        assert!(is_browser_exe("MSEdge"));
        assert!(!is_browser_exe("discord"));
        assert!(!is_browser_exe(""));
    }

    #[test]
    fn display_status_reports_at_least_one_monitor() {
        if let Some(st) = display_status() {
            assert!(st.connected >= 1);
            assert!(["", "internal", "external", "extend", "clone"].contains(&st.mode.as_str()));
        }
    }

    #[test]
    fn virtual_cable_detection() {
        assert!(is_virtual_cable_name("CABLE Input (VB-Audio Virtual C"));
        assert!(is_virtual_cable_name("VoiceMeeter Input (VB-Audio)"));
        assert!(is_virtual_cable_name("Virtual Audio Cable"));
        assert!(!is_virtual_cable_name("Speakers (Realtek(R) Audio)"));
        assert!(!is_virtual_cable_name("Headphones (HyperX Cloud II)"));
    }
}
