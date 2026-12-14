use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolType {
    Command,
    App,
    Url,
    Builtin,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolAction {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub app: Option<String>,
    /// Optional fixed model key (legacy); splash prefers runtime discovery.
    #[serde(default)]
    pub model: Option<String>,
}

/// Discovered or declared Splash model profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplashModel {
    /// Short stable id / slug (e.g. `qwen4-35b-a3b`).
    pub id: String,
    pub label: String,
    /// API model id passed to `splash serve --model` (e.g. `local/qwen4-35b-a3b`).
    pub model: String,
    pub model_dir: String,
    #[serde(default)]
    pub mmproj: Option<String>,
    #[serde(default)]
    pub draft_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub check: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(rename = "type")]
    pub tool_type: ToolType,
    /// Builtin plugin id, e.g. `splash`.
    #[serde(default)]
    pub plugin: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub binary: Option<String>,
    /// Directory of local Splash model folders (scanned at runtime).
    #[serde(default)]
    pub models_root: Option<String>,
    /// Hugging Face hub cache root for DFlash2 drafts.
    #[serde(default)]
    pub draft_root: Option<String>,
    /// Optional static models (usually empty; discovery fills runtime list).
    #[serde(default)]
    pub models: Vec<SplashModel>,
    /// Extra `--served-model-name` aliases keyed by model slug / id / `local/...`.
    /// Example: `qwen4-35b-a3b: local/qwen4` so old clients keep working.
    #[serde(default)]
    pub served_aliases: HashMap<String, String>,
    #[serde(default)]
    pub actions: Vec<ToolAction>,
    #[serde(default)]
    pub status: Option<StatusSpec>,
    /// Source YAML path (filled after load).
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct ToolRegistry {
    pub tools: Vec<Tool>,
    pub tools_dir: PathBuf,
}

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("tools directory not found: {0}")]
    MissingDir(PathBuf),
    #[error("failed to read {0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("failed to parse {0}: {1}")]
    Parse(PathBuf, String),
}

pub fn load_tools(tools_dir: &Path) -> Result<ToolRegistry, RegistryError> {
    if !tools_dir.is_dir() {
        return Err(RegistryError::MissingDir(tools_dir.to_path_buf()));
    }

    let mut tools = Vec::new();
    let entries = fs::read_dir(tools_dir)
        .map_err(|e| RegistryError::Io(tools_dir.to_path_buf(), e))?;

    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
                .unwrap_or(false)
        })
        .collect();
    paths.sort();

    for path in paths {
        let raw = fs::read_to_string(&path).map_err(|e| RegistryError::Io(path.clone(), e))?;
        let mut tool: Tool = serde_yaml::from_str(&raw)
            .map_err(|e| RegistryError::Parse(path.clone(), e.to_string()))?;
        tool.source_path = Some(path);
        tools.push(tool);
    }

    Ok(ToolRegistry {
        tools,
        tools_dir: tools_dir.to_path_buf(),
    })
}

impl ToolRegistry {
    pub fn get(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == id)
    }
}
