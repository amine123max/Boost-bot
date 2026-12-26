use super::{
    ensure_models_cache_models, toml_string, write_models_cache_file, CODEX_CONFIG_FILE,
    MODEL_CACHE_FILE,
};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

static CONFIG_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn lock_config() -> Result<MutexGuard<'static, ()>, String> {
    CONFIG_LOCK.lock().map_err(|_| "Codex 配置锁不可用".into())
}

pub(super) fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("无法定位 Codex 配置目录")?;
    let write = || -> io::Result<()> {
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        if let Ok(metadata) = fs::metadata(path) {
            staged.as_file().set_permissions(metadata.permissions())?;
        }
        staged.write_all(bytes)?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
        Ok(())
    };
    write().map_err(|err| format!("写入 {} 失败：{err}", path.display()))
}

pub(super) fn sync(
    home: &Path,
    models: &[Value],
    fetched_at: &str,
    client_version: &str,
    etag: Option<String>,
    automatic: bool,
) -> Result<Value, String> {
    let _guard = lock_config()?;
    let home = if home.is_absolute() {
        home.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|err| err.to_string())?
            .join(home)
    };
    let config_path = home.join(CODEX_CONFIG_FILE);
    let cache_path = home.join(MODEL_CACHE_FILE);
    let existing = match fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("读取 Codex 配置失败：{err}")),
    };
    let config = toml_edit::Document::parse(existing.as_str())
        .map_err(|_| "Codex config.toml 格式错误，请修复后再同步")?;
    let provider = config.get("model_provider").and_then(|item| item.as_str());
    let catalog = config.get("model_catalog_json");
    let uses_cache = catalog
        .and_then(|item| item.as_str())
        .is_some_and(|path| home.join(path) == cache_path);
    if automatic {
        let uses_boost = provider.is_some_and(|id| {
            id.eq_ignore_ascii_case("boost")
                || config
                    .get("model_providers")
                    .and_then(|providers| providers.get(id))
                    .and_then(|entry| entry.get("name"))
                    .and_then(|name| name.as_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("boost"))
        });
        if !uses_boost || (catalog.is_some() && !uses_cache) {
            return Ok(json!({"synced": false}));
        }
    }

    ensure_models_cache_models(models)?;
    let mut next = existing.clone();
    if !uses_cache {
        let path = toml_string(
            cache_path
                .to_str()
                .ok_or("Codex 模型缓存路径需要 UTF-8 编码")?,
        );
        if let Some(item) = catalog {
            let span = item
                .as_value()
                .and_then(|value| value.span())
                .ok_or("model_catalog_json 应为文件路径")?;
            next.replace_range(span, &path);
        } else {
            // Insert before all tables, leaving comments, line endings and provider settings intact.
            let newline = if existing.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            let offset = if existing.starts_with('\u{feff}') {
                3
            } else {
                0
            };
            next.insert_str(offset, &format!("model_catalog_json = {path}{newline}"));
        }
    }

    // Publish the complete cache before making a new config reference visible.
    write_models_cache_file(&cache_path, fetched_at, client_version, models, etag)?;
    if next != existing {
        replace_file(&config_path, next.as_bytes())?;
    }
    Ok(json!({
        "synced": true,
        "cachePath": cache_path,
        "configPath": config_path,
        "clientVersion": client_version,
        "modelsCount": models.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sync_model(home: &Path, slug: &str, automatic: bool) -> Result<Value, String> {
        sync(
            home,
            &[json!({"slug": slug})],
            "2026-12-26T00:00:00Z",
            "0.177.1",
            None,
            automatic,
        )
    }

    #[test]
    fn import_updates_the_same_cache_and_preserves_other_config() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let config_path = home.join(CODEX_CONFIG_FILE);
        let cache_path = home.join(MODEL_CACHE_FILE);
        let original = "# settings\r\nmodel_provider = 'boost'\r\nmodel = 'gpt-6.2-sol'\r\n[model_providers.boost]\r\nwire_api = 'responses'\r\n";
        fs::write(&config_path, original).unwrap();
        sync_model(home, "gpt-6.2-sol", true).unwrap();
        let text = fs::read_to_string(&config_path).unwrap();
        assert!(text.ends_with(original));
        let config = toml_edit::Document::parse(text.as_str()).unwrap();
        assert_eq!(config["model_catalog_json"].as_str(), cache_path.to_str());
        sync_model(home, "gpt-6.3-astra", true).unwrap();
        let cache: Value = serde_json::from_slice(&fs::read(cache_path).unwrap()).unwrap();
        assert_eq!(cache["models"][0]["slug"], "gpt-6.3-astra");
        assert_eq!(fs::read_to_string(config_path).unwrap(), text);
        assert_eq!(fs::read_dir(home).unwrap().count(), 2);
    }

    #[test]
    fn automatic_sync_respects_other_providers_and_explicit_paths() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let path = home.join(CODEX_CONFIG_FILE);
        for text in [
            "model_provider = 'openai'\n",
            "model_provider = 'Boost'\nmodel_catalog_json = 'other.json' # local\n",
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(sync_model(home, "model", true).unwrap()["synced"], false);
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
            assert!(!home.join(MODEL_CACHE_FILE).exists());
        }
        sync_model(home, "model", false).unwrap();
        let next = fs::read_to_string(&path).unwrap();
        assert!(next.ends_with(" # local\n"));
        assert_eq!(next.matches("model_catalog_json").count(), 1);
        let cache = fs::read(home.join(MODEL_CACHE_FILE)).unwrap();
        assert!(sync_model(home, "", false).is_err());
        fs::write(&path, "[broken").unwrap();
        assert!(sync_model(home, "another", false).is_err());
        assert_eq!(fs::read(home.join(MODEL_CACHE_FILE)).unwrap(), cache);
        assert_eq!(fs::read_to_string(path).unwrap(), "[broken");
    }

    #[test]
    fn configured_provider_name_and_relative_cache_path_work_without_rewriting_config() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let path = home.join(CODEX_CONFIG_FILE);
        let text = "model_provider = 'custom'\nmodel_catalog_json = './models_cache.json' # local\n[model_providers.custom]\nname = 'Boost'\n";
        fs::write(&path, text).unwrap();
        assert_eq!(
            sync_model(home, "gpt-6.3-astra", true).unwrap()["synced"],
            true
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        let cache = home.join(MODEL_CACHE_FILE);
        let original = fs::read(&cache).unwrap();
        assert!(sync(home, &[], "2026-12-26T00:00:00Z", "0.177.1", None, true).is_err());
        assert_eq!(fs::read(cache).unwrap(), original);
    }

    #[test]
    fn new_home_needs_an_explicit_sync_and_keeps_the_catalog_at_the_top_level() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("custom-codex");
        assert_eq!(sync_model(&home, "example", true).unwrap()["synced"], false);
        assert!(!home.exists());
        sync_model(&home, "example", false).unwrap();
        let text = fs::read_to_string(home.join(CODEX_CONFIG_FILE)).unwrap();
        let config = toml_edit::Document::parse(text.as_str()).unwrap();
        assert_eq!(
            config["model_catalog_json"].as_str(),
            home.join(MODEL_CACHE_FILE).to_str()
        );
        assert!(config.get("model_provider").is_none());
        assert!(config.get("model").is_none());
        assert_eq!(fs::read_dir(home).unwrap().count(), 2);
    }
}
