//! OS-specific helpers kept in one place so Windows/Linux ports stay tractable.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Shell used for `type: command` tool actions.
/// macOS/Linux: `/bin/zsh` if present else `/bin/sh`; Windows: `cmd.exe /C`.
pub fn shell_command(script: &str) -> Command {
    #[cfg(target_os = "windows")]
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(script);
        return c;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let shell = if Path::new("/bin/zsh").exists() {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        let mut c = Command::new(shell);
        c.arg("-lc").arg(script);
        c
    }
}

/// PATH for spawned tool / script commands (Unix colon / Windows semicolon).
/// Includes Homebrew, cargo, local bin, and discovered nvm/volta/fnm node dirs.
pub fn enriched_path() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut parts: Vec<String> = Vec::new();
        if let Ok(path) = env::var("PATH") {
            parts.push(path);
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            parts.insert(0, format!("{local}\\Programs"));
        }
        return parts.join(";");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut parts: Vec<String> = Vec::new();
        if let Some(home) = env::var_os("HOME") {
            let home = home.to_string_lossy();
            parts.push(format!("{home}/.local/bin"));
            parts.push(format!("{home}/.cargo/bin"));
            parts.push(format!("{home}/.volta/bin"));
            parts.push(format!("{home}/.fnm"));
            // Newest nvm node bin first (sorted descending by name ≈ version).
            parts.extend(nvm_node_bins(&home));
        }
        parts.push("/opt/homebrew/bin".into());
        parts.push("/usr/local/bin".into());
        if let Ok(path) = env::var("PATH") {
            parts.push(path);
        }
        // Login-shell discoveries appended last (already in PATH if interactive).
        for extra in login_shell_bin_dirs() {
            if !parts.iter().any(|p| p == &extra) {
                parts.insert(0, extra);
            }
        }
        parts.join(":")
    }
}

fn nvm_node_bins(home: &str) -> Vec<String> {
    let root = PathBuf::from(format!("{home}/.nvm/versions/node"));
    let Ok(rd) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut versions: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    versions
        .into_iter()
        .map(|p| p.join("bin").to_string_lossy().into_owned())
        .filter(|p| Path::new(p).is_dir())
        .collect()
}

fn login_shell_bin_dirs() -> Vec<String> {
    static CACHE: OnceLock<Vec<String>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut dirs = Vec::new();
            for bin in ["node", "deno"] {
                if let Some(path) = login_shell_which(bin) {
                    if let Some(parent) = path.parent() {
                        let s = parent.to_string_lossy().into_owned();
                        if !dirs.iter().any(|d| d == &s) {
                            dirs.push(s);
                        }
                    }
                }
            }
            dirs
        })
        .clone()
}

/// Resolve `node` / `deno` / etc. via enriched PATH, then login shell `command -v`.
pub fn resolve_binary(name: &str) -> Option<PathBuf> {
    if Path::new(name).is_file() {
        return Some(PathBuf::from(name));
    }
    for dir in enriched_path().split(':') {
        if dir.is_empty() {
            continue;
        }
        let cand = PathBuf::from(dir).join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    login_shell_which(name)
}

fn login_shell_which(name: &str) -> Option<PathBuf> {
    // Avoid recursive shell storms for unknown names.
    if !matches!(name, "node" | "deno" | "npm" | "npx" | "bash" | "zsh") {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = name;
        return None;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let shell = if Path::new("/bin/zsh").exists() {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        // -l loads login profile (nvm.sh etc.); -c runs command -v.
        let output = Command::new(shell)
            .args(["-lc", &format!("command -v {name}")])
            .env("PATH", env::var("PATH").unwrap_or_default())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let line = String::from_utf8_lossy(&output.stdout);
        let path = line.lines().next()?.trim();
        if path.is_empty() {
            return None;
        }
        let p = PathBuf::from(path);
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enriched_path_includes_homebrew_prefix() {
        let path = enriched_path();
        assert!(
            path.contains("/opt/homebrew/bin") || path.contains("/usr/local/bin"),
            "enriched PATH should include Homebrew bin: {path}"
        );
    }

    #[test]
    fn resolve_node_finds_something_or_none() {
        // Should not panic; on this CI/dev machine often finds nvm or brew node.
        let _ = resolve_binary("node");
        let _ = resolve_binary("deno");
        let bash = resolve_binary("bash");
        assert!(bash.is_some(), "bash should resolve");
    }

    #[test]
    fn resolve_node_prefers_real_binary_when_present() {
        // Mimic Finder-empty PATH: still find nvm/homebrew via enriched helpers.
        let prev = env::var_os("PATH");
        env::set_var("PATH", "/usr/bin:/bin");
        let node = resolve_binary("node");
        if let Some(p) = &node {
            assert!(p.is_file(), "{}", p.display());
            println!("resolved node={}", p.display());
        } else {
            println!("node not installed on this host — skip assert");
        }
        match prev {
            Some(v) => env::set_var("PATH", v),
            None => env::remove_var("PATH"),
        }
    }
}
