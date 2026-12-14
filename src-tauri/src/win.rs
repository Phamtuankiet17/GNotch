// Win32 helpers: list/activate top-level windows with icons, detect fullscreen apps.
use base64::Engine;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::core::{PCWSTR, PWSTR, VARIANT};
use windows::Win32::Devices::Display::{
    GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TOPOLOGY_CLONE, DISPLAYCONFIG_TOPOLOGY_EXTEND,
    DISPLAYCONFIG_TOPOLOGY_EXTERNAL, DISPLAYCONFIG_TOPOLOGY_ID, DISPLAYCONFIG_TOPOLOGY_INTERNAL,
    QDC_ALL_PATHS, QDC_DATABASE_CURRENT,
};
use windows::Win32::Foundation::{CloseHandle, BOOL, ERROR_SUCCESS, HWND, LPARAM, TRUE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationElementArray,
    IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern, TreeScope_Children,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_InvokePatternId,
    UIA_SelectionItemPatternId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
};
use windows::Win32::UI::Shell::ExtractIconExW;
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
    let has_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
    if !has_alpha {
        // Legacy icon without an alpha channel: derive alpha from the monochrome mask.
        if let Some(mask) = draw_icon_bgra(hicon, SZ, DI_MASK) {
            for (px, m) in bgra.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                px[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
    }
    for px in bgra.chunks_exact_mut(4) {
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
            &VARIANT::from(UIA_TabItemControlTypeId.0 as i32),
        )
        .ok()?;

    // Fast path: locate the Tab strip container first so we skip walking the webpage DOM.
    if let Ok(tab_strip_cond) = uia.CreatePropertyCondition(
        UIA_ControlTypePropertyId,
        &VARIANT::from(UIA_TabControlTypeId.0 as i32),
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
