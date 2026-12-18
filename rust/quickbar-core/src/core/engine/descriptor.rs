//! Declarative engine descriptors for Settings UI, catalog, and detection.

use serde::{Deserialize, Serialize};

/// Capability flags for a model engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub chat: bool,
    pub embeddings: bool,
    pub vision: bool,
    pub model_switch: bool,
    pub pull: bool,
    pub logs: bool,
    pub start_stop: bool,
    pub directories: bool,
}

impl EngineCapabilities {
    pub const fn splash() -> Self {
        Self {
            chat: true,
            embeddings: false,
            vision: true,
            model_switch: true,
            pull: false,
            logs: true,
            start_stop: true,
            directories: true,
        }
    }

    pub const fn ollama() -> Self {
        Self {
            chat: true,
            embeddings: true,
            vision: true,
            model_switch: true,
            pull: true,
            logs: true,
            start_stop: true,
            directories: false,
        }
    }

    pub const fn placeholder() -> Self {
        Self {
            chat: true,
            embeddings: false,
            vision: false,
            model_switch: false,
            pull: false,
            logs: false,
            start_stop: false,
            directories: false,
        }
    }

    pub fn badge_labels(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.chat {
            out.push("聊天");
        }
        if self.embeddings {
            out.push("Embedding");
        }
        if self.vision {
            out.push("视觉");
        }
        if self.model_switch {
            out.push("切换");
        }
        if self.pull {
            out.push("下载");
        }
        if self.start_stop {
            out.push("启停");
        }
        out
    }
}

/// Descriptor-driven form field kinds for the Settings expand panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineConfigFieldKind {
    Command,
    Port,
    BaseUrl,
    ModelsRoot,
    DraftRoot,
    Args,
    Env,
    AutoStart,
    Docs,
    Logs,
    Models,
}

/// One settings form field declared by an [`EngineDescriptor`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfigField {
    pub kind: EngineConfigFieldKind,
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub required: bool,
}

impl EngineConfigField {
    pub fn command() -> Self {
        Self {
            kind: EngineConfigFieldKind::Command,
            key: "command".into(),
            label: "命令".into(),
            placeholder: Some("可执行文件路径或命令名".into()),
            required: false,
        }
    }

    pub fn port() -> Self {
        Self {
            kind: EngineConfigFieldKind::Port,
            key: "port".into(),
            label: "端口".into(),
            placeholder: Some("默认端口".into()),
            required: false,
        }
    }

    pub fn base_url() -> Self {
        Self {
            kind: EngineConfigFieldKind::BaseUrl,
            key: "baseUrl".into(),
            label: "Base URL".into(),
            placeholder: Some("http://127.0.0.1:11434".into()),
            required: false,
        }
    }

    pub fn models_root() -> Self {
        Self {
            kind: EngineConfigFieldKind::ModelsRoot,
            key: "modelsRoot".into(),
            label: "模型目录".into(),
            placeholder: Some("本地模型根目录".into()),
            required: false,
        }
    }

    pub fn draft_root() -> Self {
        Self {
            kind: EngineConfigFieldKind::DraftRoot,
            key: "draftRoot".into(),
            label: "Draft 目录".into(),
            placeholder: Some("Draft 权重目录".into()),
            required: false,
        }
    }

    pub fn args() -> Self {
        Self {
            kind: EngineConfigFieldKind::Args,
            key: "extraArgs".into(),
            label: "额外参数".into(),
            placeholder: Some("空格分隔".into()),
            required: false,
        }
    }

    pub fn env() -> Self {
        Self {
            kind: EngineConfigFieldKind::Env,
            key: "env".into(),
            label: "环境变量".into(),
            placeholder: Some("KEY=VALUE 或 $ENV_REF".into()),
            required: false,
        }
    }

    pub fn auto_start() -> Self {
        Self {
            kind: EngineConfigFieldKind::AutoStart,
            key: "autoStart".into(),
            label: "自动启动".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn docs() -> Self {
        Self {
            kind: EngineConfigFieldKind::Docs,
            key: "docsUrl".into(),
            label: "文档".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn logs() -> Self {
        Self {
            kind: EngineConfigFieldKind::Logs,
            key: "logs".into(),
            label: "日志".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn models() -> Self {
        Self {
            kind: EngineConfigFieldKind::Models,
            key: "models".into(),
            label: "模型".into(),
            placeholder: None,
            required: false,
        }
    }

    pub fn splash_fields() -> Vec<Self> {
        vec![
            Self::models_root(),
            Self::draft_root(),
            Self::command(),
            Self::port(),
            Self::args(),
            Self::env(),
            Self::auto_start(),
            Self::logs(),
            Self::models(),
            Self::docs(),
        ]
    }

    pub fn ollama_fields() -> Vec<Self> {
        vec![
            Self::command(),
            Self::port(),
            Self::base_url(),
            Self::args(),
            Self::env(),
            Self::auto_start(),
            Self::logs(),
            Self::models(),
            Self::docs(),
        ]
    }

    pub fn placeholder_fields() -> Vec<Self> {
        vec![Self::command(), Self::docs()]
    }
}

/// Declarative engine metadata (static catalog entry).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDescriptor {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub executable: String,
    pub default_port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    pub capabilities: EngineCapabilities,
    pub config_fields: Vec<EngineConfigField>,
    #[serde(default)]
    pub placeholder: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_hint: Option<String>,
}

impl EngineDescriptor {
    pub fn config_fields_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.config_fields).unwrap_or(serde_json::json!([]))
    }

    pub fn capabilities_json(&self) -> serde_json::Value {
        serde_json::json!({
            "chat": self.capabilities.chat,
            "embeddings": self.capabilities.embeddings,
            "vision": self.capabilities.vision,
            "modelSwitch": self.capabilities.model_switch,
            "pull": self.capabilities.pull,
            "logs": self.capabilities.logs,
            "startStop": self.capabilities.start_stop,
            "directories": self.capabilities.directories,
            "badges": self.capabilities.badge_labels(),
        })
    }
}

fn desc(
    id: &str,
    name: &str,
    icon: &str,
    executable: &str,
    default_port: u16,
    docs_url: Option<&str>,
    caps: EngineCapabilities,
    fields: Vec<EngineConfigField>,
    placeholder: bool,
    install_hint: Option<&str>,
) -> EngineDescriptor {
    EngineDescriptor {
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
        executable: executable.into(),
        default_port,
        docs_url: docs_url.map(str::to_string),
        capabilities: caps,
        config_fields: fields,
        placeholder,
        install_hint: install_hint.map(str::to_string),
    }
}

/// Built-in catalog: Splash + Ollama (real) + future engine placeholders.
pub struct EngineCatalog;

impl EngineCatalog {
    pub fn all() -> Vec<EngineDescriptor> {
        vec![
            desc(
                "splash",
                "Splash",
                "waveform",
                "splash",
                11435,
                Some("https://github.com/incoai/splash"),
                EngineCapabilities::splash(),
                EngineConfigField::splash_fields(),
                false,
                Some("brew install incoai/tap/splash"),
            ),
            desc(
                "ollama",
                "Ollama",
                "cylinder.split.1x2",
                "ollama",
                11434,
                Some("https://ollama.com"),
                EngineCapabilities::ollama(),
                EngineConfigField::ollama_fields(),
                false,
                Some("安装 Ollama App 或 CLI（ollama.com）"),
            ),
            desc(
                "llama_cpp",
                "llama.cpp",
                "terminal",
                "llama-server",
                8080,
                Some("https://github.com/ggerganov/llama.cpp"),
                EngineCapabilities::placeholder(),
                EngineConfigField::placeholder_fields(),
                true,
                Some("安装 llama-server 后可启用"),
            ),
            desc(
                "mlx",
                "MLX",
                "cpu",
                "mlx_lm.server",
                8080,
                Some("https://github.com/ml-explore/mlx-examples"),
                EngineCapabilities::placeholder(),
                EngineConfigField::placeholder_fields(),
                true,
                Some("安装 mlx-lm 后可启用"),
            ),
            desc(
                "lmstudio",
                "LM Studio",
                "laptopcomputer",
                "lms",
                1234,
                Some("https://lmstudio.ai"),
                EngineCapabilities::placeholder(),
                EngineConfigField::placeholder_fields(),
                true,
                Some("安装 LM Studio 后可启用"),
            ),
            desc(
                "vllm",
                "vLLM",
                "server.rack",
                "vllm",
                8000,
                Some("https://docs.vllm.ai"),
                EngineCapabilities::placeholder(),
                EngineConfigField::placeholder_fields(),
                true,
                Some("安装 vLLM 后可启用"),
            ),
            desc(
                "custom",
                "自定义引擎…",
                "plus.app",
                "",
                0,
                None,
                EngineCapabilities::placeholder(),
                EngineConfigField::placeholder_fields(),
                true,
                Some("添加自定义本地模型服务"),
            ),
        ]
    }

    pub fn get(id: &str) -> Option<EngineDescriptor> {
        let needle = id.trim().to_ascii_lowercase();
        Self::all().into_iter().find(|d| d.id == needle)
    }

    pub fn installed_or_wired() -> Vec<EngineDescriptor> {
        Self::all().into_iter().filter(|d| !d.placeholder).collect()
    }

    pub fn addable() -> Vec<EngineDescriptor> {
        Self::all().into_iter().filter(|d| d.placeholder).collect()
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
                    "defaultPort": d.default_port,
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
    fn catalog_includes_splash_ollama_and_placeholders() {
        let all = EngineCatalog::all();
        assert!(all.iter().any(|d| d.id == "splash" && !d.placeholder));
        assert!(all.iter().any(|d| d.id == "ollama" && !d.placeholder));
        assert!(all.iter().any(|d| d.id == "llama_cpp" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "mlx" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "lmstudio" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "vllm" && d.placeholder));
        assert!(all.iter().any(|d| d.id == "custom" && d.placeholder));
    }

    #[test]
    fn capabilities_badges() {
        let caps = EngineCapabilities::ollama();
        assert!(caps.badge_labels().contains(&"Embedding"));
        assert!(caps.badge_labels().contains(&"下载"));
    }

    #[test]
    fn descriptor_json_roundtrip() {
        let splash = EngineCatalog::get("splash").unwrap();
        let v = serde_json::to_value(&splash).unwrap();
        let back: EngineDescriptor = serde_json::from_value(v).unwrap();
        assert_eq!(back.id, "splash");
        assert_eq!(back.default_port, 11435);
        assert!(!back.config_fields.is_empty());
    }
}
