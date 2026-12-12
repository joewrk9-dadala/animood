use crate::library::{database, root, sticker_path};
use rusqlite::{Connection, params};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

fn preference(
    conn: &Connection,
    key: &str,
    ids: &[String],
    initialize: bool,
) -> Result<Vec<String>, String> {
    if !matches!(key, "stars" | "recent" | "removed") {
        return Err("未知的紀錄類型".into());
    }
    let json = serde_json::to_string(ids).map_err(|e| e.to_string())?;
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
    Err("無法開啟資料夾".into())
}

#[tauri::command]
pub fn open_library(app: tauri::AppHandle, images_only: bool) -> Result<(), String> {
    let dir = root(&app)?;
    let files = dir.join("stickers");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    reveal(if images_only { &files } else { &dir })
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
        if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("無效的貼圖編號".into());
        }
        let path = sticker_path(&source.join("stickers"), &id);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err("無效的圖片檔".into());
        }
        let bytes = fs::read(&path)?;
        use sha2::{Digest, Sha256};
        if format!("{:x}", Sha256::digest(&bytes)) != id {
            return Err("貼圖內容與索引不符".into());
        }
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

#[cfg(test)]
mod tests {
    use super::*;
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
        let bytes = include_bytes!("../../public/moods/1.gif");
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
        let dir2 = create_backup(&conn, &dir, &dir).unwrap();
        let restored = Connection::open(dir2.join("animood.sqlite3")).unwrap();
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
        fs::remove_file(path).unwrap();
        assert!(create_backup(&conn, &dir, &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
