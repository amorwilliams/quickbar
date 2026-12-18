//! Declarative agent descriptors for Settings UI, catalog, and detection.
//!
//! New agents are added by registering a descriptor (+ optional adapter).
//! The Settings page is driven by [`AgentConfigField`] rather than per-provider UI.

use serde::{Deserialize, Serialize};

/// Capability flags used to filter providers per App AI module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentCapabilities {
    pub chat: bool,
    pub stream: bool,
    pub automation: bool,
    pub suggestions: bool,
    pub creator: bool,
    pub vision: bool,
}

impl AgentCapabilities {
    pub const fn full_cli() -> Self {
        Self {
            chat: true,
            stream: true,
            automation: true,
            suggestions: true,
            creator: true,
            vision: false,
        }
    }

    pub const fn chat_only() -> Self {
        Self {
            chat: true,
            stream: true,
            automation: false,
            suggestions: false,
            creator: false,
            vision: false,
        }
    }

    /// Whether this agent can serve the given module id (`suggest`/`chat`/…).
    pub fn supports_module(self, module: &str) -> bool {
        match module.trim().to_ascii_lowercase().as_str() {
            "suggest" | "suggestions" | "ai_suggestions" => self.suggestions,
            "chat" => self.chat,
            "automation" => self.automation,
            "creator" | "create" => self.creator,
            _ => false,
        }
    }

    pub fn badge_labels(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.chat {
            out.push("聊天");
        }
        if self.automation {
            out.push("自动化");
        }
        if self.suggestions {
            out.push("建议");
        }
        if self.creator {
            out.push("创建");
        }
        if self.vision {
            out.push("视觉");
        }
        out
    }
}

/// Detection / availability status shown in Settings rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetectStatus {
    Available,
    NotInstalled,
    NeedsLogin,
    VersionLow,
    Disabled,
    Placeholder,
    Unknown,
}

impl DetectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::NotInstalled => "not_installed",
            Self::NeedsLogin => "needs_login",
            Self::VersionLow => "version_low",
            Self::Disabled => "disabled",
            Self::Placeholder => "placeholder",
            Self::Unknown => "unknown",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Available => "可用",
            Self::NotInstalled => "未安装",
            Self::NeedsLogin => "需登录",
            Self::VersionLow => "版本过低",
            Self::Disabled => "已禁用",
            Self::Placeholder => "可添加",
            Self::Unknown => "未知",
        }
    }
}

/// Descriptor-driven form field kinds for the Settings expand panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentConfigFieldKind {
    Command,
    Model,
    Effort,
    Args,
    Env,
    Permissions,
    Timeout,
    Docs,
    TestConnection,
}

/// One settings form field declared by an [`AgentDescriptor`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfigField {
    pub kind: AgentConfigFieldKind,
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub required: bool,
}

impl AgentConfigField {
    pub fn command() -> Self {
        Self {
            kind: AgentConfigFieldKind::Command,
            key: "command".into(),
            label: "命令".into(),
            placeholder: Some("可执行文件路径或命令名".into()),
            required: true,
        }
    }

    pub fn model() -> Self {
        Self {
            kind: AgentConfigFieldKind::Model,
            key: "defaultModel".into(),
            label: "模型".into(),
            placeholder: Some("智能体默认".into()),
            required: false,
        }
    }

    pub fn effort() -> Self {
        Self {
            kind: AgentConfigFieldKind::Effort,
            key: "defaultEffort".into(),
            label: "推理强度".into(),
            placeholder: Some("默认".into()),
            required: false,
        }
    }

    pub fn args() -> Self {
        Self {
            kind: AgentConfigFieldKind::Args,
            key: "extraArgs".into(),
            label: "额外参数".into(),
            placeholder: Some("空格分隔，不拼接到 shell".into()),
            required: false,
        }
    }

    pub fn env() -> Self {
        Self {
            kind: AgentConfigFieldKind::Env,
            key: "env".into(),
            label: "环境变量".into(),
            placeholder: Some("KEY=VALUE 或 $ENV_REF".into()),
            required: false,
        }
    }

    pub fn permissions() -> Self {
        Self {
            kind: AgentConfigFieldKind::Permissions,
            key: "permissions".into(),
            label: "权限".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn timeout() -> Self {
        Self {
            kind: AgentConfigFieldKind::Timeout,
            key: "timeoutSecs".into(),
            label: "超时（秒）".into(),
            placeholder: Some("120".into()),
            required: false,
        }
    }

    pub fn docs() -> Self {
        Self {
            kind: AgentConfigFieldKind::Docs,
            key: "docsUrl".into(),
            label: "文档".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn test_connection() -> Self {
        Self {
            kind: AgentConfigFieldKind::TestConnection,
            key: "testConnection".into(),
            label: "测试连接".into(),
            placeholder: None,
            required: false,
        }
    }

    /// Standard expand-form fields for CLI agents.
    pub fn standard_cli_fields() -> Vec<Self> {
        vec![
            Self::command(),
            Self::model(),
            Self::effort(),
            Self::args(),
            Self::env(),
            Self::permissions(),
            Self::timeout(),
            Self::docs(),
            Self::test_connection(),
        ]
    }
}

/// Declarative agent metadata (static catalog entry).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentDescriptor {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub executable: String,
    pub detect_args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    pub capabilities: AgentCapabilities,
    pub config_fields: Vec<AgentConfigField>,
    /// True when the adapter is not yet implemented (catalog placeholder).
    #[serde(default)]
    pub placeholder: bool,
    /// Hint shown when not installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_hint: Option<String>,
}

impl AgentDescriptor {
    pub fn config_fields_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.config_fields).unwrap_or(serde_json::json!([]))
    }

    pub fn capabilities_json(&self) -> serde_json::Value {
        serde_json::json!({
            "chat": self.capabilities.chat,
            "stream": self.capabilities.stream,
            "automation": self.capabilities.automation,
            "suggestions": self.capabilities.suggestions,
            "creator": self.capabilities.creator,
            "vision": self.capabilities.vision,
            "badges": self.capabilities.badge_labels(),
        })
    }
}

fn desc(
    id: &str,
    name: &str,
    icon: &str,
    executable: &str,
    detect_args: &[&str],
    docs_url: Option<&str>,
    caps: AgentCapabilities,
    placeholder: bool,
    install_hint: Option<&str>,
) -> AgentDescriptor {
    AgentDescriptor {
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
        executable: executable.into(),
        detect_args: detect_args.iter().map(|s| (*s).to_string()).collect(),
        docs_url: docs_url.map(str::to_string),
        capabilities: caps,
        config_fields: AgentConfigField::standard_cli_fields(),
        placeholder,
        install_hint: install_hint.map(str::to_string),
    }
}

/// Built-in catalog: Pi (real) + Claude Code / Codex / Gemini / custom placeholders.
pub struct AgentCatalog;

impl AgentCatalog {
    pub fn all() -> Vec<AgentDescriptor> {
        vec![
            desc(
                "pi",
                "Pi",
                "cpu",
                "pi",
                &["--version"],
                Some("https://github.com/mariozechner/pi-coding-agent"),
                AgentCapabilities::full_cli(),
                false,
                Some("npm i -g @mariozechner/pi-coding-agent"),
            ),
            desc(
                "claude",
                "Claude Code",
                "brain.head.profile",
                "claude",
                &["--version"],
                Some("https://docs.anthropic.com/en/docs/claude-code"),
                AgentCapabilities::full_cli(),
                true,
                Some("安装 Claude Code CLI 后可启用"),
            ),
            desc(
                "codex",
                "Codex",
                "terminal",
                "codex",
                &["--version"],
                Some("https://github.com/openai/codex"),
                AgentCapabilities::full_cli(),
                true,
                Some("安装 Codex CLI 后可启用"),
            ),
            desc(
                "gemini",
                "Gemini CLI",
                "sparkles",
                "gemini",
                &["--version"],
                Some("https://github.com/google-gemini/gemini-cli"),
                AgentCapabilities::chat_only(),
                true,
                Some("安装 Gemini CLI 后可启用"),
            ),
            desc(
                "custom",
                "自定义智能体…",
                "plus.app",
                "",
                &[],
                None,
                AgentCapabilities::chat_only(),
                true,
                Some("添加自定义 CLI 命令"),
            ),
        ]
    }

    pub fn get(id: &str) -> Option<AgentDescriptor> {
        let needle = id.trim().to_ascii_lowercase();
        Self::all().into_iter().find(|d| d.id == needle)
    }

    pub fn installed_or_wired() -> Vec<AgentDescriptor> {
        Self::all().into_iter().filter(|d| !d.placeholder).collect()
    }

    pub fn addable() -> Vec<AgentDescriptor> {
        Self::all().into_iter().filter(|d| d.placeholder).collect()
    }

    /// Providers that support a given module capability.
    pub fn for_module(module: &str) -> Vec<AgentDescriptor> {
        Self::all()
            .into_iter()
            .filter(|d| !d.placeholder && d.capabilities.supports_module(module))
            .collect()
    }

    pub fn catalog_json() -> serde_json::Value {
        let entries: Vec<_> = Self::all()
            .into_iter()
            .map(|d| {
                serde_json::json!({
                    "id": d.id,
                    "name": d.name,
                    "icon": d.icon,
                    "executable": d.executable,
                    "detectArgs": d.detect_args,
                    "docsUrl": d.docs_url,
                    "capabilities": d.capabilities_json(),
                    "configFields": d.config_fields,
                    "placeholder": d.placeholder,
                    "installHint": d.install_hint,
                })
            })
            .collect();
        serde_json::json!({ "catalog": entries })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_includes_pi_and_placeholders() {
        let all = AgentCatalog::all();
        assert!(all.iter().any(|d| d.id == "pi" && !d.placeholder));
        assert!(all.iter().any(|d| d.id == "claude" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "codex" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "gemini" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "custom" && d.placeholder));
    }

    #[test]
    fn capabilities_filter_modules() {
        let caps = AgentCapabilities::chat_only();
        assert!(caps.supports_module("chat"));
        assert!(!caps.supports_module("suggest"));
        assert!(!caps.supports_module("automation"));
        let full = AgentCapabilities::full_cli();
        assert!(full.supports_module("creator"));
        assert!(full.badge_labels().contains(&"聊天"));
    }

    #[test]
    fn descriptor_json_roundtrip_fields() {
        let pi = AgentCatalog::get("pi").unwrap();
        assert!(!pi.config_fields.is_empty());
        let v = serde_json::to_value(&pi).unwrap();
        let back: AgentDescriptor = serde_json::from_value(v).unwrap();
        assert_eq!(back.id, "pi");
        assert_eq!(back.executable, "pi");
    }

    #[test]
    fn detect_status_labels() {
        assert_eq!(DetectStatus::Available.label_zh(), "可用");
        assert_eq!(DetectStatus::NotInstalled.as_str(), "not_installed");
    }
}
