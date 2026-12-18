//! Registry of AgentProvider adapters.
//!
//! Extension point: register additional adapters (Claude, Codex, GPT, …) here.
//! Business call sites always go through [`default_registry`] /
//! [`resolve_agent_model`] and never bind to a concrete provider type.

use super::cli_adapter::CliAgentAdapter;
use super::config::{effort_options_for_model, provider_config_from_prefs};
use super::descriptor::AgentCatalog;
use super::pi::PiAgentProvider;
use super::provider::{AgentProvider, ProviderProbe, ProviderTestResult};
use super::types::{AgentModel, AgentProviderMeta, ResolvedAgentModel};
use crate::core::prefs::Prefs;
use std::sync::{Arc, OnceLock};

fn static_catalog_id(id: &str) -> Option<&'static str> {
    match id {
        "pi" => Some("pi"),
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "gemini" => Some("gemini"),
        "custom" => Some("custom"),
        "gpt" => Some("custom"),
        _ => None,
    }
}

/// Placeholder metadata for agents not yet wired (shown in Settings "可添加").
///
/// Uses presence-only probing so missing/hanging catalog CLIs never block Settings IPC.
pub fn future_agent_placeholders() -> Vec<AgentProviderMeta> {
    let prefs = Prefs::load();
    AgentCatalog::addable()
        .into_iter()
        .filter_map(|d| {
            let sid = static_catalog_id(&d.id)?;
            let cfg = provider_config_from_prefs(&prefs, &d.id);
            let probe = CliAgentAdapter::new(sid).probe_presence(&cfg);
            let detail = if probe.installed {
                Some(format!(
                    "已检测到 {}；尚未完整接入，可稍后启用",
                    probe.command_path.as_deref().unwrap_or(d.executable.as_str())
                ))
            } else {
                d.install_hint
                    .clone()
                    .or_else(|| Some("尚未接入；后续可作为 Agent Provider 扩展".into()))
            };
            Some(AgentProviderMeta {
                id: d.id.clone(),
                name: d.name.clone(),
                installed: probe.installed,
                available: false,
                enabled: cfg.is_enabled() && !d.placeholder,
                command_path: probe.command_path,
                version: probe.version,
                detail,
                placeholder: true,
                detect_status: Some(probe.status.as_str().into()),
                capabilities: Some(d.capabilities_json()),
                config_fields: Some(d.config_fields_json()),
                docs_url: d.docs_url.clone(),
                icon: Some(d.icon.clone()),
                badges: Some(
                    d.capabilities
                        .badge_labels()
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                ),
            })
        })
        .collect()
}

pub struct AgentRegistry {
    providers: Vec<Arc<dyn AgentProvider>>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    pub fn register(&mut self, provider: Arc<dyn AgentProvider>) {
        let id = provider.id();
        self.providers.retain(|p| p.id() != id);
        self.providers.push(provider);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AgentProvider>> {
        self.providers.iter().find(|p| p.id() == id).cloned()
    }

    pub fn list_meta(&self) -> Vec<AgentProviderMeta> {
        let mut out: Vec<_> = self.providers.iter().map(|p| p.meta()).collect();
        let registered: Vec<String> = out.iter().map(|m| m.id.clone()).collect();
        for ph in future_agent_placeholders() {
            if !registered.iter().any(|id| id == &ph.id) {
                out.push(ph);
            }
        }
        out
    }

    /// Discover models for enabled providers (blocking; bounded by adapter timeouts).
    pub fn list_all_models_fresh(&self) -> Result<Vec<AgentModel>, String> {
        let prefs = Prefs::load();
        let mut out = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for p in &self.providers {
            let cfg = provider_config_from_prefs(&prefs, p.id());
            if !cfg.is_enabled() {
                continue;
            }
            // Call list_models even when !installed so QUICKBAR_PI_* fixtures
            // work on CI hosts without a real pi binary (Ubuntu runners).
            match p.list_models(&cfg) {
                Ok(models) => out.extend(models),
                Err(e) => errors.push(format!("{}: {e}", p.id())),
            }
        }
        if out.is_empty() && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        Ok(out)
    }

    pub fn list_all_models(&self) -> Vec<AgentModel> {
        self.list_all_models_fresh().unwrap_or_default()
    }

    /// Cached models for Settings IPC: return last snapshot immediately and refresh
    /// in the background when stale. Never blocks on `pi --list-models`.
    pub fn list_all_models_cached(&self) -> Vec<AgentModel> {
        let (cached, _err, fresh) = super::cache::cached_models();
        if !fresh {
            self.kick_models_refresh();
        }
        cached
    }

    fn kick_models_refresh(&self) {
        if !super::cache::begin_refresh() {
            return;
        }
        std::thread::Builder::new()
            .name("qb-agent-models".into())
            .spawn(|| {
                let reg = default_registry();
                match reg.list_all_models_fresh() {
                    Ok(models) => super::cache::store_models(models),
                    Err(e) => super::cache::store_models_error(e),
                }
                super::cache::end_refresh();
            })
            .ok();
    }

    /// Force rediscovery (Settings「刷新」). Invalidates cache then waits for a
    /// bounded discovery pass.
    pub fn refresh_models(&self) -> (Vec<AgentModel>, Option<String>) {
        super::cache::invalidate_models();
        match self.list_all_models_fresh() {
            Ok(models) => {
                super::cache::store_models(models.clone());
                (models, None)
            }
            Err(e) => {
                super::cache::store_models_error(e.clone());
                (Vec::new(), Some(e))
            }
        }
    }

    pub fn probe(&self, provider_id: &str) -> Option<ProviderProbe> {
        let prefs = Prefs::load();
        let cfg = provider_config_from_prefs(&prefs, provider_id);
        if let Some(p) = self.get(provider_id) {
            return Some(p.probe(&cfg));
        }
        let sid = static_catalog_id(provider_id)?;
        Some(CliAgentAdapter::new(sid).probe_with_config(&cfg))
    }

    pub fn test_connection(&self, provider_id: &str) -> Option<ProviderTestResult> {
        let prefs = Prefs::load();
        let cfg = provider_config_from_prefs(&prefs, provider_id);
        if let Some(p) = self.get(provider_id) {
            return Some(p.test_connection(&cfg));
        }
        let sid = static_catalog_id(provider_id)?;
        Some(CliAgentAdapter::new(sid).test_connection(&cfg))
    }

    pub fn list_models_for(&self, provider_id: &str) -> Result<Vec<AgentModel>, String> {
        let prefs = Prefs::load();
        let cfg = provider_config_from_prefs(&prefs, provider_id);
        if let Some(p) = self.get(provider_id) {
            return p.list_models(&cfg);
        }
        Err(format!("智能体 `{provider_id}` 未注册"))
    }

    pub fn effort_options_for(&self, provider_id: &str, model: &str) -> Vec<String> {
        if let Some(p) = self.get(provider_id) {
            return p.effort_options(model);
        }
        effort_options_for_model(provider_id, model)
    }

    pub fn complete(
        &self,
        resolved: &ResolvedAgentModel,
        system: &str,
        user: &str,
    ) -> Result<String, String> {
        let provider = self.get(&resolved.agent_id).ok_or_else(|| {
            format!(
                "智能体 `{}` 未注册（当前仅支持 Pi；后续可扩展 Claude/Codex/GPT）",
                resolved.agent_id
            )
        })?;
        provider.complete(
            &resolved.nested_provider,
            &resolved.model,
            system,
            user,
            None,
        )
    }
}

impl Default for AgentRegistry {
    fn default() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(PiAgentProvider::new()));
        reg
    }
}

static DEFAULT: OnceLock<AgentRegistry> = OnceLock::new();

/// Process-wide registry (Pi registered; more agents later).
pub fn default_registry() -> &'static AgentRegistry {
    DEFAULT.get_or_init(AgentRegistry::default)
}

fn agents_status_with_models(models: Vec<AgentModel>, models_error: Option<String>) -> serde_json::Value {
    let reg = default_registry();
    let prefs = Prefs::load();
    let agents = reg.list_meta();
    let detected = agents.iter().filter(|a| a.installed && !a.placeholder).count();
    let catalog = AgentCatalog::catalog_json();
    let mut v = serde_json::json!({
        "agents": agents,
        "models": models,
        "detectedCount": detected,
        "defaultAgent": prefs.default_agent.clone().unwrap_or_else(|| "pi".into()),
        "defaultEffort": prefs.default_effort.clone().unwrap_or_else(|| "default".into()),
        "catalog": catalog.get("catalog").cloned().unwrap_or(serde_json::json!([])),
        "providersConfig": prefs
            .agents
            .as_ref()
            .map(|a| serde_json::to_value(&a.providers).unwrap_or(serde_json::json!({})))
            .unwrap_or(serde_json::json!({})),
        "extensionPoint": "Add AgentDescriptor to AgentCatalog + CliAgentAdapter/AgentProvider in registry; Settings UI is descriptor-driven.",
        "modelsRefreshing": super::cache::is_refreshing(),
    });
    if let Some(err) = models_error {
        if let Some(obj) = v.as_object_mut() {
            obj.insert("modelsError".into(), serde_json::Value::String(err));
        }
    }
    v
}

/// Settings / IPC snapshot of agents + models + catalog (cached models; non-blocking).
pub fn agents_status_json() -> serde_json::Value {
    let reg = default_registry();
    let models = reg.list_all_models_cached();
    let (_, err, _) = super::cache::cached_models();
    agents_status_with_models(models, err)
}

/// Forced refresh for Settings「刷新检测」— rediscovers models with timeouts.
pub fn refresh_agents_status_json() -> serde_json::Value {
    let reg = default_registry();
    let (models, err) = reg.refresh_models();
    agents_status_with_models(models, err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;

    #[test]
    fn default_includes_pi_and_placeholders() {
        let reg = AgentRegistry::default();
        let meta = reg.list_meta();
        assert!(meta.iter().any(|m| m.id == "pi" && !m.placeholder));
        assert!(meta.iter().any(|m| m.id == "claude" && m.placeholder));
        assert!(meta.iter().any(|m| m.id == "codex" && m.placeholder));
        assert!(meta.iter().any(|m| m.id == "gemini" && m.placeholder));
    }

    #[test]
    fn list_all_models_uses_fixture_without_installed_pi() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-reg-fixture-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        std::fs::write(
            &path,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        )
        .unwrap();
        let prev_path = std::env::var_os("PATH");
        std::env::set_var("PATH", "/nonexistent-quickbar-ci-path");
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        super::super::cache::invalidate_models();
        let reg = AgentRegistry::default();
        let models = reg.list_all_models();
        assert!(
            models.iter().any(|m| m.id == "pi:bailian/qwen3.8-max"),
            "fixture models must surface even when pi is not installed; got {models:?}"
        );
        let status = agents_status_json();
        let agents = status.get("agents").and_then(|v| v.as_array()).unwrap();
        assert!(agents.iter().any(|a| a.get("id").and_then(|v| v.as_str()) == Some("claude")));
        assert!(agents.iter().any(|a| a.get("id").and_then(|v| v.as_str()) == Some("custom")));
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        match prev_path {
            Some(v) => std::env::set_var("PATH", v),
            None => std::env::remove_var("PATH"),
        }
        let _ = std::fs::remove_dir_all(dir);
        super::super::cache::invalidate_models();
    }

    #[test]
    fn refresh_agents_status_reports_error_without_hanging() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_path = std::env::var_os("PATH");
        std::env::set_var("PATH", "/nonexistent-quickbar-ci-path");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        super::super::cache::invalidate_models();
        let status = refresh_agents_status_json();
        assert!(status.get("agents").is_some());
        assert!(status.get("catalog").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false));
        match prev_path {
            Some(v) => std::env::set_var("PATH", v),
            None => std::env::remove_var("PATH"),
        }
        super::super::cache::invalidate_models();
    }

    #[test]
    fn probe_placeholder_via_fixture() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("QUICKBAR_AGENT_PROBE_CLAUDE", "missing");
        let reg = AgentRegistry::default();
        let probe = reg.probe("claude").unwrap();
        assert!(!probe.installed);
        std::env::remove_var("QUICKBAR_AGENT_PROBE_CLAUDE");
    }
}
