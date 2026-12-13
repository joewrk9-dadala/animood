use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
};
use tauri::{Emitter, Manager, WebviewWindow};

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static VISIBILITY: Mutex<Visibility> = Mutex::new(Visibility::new());

unsafe extern "C" {
    fn am_install_tray(handle: *mut c_void, action: extern "C" fn(i32));
    fn am_watch_fullscreen(handle: *mut c_void, enabled: i32, sample: extern "C" fn(i32)) -> i32;
    fn am_auto_hide(handle: *mut c_void, hidden: i32) -> i32;
}

fn handle(panel: &WebviewWindow) -> tauri::Result<*mut c_void> {
    #[cfg(windows)]
    return Ok(panel.hwnd()?.0);
    #[cfg(target_os = "macos")]
    panel.ns_window()
}

pub fn install(app: &tauri::AppHandle) -> tauri::Result<()> {
    extern "C" fn action(quit: i32) {
        if let Some(app) = APP.get() {
            if quit != 0 {
                app.exit(0);
            } else {
                crate::show_picker(app);
            }
        }
    }
    APP.get_or_init(|| app.clone());
    if let Some(panel) = app.get_webview_window("main") {
        unsafe { am_install_tray(handle(&panel)?, action) };
    }
    Ok(())
}

// Only undo a hide that we initiated. Ignore one short interruption from
// overlays or a window switch before bringing the picker back.
#[derive(Clone, Copy, serde::Serialize)]
struct Visibility {
    hidden: bool,
    compact: bool,
    #[serde(skip)]
    clearing: bool,
}

impl Visibility {
    const fn new() -> Self {
        Self {
            hidden: false,
            compact: false,
            clearing: false,
        }
    }

    // Freeze the actual picker mode while hidden. A delayed idle timeout in
    // the WebView must not change the window that will be restored.
    fn set_compact(&mut self, compact: bool) {
        if !self.hidden {
            self.compact = compact;
        }
    }

    fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.clearing = false;
    }

    fn sample(&mut self, fullscreen: bool, visible: bool) -> Option<bool> {
        if fullscreen {
            self.clearing = false;
            return (!self.hidden && visible).then_some(true);
        }
        if self.hidden {
            if self.clearing {
                return Some(false);
            }
            self.clearing = true;
        }
        None
    }
}

pub fn hidden() -> bool {
    VISIBILITY.lock().unwrap().hidden
}

pub fn record_compact(compact: bool) {
    VISIBILITY.lock().unwrap().set_compact(compact);
}

fn apply(panel: &WebviewWindow, hidden: bool) {
    let Ok(handle) = handle(panel) else { return };
    // Native restoration avoids activating Animood or moving keyboard focus.
    if unsafe { am_auto_hide(handle, hidden.into()) } != 0 {
        let snapshot = {
            let mut state = VISIBILITY.lock().unwrap();
            state.set_hidden(hidden);
            *state
        };
        let _ = panel.emit("fullscreen-visibility", snapshot);
    }
}

pub fn restore(panel: &WebviewWindow) {
    if hidden() {
        apply(panel, false);
    }
}

extern "C" fn sample(fullscreen: i32) {
    let Some(panel) = APP.get().and_then(|app| app.get_webview_window("main")) else {
        return;
    };
    let visible = panel.is_visible().unwrap_or(false) && !panel.is_minimized().unwrap_or(true);
    let action = VISIBILITY.lock().unwrap().sample(fullscreen != 0, visible);
    if let Some(hidden) = action {
        apply(&panel, hidden);
    }
}

pub fn watch(panel: &WebviewWindow, enabled: bool) -> Result<(), String> {
    let handle = handle(panel).map_err(|e| e.to_string())?;
    if unsafe { am_watch_fullscreen(handle, enabled.into(), sample) } == 0 {
        return Err("無法啟用全螢幕偵測".into());
    }
    if !enabled {
        restore(panel);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Visibility;

    #[test]
    fn ignore_manually_hidden_picker() {
        let mut state = Visibility::new();
        for fullscreen in [true, true, false, false] {
            assert_eq!(state.sample(fullscreen, false), None);
        }
    }

    #[test]
    fn keep_icon_or_panel_through_delayed_resize_and_repeated_samples() {
        let mut state = Visibility::new();
        for compact in [true, false] {
            state.set_compact(compact);
            assert_eq!(state.sample(true, true), Some(true));
            state.set_hidden(true);
            state.set_compact(!compact);
            for _ in 0..10 {
                assert_eq!(state.sample(true, false), None);
            }
            assert_eq!(state.sample(false, false), None);
            assert_eq!(state.sample(false, false), Some(false));
            state.set_hidden(false);
            assert_eq!(state.compact, compact);
        }
    }

    #[test]
    fn restore_once_after_stable_exit() {
        let mut state = Visibility::new();
        assert_eq!(state.sample(true, true), Some(true));
        state.set_hidden(true);
        for fullscreen in [true, false, true, false] {
            assert_eq!(state.sample(fullscreen, false), None);
        }
        assert_eq!(state.sample(false, false), Some(false));
        state.set_hidden(false);
        assert_eq!(state.sample(false, true), None);
    }
}
