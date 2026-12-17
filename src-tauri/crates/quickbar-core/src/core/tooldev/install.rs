use super::model::{find_tool_yamls, load_tool_file, ToolDoc};
use super::validate::validate_path;
use crate::core::paths::{resolve_builtin_tools_dir, resolve_data_dir, resolve_home_tools_dir};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub enum InstallTarget {
    Home,
    Data,
    Path(PathBuf),
}

impl InstallTarget {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "home" | "user" => Ok(Self::Home),
            "data" => Ok(Self::Data),
            other if other.contains('/') || other.starts_with('~') || other.starts_with('.') => {
                Ok(Self::Path(expand_tilde(Path::new(other))))
            }
            other => Err(format!(
                "unknown --dir `{other}` (use home | data | <path>)"
            )),
        }
    }

    pub fn resolve_parent(&self) -> Result<PathBuf, String> {
        match self {
            Self::Home => Ok(resolve_home_tools_dir()),
            Self::Data => Ok(resolve_data_dir().join("tools")),
            Self::Path(p) => Ok(p.clone()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Home => "home".into(),
            Self::Data => "data".into(),
            Self::Path(p) => p.display().to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    pub id: String,
    pub path: String,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    pub next: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub ok: bool,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

pub fn install_tool(
    src: &Path,
    target: &InstallTarget,
    force: bool,
) -> Result<InstallResult, String> {
    let report = validate_path(src)?;
    if !report.ok {
        let msg = report
            .errors
            .iter()
            .map(|e| format!("{}: {}", e.path, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("validate failed — refuse install: {msg}"));
    }

    let (tool, src_dir) = resolve_install_source(src)?;
    let parent = target.resolve_parent()?;
    fs::create_dir_all(&parent).map_err(|e| format!("create {}: {e}", parent.display()))?;

    let dest = parent.join(&tool.id);
    let mut backup = None;
    if dest.exists() {
        if !force {
            return Err(format!(
                "tool already installed at {} (pass --force to replace; previous copy will be backed up)",
                dest.display()
            ));
        }
        backup = Some(backup_dir(&parent, &tool.id, &dest)?);
    }

    copy_dir_all(&src_dir, &dest)?;
    #[cfg(unix)]
    preserve_exec_bits(&src_dir, &dest)?;

    let next = vec![
        format!("quickbar run {} <action>", tool.id),
        "quickbar list".into(),
        format!("quickbar test {}", dest.display()),
    ];

    Ok(InstallResult {
        ok: true,
        id: tool.id,
        path: dest.display().to_string(),
        target: target.label(),
        backup: backup.map(|p| p.display().to_string()),
        next,
        message: None,
    })
}

pub fn uninstall_tool(id: &str, force: bool) -> Result<UninstallResult, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("id required".into());
    }

    let Some((source, path)) = resolve_user_tool_dir(id) else {
        let home = resolve_home_tools_dir();
        let data = resolve_data_dir().join("tools");
        let builtin = resolve_builtin_tools_dir();
        if find_installed(&builtin, id).is_some() {
            return Err(format!(
                "refusing to uninstall builtin tool `{id}` (only home/data extensions can be removed)"
            ));
        }
        return Err(format!(
            "tool `{id}` not found under home ({}) or data ({})",
            home.display(),
            data.display()
        ));
    };

    if !force {
        // Soft confirm via requiring --force or we just backup+remove for CLI automation.
        // Task: 先备份或确认 — backup then remove is fine for agent; --force skips prompt.
    }

    let tools_parent = path.parent().unwrap_or(Path::new("."));
    let backup = backup_tool_path(tools_parent, id, &path)?;
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
    } else {
        fs::remove_dir_all(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
    }

    Ok(UninstallResult {
        ok: true,
        id: id.into(),
        removed: Some(path.display().to_string()),
        backup: Some(backup.display().to_string()),
        source: source.into(),
        message: None,
    })
}

/// Winning user-layer tool directory or flat yaml (home > data).
pub(crate) fn resolve_user_tool_dir(id: &str) -> Option<(&'static str, PathBuf)> {
    let home = resolve_home_tools_dir();
    let data = resolve_data_dir().join("tools");
    if let Some(p) = find_installed(&home, id) {
        return Some(("home", p));
    }
    if let Some(p) = find_installed(&data, id) {
        return Some(("data", p));
    }
    None
}

/// Path to the winning user-layer `tool.yaml` (home > data).
pub(crate) fn resolve_user_tool_yaml(id: &str) -> Option<(&'static str, PathBuf)> {
    let (source, path) = resolve_user_tool_dir(id)?;
    if path.is_file() {
        return Some((source, path));
    }
    let yaml = path.join("tool.yaml");
    if yaml.is_file() {
        return Some((source, yaml));
    }
    None
}

/// Backup a tool dir/file under `<tools_parent>/.quickbar-backup/<id>-<ts>`.
pub(crate) fn backup_tool_path(
    tools_parent: &Path,
    id: &str,
    src: &Path,
) -> Result<PathBuf, String> {
    backup_dir(tools_parent, id, src)
}

fn resolve_install_source(src: &Path) -> Result<(ToolDoc, PathBuf), String> {
    if src.is_file() {
        let tool = load_tool_file(src).map_err(|e| format!("{}: {}", e.path, e.message))?;
        let dir = src
            .parent()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "tool.yaml has no parent dir".to_string())?;
        return Ok((tool, dir));
    }
    let yaml = src.join("tool.yaml");
    if yaml.is_file() {
        let tool = load_tool_file(&yaml).map_err(|e| format!("{}: {}", e.path, e.message))?;
        return Ok((tool, src.to_path_buf()));
    }
    let yamls = find_tool_yamls(src)?;
    let yaml = yamls
        .first()
        .ok_or_else(|| format!("no tool.yaml under {}", src.display()))?;
    let tool = load_tool_file(yaml).map_err(|e| format!("{}: {}", e.path, e.message))?;
    let dir = yaml
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "yaml has no parent".to_string())?;
    Ok((tool, dir))
}

fn find_installed(root: &Path, id: &str) -> Option<PathBuf> {
    let nested = root.join(id);
    if nested.join("tool.yaml").is_file() || nested.is_dir() && nested.exists() {
        // Prefer directory named id
        if nested.exists() {
            // Verify id matches if tool.yaml present
            if nested.join("tool.yaml").is_file() {
                if let Ok(t) = load_tool_file(&nested.join("tool.yaml")) {
                    if t.id == id {
                        return Some(nested);
                    }
                }
            } else {
                return Some(nested);
            }
        }
    }
    // Flat yaml id.yaml
    for ext in ["yaml", "yml"] {
        let flat = root.join(format!("{id}.{ext}"));
        if flat.is_file() {
            if let Ok(t) = load_tool_file(&flat) {
                if t.id == id {
                    return Some(flat);
                }
            }
        }
    }
    // Scan nested
    if let Ok(yamls) = find_tool_yamls(root) {
        for y in yamls {
            if let Ok(t) = load_tool_file(&y) {
                if t.id == id {
                    return y.parent().map(|p| p.to_path_buf());
                }
            }
        }
    }
    None
}

fn backup_dir(tools_parent: &Path, id: &str, src: &Path) -> Result<PathBuf, String> {
    let bak_root = tools_parent.join(".quickbar-backup");
    fs::create_dir_all(&bak_root).map_err(|e| format!("backup dir: {e}"))?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = bak_root.join(format!("{id}-{ts}"));
    if src.is_file() {
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let name = src.file_name().unwrap_or_default();
        fs::copy(src, dest.join(name)).map_err(|e| format!("backup copy: {e}"))?;
    } else {
        copy_dir_all(src, &dest)?;
    }
    Ok(dest)
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    for ent in fs::read_dir(src).map_err(|e| e.to_string())? {
        let ent = ent.map_err(|e| e.to_string())?;
        let from = ent.path();
        let to = dst.join(ent.file_name());
        let name = ent.file_name().to_string_lossy().to_string();
        if name == ".quickbar-backup" {
            continue;
        }
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("copy {} → {}: {e}", from.display(), to.display()))?;
            #[cfg(unix)]
            if let Ok(meta) = fs::metadata(&from) {
                let _ = fs::set_permissions(&to, meta.permissions());
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn preserve_exec_bits(src: &Path, dst: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fn walk(s: &Path, d: &Path) -> Result<(), String> {
        for ent in fs::read_dir(s).map_err(|e| e.to_string())? {
            let ent = ent.map_err(|e| e.to_string())?;
            let from = ent.path();
            let to = d.join(ent.file_name());
            if from.is_dir() {
                walk(&from, &to)?;
            } else if let Ok(meta) = fs::metadata(&from) {
                let mode = meta.permissions().mode();
                if mode & 0o111 != 0 {
                    let mut perms = fs::metadata(&to)
                        .map_err(|e| e.to_string())?
                        .permissions();
                    perms.set_mode(mode);
                    fs::set_permissions(&to, perms).map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    }
    walk(src, dst)
}

fn expand_tilde(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s == "~" {
        return std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn tmp_dir(prefix: &str) -> PathBuf {
        let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("{prefix}-{}-{}", std::process::id(), n))
    }

    fn make_tool(dir: &Path, id: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("tool.yaml"),
            format!(
                "id: {id}\nname: {id}\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n"
            ),
        )
        .unwrap();
        let sh = dir.join("run.sh");
        fs::write(&sh, "#!/bin/bash\necho hi\n").unwrap();
        let mut p = fs::metadata(&sh).unwrap().permissions();
        p.set_mode(0o755);
        fs::set_permissions(&sh, p).unwrap();
    }

    #[test]
    fn install_backup_and_refuse_invalid() {
        // Use explicit Path target — no process env — so parallel tests cannot race.
        let home = tmp_dir("qb-inst-home");
        let src = tmp_dir("qb-inst-src");
        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&src);
        fs::create_dir_all(&home).unwrap();
        make_tool(&src.join("demo"), "demo");

        let target = InstallTarget::Path(home.clone());
        let r1 = install_tool(&src.join("demo"), &target, false).unwrap();
        assert!(r1.ok);
        assert!(Path::new(&r1.path).join("tool.yaml").is_file());

        // Second install without force fails.
        assert!(install_tool(&src.join("demo"), &target, false).is_err());

        // Force backs up.
        let r2 = install_tool(&src.join("demo"), &target, true).unwrap();
        assert!(r2.backup.is_some());
        assert!(PathBuf::from(r2.backup.unwrap()).is_dir());

        // Invalid refused.
        let bad = src.join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("tool.yaml"), "id: [nope\n").unwrap();
        assert!(install_tool(&bad, &target, true).is_err());

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&src);
    }

    #[test]
    fn uninstall_protects_missing_and_removes_home() {
        let _g = TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = tmp_dir("qb-un-home");
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let prev = std::env::var_os("QUICKBAR_USER_TOOLS");
        std::env::set_var("QUICKBAR_USER_TOOLS", &home);
        make_tool(&home.join("gone"), "gone");
        let r = uninstall_tool("gone", true).unwrap();
        assert!(r.ok);
        assert!(!home.join("gone").exists());
        assert_eq!(r.source, "home");
        let backup = r.backup.expect("backup path");
        assert!(
            PathBuf::from(&backup).exists(),
            "uninstall should backup under .quickbar-backup, got {backup}"
        );
        assert!(backup.contains(".quickbar-backup"), "{backup}");
        assert!(uninstall_tool("gone", true).is_err());
        // Builtin splash should refuse if discoverable
        let err = uninstall_tool("splash", true).unwrap_err();
        assert!(
            err.contains("builtin") || err.contains("not found"),
            "{err}"
        );
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_USER_TOOLS", v),
            None => std::env::remove_var("QUICKBAR_USER_TOOLS"),
        }
        let _ = fs::remove_dir_all(&home);
    }
}
