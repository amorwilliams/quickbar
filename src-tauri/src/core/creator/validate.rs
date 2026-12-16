//! Draft tool.yaml validation (shared by creator window / daemon).

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ValidateSummary {
    pub ok: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPreview {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub tool_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub actions: Vec<PreviewAction>,
    pub permissions: Vec<String>,
    pub dangerous_permissions: bool,
    pub files: Vec<DraftFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAction {
    pub id: String,
    pub label: String,
    pub confirm: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftFile {
    pub path: String,
    pub name: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
struct YamlTool {
    id: String,
    name: String,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(rename = "type")]
    tool_type: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    timeout: Option<u64>,
    #[serde(default)]
    permissions: Option<YamlPerms>,
    #[serde(default)]
    actions: Vec<YamlAction>,
}

#[derive(Debug, Deserialize, Default)]
struct YamlPerms {
    #[serde(default)]
    allow_all: bool,
    #[serde(default)]
    write: Vec<String>,
    #[serde(default)]
    run: Vec<String>,
    #[serde(default)]
    read: Vec<String>,
    #[serde(default)]
    net: Vec<String>,
    #[serde(default)]
    env: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct YamlAction {
    id: String,
    label: String,
    #[serde(default)]
    confirm: bool,
}

use serde::Deserialize;

fn validate_id(id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("id empty".into());
    }
    if id.len() > 64 {
        return Err("id too long".into());
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return Err("id empty".into());
    };
    if !first.is_ascii_alphabetic() {
        return Err("id must start with a letter".into());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("id has invalid characters".into());
    }
    Ok(())
}

fn find_yaml(dir: &Path) -> Option<PathBuf> {
    let nested = dir.join("tool.yaml");
    if nested.is_file() {
        return Some(nested);
    }
    let entries = fs::read_dir(dir).ok()?;
    for ent in entries.flatten() {
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
        if p.is_file() && (name.ends_with(".yaml") || name.ends_with(".yml")) {
            return Some(p);
        }
    }
    None
}

pub fn validate_draft_dir(dir: &Path) -> ValidateSummary {
    let mut out = ValidateSummary {
        ok: false,
        errors: vec![],
        warnings: vec![],
        files: list_files(dir),
        tool_id: None,
        tool_name: None,
    };
    let Some(yaml_path) = find_yaml(dir) else {
        out.errors
            .push("missing tool.yaml in draft directory".into());
        return out;
    };
    let raw = match fs::read_to_string(&yaml_path) {
        Ok(s) => s,
        Err(e) => {
            out.errors.push(format!("read {}: {e}", yaml_path.display()));
            return out;
        }
    };
    let tool: YamlTool = match serde_yaml::from_str(&raw) {
        Ok(t) => t,
        Err(e) => {
            out.errors.push(format!("parse tool.yaml: {e}"));
            return out;
        }
    };
    out.tool_id = Some(tool.id.clone());
    out.tool_name = Some(tool.name.clone());
    if let Err(e) = validate_id(&tool.id) {
        out.errors.push(format!("id: {e}"));
    }
    if tool.name.trim().is_empty() {
        out.errors.push("name must not be empty".into());
    }
    if tool.actions.is_empty() {
        out.errors.push("actions must not be empty".into());
    }
    let ty = tool.tool_type.to_ascii_lowercase();
    if ty == "script" || tool.runtime.is_some() {
        let rt = tool
            .runtime
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(rt.as_str(), "bash" | "node" | "deno") {
            out.errors
                .push("script requires runtime: bash|node|deno".into());
        }
        let entry = tool.entry.as_deref().unwrap_or("").trim();
        if entry.is_empty() {
            out.errors.push("script requires entry".into());
        } else if entry.contains("..") {
            out.errors.push("entry must not contain ..".into());
        } else {
            let ep = dir.join(entry);
            if !ep.is_file() {
                out.errors
                    .push(format!("entry not found: {}", ep.display()));
            } else if rt == "bash" {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if fs::metadata(&ep)
                        .map(|m| m.permissions().mode() & 0o111 == 0)
                        .unwrap_or(true)
                    {
                        out.warnings
                            .push(format!("bash entry not executable: {}", ep.display()));
                    }
                }
            }
        }
    }
    if let Some(t) = tool.timeout {
        if t == 0 {
            out.errors.push("timeout must be >= 1".into());
        }
    }
    if let Some(p) = &tool.permissions {
        if p.allow_all || !p.write.is_empty() || !p.run.is_empty() {
            out.warnings
                .push("dangerous Deno permissions declared (allow_all/write/run)".into());
        }
        let _ = (&p.read, &p.net, &p.env);
    }
    out.ok = out.errors.is_empty();
    out
}

pub fn preview_draft_dir(dir: &Path) -> Result<DraftPreview, String> {
    let yaml_path = find_yaml(dir).ok_or_else(|| "missing tool.yaml".to_string())?;
    let raw = fs::read_to_string(&yaml_path).map_err(|e| e.to_string())?;
    let tool: YamlTool = serde_yaml::from_str(&raw).map_err(|e| e.to_string())?;
    let mut permissions = Vec::new();
    let mut dangerous = false;
    if let Some(p) = &tool.permissions {
        if p.allow_all {
            permissions.push("allow_all".into());
            dangerous = true;
        }
        for (k, list) in [
            ("read", &p.read),
            ("write", &p.write),
            ("net", &p.net),
            ("env", &p.env),
            ("run", &p.run),
        ] {
            if !list.is_empty() {
                permissions.push(format!("{k}:{}", list.join(",")));
                if k == "write" || k == "run" {
                    dangerous = true;
                }
            }
        }
    }
    let files = collect_preview_files(dir);
    Ok(DraftPreview {
        id: tool.id,
        name: tool.name,
        group: tool.group,
        icon: tool.icon,
        tool_type: tool.tool_type,
        runtime: tool.runtime,
        actions: tool
            .actions
            .into_iter()
            .map(|a| PreviewAction {
                id: a.id,
                label: a.label,
                confirm: a.confirm,
            })
            .collect(),
        permissions,
        dangerous_permissions: dangerous,
        files,
    })
}

fn list_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk(root, &p, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

fn collect_preview_files(dir: &Path) -> Vec<DraftFile> {
    let mut names = list_files(dir);
    names.retain(|n| {
        let lower = n.to_ascii_lowercase();
        lower.ends_with(".yaml")
            || lower.ends_with(".yml")
            || lower.ends_with(".sh")
            || lower.ends_with(".js")
            || lower.ends_with(".mjs")
            || lower.ends_with(".ts")
            || lower.ends_with(".json")
    });
    names
        .into_iter()
        .filter_map(|rel| {
            let full = dir.join(&rel);
            let content = fs::read_to_string(&full).ok()?;
            // Cap preview size
            let content = if content.len() > 80_000 {
                format!("{}…\n/* truncated */", &content[..80_000])
            } else {
                content
            };
            Some(DraftFile {
                path: rel.clone(),
                name: Path::new(&rel)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or(rel),
                content,
            })
        })
        .collect()
}
