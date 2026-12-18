//! Shared types for the Agent Provider architecture.
//!
//! Storage labels use `pi:<nested_provider>/<model>` (model may contain `/`,
//! e.g. Splash `local/qwen4-35b-a3b`). Future agents would use their own prefix
//! (`claude:…`, `codex:…`) without changing call sites.

use serde::{Deserialize, Serialize};

/// True for legacy / unknown-default ids that must never be sent as request models.
pub fn is_placeholder_model(model: &str) -> bool {
    matches!(
        model.trim().to_ascii_lowercase().as_str(),
        "" | "local"
            | "local/default"
            | "default"
            | "llama3.2"
            | "llama3.2:latest"
            | "splash/local/default"
    )
}

/// How a model was chosen by [`crate::core::agent::resolve_agent_model`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    /// Explicit override (chat session / automation `agent.model`).
    Override,
    /// Per-module prefs override (`agent_chat` / `agent_suggest` / …).
    Module,
    /// Validated prefs `default_llm_model`.
    Prefs,
    /// First available model from an enabled agent provider catalog.
    Discovered,
    /// Provider-reported default (reserved for future agents).
    ProviderDefault,
}

/// Local vs cloud (inferred from nested provider id for Pi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelLocality {
    Local,
    Cloud,
}

impl ModelLocality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Cloud => "cloud",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Local => "本地",
            Self::Cloud => "云端",
        }
    }

    pub fn infer_from_nested_provider(nested: &str) -> Self {
        match nested {
            "splash" | "ollama" => Self::Local,
            _ => Self::Cloud,
        }
    }
}

/// Metadata for an installable / configurable agent backend (Pi, Claude, …).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProviderMeta {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub available: bool,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// True when this adapter is a stub / not yet implemented.
    #[serde(default)]
    pub placeholder: bool,
    /// Detect status id (`available` / `not_installed` / …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_fields: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badges: Option<Vec<String>>,
}

/// A model exposed by an agent provider (`list_models`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    /// Storage id, e.g. `pi:bailian/qwen3.8-max`.
    pub id: String,
    pub label: String,
    /// Agent provider id (`pi`).
    pub agent_id: String,
    /// Nested provider inside the agent (bailian / splash / ollama / …).
    pub nested_provider: String,
    /// Model id as understood by the agent CLI (`qwen3.8-max`, `local/qwen4-…`).
    pub model: String,
    pub locality: ModelLocality,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

/// Concrete agent + model selected for an AI feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAgentModel {
    pub agent_id: String,
    pub nested_provider: String,
    pub model: String,
    /// Canonical storage / display label (`pi:provider/model`).
    pub label: String,
    pub source: ModelSource,
    pub locality: ModelLocality,
}

impl ResolvedAgentModel {
    pub fn pi(provider: impl Into<String>, model: impl Into<String>, source: ModelSource) -> Self {
        let nested_provider = provider.into();
        let model = model.into();
        let locality = ModelLocality::infer_from_nested_provider(&nested_provider);
        let label = format!("pi:{nested_provider}/{model}");
        Self {
            agent_id: "pi".into(),
            nested_provider,
            model,
            label,
            source,
            locality,
        }
    }

    /// `provider/model` argv fragment for Pi CLI `--model`.
    pub fn pi_cli_model(&self) -> String {
        format!("{}/{}", self.nested_provider, self.model)
    }
}

/// Parse `pi:provider/model` or compatibility `pi/provider/model`.
/// Model id may itself contain `/` (e.g. splash `local/qwen…`).
pub fn parse_pi_model_ref(raw: &str) -> Option<(String, String)> {
    let s = raw.trim();
    let rest = if let Some(r) = s.strip_prefix("pi:") {
        r.trim()
    } else if let Some(r) = s.strip_prefix("pi/") {
        r.trim()
    } else {
        return None;
    };
    let (provider, model) = rest.split_once('/')?;
    let provider = provider.trim();
    let model = model.trim();
    if provider.is_empty() || model.is_empty() || provider.contains('/') {
        return None;
    }
    Some((provider.to_string(), model.to_string()))
}

/// Format canonical storage label for a Pi nested model.
pub fn pi_storage_label(provider: &str, model: &str) -> String {
    format!("pi:{provider}/{model}")
}

pub fn title_case_provider(id: &str) -> String {
    match id {
        "deepseek" => "DeepSeek".into(),
        "openai" => "OpenAI".into(),
        "bailian" => "Bailian".into(),
        "ollama" => "Ollama".into(),
        "splash" => "Splash".into(),
        "anthropic" => "Anthropic".into(),
        "codex" => "Codex".into(),
        _ => {
            let mut chars = id.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => id.to_string(),
            }
        }
    }
}
