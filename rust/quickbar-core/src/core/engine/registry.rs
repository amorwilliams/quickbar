//! Registry of EngineProvider adapters + Settings status JSON.

use super::config::engine_config_from_prefs;
use super::descriptor::EngineCatalog;
use super::ollama::OllamaEngine;
use super::provider::EngineProvider;
use super::splash::SplashEngine;
use super::types::{
    EngineActionResult, EngineDetectStatus, EngineModel, EngineRunState, EngineStatus,
};
use crate::core::platform::enriched_path;
use crate::core::prefs::Prefs;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn static_catalog_id(id: &str) -> Option<&'static str> {
    match id.trim().to_ascii_lowercase().as_str() {
        "splash" => Some("splash"),
        "ollama" => Some("ollama"),
        "llama_cpp" | "llamacpp" => Some("llama_cpp"),
        "mlx" => Some("mlx"),
        "lmstudio" | "lm_studio" => Some("lmstudio"),
        "vllm" => Some("vllm"),
        "custom" => Some("custom"),
        _ => None,
    }
}

fn which_exists(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    #[cfg(target_os = "windows")]
    let sep = ';';
    #[cfg(not(target_os = "windows"))]
    let sep = ':';
    for dir in enriched_path().split(sep) {
        if dir.is_empty() {
            continue;
        }
        let cand = PathBuf::from(dir).join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Placeholder metadata for engines not yet wired (Settings「可添加」).
pub fn future_engine_placeholders() -> Vec<EngineStatus> {
    let prefs = Prefs::load();
    EngineCatalog::addable()
        .into_iter()
        .filter_map(|d| {
            let _sid = static_catalog_id(&d.id)?;
            let cfg = engine_config_from_prefs(&prefs, &d.id);
            let path = if d.executable.is_empty() {
                None
            } else {
                which_exists(&d.executable)
            };
            let installed = path.is_some();
            let detail = if installed {
                Some(format!(
                    "已检测到 {}；尚未完整接入，可稍后启用",
                    path.as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| d.executable.clone())
                ))
            } else {
                d.install_hint.clone()
            };
            Some(EngineStatus {
                id: d.id.clone(),
                name: d.name.clone(),
                installed,
                available: false,
                enabled: cfg.is_enabled() && !d.placeholder,
                auto_start: cfg.auto_start(),
                run_state: EngineRunState::Unknown,
                detect_status: if installed {
                    EngineDetectStatus::Available
                } else {
                    EngineDetectStatus::Placeholder
                },
                command_path: path.map(|p| p.display().to_string()),
                version: None,
                port: d.default_port,
                base_url: None,
                current_model: None,
                model_count: None,
                detail,
                placeholder: true,
                logs_path: None,
                icon: Some(d.icon.clone()),
                docs_url: d.docs_url.clone(),
                badges: d
                    .capabilities
                    .badge_labels()
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                capabilities: Some(d.capabilities_json()),
                config_fields: Some(d.config_fields_json()),
                diagnostics: format!("placeholder id={}", d.id),
            })
        })
        .collect()
}

pub struct EngineRegistry {
    providers: Vec<Arc<dyn EngineProvider>>,
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    pub fn register(&mut self, provider: Arc<dyn EngineProvider>) {
        let id = provider.id();
        self.providers.retain(|p| p.id() != id);
        self.providers.push(provider);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn EngineProvider>> {
        self.providers.iter().find(|p| p.id() == id).cloned()
    }

    pub fn list_status_fresh(&self) -> Vec<EngineStatus> {
        let prefs = Prefs::load();
        let mut out: Vec<_> = self
            .providers
            .iter()
            .map(|p| {
                let cfg = engine_config_from_prefs(&prefs, p.id());
                p.probe(&cfg)
            })
            .collect();
        let registered: Vec<String> = out.iter().map(|s| s.id.clone()).collect();
        for ph in future_engine_placeholders() {
            if !registered.iter().any(|id| id == &ph.id) {
                out.push(ph);
            }
        }
        out
    }

    /// Cache-only: never blocks on Splash/Ollama / removable-volume scans.
    /// Kicks a background refresh when missing or stale.
    pub fn list_status_cached(&self) -> Vec<EngineStatus> {
        let (cached, _err, fresh, _updated) = super::cache::cached_status();
        if !fresh || cached.is_empty() {
            self.kick_status_refresh();
        }
        cached
    }

    fn kick_status_refresh(&self) {
        if !super::cache::begin_refresh() {
            return;
        }
        std::thread::Builder::new()
            .name("qb-engine-status".into())
            .spawn(|| {
                let _ = run_probe_and_store();
                super::cache::end_refresh();
            })
            .ok();
    }

    /// Forced rescan (Settings「刷新」): waits for probe, writes durable cache.
    pub fn refresh_status(&self) -> (Vec<EngineStatus>, Option<String>) {
        super::cache::invalidate();
        let (statuses, err) = run_probe_and_store();
        (statuses, err)
    }

    pub fn probe(&self, engine_id: &str) -> Option<EngineStatus> {
        let prefs = Prefs::load();
        let cfg = engine_config_from_prefs(&prefs, engine_id);
        if let Some(p) = self.get(engine_id) {
            return Some(p.probe(&cfg));
        }
        future_engine_placeholders()
            .into_iter()
            .find(|s| s.id == engine_id)
    }

    pub fn list_models_for(&self, engine_id: &str) -> Result<Vec<EngineModel>, String> {
        if let Some(cached) = super::cache::cached_models(engine_id) {
            // Kick refresh but return cache immediately when present.
            self.kick_status_refresh();
            return Ok(cached);
        }
        let prefs = Prefs::load();
        let cfg = engine_config_from_prefs(&prefs, engine_id);
        if let Some(p) = self.get(engine_id) {
            let models = p.list_models(&cfg)?;
            super::cache::store_models(engine_id, models.clone());
            return Ok(models);
        }
        Err(format!("引擎 `{engine_id}` 未注册"))
    }

    pub fn action(
        &self,
        engine_id: &str,
        action: &str,
        model: Option<&str>,
    ) -> Result<EngineActionResult, String> {
        let prefs = Prefs::load();
        let cfg = engine_config_from_prefs(&prefs, engine_id);
        let p = self
            .get(engine_id)
            .ok_or_else(|| format!("引擎 `{engine_id}` 未注册"))?;
        let result = match action.trim().to_ascii_lowercase().as_str() {
            "start" => p.start(&cfg)?,
            "stop" => p.stop(&cfg)?,
            "restart" => p.restart(&cfg)?,
            "switch" => {
                let m = model
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "switch 需要 model".to_string())?;
                p.switch_model(&cfg, m)?
            }
            "pull" => {
                let m = model
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "pull 需要 model".to_string())?;
                p.pull_model(&cfg, m)?
            }
            other => return Err(format!("未知引擎动作 `{other}`")),
        };
        super::cache::invalidate();
        Ok(result)
    }

    pub fn logs_path(&self, engine_id: &str) -> Option<PathBuf> {
        let prefs = Prefs::load();
        let cfg = engine_config_from_prefs(&prefs, engine_id);
        self.get(engine_id).and_then(|p| p.logs_path(&cfg))
    }
}

impl Default for EngineRegistry {
    fn default() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(SplashEngine::new()));
        reg.register(Arc::new(OllamaEngine::new()));
        reg
    }
}

static DEFAULT: OnceLock<EngineRegistry> = OnceLock::new();

pub fn default_registry() -> &'static EngineRegistry {
    DEFAULT.get_or_init(EngineRegistry::default)
}

/// Probe Splash/Ollama (existing EngineProvider timeouts) and atomically persist.
fn run_probe_and_store() -> (Vec<EngineStatus>, Option<String>) {
    use std::collections::HashMap;

    let reg = default_registry();
    let statuses = reg.list_status_fresh();
    let prefs = Prefs::load();
    let mut models: HashMap<String, Vec<EngineModel>> = HashMap::new();
    let mut engine_errors: HashMap<String, String> = HashMap::new();
    let mut last_error: Option<String> = None;

    for p in &reg.providers {
        let cfg = engine_config_from_prefs(&prefs, p.id());
        match p.list_models(&cfg) {
            Ok(list) => {
                models.insert(p.id().to_string(), list);
            }
            Err(e) => {
                let msg = e.to_string();
                engine_errors.insert(p.id().to_string(), msg.clone());
                last_error = Some(format!("{}: {msg}", p.id()));
            }
        }
    }

    // Fold per-engine errors into status detail when models failed (e.g. volume gone).
    let statuses: Vec<EngineStatus> = statuses
        .into_iter()
        .map(|mut s| {
            if let Some(err) = engine_errors.get(&s.id) {
                if s.detail.as_ref().map(|d| d.is_empty()).unwrap_or(true) {
                    s.detail = Some(err.clone());
                }
            }
            if let Some(m) = models.get(&s.id) {
                s.model_count = Some(m.len());
            }
            s
        })
        .collect();

    super::cache::store_snapshot(
        statuses.clone(),
        models,
        engine_errors,
        last_error.clone(),
    );
    (statuses, last_error)
}

/// After daemon boot: background scan once (never blocks IPC / startup).
pub fn schedule_startup_scan() {
    // Ensure disk snapshot (if any) is already in memory via cache OnceLock init.
    let _ = super::cache::cached_status();
    if !super::cache::begin_refresh() {
        return;
    }
    std::thread::Builder::new()
        .name("qb-engine-startup".into())
        .spawn(|| {
            let _ = run_probe_and_store();
            super::cache::end_refresh();
        })
        .ok();
}

/// Settings / IPC snapshot of engines + catalog (cached status; non-blocking).
pub fn engines_status_json() -> serde_json::Value {
    let reg = default_registry();
    let prefs = Prefs::load();
    let engines = reg.list_status_cached();
    let detected = engines
        .iter()
        .filter(|e| e.installed && !e.placeholder)
        .count();
    let catalog = EngineCatalog::catalog_json();
    let mut models = serde_json::Map::new();
    for e in &engines {
        if e.placeholder {
            continue;
        }
        if let Some(m) = super::cache::cached_models(&e.id) {
            models.insert(
                e.id.clone(),
                serde_json::to_value(m).unwrap_or(serde_json::json!([])),
            );
        }
    }
    let (_cached, last_error, _fresh, updated_at) = super::cache::cached_status();
    let stale = super::cache::is_stale();
    let mut v = serde_json::json!({
        "engines": engines,
        "detectedCount": detected,
        "catalog": catalog.get("catalog").cloned().unwrap_or(serde_json::json!([])),
        "providersConfig": prefs
            .engines
            .as_ref()
            .map(|a| serde_json::to_value(&a.providers).unwrap_or(serde_json::json!({})))
            .unwrap_or(serde_json::json!({})),
        "models": models,
        "embeddingModel": prefs.embedding_model.clone().unwrap_or_default(),
        "semanticRerank": prefs.semantic_rerank.unwrap_or(true),
        "extensionPoint": "Add EngineDescriptor to EngineCatalog + EngineProvider adapter in registry; Settings UI is descriptor-driven.",
        "refreshing": super::cache::is_refreshing(),
        "stale": stale,
        "updatedAt": updated_at,
    });
    if let Some(err) = last_error {
        if let Some(obj) = v.as_object_mut() {
            obj.insert("error".into(), serde_json::Value::String(err));
        }
    }
    v
}

pub fn refresh_engines_status_json() -> serde_json::Value {
    let reg = default_registry();
    let _ = reg.refresh_status();
    engines_status_json()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use std::env;
    use std::fs;
    use std::time::{Duration, Instant, SystemTime};

    #[test]
    fn default_registry_has_splash_and_ollama() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_data = env::var_os("QUICKBAR_DATA");
        let tmp = env::temp_dir().join(format!("qb-eng-reg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        env::set_var("QUICKBAR_DATA", &tmp);
        let reg = EngineRegistry::default();
        assert!(reg.get("splash").is_some());
        assert!(reg.get("ollama").is_some());
        let statuses = reg.list_status_fresh();
        assert!(statuses.iter().any(|s| s.id == "splash"));
        assert!(statuses.iter().any(|s| s.id == "ollama"));
        assert!(statuses.iter().any(|s| s.placeholder));
        let ollama = statuses.iter().find(|s| s.id == "ollama").unwrap();
        assert_eq!(ollama.base_url.as_deref(), Some("http://127.0.0.1:1"));
        match prev_data {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn status_json_shape() {
        let _g = super::super::cache::test_lock();
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_data = env::var_os("QUICKBAR_DATA");
        let tmp = env::temp_dir().join(format!("qb-eng-json-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        env::set_var("QUICKBAR_DATA", &tmp);
        super::super::cache::set_cache_path_override(Some(tmp.join("engine-cache.json")));
        super::super::cache::clear_all();
        let v = engines_status_json();
        assert!(v.get("engines").is_some());
        assert!(v.get("catalog").is_some());
        assert!(v.get("providersConfig").is_some());
        assert!(v.as_object().unwrap().contains_key("stale"));
        assert!(v.as_object().unwrap().contains_key("updatedAt"));
        super::super::cache::set_cache_path_override(None);
        super::super::cache::clear_all();
        match prev_data {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn unknown_action_errors() {
        let reg = EngineRegistry::default();
        let err = reg.action("splash", "explode", None).unwrap_err();
        assert!(err.contains("未知"));
    }

    #[test]
    fn list_status_cached_does_not_block_on_empty() {
        let _g = super::super::cache::test_lock();
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_data = env::var_os("QUICKBAR_DATA");
        let tmp = env::temp_dir().join(format!(
            "qb-eng-cached-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        env::set_var("QUICKBAR_DATA", &tmp);
        super::super::cache::set_cache_path_override(Some(tmp.join("engine-cache.json")));
        super::super::cache::clear_all();

        let reg = EngineRegistry::default();
        let started = Instant::now();
        let _statuses = reg.list_status_cached();
        assert!(
            started.elapsed() < Duration::from_millis(800),
            "cache miss must not synchronously probe"
        );

        // Allow background kick to finish before teardown.
        std::thread::sleep(Duration::from_millis(50));
        super::super::cache::end_refresh();
        super::super::cache::set_cache_path_override(None);
        super::super::cache::clear_all();
        match prev_data {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn startup_scan_writes_cache_file() {
        let _g = super::super::cache::test_lock();
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_data = env::var_os("QUICKBAR_DATA");
        let prev_models = env::var_os("QUICKBAR_SPLASH_MODELS_ROOT");
        let tmp = env::temp_dir().join(format!(
            "qb-eng-startup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let models = tmp.join("models");
        fs::create_dir_all(models.join("Demo")).unwrap();
        fs::write(models.join("Demo/weights.gguf"), b"gguf").unwrap();

        env::set_var("QUICKBAR_DATA", &tmp);
        env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", &models);
        let cache_path = tmp.join("engine-cache.json");
        super::super::cache::set_cache_path_override(Some(cache_path.clone()));
        super::super::cache::clear_all();
        crate::plugins::splash::invalidate_discover_cache();

        // Synchronous path used by the startup worker — fixture dirs, no live Ollama required.
        let (statuses, _err) = run_probe_and_store();
        assert!(statuses.iter().any(|s| s.id == "splash"));
        assert!(statuses.iter().any(|s| s.id == "ollama"));
        assert!(
            cache_path.is_file(),
            "startup probe must write {}",
            cache_path.display()
        );
        let raw = fs::read_to_string(&cache_path).unwrap();
        let disk = super::super::cache::parse_disk_cache(&raw).expect("schema ok");
        assert_eq!(disk.schema, super::super::cache::CACHE_SCHEMA);
        assert!(disk.updated_at > 0);
        assert!(!disk.engines.is_empty());

        let v = engines_status_json();
        assert_eq!(v.get("stale").and_then(|x| x.as_bool()), Some(false));
        assert!(v.get("updatedAt").and_then(|x| x.as_u64()).unwrap_or(0) > 0);

        super::super::cache::set_cache_path_override(None);
        super::super::cache::clear_all();
        crate::plugins::splash::invalidate_discover_cache();
        match prev_data {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        match prev_models {
            Some(v) => env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", v),
            None => env::remove_var("QUICKBAR_SPLASH_MODELS_ROOT"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
