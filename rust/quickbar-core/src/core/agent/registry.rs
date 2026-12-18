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
pub fn future_agent_placeholders() -> Vec<AgentProviderMeta> {
    let prefs = Prefs::load();
    AgentCatalog::addable()
        .into_iter()
        .filter_map(|d| {
            let sid = static_catalog_id(&d.id)?;
            let cfg = provider_config_from_prefs(&prefs, &d.id);
            let probe = CliAgentAdapter::new(sid).probe_with_config(&cfg);
            Some(AgentProviderMeta {
                id: d.id.clone(),
                name: d.name.clone(),
                installed: probe.installed,
                available: false,
                enabled: cfg.is_enabled() && !d.placeholder,
                command_path: probe.command_path,
                version: probe.version,
                detail: d
                    .install_hint
                    .clone()
                    .or_else(|| Some("尚未接入；后续可作为 Agent Provider 扩展".into())),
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

    pub fn list_all_models(&self) -> Vec<AgentModel> {
        let prefs = Prefs::load();
        let mut out = Vec::new();
        for p in &self.providers {
            let cfg = provider_config_from_prefs(&prefs, p.id());
            if !cfg.is_enabled() {
                continue;
            }
            // Call list_models even when !installed so QUICKBAR_PI_* fixtures
            // work on CI hosts without a real pi binary (Ubuntu runners).
            match p.list_models(&cfg) {
                Ok(models) => out.extend(models),
                Err(_) => continue,
            }
        }
        out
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

/// Settings / IPC snapshot of agents + models + catalog.
pub fn agents_status_json() -> serde_json::Value {
    let reg = default_registry();
    let prefs = Prefs::load();
    let agents = reg.list_meta();
    let models = reg.list_all_models();
    let detected = agents.iter().filter(|a| a.installed && !a.placeholder).count();
    let catalog = AgentCatalog::catalog_json();
    serde_json::json!({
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
    })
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
        let reg = AgentRegistry::default();
        let models = reg.list_all_models();
        assert!(
            models.iter().any(|m| m.id == "pi:bailian/qwen3.8-max"),
            "fixture models must surface even when pi is not installed; got {models:?}"
        );
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        match prev_path {
            Some(v) => std::env::set_var("PATH", v),
            None => std::env::remove_var("PATH"),
        }
        let _ = std::fs::remove_dir_all(dir);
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
