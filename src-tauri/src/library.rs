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
}

fn root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

fn database(app: &tauri::AppHandle) -> Result<Connection, String> {
    let dir = root(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let conn = Connection::open(dir.join("animood.sqlite3")).map_err(|e| e.to_string())?;
    setup(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

fn setup(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS stickers(
        id TEXT PRIMARY KEY, name TEXT NOT NULL, series TEXT NOT NULL, source_url TEXT
    );
    CREATE TABLE IF NOT EXISTS sticker_tags(
        sticker_id TEXT NOT NULL REFERENCES stickers(id) ON DELETE CASCADE,
        tag TEXT NOT NULL, PRIMARY KEY(sticker_id,tag)
    ); CREATE INDEX IF NOT EXISTS tags_by_name ON sticker_tags(tag);",
    )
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
    load(&database(&app)?).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_stickers(app: tauri::AppHandle, items: Vec<Metadata>) -> Result<(), String> {
    for item in &items {
        if item.name.trim().is_empty()
            || item.pack.trim().is_empty()
            || !(item.id.len() == 64 && item.id.bytes().all(|c| c.is_ascii_hexdigit())
                || item
                    .id
                    .strip_prefix("sample-")
                    .and_then(|n| n.parse::<u8>().ok())
                    .is_some_and(|n| n < 12))
        {
            return Err("貼圖資料不完整".into());
        }
    }
    save(&mut database(&app)?, &items).map_err(|e| e.to_string())
}

pub fn store(dir: PathBuf, bytes: &[u8]) -> Result<(String, PathBuf), String> {
    if bytes.len() < 33 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() > 8 * 1024 * 1024
    {
        return Err("請使用 8 MB 以內的 PNG".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let id = format!("{:x}", Sha256::digest(bytes));
    let path = dir.join(format!("{id}.png"));
    if !path.exists() {
        let temp = dir.join(format!("{id}.tmp"));
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(temp, &path).map_err(|e| e.to_string())?;
    }
    Ok((id, path))
}

#[tauri::command]
pub fn import_png(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("需要 PNG 原檔".into());
    };
    Ok(store(root(&app)?.join("stickers"), bytes)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_series_and_tags() {
        let mut conn = Connection::open_in_memory().unwrap();
        setup(&conn).unwrap();
        let mut item = Metadata {
            id: "sample-1".into(),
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
