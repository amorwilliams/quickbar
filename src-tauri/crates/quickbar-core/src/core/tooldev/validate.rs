use super::model::{
    find_tool_yamls, is_executable, load_tool_file, validate_id, which_bin, ToolDoc, ToolLoadError,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub path: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateReport {
    pub ok: bool,
    pub files: Vec<String>,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}

impl ValidateReport {
    pub fn merge(&mut self, other: ValidateReport) {
        self.files.extend(other.files);
        self.errors.extend(other.errors);
        self.warnings.extend(other.warnings);
        self.ok = self.errors.is_empty();
    }
}

pub fn validate_path(path: &Path) -> Result<ValidateReport, String> {
    let yamls = find_tool_yamls(path)?;
    if yamls.is_empty() {
        return Ok(ValidateReport {
            ok: false,
            files: vec![],
            errors: vec![Issue {
                path: path.display().to_string(),
                level: "error".into(),
                message: "no tool.yaml / *.yaml found".into(),
            }],
            warnings: vec![],
        });
    }
    let mut report = ValidateReport {
        ok: true,
        files: vec![],
        errors: vec![],
        warnings: vec![],
    };
    for y in yamls {
        report.merge(validate_file(&y));
    }
    report.ok = report.errors.is_empty();
    Ok(report)
}

fn validate_file(path: &Path) -> ValidateReport {
    let path_s = path.display().to_string();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let files = vec![path_s.clone()];

    let tool = match load_tool_file(path) {
        Ok(t) => t,
        Err(ToolLoadError { path, message }) => {
            return ValidateReport {
                ok: false,
                files,
                errors: vec![Issue {
                    path,
                    level: "error".into(),
                    message,
                }],
                warnings: vec![],
            };
        }
    };

    if let Err(e) = validate_id(&tool.id) {
        errors.push(err(&path_s, format!("id: {e}")));
    }
    if tool.name.trim().is_empty() {
        errors.push(err(&path_s, "name must not be empty"));
    }

    let ty = tool.tool_type.trim().to_ascii_lowercase();
    match ty.as_str() {
        "script" | "command" | "app" | "url" | "builtin" => {}
        other => errors.push(err(
            &path_s,
            format!("unsupported type `{other}` (script|command|app|url|builtin)"),
        )),
    }

    if tool.actions.is_empty() {
        errors.push(err(&path_s, "actions must not be empty"));
    } else {
        let mut seen = std::collections::HashSet::new();
        for (i, a) in tool.actions.iter().enumerate() {
            if a.id.trim().is_empty() {
                errors.push(err(&path_s, format!("actions[{i}].id empty")));
            } else if !seen.insert(a.id.clone()) {
                errors.push(err(
                    &path_s,
                    format!("duplicate action id `{}`", a.id),
                ));
            }
            if a.label.trim().is_empty() {
                errors.push(err(&path_s, format!("actions[{i}].label empty")));
            }
            if let Some(t) = a.timeout {
                if t == 0 {
                    errors.push(err(&path_s, format!("actions[{i}].timeout must be >= 1")));
                }
            }
        }
    }

    if let Some(t) = tool.timeout {
        if t == 0 {
            errors.push(err(&path_s, "timeout must be >= 1"));
        }
    }

    if let Some(icon) = tool.icon.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if looks_like_path(icon) && !icon.starts_with("http://") && !icon.starts_with("https://") {
            let dir = path.parent().unwrap_or(Path::new("."));
            let icon_path = resolve_rel(dir, icon);
            if !icon_path.exists() {
                warnings.push(warn(
                    &path_s,
                    format!("icon path not found: {}", icon_path.display()),
                ));
            }
        }
    }

    if let Some(g) = tool.group.as_deref() {
        if g.trim().is_empty() {
            warnings.push(warn(&path_s, "group is empty string (will show as 其他)"));
        }
    }

    if tool.is_script() || ty == "script" {
        validate_script(&tool, &path_s, &mut errors, &mut warnings);
    }

    if let Some(perms) = &tool.permissions {
        if ty != "script" && tool.runtime.as_deref() != Some("deno") {
            warnings.push(warn(
                &path_s,
                "permissions are only applied for deno script tools",
            ));
        }
        if perms.allow_all {
            warnings.push(warn(
                &path_s,
                "permissions.allow_all is dangerous (requires user ack)",
            ));
        }
        if !perms.write.is_empty() || !perms.run.is_empty() {
            warnings.push(warn(
                &path_s,
                "permissions.write/run are dangerous (requires user ack)",
            ));
        }
    }

    ValidateReport {
        ok: errors.is_empty(),
        files,
        errors,
        warnings,
    }
}

fn validate_script(
    tool: &ToolDoc,
    path_s: &str,
    errors: &mut Vec<Issue>,
    warnings: &mut Vec<Issue>,
) {
    let runtime = match tool.runtime_kind() {
        Some(r) => r.to_ascii_lowercase(),
        None => {
            errors.push(err(path_s, "script requires runtime: bash|node|deno"));
            return;
        }
    };
    match runtime.as_str() {
        "bash" | "node" | "deno" => {}
        other => {
            errors.push(err(
                path_s,
                format!("unsupported runtime `{other}` (bash|node|deno)"),
            ));
            return;
        }
    }

    let entry = match tool.entry.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(e) => e,
        None => {
            errors.push(err(path_s, "script requires entry"));
            return;
        }
    };
    if entry.contains("..") {
        errors.push(err(path_s, "entry must not contain `..`"));
        return;
    }

    let dir = tool.tool_dir().unwrap_or_else(|| PathBuf::from("."));
    let entry_path = resolve_rel(&dir, entry);
    if !entry_path.is_file() {
        errors.push(err(
            path_s,
            format!("entry not found: {}", entry_path.display()),
        ));
    } else if runtime == "bash" && !is_executable(&entry_path) {
        warnings.push(warn(
            path_s,
            format!(
                "bash entry is not executable (chmod +x): {}",
                entry_path.display()
            ),
        ));
    }

    let bin_name = match runtime.as_str() {
        "bash" => "bash",
        "node" => "node",
        "deno" => "deno",
        _ => return,
    };
    if which_bin(bin_name).is_none() {
        errors.push(err(
            path_s,
            format!("{bin_name} not found on PATH (required for runtime: {runtime})"),
        ));
    }
}

fn resolve_rel(dir: &Path, rel: &str) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        dir.join(rel)
    }
}

fn looks_like_path(s: &str) -> bool {
    s.contains('/') || s.contains('\\') || s.ends_with(".png") || s.ends_with(".svg")
}

fn err(path: &str, message: impl Into<String>) -> Issue {
    Issue {
        path: path.into(),
        level: "error".into(),
        message: message.into(),
    }
}

fn warn(path: &str, message: impl Into<String>) -> Issue {
    Issue {
        path: path.into(),
        level: "warning".into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn rejects_bad_id_and_missing_entry() {
        let root = std::env::temp_dir().join(format!("qb-val-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        write(
            &root,
            "tool.yaml",
            "id: 1bad\nname: X\ntype: script\nruntime: bash\nentry: ./missing.sh\nactions:\n  - id: run\n    label: Run\n",
        );
        let r = validate_path(&root).unwrap();
        assert!(!r.ok);
        assert!(r.errors.iter().any(|e| e.message.contains("id")));
        assert!(r.errors.iter().any(|e| e.message.contains("entry not found")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn accepts_hello_bash_example() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo = ["../tools", "../../tools", "../../../tools"]
            .iter()
            .map(|rel| manifest.join(rel).join("examples/hello-bash"))
            .find(|p| p.join("tool.yaml").is_file());
        let Some(repo) = repo else {
            return;
        };
        let r = validate_path(&repo).unwrap();
        assert!(r.ok, "{:?}", r.errors);
    }

    #[test]
    fn warns_non_executable_bash() {
        let root = std::env::temp_dir().join(format!("qb-val-nx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        write(
            &root,
            "tool.yaml",
            "id: nx\nname: NX\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n",
        );
        let sh = write(&root, "run.sh", "#!/bin/bash\necho ok\n");
        let mut perms = fs::metadata(&sh).unwrap().permissions();
        perms.set_mode(0o644);
        fs::set_permissions(&sh, perms).unwrap();
        let r = validate_path(&root).unwrap();
        assert!(r.ok);
        assert!(r.warnings.iter().any(|w| w.message.contains("not executable")));
        let _ = fs::remove_dir_all(&root);
    }
}
