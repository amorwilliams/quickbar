//! Unified tool plugin runtime.
//!
//! Panel / daemon / CLI dispatch actions, status, and optional capabilities
//! (models, logs, view enrichment) through [`ToolPlugin`] instead of
//! scattered type-specific branches in core.

use crate::core::actions::{ActionError, ActionResult};
use crate::core::registry::Tool;
use crate::core::status::ToolRuntimeStatus;
use serde::Serialize;
use std::sync::OnceLock;

/// Optional parameters for action execution (model switch, future key/values).
#[derive(Debug, Clone, Default)]
pub struct ActionParams<'a> {
    pub model: Option<&'a str>,
}

/// Panel action row (YAML + plugin-injected).
#[derive(Debug, Clone, Serialize)]
pub struct ActionView {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// YAML `confirm: true`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm: bool,
    /// Effective: YAML confirm or unacked dangerous permissions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_confirm: bool,
}

/// Shared model row for tools that expose a model catalog (e.g. Splash).
#[derive(Debug, Clone, Serialize)]
pub struct ModelListing {
    pub id: String,
    pub model: String,
    pub label: String,
    pub model_dir: String,
    pub available: bool,
    pub has_mmproj: bool,
    pub has_draft: bool,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_model: Option<String>,
}

/// Optional view fields filled by the owning plugin.
#[derive(Debug, Clone, Default)]
pub struct ViewEnrichment {
    pub models: Vec<ModelListing>,
    pub models_hint: Option<String>,
    pub extra_actions: Vec<ActionView>,
    pub log_path: Option<String>,
}

/// Backend that owns run / probe / optional catalog for a class of tools.
pub trait ToolPlugin: Send + Sync {
    /// Stable plugin id (`splash`, `script`, `declarative`, …).
    fn id(&self) -> &'static str;

    /// Whether this plugin handles the tool.
    fn matches(&self, tool: &Tool) -> bool;

    /// Execute an action (may accept dynamic ids not listed in YAML).
    fn run_action(
        &self,
        tool: &Tool,
        action_id: &str,
        params: &ActionParams<'_>,
    ) -> Result<ActionResult, ActionError>;

    /// Live status. `None` → fall through to generic YAML `status:` probing.
    fn probe_status(&self, tool: &Tool) -> Option<ToolRuntimeStatus> {
        let _ = tool;
        None
    }

    /// True when this tool should participate in “has status” sorting even
    /// without a YAML `status:` block.
    fn provides_status(&self, tool: &Tool) -> bool {
        let _ = tool;
        false
    }

    fn supports_models(&self, tool: &Tool) -> bool {
        let _ = tool;
        false
    }

    fn list_models(&self, tool: &Tool) -> Result<Vec<ModelListing>, String> {
        let _ = tool;
        Ok(Vec::new())
    }

    /// Hint when models are empty / binary missing / path bad.
    fn models_hint(&self, tool: &Tool, models: &[ModelListing]) -> Option<String> {
        let _ = (tool, models);
        None
    }

    /// Extra actions injected into the panel (e.g. dynamic start).
    fn extra_actions(&self, tool: &Tool) -> Vec<ActionView> {
        let _ = tool;
        Vec::new()
    }

    fn log_path(&self, tool: &Tool, status: &ToolRuntimeStatus) -> Option<String> {
        let _ = (tool, status);
        None
    }

    fn enrich_view(&self, tool: &Tool, status: &ToolRuntimeStatus) -> ViewEnrichment {
        let mut out = ViewEnrichment::default();
        if self.supports_models(tool) {
            match self.list_models(tool) {
                Ok(m) => {
                    out.models_hint = self.models_hint(tool, &m);
                    out.models = m;
                }
                Err(e) => {
                    out.models_hint = Some(e);
                }
            }
        }
        out.extra_actions = self.extra_actions(tool);
        out.log_path = self.log_path(tool, status);
        out
    }
}

/// Ordered plugin table (first match wins).
pub struct PluginRuntime {
    plugins: Vec<&'static dyn ToolPlugin>,
}

impl PluginRuntime {
    pub fn new(plugins: Vec<&'static dyn ToolPlugin>) -> Self {
        Self { plugins }
    }

    pub fn plugin_for(&self, tool: &Tool) -> Option<&'static dyn ToolPlugin> {
        self.plugins.iter().copied().find(|p| p.matches(tool))
    }

    pub fn run_action(
        &self,
        tool: &Tool,
        action_id: &str,
        params: &ActionParams<'_>,
    ) -> Result<ActionResult, ActionError> {
        let plugin = self
            .plugin_for(tool)
            .ok_or_else(|| ActionError::UnsupportedType(format!("{:?}", tool.tool_type)))?;
        plugin.run_action(tool, action_id, params)
    }

    pub fn probe_status(&self, tool: &Tool) -> Option<ToolRuntimeStatus> {
        self.plugin_for(tool).and_then(|p| p.probe_status(tool))
    }

    pub fn provides_status(&self, tool: &Tool) -> bool {
        self.plugin_for(tool)
            .map(|p| p.provides_status(tool))
            .unwrap_or(false)
    }

    pub fn list_models(&self, tool: &Tool) -> Result<Vec<ModelListing>, String> {
        match self.plugin_for(tool) {
            Some(p) if p.supports_models(tool) => p.list_models(tool),
            Some(_) => Err(format!("tool `{}` does not expose models", tool.id)),
            None => Err(format!("no plugin for tool `{}`", tool.id)),
        }
    }

    pub fn enrich_view(&self, tool: &Tool, status: &ToolRuntimeStatus) -> ViewEnrichment {
        self.plugin_for(tool)
            .map(|p| p.enrich_view(tool, status))
            .unwrap_or_default()
    }
}

static RUNTIME: OnceLock<PluginRuntime> = OnceLock::new();

/// Global plugin table (initialized once from `plugins::install_default_runtime`).
pub fn runtime() -> &'static PluginRuntime {
    RUNTIME.get_or_init(crate::plugins::build_default_runtime)
}

pub fn install_runtime(rt: PluginRuntime) {
    let _ = RUNTIME.set(rt);
}

/// Whether the tool has live status (plugin-owned or YAML `status:`).
pub fn tool_has_live_status(tool: &Tool) -> bool {
    tool.status.is_some() || runtime().provides_status(tool)
}
