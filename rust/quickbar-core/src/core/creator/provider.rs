//! Tool-generation provider abstraction (frontend-agnostic).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Unified stream / status events for any provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CreatorEvent {
    Status {
        message: String,
    },
    Log {
        stream: String,
        line: String,
    },
    ToolCall {
        name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    FileWritten {
        path: String,
    },
    Validation {
        ok: bool,
        #[serde(default)]
        errors: Vec<String>,
        #[serde(default)]
        warnings: Vec<String>,
    },
    Done {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        summary: String,
    },
    Error {
        message: String,
    },
}

impl CreatorEvent {
    pub fn status(message: impl Into<String>) -> Self {
        Self::Status {
            message: message.into(),
        }
    }
    pub fn log(stream: impl Into<String>, line: impl Into<String>) -> Self {
        Self::Log {
            stream: stream.into(),
            line: line.into(),
        }
    }
    pub fn error(message: impl Into<String>) -> Self {
        Self::Error {
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub streaming: bool,
    pub file_tools: bool,
    pub cancelable: bool,
    pub models: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub display_name: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub hints: Vec<ProviderHint>,
    pub capabilities: ProviderCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHint {
    pub code: String,
    pub message: String,
    /// Optional UI action: install_pi | configure_pi | start_splash | open_settings
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GenerateRequest {
    pub draft_id: String,
    pub draft_dir: PathBuf,
    pub prompt: String,
    /// Optional retry context (previous validate errors).
    pub retry_errors: Option<String>,
    pub runtime_pref: Option<String>,
    pub tool_id_hint: Option<String>,
    pub name_hint: Option<String>,
    /// Rendered related existing tools for prompt injection.
    pub related_tools_summary: String,
    /// pi `--provider` (defaults to `splash` when unset).
    pub model_provider: Option<String>,
    /// Model id within the provider (e.g. `deepseek-flash` or `local/qwen4-35b-a3b`).
    pub model: Option<String>,
    pub timeout_secs: u64,
    pub cancel: Arc<AtomicBool>,
}

pub type EventSink = Arc<dyn Fn(CreatorEvent) + Send + Sync>;

/// Handle for an in-flight generation job.
#[derive(Clone)]
pub struct JobHandle {
    pub cancel: Arc<AtomicBool>,
}

impl JobHandle {
    pub fn new(cancel: Arc<AtomicBool>) -> Self {
        Self { cancel }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// Context passed when probing provider readiness (Splash / pi / paths).
#[derive(Debug, Clone, Default)]
pub struct ProviderContext {
    pub splash_running: bool,
    pub splash_weights_released: bool,
    pub splash_model: Option<String>,
    pub splash_model_label: Option<String>,
    pub skill_path: Option<PathBuf>,
    /// From prefs `ai_suggestions` — shared with Spotlight suggest.
    /// `Off` still uses local default for creation (off only disables suggest).
    pub ai_target: crate::core::suggest::SuggestionTarget,
    /// Unified default local model label (`local/…` or `ollama/…`), when available.
    pub default_model_label: Option<String>,
    /// Provider hint for the unified default (`splash` / `ollama`).
    pub default_model_provider: Option<String>,
}

/// Frontend-agnostic generation backend.
pub trait ToolGenerationProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn capabilities(&self) -> ProviderCapabilities;
    fn status(&self, ctx: &ProviderContext) -> ProviderStatus;
    /// Start generation; returns immediately with a cancel handle. Events go to `sink`.
    fn start_generate(&self, req: GenerateRequest, sink: EventSink) -> Result<JobHandle, String>;
}
