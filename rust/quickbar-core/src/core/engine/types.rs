//! Shared types for the Model Engine Provider architecture.

use serde::{Deserialize, Serialize};

/// Runtime / detect state shown in Settings engine rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineRunState {
    Running,
    Stopped,
    Starting,
    Error,
    Unknown,
}

impl EngineRunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Error => "error",
            Self::Unknown => "unknown",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Running => "运行中",
            Self::Stopped => "已停止",
            Self::Starting => "启动中",
            Self::Error => "错误",
            Self::Unknown => "未知",
        }
    }
}

/// Detection / availability status (mirrors agent DetectStatus naming).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineDetectStatus {
    Available,
    NotInstalled,
    Disabled,
    Placeholder,
    Unknown,
}

impl EngineDetectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::NotInstalled => "not_installed",
            Self::Disabled => "disabled",
            Self::Placeholder => "placeholder",
            Self::Unknown => "unknown",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Available => "可用",
            Self::NotInstalled => "未安装",
            Self::Disabled => "已禁用",
            Self::Placeholder => "可添加",
            Self::Unknown => "未知",
        }
    }
}

/// Probe / status snapshot for an engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub available: bool,
    pub enabled: bool,
    pub auto_start: bool,
    pub run_state: EngineRunState,
    pub detect_status: EngineDetectStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub placeholder: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logs_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_fields: Option<serde_json::Value>,
    #[serde(default)]
    pub diagnostics: String,
}

impl EngineStatus {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::json!({}))
    }
}

/// Kind of model exposed by an engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineModelKind {
    Chat,
    Embedding,
    Vision,
    Other,
}

impl EngineModelKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Embedding => "embedding",
            Self::Vision => "vision",
            Self::Other => "other",
        }
    }
}

/// A model listed by an engine (`list_models`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineModel {
    pub id: String,
    pub label: String,
    pub engine_id: String,
    pub kind: EngineModelKind,
    pub available: bool,
    /// Whether model files are present locally. Defaults to `true` for older
    /// payloads that only set `available`.
    #[serde(default = "default_true")]
    pub installed: bool,
    /// Whether this engine can pull/download the model (Ollama yes, Splash no).
    #[serde(default)]
    pub downloadable: bool,
    #[serde(default)]
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_hint: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Result of a Settings engine action (start/stop/restart/switch/pull).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineActionResult {
    pub ok: bool,
    pub action: String,
    pub engine_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl EngineActionResult {
    pub fn ok(engine_id: &str, action: &str, message: impl Into<String>) -> Self {
        Self {
            ok: true,
            action: action.into(),
            engine_id: engine_id.into(),
            message: Some(message.into()),
            detail: None,
        }
    }

    pub fn err(engine_id: &str, action: &str, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            action: action.into(),
            engine_id: engine_id.into(),
            message: Some(message.into()),
            detail: None,
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_state_labels() {
        assert_eq!(EngineRunState::Running.as_str(), "running");
        assert_eq!(EngineRunState::Stopped.label_zh(), "已停止");
    }

    #[test]
    fn detect_status_labels() {
        assert_eq!(EngineDetectStatus::Available.label_zh(), "可用");
        assert_eq!(EngineDetectStatus::NotInstalled.as_str(), "not_installed");
    }

    #[test]
    fn engine_model_serde_defaults_keep_old_payloads() {
        let json = r#"{"id":"m","label":"M","engineId":"ollama","kind":"chat","available":true}"#;
        let m: EngineModel = serde_json::from_str(json).expect("decode");
        assert!(m.installed);
        assert!(!m.downloadable);
        assert!(!m.active);
    }
}
