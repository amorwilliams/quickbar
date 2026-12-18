//! Registry of AgentProvider adapters.
//!
//! Extension point: register additional adapters (Claude, Codex, GPT, …) here.
//! Business call sites always go through [`default_registry`] /
//! [`resolve_agent_model`] and never bind to a concrete provider type.

use super::pi::PiAgentProvider;
use super::provider::AgentProvider;
use super::types::{AgentModel, AgentProviderMeta, ResolvedAgentModel};
use std::sync::{Arc, OnceLock};

/// Placeholder metadata for agents not yet wired (shown in Settings).
pub fn future_agent_placeholders() -> Vec<AgentProviderMeta> {
    [
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("gpt", "GPT"),
    ]
    .into_iter()
    .map(|(id, name)| AgentProviderMeta {
        id: id.into(),
        name: name.into(),
        installed: false,
        available: false,
        enabled: false,
        command_path: None,
        version: None,
        detail: Some("尚未接入；后续可作为 Agent Provider 扩展".into()),
        placeholder: true,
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
        out.extend(future_agent_placeholders());
        out
    }

    pub fn list_all_models(&self) -> Vec<AgentModel> {
        let mut out = Vec::new();
        for p in &self.providers {
            let meta = p.meta();
            if !meta.enabled {
                continue;
            }
            // Call list_models even when !installed so QUICKBAR_PI_* fixtures
            // work on CI hosts without a real pi binary (Ubuntu runners).
            match p.list_models() {
                Ok(models) => out.extend(models),
                Err(_) => continue,
            }
        }
        out
    }

    pub fn complete(&self, resolved: &ResolvedAgentModel, system: &str, user: &str) -> Result<String, String> {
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

/// Settings / IPC snapshot of agents + models.
pub fn agents_status_json() -> serde_json::Value {
    let reg = default_registry();
    let agents = reg.list_meta();
    let models = reg.list_all_models();
    serde_json::json!({
        "agents": agents,
        "models": models,
        "defaultAgent": crate::core::prefs::Prefs::load()
            .default_agent
            .unwrap_or_else(|| "pi".into()),
        "extensionPoint": "Register a new AgentProvider adapter in core::agent::registry; call sites use resolve_agent_model + registry.complete.",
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
        assert!(meta.iter().any(|m| m.id == "gpt" && m.placeholder));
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
        // Ensure probe_pi cannot find a binary via a barren PATH while fixture is set.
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
}
