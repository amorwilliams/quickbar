//! AgentProvider trait — App AI goes through agents, not raw HTTP endpoints.

use super::config::ProviderConfig;
use super::descriptor::{AgentDescriptor, DetectStatus};
use super::types::{AgentModel, AgentProviderMeta};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Result of probing an agent binary / login state.
#[derive(Debug, Clone)]
pub struct ProviderProbe {
    pub status: DetectStatus,
    pub installed: bool,
    pub available: bool,
    pub command_path: Option<String>,
    pub version: Option<String>,
    pub detail: Option<String>,
    pub diagnostics: String,
}

impl ProviderProbe {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "status": self.status.as_str(),
            "statusLabel": self.status.label_zh(),
            "installed": self.installed,
            "available": self.available,
            "commandPath": self.command_path,
            "version": self.version,
            "detail": self.detail,
            "diagnostics": self.diagnostics,
        })
    }
}

/// Result of a Settings "测试连接" action.
#[derive(Debug, Clone)]
pub struct ProviderTestResult {
    pub ok: bool,
    pub message: String,
    pub diagnostics: String,
}

impl ProviderTestResult {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "ok": self.ok,
            "message": self.message,
            "diagnostics": self.diagnostics,
        })
    }
}

/// Extensible AI agent backend (Pi today; Claude / Codex / GPT later).
///
/// Call sites resolve an agent + model once, then invoke
/// [`AgentProvider::complete`] (or higher-level helpers). New agents need only
/// an adapter + registry entry — no changes to chat / draft / automation wiring.
pub trait AgentProvider: Send + Sync {
    fn id(&self) -> &'static str;

    /// Declarative descriptor for Settings / catalog.
    fn descriptor(&self) -> AgentDescriptor {
        super::descriptor::AgentCatalog::get(self.id()).unwrap_or_else(|| AgentDescriptor {
            id: self.id().into(),
            name: self.id().into(),
            icon: "terminal".into(),
            executable: self.id().into(),
            detect_args: vec!["--version".into()],
            docs_url: None,
            capabilities: super::descriptor::AgentCapabilities::chat_only(),
            config_fields: super::descriptor::AgentConfigField::standard_cli_fields(),
            placeholder: true,
            install_hint: None,
        })
    }

    fn meta(&self) -> AgentProviderMeta;

    /// Probe with explicit provider config (command override, enabled, …).
    fn probe(&self, cfg: &ProviderConfig) -> ProviderProbe {
        let meta = self.meta();
        let status = if meta.placeholder {
            DetectStatus::Placeholder
        } else if !meta.installed {
            DetectStatus::NotInstalled
        } else if !meta.enabled {
            DetectStatus::Disabled
        } else if meta.available {
            DetectStatus::Available
        } else {
            DetectStatus::Unknown
        };
        let _ = cfg;
        ProviderProbe {
            status,
            installed: meta.installed,
            available: meta.available,
            command_path: meta.command_path,
            version: meta.version,
            detail: meta.detail,
            diagnostics: format!("id={}", self.id()),
        }
    }

    /// Discover models dynamically. Prefer cfg.command when set.
    fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<AgentModel>, String>;

    /// Effort / reasoning strength options for a model (may be empty → UI hides).
    fn effort_options(&self, model: &str) -> Vec<String> {
        let _ = model;
        super::config::effort_options_for_model(self.id(), model)
    }

    /// Settings "测试连接".
    fn test_connection(&self, cfg: &ProviderConfig) -> ProviderTestResult {
        let probe = self.probe(cfg);
        if probe.available {
            ProviderTestResult {
                ok: true,
                message: "可用".into(),
                diagnostics: probe.diagnostics,
            }
        } else {
            ProviderTestResult {
                ok: false,
                message: probe.detail.unwrap_or_else(|| probe.status.label_zh().into()),
                diagnostics: probe.diagnostics,
            }
        }
    }

    /// Non-streaming text completion. Supports cancel via `cancel` when the
    /// implementation spawns a child process.
    fn complete(
        &self,
        nested_provider: &str,
        model: &str,
        system: &str,
        user: &str,
        cancel: Option<&Arc<AtomicBool>>,
    ) -> Result<String, String>;
}
