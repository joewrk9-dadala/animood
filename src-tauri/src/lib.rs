mod backup;
mod batch;
mod config;
mod convert;
mod library;
#[cfg(any(windows, target_os = "macos"))]
mod tray;
#[cfg(windows)]
mod windows;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
fn copy_url(path: &std::path::Path) -> Result<isize, String> {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    write_file_url(&board, path)?;
    Ok(board.changeCount())
}

#[cfg(target_os = "macos")]
fn write_file_url(
    board: &objc2_app_kit::NSPasteboard,
    path: &std::path::Path,
) -> Result<(), String> {
    use objc2_foundation::NSString;
    let url = tauri::Url::from_file_path(path).map_err(|_| "無法建立檔案網址")?;

    board.clearContents();
    if board.setString_forType(
        &NSString::from_str(url.as_str()),
        &NSString::from_str("public.file-url"),
    ) {
        Ok(())
    } else {
        Err("剪貼簿寫入失敗".into())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn copy_url(_: &std::path::Path) -> Result<isize, String> {
    Err("目前僅支援 macOS".into())
}

#[tauri::command]
fn copy_sticker(app: tauri::AppHandle, id: String) -> Result<isize, String> {
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("貼圖編號無效".into());
    }
    let path = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("stickers");
    let path = library::sticker_path(&path, &id);
    if !path.is_file() {
        return Err("貼圖原檔遺失".into());
    }
    #[cfg(windows)]
    return windows::copy(&app, &path);
    #[cfg(not(windows))]
    copy_url(&path)
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn am_compact(handle: *mut std::ffi::c_void, compact: i32);
    fn am_appearance(handle: *mut std::ffi::c_void, transparency: u8);
    fn am_capture();
    fn am_enable(on: i32);
    fn am_access(prompt: i32) -> i32;
    fn am_paste(change: isize) -> i32;
}

#[tauri::command]
fn configure_paste(enabled: bool, prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        am_enable(enabled as i32);
        am_access(prompt as i32) != 0
    }
    #[cfg(windows)]
    {
        let _ = prompt;
        windows::configure(enabled)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (enabled, prompt);
        false
    }
}

#[tauri::command]
async fn paste_original(app: tauri::AppHandle, change: isize) -> i32 {
    #[cfg(not(windows))]
    let _ = app;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || windows::paste(&app, change))
            .await
            .unwrap_or(3)
    }
    #[cfg(target_os = "macos")]
    {
        tauri::async_runtime::spawn_blocking(move || unsafe { am_paste(change) })
            .await
            .unwrap_or(3)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = change;
        3
    }
}

#[tauri::command]
fn set_appearance(window: tauri::WebviewWindow, transparency: u8) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let handle = window.ns_window().map_err(|e| e.to_string())?;
        unsafe { am_appearance(handle, transparency) };
    }
    #[cfg(windows)]
    windows::appearance(&window, transparency)?;
    Ok(())
}

#[tauri::command]
fn set_compact(window: tauri::WebviewWindow, compact: bool) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    if tray::hidden() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let handle = window.ns_window().map_err(|e| e.to_string())?;
        unsafe { am_compact(handle, compact as i32) };
    }
    #[cfg(windows)]
    windows::compact(&window, compact).map_err(|e| e.to_string())?;
    #[cfg(any(windows, target_os = "macos"))]
    tray::record_compact(compact);
    Ok(())
}

#[tauri::command]
fn hide_panel(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    return windows::hide_to_tray(&window);
    #[cfg(not(windows))]
    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
fn watch_fullscreen(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    tray::watch(&window, enabled)?;
    Ok(())
}

fn show_picker(app: &tauri::AppHandle) {
    if let Some(panel) = app.get_webview_window("main") {
        #[cfg(any(windows, target_os = "macos"))]
        tray::restore(&panel);
        let _ = panel.emit("expand-picker", ());
        let _ = panel.unminimize();
        let _ = panel.show();
        let _ = panel.set_focus();
    }
}

pub fn run() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("import")) {
        if let Err(error) = batch::cli(args.map(std::path::PathBuf::from).collect()) {
            eprintln!("匯入失敗：{error}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        // Handle repeat launches before registering the global shortcut.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || show_picker(&handle));
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            #[cfg(windows)]
            windows::install(app.handle());
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            #[cfg(any(windows, target_os = "macos"))]
            tray::install(app.handle())?;
            // Apply the tray and taskbar styles before the first visible frame.
            if let Some(panel) = app.get_webview_window("main") {
                panel.show()?;
            }
            let toggle = Shortcut::new(Some(Modifiers::ALT), Code::KeyS);
            let registered = app.global_shortcut().on_shortcut(toggle, |app, _, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                if let Some(panel) = app.get_webview_window("main") {
                    let compact = panel
                        .inner_size()
                        .ok()
                        .zip(panel.scale_factor().ok())
                        .is_some_and(|(size, scale)| size.to_logical::<f64>(scale).width < 100.0);
                    if !compact
                        && panel.is_visible().unwrap_or(false)
                        && panel.is_focused().unwrap_or(false)
                    {
                        let _ = panel.hide();
                    } else {
                        #[cfg(target_os = "macos")]
                        unsafe {
                            am_capture();
                        }
                        #[cfg(windows)]
                        windows::capture();
                        show_picker(app);
                    }
                }
            });
            if let Err(e) = registered {
                eprintln!("Option+S unavailable: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            hide_panel,
            watch_fullscreen,
            set_compact,
            set_appearance,
            copy_sticker,
            configure_paste,
            paste_original,
            batch::import_packs,
            library::import_sticker,
            library::save_stickers,
            library::delete_stickers,
            config::load_config,
            config::save_config,
            backup::library_state,
            backup::open_library,
            backup::backup_library,
            backup::restore_library,
            library::list_stickers
        ])
        .build(tauri::generate_context!())
        .expect("Animood failed to start")
        .run(|app, event| {
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_picker(app);
            }
        });
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn roundtrip_gif_on_private_pasteboard() {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;
    let dir = std::env::temp_dir().join(format!("animood 測試-{}", std::process::id()));
    let bytes = convert::normalize(include_bytes!("../../tests/mood.png")).unwrap();
    let (_, path) = library::store(dir.clone(), &bytes).unwrap();
    let board = NSPasteboard::pasteboardWithUniqueName();
    write_file_url(&board, &path).unwrap();
    let value = board
        .stringForType(&NSString::from_str("public.file-url"))
        .unwrap()
        .to_string();
    let resolved = tauri::Url::parse(&value).unwrap().to_file_path().unwrap();
    assert_eq!(resolved, path);
    assert_eq!(std::fs::read(&resolved).unwrap(), bytes);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
