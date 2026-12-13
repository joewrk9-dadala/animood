use crate::library::root;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

const FILE: &str = "config.json";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    theme: Theme,
    transparency: u8,
    pin: bool,
    direct_paste: bool,
    floating: bool,
    auto_hide_fullscreen: bool,
    idle_seconds: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            transparency: 0,
            pin: true,
            direct_paste: true,
            floating: false,
            auto_hide_fullscreen: true,
            idle_seconds: 5,
        }
    }
}

impl Config {
    fn validate(&self) -> Result<(), String> {
        if self.transparency > 65
            || !matches!(
                self.idle_seconds,
                3 | 5 | 10 | 15 | 20 | 30 | 45 | 60 | 90 | 120
            )
        {
            return Err("config.json 中的透明度或收合時間無效".into());
        }
        Ok(())
    }
}

fn read(dir: &Path) -> Result<Option<Config>, String> {
    let path = dir.join(FILE);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return Err("無效的 config.json 檔案".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let config: Config =
        serde_json::from_slice(&bytes).map_err(|e| format!("config.json 格式錯誤：{e}"))?;
    config.validate()?;
    Ok(Some(config))
}

// Publish complete files only, including when replacing an existing file on Windows.
fn write(dir: &Path, config: &Config) -> Result<(), String> {
    config.validate()?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    temp.persist(dir.join(FILE)).map_err(|e| e.to_string())?;
    Ok(())
}

fn initialize_if_missing(dir: &Path, legacy: Config) -> Result<Config, String> {
    if let Some(saved) = read(dir)? {
        return Ok(saved);
    }
    write(dir, &legacy)?;
    Ok(legacy)
}

#[tauri::command]
pub fn load_config(app: tauri::AppHandle) -> Result<Option<Config>, String> {
    read(&root(&app)?)
}

#[tauri::command]
pub fn save_config(
    app: tauri::AppHandle,
    config: Config,
    initialize: bool,
) -> Result<Config, String> {
    let dir = root(&app)?;
    if initialize {
        // Recheck in case a config was copied in while the WebView read legacy settings.
        return initialize_if_missing(&dir, config);
    }
    write(&dir, &config)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_once_then_use_disk_settings() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("app");
        let legacy = Config {
            theme: Theme::Dark,
            transparency: 50,
            pin: false,
            direct_paste: false,
            floating: true,
            auto_hide_fullscreen: false,
            idle_seconds: 30,
        };
        let first = initialize_if_missing(&dir, legacy).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "theme":"dark", "transparency":50, "pin":false, "directPaste":false,
                "floating":true, "autoHideFullscreen":false, "idleSeconds":30
            })
        );
        assert_eq!(
            initialize_if_missing(&dir, Config::default()).unwrap(),
            first
        );
        write(&dir, &Config::default()).unwrap();
        assert_eq!(read(&dir).unwrap(), Some(Config::default()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn validate_config_without_overwriting_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        assert_eq!(
            read(dir.path()).unwrap().unwrap(),
            Config {
                theme: Theme::Light,
                ..Config::default()
            }
        );
        for raw in [
            "{",
            r#"{"theme":"missing"}"#,
            r#"{"idleSeconds":0}"#,
            r#"{"transparency":66}"#,
            r#"{"pin":"true"}"#,
        ] {
            fs::write(&path, raw).unwrap();
            assert!(initialize_if_missing(dir.path(), Config::default()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        }
    }
}
