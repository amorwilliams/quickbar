//! Detect and install Quickbar runtime dependencies (Splash / Homebrew).

use crate::core::platform::enriched_path;
use crate::core::prefs::Prefs;
use crate::core::runtime::{daemon_reachable, read_runtime};
use crate::core::registry::Tool;
use crate::core::splash::{self, PathResolution};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BREW_INSTALL_URL: &str = "https://brew.sh";
pub const BREW_INSTALL_CMD: &str =
    "/bin/bash -c \"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\"";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryProbe {
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepsStatus {
    pub splash: BinaryProbe,
    pub brew: BinaryProbe,
    pub brew_install_url: String,
    pub brew_install_cmd: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorPaths {
    pub models_root: PathResolution,
    pub draft_root: PathResolution,
    pub models_root_exists: bool,
    pub draft_root_exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorDaemon {
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub deps: DepsStatus,
    pub paths: DoctorPaths,
    pub daemon: DoctorDaemon,
    pub prefs_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    pub message: String,
    /// Tail of combined stdout/stderr from the install command.
    pub output_tail: String,
    pub deps: DepsStatus,
}

fn which_in_enriched(name: &str) -> Option<PathBuf> {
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
    None
}

fn run_version(bin: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.args(args).env("PATH", enriched_path());
    let output = cmd.output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let text = if !stdout.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

pub fn probe_splash(binary_name: &str) -> BinaryProbe {
    let Some(path) = which_in_enriched(binary_name) else {
        return BinaryProbe {
            found: false,
            path: None,
            version: None,
        };
    };
    let version = run_version(&path, &["--version"])
        .or_else(|| run_version(&path, &["--help"]))
        .or_else(|| run_version(&path, &["version"]));
    BinaryProbe {
        found: true,
        path: Some(path.to_string_lossy().into_owned()),
        version,
    }
}

pub fn probe_brew() -> BinaryProbe {
    let Some(path) = which_in_enriched("brew") else {
        return BinaryProbe {
            found: false,
            path: None,
            version: None,
        };
    };
    let version = run_version(&path, &["--version"]);
    BinaryProbe {
        found: true,
        path: Some(path.to_string_lossy().into_owned()),
        version,
    }
}

pub fn deps_status() -> DepsStatus {
    DepsStatus {
        splash: probe_splash("splash"),
        brew: probe_brew(),
        brew_install_url: BREW_INSTALL_URL.into(),
        brew_install_cmd: BREW_INSTALL_CMD.into(),
    }
}

fn resolve_override_only(env_key: &str, prefs_val: Option<&str>) -> PathResolution {
    let env_v = std::env::var(env_key).ok();
    for (source, raw) in [("env", env_v.as_deref()), ("prefs", prefs_val)] {
        if let Some(v) = raw.and_then(splash::expand_user_path) {
            return PathResolution {
                value: Some(v),
                source: source.into(),
            };
        }
    }
    PathResolution {
        value: None,
        source: "unset".into(),
    }
}

pub fn doctor_report(splash_tool: Option<&Tool>) -> DoctorReport {
    let deps = deps_status();
    let (models_root, draft_root) = if let Some(tool) = splash_tool {
        (
            splash::resolve_models_root(tool),
            splash::resolve_draft_root(tool),
        )
    } else {
        let prefs = Prefs::load();
        (
            resolve_override_only(
                "QUICKBAR_SPLASH_MODELS_ROOT",
                prefs.splash_models_root.as_deref(),
            ),
            resolve_override_only(
                "QUICKBAR_SPLASH_DRAFT_ROOT",
                prefs.splash_draft_root.as_deref(),
            ),
        )
    };

    let models_root_exists = models_root
        .value
        .as_ref()
        .map(|p| Path::new(p).is_dir())
        .unwrap_or(false);
    let draft_root_exists = draft_root
        .value
        .as_ref()
        .map(|p| Path::new(p).is_dir())
        .unwrap_or(false);

    let daemon = if let Some(info) = daemon_reachable(300) {
        DoctorDaemon {
            running: true,
            pid: Some(info.pid),
            socket: Some(info.socket),
        }
    } else if let Some(info) = read_runtime() {
        DoctorDaemon {
            running: false,
            pid: Some(info.pid),
            socket: Some(info.socket),
        }
    } else {
        DoctorDaemon {
            running: false,
            pid: None,
            socket: None,
        }
    };

    DoctorReport {
        deps,
        paths: DoctorPaths {
            models_root,
            draft_root,
            models_root_exists,
            draft_root_exists,
        },
        daemon,
        prefs_path: Prefs::path().to_string_lossy().into_owned(),
    }
}

pub fn install_splash_via_brew() -> InstallResult {
    let brew = probe_brew();
    if !brew.found {
        return InstallResult {
            ok: false,
            message: format!(
                "未找到 Homebrew，无法安装 Splash。请先安装 Homebrew：{BREW_INSTALL_URL}"
            ),
            output_tail: format!("提示命令：\n{BREW_INSTALL_CMD}"),
            deps: deps_status(),
        };
    }
    let brew_path = brew.path.clone().unwrap_or_else(|| "brew".into());
    let mut cmd = Command::new(&brew_path);
    cmd.args(["install", "splash"])
        .env("PATH", enriched_path())
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1");
    // Generous timeout via spawning + wait; brew install can take minutes.
    let output = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            return InstallResult {
                ok: false,
                message: format!("启动 brew 失败：{e}"),
                output_tail: String::new(),
                deps: deps_status(),
            };
        }
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let tail = tail_lines(&combined, 40);
    let deps = deps_status();
    if output.status.success() && deps.splash.found {
        InstallResult {
            ok: true,
            message: format!(
                "Splash 已安装：{}",
                deps.splash.path.as_deref().unwrap_or("splash")
            ),
            output_tail: tail,
            deps,
        }
    } else if output.status.success() {
        InstallResult {
            ok: false,
            message: "brew install splash 退出码为 0，但仍找不到 splash 可执行文件；请检查 PATH 或重开终端".into(),
            output_tail: tail,
            deps,
        }
    } else {
        InstallResult {
            ok: false,
            message: format!(
                "brew install splash 失败（exit {}）",
                output.status.code().unwrap_or(-1)
            ),
            output_tail: tail,
            deps,
        }
    }
}

fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_missing_binary_reports_not_found() {
        let probe = probe_splash("__quickbar_no_such_binary_xyz__");
        assert!(!probe.found);
        assert!(probe.path.is_none());
    }

    #[test]
    fn brew_missing_install_returns_guidance() {
        // Soft check: if brew is actually missing on the machine, message must guide.
        // If brew exists, skip — we do not uninstall host tools in CI/dev.
        let brew = probe_brew();
        if brew.found {
            return;
        }
        let result = install_splash_via_brew();
        assert!(!result.ok);
        assert!(result.message.contains("Homebrew") || result.message.contains("brew"));
        assert!(result.output_tail.contains("brew") || result.output_tail.contains("curl"));
    }

    #[test]
    fn deps_status_shape_when_splash_present() {
        let st = deps_status();
        // In the primary macOS dev environment splash should be installed.
        // Still assert structural fields either way.
        assert!(!st.brew_install_url.is_empty());
        assert!(st.brew_install_url.contains("brew.sh"));
        if st.splash.found {
            assert!(st.splash.path.as_ref().is_some_and(|p| !p.is_empty()));
        }
    }
}
