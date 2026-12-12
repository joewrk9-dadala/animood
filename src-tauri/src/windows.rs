use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tauri::{LogicalSize, Manager, PhysicalPosition, WebviewWindow};

unsafe extern "C" {
    fn am_copy_file(owner: *mut c_void, path: *const u16) -> u32;
    fn am_install(owner: *mut c_void);
    fn am_install_tray(owner: *mut c_void, action: extern "C" fn(i32));
    fn am_tray_ready(owner: *mut c_void) -> i32;
    fn am_tray_balloon(owner: *mut c_void);
    fn am_configure(enabled: i32) -> i32;
    fn am_capture();
    fn am_paste(owner: *mut c_void, sequence: u32) -> i32;
    fn am_clip_icon(window: *mut c_void, compact: i32);
    fn am_choose_folder(owner: *mut c_void, importing: i32) -> *mut u16;
    fn am_free_path(path: *mut u16);
    fn am_appearance(window: *mut c_void, transparency: u8) -> i32;
    fn lstrlenW(path: *const u16) -> i32;
}

fn owner(app: &tauri::AppHandle) -> Option<*mut c_void> {
    Some(app.get_webview_window("main")?.hwnd().ok()?.0)
}

pub fn copy(app: &tauri::AppHandle, path: &Path) -> Result<isize, String> {
    let handle = owner(app).ok_or("找不到主視窗")?;
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let sequence = unsafe { am_copy_file(handle, path.as_ptr()) };
    if sequence == 0 {
        return Err("剪貼簿寫入失敗".into());
    }
    Ok(sequence as isize)
}

pub fn install(app: &tauri::AppHandle) {
    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    extern "C" fn tray_action(quit: i32) {
        if let Some(app) = APP.get() {
            if quit != 0 {
                app.exit(0);
            } else {
                crate::show_picker(app);
            }
        }
    }

    if let Some(handle) = owner(app) {
        APP.get_or_init(|| app.clone());
        unsafe {
            am_install(handle);
            am_install_tray(handle, tray_action);
        }
    }
}

pub fn hide_to_tray(window: &WebviewWindow) -> Result<(), String> {
    let handle = window.hwnd().map_err(|e| e.to_string())?;
    if unsafe { am_tray_ready(handle.0) } == 0 {
        return Err("無法建立系統匣圖示，請按 Alt+F4 結束".into());
    }
    window.hide().map_err(|e| e.to_string())?;
    unsafe { am_tray_balloon(handle.0) };
    Ok(())
}

pub fn configure(enabled: bool) -> bool {
    unsafe { am_configure(enabled.into()) != 0 }
}

pub fn capture() {
    unsafe { am_capture() }
}

pub fn paste(app: &tauri::AppHandle, change: isize) -> i32 {
    owner(app).map_or(3, |handle| unsafe { am_paste(handle, change as u32) })
}

pub fn choose_folder(app: &tauri::AppHandle, importing: bool) -> Option<PathBuf> {
    // The shell returns a NUL-terminated UTF-16 string or null on cancellation.
    unsafe {
        let path = am_choose_folder(owner(app)?, importing.into());
        if path.is_null() {
            return None;
        }
        let folder = OsString::from_wide(std::slice::from_raw_parts(path, lstrlenW(path) as usize));
        am_free_path(path);
        Some(folder.into())
    }
}

pub fn appearance(window: &WebviewWindow, transparency: u8) -> Result<(), String> {
    let handle = window.hwnd().map_err(|e| e.to_string())?;
    if unsafe { am_appearance(handle.0, transparency) } == 0 {
        return Err("無法調整透明度".into());
    }
    Ok(())
}

pub fn compact(window: &WebviewWindow, compact: bool) -> tauri::Result<()> {
    // Remember logical dimensions so the icon can move between monitors.
    static EXPANDED: Mutex<Option<LogicalSize<f64>>> = Mutex::new(None);
    let mut saved = EXPANDED.lock().unwrap();
    if compact == saved.is_some() {
        return Ok(());
    }
    let scale = window.scale_factor()?;
    let old = window.inner_size()?;
    let mut pos = window.outer_position()?;
    let icon = LogicalSize::new(60.0, 60.0);
    let size = saved.unwrap_or(icon);
    let monitor = window.current_monitor()?;
    let handle = window.hwnd()?;
    window.set_shadow(!compact)?;
    if compact {
        window.set_min_size(Some(icon))?;
        window.set_max_size(Some(icon))?;
    } else {
        window.set_max_size(Some(LogicalSize::new(500.0, 10000.0)))?;
        window.set_min_size(Some(LogicalSize::new(350.0, 380.0)))?;
    }
    window.set_size(size)?;
    // Apply the region and opacity only after the native frame has changed.
    unsafe { am_clip_icon(handle.0, compact.into()) };
    *saved = compact.then(|| old.to_logical(scale));
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let new = size.to_physical::<i32>(scale);
        let anchor = |p: i32, from: u32, to: i32, start: i32, span: u32| {
            let end = start + span as i32;
            let right = p + from as i32 / 2 > start + span as i32 / 2;
            let p = if right { p + from as i32 - to } else { p };
            p.min(end - to).max(start)
        };
        pos = PhysicalPosition::new(
            anchor(
                pos.x,
                old.width,
                new.width,
                area.position.x,
                area.size.width,
            ),
            anchor(
                pos.y,
                old.height,
                new.height,
                area.position.y,
                area.size.height,
            ),
        );
        window.set_position(pos)?;
    }
    Ok(())
}
