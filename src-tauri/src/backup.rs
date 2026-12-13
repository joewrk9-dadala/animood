use crate::library::{database, root, sticker_path};
use rusqlite::{Connection, params};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

pub(crate) fn preference(
    conn: &Connection,
    key: &str,
    ids: &[String],
    initialize: bool,
) -> Result<Vec<String>, String> {
    if !matches!(key, "stars" | "recent" | "removed") {
        return Err("未知的紀錄類型".into());
    }
    let ids: Vec<_> = ids.iter().filter(|id| !id.starts_with("sample-")).collect();
    let json = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO library_state(key_name,ids) VALUES (?1,?2)
        ON CONFLICT(key_name) DO UPDATE SET ids=excluded.ids WHERE NOT ?3",
        params![key, json, initialize],
    )
    .map_err(|e| e.to_string())?;
    let result: String = conn
        .query_row(
            "SELECT ids FROM library_state WHERE key_name=?1",
            [key],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&result).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn library_state(
    app: tauri::AppHandle,
    key: String,
    ids: Vec<String>,
    initialize: bool,
) -> Result<Vec<String>, String> {
    preference(&database(&app)?, &key, &ids, initialize)
}

fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/open")
            .arg(path)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    Err("無法開啟資料夾".into())
}

#[tauri::command]
pub fn open_library(app: tauri::AppHandle, images_only: bool) -> Result<(), String> {
    let dir = root(&app)?;
    let files = dir.join("stickers");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    reveal(if images_only { &files } else { &dir })
}

fn verified_image(dir: &Path, id: &str) -> RestoreResult<(PathBuf, Vec<u8>)> {
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("無效的貼圖編號".into());
    }
    let path = sticker_path(dir, id);
    let meta = fs::symlink_metadata(&path).map_err(|_| "找不到貼圖原檔")?;
    if !meta.is_file() || !(14..=8 * 1024 * 1024).contains(&meta.len()) {
        return Err("無效的圖片檔".into());
    }
    let bytes = fs::read(&path)?;
    use sha2::{Digest, Sha256};
    if format!("{:x}", Sha256::digest(&bytes)) != id {
        return Err("貼圖內容與索引不符".into());
    }
    let gif = bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a");
    if (gif && !path.ends_with(format!("{id}.gif")))
        || (!gif
            && (!bytes.starts_with(b"\x89PNG\r\n\x1a\n") || !path.ends_with(format!("{id}.png"))))
    {
        return Err("圖片格式與副檔名不符".into());
    }
    Ok((path, bytes))
}

// Snapshot the database first, then copy its referenced, content-addressed files.
// Publish only complete backups. No writes to the live library.
fn snapshot(
    conn: &Connection,
    source: &Path,
    dest: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let db = dest.join("animood.sqlite3");
    conn.execute("VACUUM INTO ?1", [db.to_str().ok_or("無效的路徑")?])?;
    let copy = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = copy.prepare("SELECT id FROM stickers")?;
    let files = dest.join("stickers");
    fs::create_dir(&files)?;
    for row in stmt.query_map([], |r| r.get::<_, String>(0))? {
        let id = row?;
        if id.starts_with("sample-") {
            continue;
        }
        let (path, bytes) = verified_image(&source.join("stickers"), &id)?;
        fs::write(files.join(path.file_name().unwrap()), bytes)?;
    }
    Ok(())
}

fn create_backup(conn: &Connection, source: &Path, parent: &Path) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let name = format!("Animood-{stamp}");
    let dest = parent.join(&name);
    let staging = parent.join(format!(".{name}.partial"));
    fs::create_dir(&staging).map_err(|e| e.to_string())?;
    let result = snapshot(conn, source, &staging).and_then(|_| Ok(fs::rename(&staging, &dest)?));
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e.to_string());
    }
    Ok(dest)
}

#[tauri::command]
pub async fn backup_library(app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
        let dest = create_backup(&database(&app)?, &root(&app)?, &downloads)?;
        let _ = reveal(&dest);
        Ok(dest.file_name().unwrap().to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
pub(crate) fn choose_folder(_app: &tauri::AppHandle, importing: bool) -> Option<PathBuf> {
    use std::ffi::{CStr, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn am_choose_folder(importing: i32) -> *mut c_char;
        fn am_free_path(path: *mut c_char);
    }
    // AppKit returns a strdup copy, or null if the user cancelled.
    unsafe {
        let path = am_choose_folder(importing as i32);
        if path.is_null() {
            return None;
        }
        let folder = std::ffi::OsStr::from_bytes(CStr::from_ptr(path).to_bytes()).to_owned();
        am_free_path(path);
        Some(folder.into())
    }
}

#[cfg(windows)]
pub(crate) use crate::windows::choose_folder;

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn choose_folder(_app: &tauri::AppHandle, importing: bool) -> Option<PathBuf> {
    None
}

#[tauri::command]
pub async fn restore_library(app: tauri::AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(source) = choose_folder(&app, false) else {
            return Ok(None);
        };
        let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
        let backup = restore(&mut database(&app)?, &root(&app)?, &source, &downloads)
            .map_err(|e| format!("無法還原貼圖庫：{e}"))?;
        Ok(Some(
            backup.file_name().unwrap().to_string_lossy().into_owned(),
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

type RestoreResult<T> = Result<T, Box<dyn std::error::Error>>;

fn restore(
    live: &mut Connection,
    root: &Path,
    source: &Path,
    downloads: &Path,
) -> RestoreResult<PathBuf> {
    let db = source.join("animood.sqlite3");
    let images = source.join("stickers");
    if source.canonicalize()? == root.canonicalize()?
        || !db.symlink_metadata().is_ok_and(|m| m.is_file())
        || !images.symlink_metadata().is_ok_and(|m| m.is_dir())
    {
        return Err("請選擇含有 animood.sqlite3 和 stickers 的備份資料夾".into());
    }
    let input = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    input.execute_batch("PRAGMA trusted_schema=OFF; BEGIN")?;
    if input.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? != "ok"
        || input.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err("備份資料庫已損毀".into());
    }

    // Import values only. Never install a backup's schema, triggers or indexes.
    let mut rows =
        input.prepare("SELECT id,name,series,source_url FROM stickers WHERE id NOT GLOB 'sample-*' ORDER BY rowid")?;
    let mut tags = input.prepare("SELECT sticker_id,tag FROM sticker_tags WHERE sticker_id NOT GLOB 'sample-*' ORDER BY rowid")?;
    let mut state = input.prepare("SELECT key_name,ids FROM library_state")?;
    let safety = create_backup(live, root, downloads)
        .map_err(|e| format!("無法備份目前的貼圖庫，已停止還原：{e}"))?;
    let files = root.join("stickers");
    fs::create_dir_all(&files)?;
    let mut added = Vec::new();
    // Files are content-addressed. Only add missing files, so the previous
    // database remains usable until the transaction commits.
    let result = (|| -> RestoreResult<()> {
        let tx = live.transaction()?;
        tx.execute_batch(
            "DELETE FROM sticker_tags; DELETE FROM stickers; DELETE FROM library_state;",
        )?;
        let mut stickers = rows.query([])?;
        while let Some(row) = stickers.next()? {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let series: String = row.get(2)?;
            let url: Option<String> = row.get(3)?;
            if name.trim().is_empty() || series.trim().is_empty() {
                return Err("備份缺少貼圖名稱或系列".into());
            }
            let (path, bytes) = verified_image(&images, &id)?;
            let dest = files.join(path.file_name().unwrap());
            if dest.exists() {
                verified_image(&files, &id)?;
            } else {
                let (_, saved) = crate::library::store(files.clone(), &bytes)?;
                added.push(saved);
            }
            tx.execute(
                "INSERT INTO stickers(id,name,series,source_url) VALUES(?1,?2,?3,?4)",
                params![id, name, series, url],
            )?;
        }
        let mut pairs = tags.query([])?;
        while let Some(row) = pairs.next()? {
            tx.execute(
                "INSERT INTO sticker_tags(sticker_id,tag) VALUES(?1,?2)",
                params![row.get::<_, String>(0)?, row.get::<_, String>(1)?],
            )?;
        }
        let mut lists = state.query([])?;
        while let Some(row) = lists.next()? {
            let ids: Vec<String> = serde_json::from_str(&row.get::<_, String>(1)?)?;
            preference(&tx, &row.get::<_, String>(0)?, &ids, false)?;
        }
        // Prevent legacy WebView preferences from leaking into a partial backup.
        for key in ["stars", "recent", "removed"] {
            preference(&tx, key, &[], true)?;
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(e) = result {
        for path in added {
            let _ = fs::remove_file(path);
        }
        return Err(e);
    }
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_backups_leave_config_alone() {
        let home = tempfile::tempdir().unwrap();
        let downloads = tempfile::tempdir().unwrap();
        let mut db = Connection::open_in_memory().unwrap();
        crate::library::setup(&db).unwrap();
        let local = home.path().join("config.json");
        fs::write(&local, r#"{"theme":"dark"}"#).unwrap();
        let backup = create_backup(&db, home.path(), downloads.path()).unwrap();
        let extra = backup.join("config.json");
        assert!(!extra.exists());
        fs::write(extra, r#"{"theme":"light"}"#).unwrap();
        let safety = restore(&mut db, home.path(), &backup, home.path()).unwrap();
        assert!(!safety.join("config.json").exists());
        assert_eq!(fs::read_to_string(local).unwrap(), r#"{"theme":"dark"}"#);
    }

    #[test]
    fn portable_snapshot() {
        let dir = std::env::temp_dir().join(format!(
            "animood-backup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::library::setup(&conn).unwrap();
        let bytes = include_bytes!("../icons/32x32.png");
        let (id, path) = crate::library::store(dir.join("stickers"), bytes).unwrap();
        conn.execute(
            "INSERT INTO stickers(id,name,series) VALUES(?1,'早安','咖波')",
            [&id],
        )
        .unwrap();
        conn.execute("INSERT INTO sticker_tags VALUES(?1,'招呼')", [&id])
            .unwrap();
        for key in ["stars", "recent", "removed"] {
            preference(&conn, key, std::slice::from_ref(&id), true).unwrap();
        }
        // Simulate a legacy backup with a customized sample and stale list entries.
        conn.execute_batch(
            "INSERT INTO stickers(id,name,series) VALUES('sample-1','舊範例','舊系列');
        INSERT INTO sticker_tags VALUES('sample-1','舊標籤');
        UPDATE library_state SET ids=json_insert(ids,'$[#]','sample-1');",
        )
        .unwrap();
        let dir2 = create_backup(&conn, &dir, &dir).unwrap();
        let target = dir.join("target");
        fs::create_dir(&target).unwrap();
        let mut restored = Connection::open(target.join("animood.sqlite3")).unwrap();
        crate::library::setup(&restored).unwrap();
        restored
            .execute(
                "INSERT INTO stickers(id,name,series) VALUES('sample-0','原本','舊系列')",
                [],
            )
            .unwrap();
        let safety = restore(&mut restored, &target, &dir2, &target).unwrap();
        let old = Connection::open(safety.join("animood.sqlite3")).unwrap();
        let names = |db: &Connection| {
            db.query_row("SELECT group_concat(name) FROM stickers", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
        };
        assert_eq!(names(&old), "原本");
        assert_eq!(names(&restored), "早安");
        assert_eq!(
            restored
                .query_row("SELECT COUNT(*) FROM sticker_tags", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            fs::read(sticker_path(&target.join("stickers"), &id)).unwrap(),
            bytes
        );
        for key in ["stars", "recent", "removed"] {
            assert_eq!(preference(&restored, key, &[], true).unwrap(), [id.clone()]);
        }
        assert_eq!(
            restored
                .query_row("SELECT tag FROM sticker_tags", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "招呼"
        );
        assert_eq!(
            fs::read(sticker_path(&dir2.join("stickers"), &id)).unwrap(),
            bytes
        );
        // Damage the backup after export. Neither the current library nor
        // its working image should change when validation fails.
        restored
            .execute("UPDATE stickers SET name='保留'", [])
            .unwrap();
        fs::write(sticker_path(&dir2.join("stickers"), &id), b"broken").unwrap();
        let failed = dir.join("failed");
        fs::create_dir(&failed).unwrap();
        assert!(
            restore(&mut restored, &target, &dir2, &failed)
                .unwrap_err()
                .to_string()
                .contains("無效的圖片檔")
        );
        assert_eq!(names(&restored), "保留");
        assert_eq!(
            fs::read(sticker_path(&target.join("stickers"), &id)).unwrap(),
            bytes
        );
        assert!(
            restore(&mut restored, &target, &dir2, &dir.join("missing"))
                .unwrap_err()
                .to_string()
                .contains("已停止還原")
        );
        assert_eq!(names(&restored), "保留");
        fs::remove_file(path).unwrap();
        assert!(create_backup(&conn, &dir, &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        fs::remove_dir_all(dir).unwrap();
    }
}
