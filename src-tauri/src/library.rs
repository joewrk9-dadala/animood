use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tauri::Manager;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Metadata {
    id: String,
    name: String,
    pack: String,
    tags: Vec<String>,
    #[serde(default)]
    gif: bool,
}

pub(crate) fn root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

pub(crate) fn database(app: &tauri::AppHandle) -> Result<Connection, String> {
    database_at(&root(app)?)
}

pub(crate) fn database_at(dir: &std::path::Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let conn = Connection::open(dir.join("animood.sqlite3")).map_err(|e| e.to_string())?;
    setup(&conn).map_err(|e| e.to_string())?;
    remove_legacy_samples(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

pub(crate) fn setup(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS library_state(key_name TEXT PRIMARY KEY,ids TEXT NOT NULL); CREATE TABLE IF NOT EXISTS stickers(
        id TEXT PRIMARY KEY, name TEXT NOT NULL, series TEXT NOT NULL, source_url TEXT
    );
    CREATE TABLE IF NOT EXISTS sticker_tags(
        sticker_id TEXT NOT NULL REFERENCES stickers(id) ON DELETE CASCADE,
        tag TEXT NOT NULL, PRIMARY KEY(sticker_id,tag)
    ); CREATE INDEX IF NOT EXISTS tags_by_name ON sticker_tags(tag);",
    )
}

// Older releases could persist edits and preferences for bundled stickers.
fn remove_legacy_samples(conn: &Connection) -> rusqlite::Result<()> {
    if !conn
        .prepare(
            "SELECT 1 FROM stickers WHERE id GLOB 'sample-*'
        UNION ALL SELECT 1 FROM library_state WHERE ids LIKE '%sample-%'",
        )?
        .exists([])?
    {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "DELETE FROM sticker_tags WHERE sticker_id GLOB 'sample-*';
        DELETE FROM stickers WHERE id GLOB 'sample-*';
        UPDATE library_state SET ids = (
          SELECT json_group_array(value) FROM json_each(library_state.ids)
          WHERE value NOT GLOB 'sample-*' ORDER BY key
        ) WHERE ids LIKE '%sample-%' AND json_valid(ids);",
    )?;
    tx.commit()
}

fn save(conn: &mut Connection, items: &[Metadata]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    for item in items {
        tx.execute(
            "INSERT INTO stickers(id,name,series) VALUES(?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET name=excluded.name,series=excluded.series",
            params![item.id, item.name, item.pack],
        )?;
        tx.execute("DELETE FROM sticker_tags WHERE sticker_id=?1", [&item.id])?;
        for tag in &item.tags {
            tx.execute(
                "INSERT OR IGNORE INTO sticker_tags VALUES(?1,?2)",
                params![item.id, tag],
            )?;
        }
    }
    tx.commit()
}

fn load(conn: &Connection) -> rusqlite::Result<Vec<Metadata>> {
    let mut stmt=conn.prepare("SELECT s.id,s.name,s.series,t.tag FROM stickers s LEFT JOIN sticker_tags t ON s.id=t.sticker_id ORDER BY s.rowid DESC,t.rowid")?;
    let mut rows = stmt.query([])?;
    let mut items: Vec<Metadata> = vec![];
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if items.last().is_none_or(|v| v.id != id) {
            items.push(Metadata {
                gif: false,
                id,
                name: row.get(1)?,
                pack: row.get(2)?,
                tags: vec![],
            });
        }
        if let Some(tag) = row.get::<_, Option<String>>(3)? {
            items.last_mut().unwrap().tags.push(tag);
        }
    }
    Ok(items)
}

#[tauri::command]
pub fn list_stickers(app: tauri::AppHandle) -> Result<Vec<Metadata>, String> {
    let mut items = load(&database(&app)?).map_err(|e| e.to_string())?;
    let dir = root(&app)?.join("stickers");
    for item in &mut items {
        item.gif = dir.join(format!("{}.gif", item.id)).is_file();
    }
    Ok(items)
}

#[tauri::command]
pub fn save_stickers(app: tauri::AppHandle, items: Vec<Metadata>) -> Result<(), String> {
    for item in &items {
        if item.name.trim().is_empty()
            || item.pack.trim().is_empty()
            || item.id.len() != 64
            || !item.id.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("貼圖資料不完整".into());
        }
    }
    save(&mut database(&app)?, &items).map_err(|e| e.to_string())
}

pub fn sticker_path(dir: &std::path::Path, id: &str) -> PathBuf {
    let gif = dir.join(format!("{id}.gif"));
    if gif.is_file() {
        gif
    } else {
        dir.join(format!("{id}.png"))
    }
}

pub fn store(dir: PathBuf, bytes: &[u8]) -> Result<(String, PathBuf), String> {
    let ext = if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
        "gif"
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else {
        return Err("無法辨識圖片".into());
    };
    if bytes.len() < 14 || bytes.len() > 8 * 1024 * 1024 {
        return Err("貼圖大小超出限制".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let id = format!("{:x}", Sha256::digest(bytes));
    let path = dir.join(format!("{id}.{ext}"));
    if !path.exists() {
        let temp = dir.join(format!("{id}.tmp"));
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(temp, &path).map_err(|e| e.to_string())?;
    }
    Ok((id, path))
}

#[tauri::command]
pub async fn import_sticker(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("需要圖片原檔".into());
    };
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let normalized = crate::convert::normalize(&bytes)?;
        Ok(store(root(&app)?.join("stickers"), &normalized)?.0)
    })
    .await
    .map_err(|e| e.to_string())?
}

// Stage file removals while SQLite is still able to roll back the batch.
fn delete_batch(
    conn: &mut Connection,
    dir: &std::path::Path,
    ids: &[String],
) -> Result<bool, Box<dyn std::error::Error>> {
    use std::{collections::HashSet, fs};
    let selected: HashSet<_> = ids.iter().collect();
    if selected.is_empty()
        || selected.len() != ids.len()
        || ids
            .iter()
            .any(|id| id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err("無效的貼圖編號".into());
    }
    let mut moved = Vec::new();
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM sticker_tags WHERE sticker_id=?1", [id])?;
            let count = tx.execute("DELETE FROM stickers WHERE id=?1", [id])?;
            if count == 0 {
                return Err("貼圖已不存在，請重新整理".into());
            }
            let file = sticker_path(dir, id);
            if file.try_exists()? {
                let pending = file.with_extension("deleting");
                if pending.try_exists()? || !file.symlink_metadata()?.is_file() {
                    return Err("貼圖檔案狀態異常".into());
                }
                fs::rename(&file, &pending)?;
                moved.push((file, pending));
            }
        }
        for key in ["stars", "recent", "removed"] {
            let mut list = crate::backup::preference(&tx, key, &[], true)?;
            list.retain(|id| !selected.contains(id));
            crate::backup::preference(&tx, key, &list, false)?;
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(err) = result {
        for (file, pending) in moved {
            fs::rename(pending, file)?;
        }
        return Err(err);
    }
    let mut complete = true;
    for (_, pending) in moved {
        if fs::remove_file(pending).is_err() {
            complete = false;
        }
    }
    Ok(complete)
}

#[tauri::command]
pub fn delete_stickers(app: tauri::AppHandle, ids: Vec<String>) -> Result<bool, String> {
    delete_batch(&mut database(&app)?, &root(&app)?.join("stickers"), &ids)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remove_only_legacy_samples() {
        let conn = Connection::open_in_memory().unwrap();
        setup(&conn).unwrap();
        conn.execute_batch("INSERT INTO stickers(id,name,series) VALUES ('sample-0','舊圖','舊系列'),('real','保留','匯入');
        INSERT INTO sticker_tags VALUES('sample-0','舊標籤'),('real','標籤');").unwrap();
        for key in ["stars", "recent", "removed"] {
            conn.execute(
                "INSERT INTO library_state(key_name,ids) VALUES(?1,?2)",
                [key, r#"["sample-0","real","sample-11"]"#],
            )
            .unwrap();
        }
        remove_legacy_samples(&conn).unwrap();
        remove_legacy_samples(&conn).unwrap();
        let items = load(&conn).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].tags, ["標籤"]);
        for key in ["stars", "recent", "removed"] {
            assert_eq!(
                crate::backup::preference(&conn, key, &[], true).unwrap(),
                ["real"]
            );
        }
    }

    #[test]
    fn deletion_is_permanent_and_rolls_back_on_failure() {
        let dir = std::env::temp_dir().join(format!("animood-delete-{}", std::process::id()));
        let mut conn = Connection::open_in_memory().unwrap();
        setup(&conn).unwrap();
        let (id, file) = store(dir.clone(), include_bytes!("../icons/32x32.png")).unwrap();
        let ids = vec![id.clone()];
        conn.execute(
            "INSERT INTO stickers(id,name,series) VALUES(?1,'測試','系列')",
            [&id],
        )
        .unwrap();
        conn.execute("INSERT INTO sticker_tags VALUES(?1,'招呼')", [&id])
            .unwrap();
        for key in ["stars", "recent"] {
            crate::backup::preference(&conn, key, &ids, false).unwrap();
        }
        assert!(delete_batch(&mut conn, &dir, &[id.clone(), "a".repeat(64)]).is_err());
        assert!(file.exists());
        assert_eq!(load(&conn).unwrap()[0].tags, ["招呼"]);
        assert!(delete_batch(&mut conn, &dir, &ids).unwrap());
        assert!(load(&conn).unwrap().is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        for key in ["stars", "recent"] {
            assert!(
                crate::backup::preference(&conn, key, &[], true)
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(
            crate::backup::preference(&conn, "removed", &[], true)
                .unwrap()
                .is_empty()
        );
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn edit_series_and_tags() {
        let mut conn = Connection::open_in_memory().unwrap();
        setup(&conn).unwrap();
        let mut item = Metadata {
            gif: false,
            id: "a".repeat(64),
            name: "早安".into(),
            pack: "咖波".into(),
            tags: vec!["開心".into(), "招呼".into()],
        };
        save(&mut conn, std::slice::from_ref(&item)).unwrap();
        assert_eq!(load(&conn).unwrap(), std::slice::from_ref(&item));
        item.pack = "咖波 × 初音".into();
        item.tags.clear();
        save(&mut conn, std::slice::from_ref(&item)).unwrap();
        assert_eq!(load(&conn).unwrap(), vec![item]);
    }
}
