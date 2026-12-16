//! Install a validated draft directory into home/data tools.

use crate::core::paths::ToolsPaths;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorInstallResult {
    pub ok: bool,
    pub id: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

pub fn install_draft_to_home(
    draft_dir: &Path,
    tool_id: &str,
    paths: &ToolsPaths,
    force: bool,
) -> Result<CreatorInstallResult, String> {
    let parent = &paths.home_dir;
    fs::create_dir_all(parent).map_err(|e| format!("create home tools: {e}"))?;
    let dest = parent.join(tool_id);
    let mut backup = None;
    if dest.exists() {
        if !force {
            return Err(format!(
                "tool `{tool_id}` already exists at {} (pass force to replace)",
                dest.display()
            ));
        }
        backup = Some(backup_existing(parent, tool_id, &dest)?);
        if dest.is_dir() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        } else {
            fs::remove_file(&dest).map_err(|e| e.to_string())?;
        }
    }
    copy_dir_all(draft_dir, &dest)?;
    #[cfg(unix)]
    chmod_scripts(&dest);
    Ok(CreatorInstallResult {
        ok: true,
        id: tool_id.into(),
        path: dest.display().to_string(),
        backup: backup.map(|p| p.display().to_string()),
        message: None,
    })
}

fn backup_existing(parent: &Path, id: &str, src: &Path) -> Result<PathBuf, String> {
    let bak_root = parent.join(".quickbar-backup");
    fs::create_dir_all(&bak_root).map_err(|e| e.to_string())?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = bak_root.join(format!("{id}-{ts}"));
    copy_dir_all(src, &dest)?;
    Ok(dest)
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for ent in fs::read_dir(src).map_err(|e| e.to_string())? {
        let ent = ent.map_err(|e| e.to_string())?;
        let from = ent.path();
        let name = ent.file_name();
        let name_s = name.to_string_lossy();
        if name_s.starts_with('.') {
            continue;
        }
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("copy {}: {e}", from.display()))?;
            #[cfg(unix)]
            if let Ok(meta) = fs::metadata(&from) {
                let _ = fs::set_permissions(&to, meta.permissions());
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn chmod_scripts(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            chmod_scripts(&p);
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".sh") {
            if let Ok(meta) = fs::metadata(&p) {
                let mut perms = meta.permissions();
                perms.set_mode(perms.mode() | 0o755);
                let _ = fs::set_permissions(&p, perms);
            }
        }
    }
}
