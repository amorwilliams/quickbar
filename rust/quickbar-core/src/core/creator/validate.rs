//! Draft tool.yaml validation (shared by creator window / daemon).
//! Validation rules live in `core::tooldev`; this module maps reports for the UI
//! and builds draft previews.

use crate::core::tooldev::{self, load_tool_file};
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

pub fn validate_draft_dir(dir: &Path) -> ValidateSummary {
    let files = list_files(dir);
    match tooldev::validate_path(dir) {
        Ok(report) => {
            let (tool_id, tool_name) = match find_yaml(dir).and_then(|p| load_tool_file(&p).ok()) {
                Some(t) => (Some(t.id), Some(t.name)),
                None => (None, None),
            };
            ValidateSummary {
                ok: report.ok,
                errors: report
                    .errors
                    .into_iter()
                    .map(|e| {
                        if e.path.is_empty() {
                            e.message
                        } else {
                            format!("{}: {}", e.path, e.message)
                        }
                    })
                    .collect(),
                warnings: report
                    .warnings
                    .into_iter()
                    .map(|w| {
                        if w.path.is_empty() {
                            w.message
                        } else {
                            format!("{}: {}", w.path, w.message)
                        }
                    })
                    .collect(),
                files: if report.files.is_empty() {
                    files
                } else {
                    report.files
                },
                tool_id,
                tool_name,
            }
        }
        Err(e) => ValidateSummary {
            ok: false,
            errors: vec![e],
            warnings: vec![],
            files,
            tool_id: None,
            tool_name: None,
        },
    }
}

pub fn preview_draft_dir(dir: &Path) -> Result<DraftPreview, String> {
    let yaml_path = find_yaml(dir).ok_or_else(|| "missing tool.yaml".to_string())?;
    let tool = load_tool_file(&yaml_path).map_err(|e| e.message)?;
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
