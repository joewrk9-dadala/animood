use crate::{backup, convert, library};
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Pack {
    series: String,
    stickers: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    file: String,
    name: String,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Report {
    packs: usize,
    added: usize,
    skipped: usize,
}

fn folders(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut packs = Vec::new();
    for input in inputs {
        if !input.is_dir() {
            return Err(format!("不是資料夾：{}", input.display()).into());
        }
        if input.join("manifest.json").try_exists()? {
            packs.push(input.clone());
            continue;
        }
        let mut children = Vec::new();
        for child in fs::read_dir(input)? {
            let child = child?;
            if child.file_type()?.is_dir()
                && !child.file_name().to_string_lossy().starts_with('.')
                && child.path().join("manifest.json").try_exists()?
            {
                children.push(child.path());
            }
        }
        if children.is_empty() {
            return Err(format!("{} 找不到含 manifest.json 的貼圖包", input.display()).into());
        }
        children.sort();
        packs.extend(children);
    }
    if packs.is_empty() {
        return Err("請指定貼圖包資料夾".into());
    }
    Ok(packs)
}

fn read_file(folder: &Path, name: &str, limit: u64) -> Result<Vec<u8>> {
    if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) || name.contains('\\') {
        return Err("只允許貼圖包內的單一檔名".into());
    }
    let file = folder.join(name);
    let meta = file.symlink_metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err("檔案過大或不是一般檔案".into());
    }
    Ok(fs::read(file)?)
}

fn prepare_image(folder: &Path, file: &str, staging: &Path) -> Result<(String, PathBuf)> {
    let bytes = read_file(folder, file, 8 * 1024 * 1024)?;
    let format = image::guess_format(&bytes)?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Gif) {
        return Err("只支援 PNG、APNG 和 GIF".into());
    }
    // Folder imports bypass the browser's image decoder.
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader.decode()?;
    let normalized = convert::normalize(&bytes)?;
    Ok(library::store(staging.to_owned(), &normalized)?)
}

fn import(root: &Path, inputs: &[PathBuf]) -> Result<Report> {
    let dirs = folders(inputs)?;
    fs::create_dir_all(root)?;
    let stage = tempfile::tempdir_in(root)?;
    let mut report = Report {
        packs: dirs.len(),
        added: 0,
        skipped: 0,
    };
    let mut prepared = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let data = read_file(&dir, "manifest.json", 4 * 1024 * 1024)?;
        let pack: Pack = serde_json::from_slice(&data)
            .map_err(|e| format!("{} 的 manifest.json 格式錯誤：{e}", dir.display()))?;
        let series = pack.series.trim();
        if series.is_empty() || pack.stickers.is_empty() {
            return Err("貼圖包缺少系列名稱或貼圖".into());
        }
        for item in pack.stickers {
            if item.name.trim().is_empty() {
                return Err(format!("{} 缺少貼圖名稱", item.file).into());
            }
            let (id, path) = prepare_image(&dir, &item.file, stage.path())
                .map_err(|e| format!("{series}／{}：{e}", item.file))?;
            if !seen.insert(id.clone()) {
                report.skipped += 1;
                continue;
            }
            prepared.push((id, path, series.to_owned(), item));
        }
    }
    let files = root.join("stickers");
    fs::create_dir_all(&files)?;
    let mut db = library::database_at(root)?;
    let mut added_files = Vec::new();
    let result = (|| -> Result<()> {
        // Hold the write lock only after all image conversions succeed.
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // The picker orders by descending rowid. Keep manifest order on screen.
        for (id, path, series, item) in prepared.iter().rev() {
            if tx.execute(
                "INSERT INTO stickers(id,name,series) VALUES(?1,?2,?3) ON CONFLICT(id) DO NOTHING",
                params![id, item.name.trim(), series],
            )? == 0
            {
                report.skipped += 1;
                continue;
            }
            let dest = files.join(path.file_name().unwrap());
            if dest.try_exists()? {
                if !dest.symlink_metadata()?.is_file() || fs::read(&dest)? != fs::read(path)? {
                    return Err(format!("{} 的本機圖片內容不符", item.name).into());
                }
            } else {
                fs::hard_link(path, &dest)?;
                added_files.push(dest);
            }
            for tag in item.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                tx.execute(
                    "INSERT OR IGNORE INTO sticker_tags(sticker_id,tag) VALUES(?1,?2)",
                    params![id, tag],
                )?;
            }
            report.added += 1;
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(error) = result {
        for path in added_files {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(report)
}

#[tauri::command]
pub async fn import_packs(app: tauri::AppHandle) -> std::result::Result<Option<Report>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(folder) = backup::choose_folder(&app, true) else {
            return Ok(None);
        };
        import(&library::root(&app)?, &[folder])
            .map(Some)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn cli(paths: Vec<PathBuf>) -> Result<()> {
    let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))?;
    let root = dirs::data_dir()
        .ok_or("找不到資料目錄")?
        .join(config["identifier"].as_str().ok_or("找不到 App 識別碼")?);
    let report = import(&root, &paths)?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pack(dir: &Path, series: &str, file: &str, data: &[u8]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("image.png"), data).unwrap();
        let manifest = json!({"series":series,"stickers":[
            {"name":"早安","file":file,"tags":["招呼","開心","招呼"]}]});
        fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    }

    #[test]
    fn merge_packs_without_replacing_existing_metadata() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("db");
        let parent = home.path().join("packs");
        let first = parent.join("a");
        pack(
            &first,
            "靜態",
            "image.png",
            include_bytes!("../icons/32x32.png"),
        );
        pack(
            &parent.join("b"),
            "動畫",
            "image.png",
            include_bytes!("../../tests/mood.png"),
        );
        let one = import(&root, &[first]).unwrap();
        assert_eq!(one.added, 1);
        let db = library::database_at(&root).unwrap();
        let id: String = db
            .query_row("SELECT id FROM stickers", [], |r| r.get(0))
            .unwrap();
        db.execute("UPDATE stickers SET name='改名',series='保留'", [])
            .unwrap();
        db.execute("DELETE FROM sticker_tags WHERE tag='開心'", [])
            .unwrap();
        for key in ["stars", "recent"] {
            backup::preference(&db, key, std::slice::from_ref(&id), false).unwrap();
        }
        assert_eq!(
            import(&root, std::slice::from_ref(&parent)).unwrap(),
            Report {
                packs: 2,
                added: 1,
                skipped: 1
            }
        );
        assert_eq!(import(&root, &[parent]).unwrap().skipped, 2);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM stickers WHERE name='改名' AND series='保留'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM sticker_tags", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            3
        );
        for key in ["stars", "recent"] {
            assert_eq!(
                backup::preference(&db, key, &[], true).unwrap(),
                [id.clone()]
            );
        }
        let files = root.join("stickers");
        assert!(files.join(format!("{id}.png")).is_file());
        let gif: String = db
            .query_row("SELECT id FROM stickers WHERE series='動畫'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(
            fs::read(files.join(format!("{gif}.gif")))
                .unwrap()
                .starts_with(b"GIF89a")
        );
    }

    #[test]
    fn reject_incomplete_or_unsafe_packs_before_writing() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("db");
        let parent = home.path().join("packs");
        let png = include_bytes!("../icons/32x32.png");
        pack(&parent.join("a"), "正常", "image.png", png);
        fs::write(parent.join("outside.png"), png).unwrap();
        let bad = parent.join("b");
        for name in ["../outside.png", "image.png", "missing.png"] {
            pack(&bad, "錯誤", name, b"broken");
            assert!(import(&root, std::slice::from_ref(&parent)).is_err());
            assert!(!root.join("animood.sqlite3").exists());
            assert!(!root.join("stickers").exists());
        }
        #[cfg(unix)]
        {
            pack(&bad, "連結", "link.png", png);
            std::os::unix::fs::symlink(parent.join("outside.png"), bad.join("link.png")).unwrap();
            assert!(import(&root, &[parent]).is_err());
        }
    }
}
