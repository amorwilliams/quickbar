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

    pub fn list_status_cached(&self) -> Vec<EngineStatus> {
        let (cached, _err, fresh) = super::cache::cached_status();
        if !fresh || cached.is_empty() {
            self.kick_status_refresh();
            if !cached.is_empty() {
                return cached;
            }
            // First paint: do a quick probe so UI is not empty.
            let statuses = self.list_status_fresh();
            super::cache::store_status(statuses.clone());
            return statuses;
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
                let reg = default_registry();
                let statuses = reg.list_status_fresh();
                super::cache::store_status(statuses);
                // Also refresh models for wired engines in background.
                let prefs = Prefs::load();
                for p in &reg.providers {
                    let cfg = engine_config_from_prefs(&prefs, p.id());
                    if let Ok(models) = p.list_models(&cfg) {
                        super::cache::store_models(p.id(), models);
                    }
                }
                super::cache::end_refresh();
            })
            .ok();
    }

    pub fn refresh_status(&self) -> (Vec<EngineStatus>, Option<String>) {
        super::cache::invalidate();
        let statuses = self.list_status_fresh();
        super::cache::store_status(statuses.clone());
        let prefs = Prefs::load();
        for p in &self.providers {
            let cfg = engine_config_from_prefs(&prefs, p.id());
            match p.list_models(&cfg) {
                Ok(models) => super::cache::store_models(p.id(), models),
                Err(e) => super::cache::store_error(format!("{}: {e}", p.id())),
            }
        }
        (statuses, None)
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
    let (_cached, last_error, _) = super::cache::cached_status();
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

    #[test]
    fn default_registry_has_splash_and_ollama() {
        let reg = EngineRegistry::default();
        assert!(reg.get("splash").is_some());
        assert!(reg.get("ollama").is_some());
        let statuses = reg.list_status_fresh();
        assert!(statuses.iter().any(|s| s.id == "splash"));
        assert!(statuses.iter().any(|s| s.id == "ollama"));
        assert!(statuses.iter().any(|s| s.placeholder));
    }

    #[test]
    fn status_json_shape() {
        let v = engines_status_json();
        assert!(v.get("engines").is_some());
        assert!(v.get("catalog").is_some());
        assert!(v.get("providersConfig").is_some());
    }

    #[test]
    fn unknown_action_errors() {
        let reg = EngineRegistry::default();
        let err = reg.action("splash", "explode", None).unwrap_err();
        assert!(err.contains("未知"));
    }
}
