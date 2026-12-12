mod library;
use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
fn copy_url(path: &std::path::Path) -> Result<(), String> {
    write_file_url(&objc2_app_kit::NSPasteboard::generalPasteboard(), path)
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

#[cfg(not(target_os = "macos"))]
fn copy_url(_: &std::path::Path) -> Result<(), String> {
    Err("目前僅支援 macOS".into())
}

#[tauri::command]
fn copy_png(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if let Some(index) = id
        .strip_prefix("sample-")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n < 12)
    {
        let sample = app
            .asset_resolver()
            .get(format!("moods/{index}.png"))
            .ok_or("找不到範例貼圖")?;
        let folder = app
            .path()
            .app_cache_dir()
            .map_err(|e| e.to_string())?
            .join("clipboard");
        let (_, path) = library::store(folder, sample.bytes())?;
        return copy_url(&path);
    }
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("貼圖編號無效".into());
    }
    let path = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("stickers")
        .join(format!("{id}.png"));
    if !path.is_file() {
        return Err("貼圖原檔遺失".into());
    }
    copy_url(&path)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let toggle = Shortcut::new(Some(Modifiers::ALT), Code::KeyS);
            let registered = app.global_shortcut().on_shortcut(toggle, |app, _, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                if let Some(panel) = app.get_webview_window("main") {
                    if panel.is_visible().unwrap_or(false) && panel.is_focused().unwrap_or(false) {
                        let _ = panel.hide();
                    } else {
                        let _ = panel.show();
                        let _ = panel.set_focus();
                    }
                }
            });
            if let Err(e) = registered {
                eprintln!("Option+S unavailable: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            copy_png,
            library::import_png,
            library::save_stickers,
            library::list_stickers
        ])
        .build(tauri::generate_context!())
        .expect("Animood failed to start")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                if let Some(panel) = app.get_webview_window("main") {
                    let _ = panel.show();
                    let _ = panel.set_focus();
                }
            }
        });
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn roundtrip_original_apng_on_private_pasteboard() {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;
    let dir = std::env::temp_dir().join(format!("animood 測試-{}", std::process::id()));
    let bytes = include_bytes!("../../public/moods/0.png");
    let (_, path) = library::store(dir.clone(), bytes).unwrap();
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
