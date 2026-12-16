//! Lightweight tool.yaml model for offline validate / test / install (no daemon).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ToolLoadError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToolDoc {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(rename = "type")]
    pub tool_type: String,
    #[serde(default)]
    pub plugin: Option<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub permissions: Option<PermissionsDoc>,
    #[serde(default)]
    pub timeout: Option<u64>,
    #[serde(default)]
    pub actions: Vec<ActionDoc>,
    #[serde(default)]
    pub status: Option<serde_yaml::Value>,
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct PermissionsDoc {
    #[serde(default)]
    pub allow_all: bool,
    #[serde(default)]
    pub read: Vec<String>,
    #[serde(default)]
    pub write: Vec<String>,
    #[serde(default)]
    pub net: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub run: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ActionDoc {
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
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub timeout: Option<u64>,
}

impl ToolDoc {
    pub fn tool_dir(&self) -> Option<PathBuf> {
        self.source_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    }

    pub fn is_script(&self) -> bool {
        self.tool_type.eq_ignore_ascii_case("script") || self.runtime.is_some()
    }

    pub fn runtime_kind(&self) -> Option<&str> {
        self.runtime.as_deref().map(|r| r.trim())
    }
}

pub fn load_tool_file(path: &Path) -> Result<ToolDoc, ToolLoadError> {
    let path_s = path.display().to_string();
    let raw = fs::read_to_string(path).map_err(|e| ToolLoadError {
        path: path_s.clone(),
        message: format!("read failed: {e}"),
    })?;
    let mut tool: ToolDoc = serde_yaml::from_str(&raw).map_err(|e| ToolLoadError {
        path: path_s.clone(),
        message: format!("parse failed: {e}"),
    })?;
    if tool.id.trim().is_empty() {
        return Err(ToolLoadError {
            path: path_s,
            message: "empty id".into(),
        });
    }
    tool.source_path = Some(path.to_path_buf());
    Ok(tool)
}

/// Collect tool.yaml / *.yaml candidates under path (file or directory).
/// Directory: top-level yaml + one nested level (`subdir/tool.yaml`), skip `examples/` and `.quickbar-backup/`.
pub fn find_tool_yamls(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.is_dir() {
        return Err(format!("path not found: {}", path.display()));
    }
    let mut out = Vec::new();
    collect_dir(path, true, &mut out)?;
    out.sort();
    Ok(out)
}

fn collect_dir(dir: &Path, nested: bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for ent in entries {
        let ent = ent.map_err(|e| e.to_string())?;
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "examples" || name == ".quickbar-backup" {
            continue;
        }
        if p.is_file() {
            if is_tool_yaml(&name) {
                out.push(p);
            }
        } else if nested && p.is_dir() {
            let nested_yaml = p.join("tool.yaml");
            if nested_yaml.is_file() {
                out.push(nested_yaml);
            } else {
                // also accept any yaml in one-level subdir
                if let Ok(sub) = fs::read_dir(&p) {
                    for s in sub.flatten() {
                        let sp = s.path();
                        let sn = s.file_name().to_string_lossy().to_string();
                        if sp.is_file() && is_tool_yaml(&sn) {
                            out.push(sp);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn is_tool_yaml(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".example.yaml") || lower.ends_with(".example.yml") {
        return false;
    }
    lower.ends_with(".yaml") || lower.ends_with(".yml")
}

/// Validate id like scaffold: `[a-zA-Z][a-zA-Z0-9_-]*`, len 1..=64.
pub fn validate_id(id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("id must not be empty".into());
    }
    if id.len() > 64 {
        return Err("id must be at most 64 characters".into());
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("id must not contain path separators or `..`".into());
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return Err("id must not be empty".into());
    };
    if !first.is_ascii_alphabetic() {
        return Err("id must start with a letter (a-z / A-Z)".into());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("id may only contain letters, digits, `_`, and `-`".into());
    }
    Ok(())
}

pub fn which_bin(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    if name == "bash" {
        let p = PathBuf::from("/bin/bash");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[allow(dead_code)]
pub fn bin_version(bin: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(bin).args(args).output().ok()?;
    let text = if !out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stdout)
    } else {
        String::from_utf8_lossy(&out.stderr)
    };
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

#[cfg(unix)]
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub fn is_executable(path: &Path) -> bool {
    path.is_file()
}
