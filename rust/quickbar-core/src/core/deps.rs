//! Detect and install Quickbar runtime dependencies (Splash / Homebrew).

use crate::core::paths::{ToolsPaths, DEFAULT_HOME_TOOLS_DISPLAY};
use crate::core::platform::enriched_path;
use crate::core::prefs::Prefs;
use crate::core::runtime::{daemon_reachable, read_runtime};
use crate::core::registry::Tool;
use crate::plugins::splash::{self, PathResolution};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BREW_INSTALL_URL: &str = "https://brew.sh";
pub const BREW_INSTALL_CMD: &str =
    "/bin/bash -c \"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\"";
/// Splash lives on the third-party tap `incoai/tap`, not homebrew-core.
pub const SPLASH_BREW_FORMULA: &str = "incoai/tap/splash";
pub const SPLASH_BREW_TAP: &str = "incoai/tap";
pub const SPLASH_BREW_INSTALL_CMD: &str = "brew install incoai/tap/splash";
/// Homebrew formula requires Apple silicon + macOS Tahoe (26)+.
pub const SPLASH_BREW_MIN_MACOS_MAJOR: u32 = 26;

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
pub struct HostPlatform {
    pub os: String,
    pub arch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
    /// Whether `brew install incoai/tap/splash` is expected to work on this host.
    pub splash_brew_supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub splash_brew_blocker: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepsStatus {
    pub splash: BinaryProbe,
    pub brew: BinaryProbe,
    /// Optional script runtime for `type: script` tools.
    pub node: BinaryProbe,
    pub deno: BinaryProbe,
    pub brew_install_url: String,
    pub brew_install_cmd: String,
    /// Correct Homebrew install command for Splash (`brew install incoai/tap/splash`).
    pub splash_install_cmd: String,
    pub node_install_cmd: String,
    pub deno_install_cmd: String,
    pub platform: HostPlatform,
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
pub struct DoctorTools {
    pub builtin_dir: String,
    pub builtin_exists: bool,
    pub builtin_yaml_count: usize,
    pub data_dir: String,
    pub data_exists: bool,
    pub data_yaml_count: usize,
    /// Home extension dir (`~/.quickbar/tools`); highest priority.
    pub user_dir: String,
    pub user_dir_display: String,
    pub user_dir_source: String,
    pub user_exists: bool,
    pub user_yaml_count: usize,
    /// Alias fields for clarity in JSON clients.
    pub home_dir: String,
    pub home_dir_display: String,
    pub home_exists: bool,
    pub home_yaml_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_dir: Option<String>,
    pub override_only: bool,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsDirsView {
    pub builtin_dir: String,
    pub data_dir: String,
    pub data_exists: bool,
    pub user_dir: String,
    pub user_dir_display: String,
    pub user_dir_source: String,
    pub user_exists: bool,
    pub home_dir: String,
    pub home_dir_display: String,
    pub home_exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_dir: Option<String>,
    pub override_only: bool,
    pub priority: String,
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
pub struct LoadErrorView {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub deps: DepsStatus,
    pub paths: DoctorPaths,
    pub tools: DoctorTools,
    pub daemon: DoctorDaemon,
    pub prefs_path: String,
    /// Application data directory (`QUICKBAR_DATA` / Application Support).
    pub data_dir: String,
    /// Existing `/tmp/splash-*.log` paths (newest last).
    #[serde(default)]
    pub splash_logs: Vec<String>,
    /// Invalid YAML / skipped tools from the last registry load.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_errors: Vec<LoadErrorView>,
    /// Successfully loaded tool count (filled by daemon when available).
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub tool_count: usize,
    /// SQLite store path, schema version, and table row counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<crate::core::store::StoreDoctor>,
    /// Same snapshot as IPC `health_summary` (filled by the daemon).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_summary: Option<serde_json::Value>,
}

fn is_zero_usize(n: &usize) -> bool {
    *n == 0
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
    crate::core::platform::resolve_binary(name)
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

fn macos_product_version() -> Option<String> {
    let output = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

fn parse_major_version(ver: &str) -> Option<u32> {
    ver.split('.').next()?.parse().ok()
}

pub fn probe_host_platform() -> HostPlatform {
    let arch = std::env::consts::ARCH.to_string();
    #[cfg(target_os = "macos")]
    {
        let os_version = macos_product_version();
        let major = os_version.as_deref().and_then(parse_major_version);
        let is_arm = arch == "aarch64" || arch == "arm64";
        let (splash_brew_supported, splash_brew_blocker) = if !is_arm {
            (
                false,
                Some(
                    "Splash 的 Homebrew formula 仅支持 Apple silicon（arm64），当前架构无法用 brew 安装"
                        .into(),
                ),
            )
        } else if major.is_some_and(|m| m < SPLASH_BREW_MIN_MACOS_MAJOR) {
            (
                false,
                Some(format!(
                    "Splash 的 Homebrew formula 要求 macOS >= {SPLASH_BREW_MIN_MACOS_MAJOR}（当前 {}）；请升级系统，或从官网/源码手动安装 splash",
                    os_version.as_deref().unwrap_or("未知")
                )),
            )
        } else if major.is_none() {
            (
                true,
                Some("未能读取 macOS 版本；若 brew 安装失败，请确认系统为 macOS 26+ / arm64".into()),
            )
        } else {
            (true, None)
        };
        return HostPlatform {
            os: "macos".into(),
            arch: if is_arm {
                "arm64".into()
            } else {
                arch
            },
            os_version,
            splash_brew_supported,
            splash_brew_blocker,
        };
    }
    #[cfg(not(target_os = "macos"))]
    {
        HostPlatform {
            os: std::env::consts::OS.into(),
            arch,
            os_version: None,
            splash_brew_supported: false,
            splash_brew_blocker: Some(
                "Splash 的 Homebrew 安装目前仅支持 macOS Apple silicon".into(),
            ),
        }
    }
}

pub fn probe_named(bin: &str, version_args: &[&str]) -> BinaryProbe {
    let Some(path) = which_in_enriched(bin) else {
        return BinaryProbe {
            found: false,
            path: None,
            version: None,
        };
    };
    let version = run_version(&path, version_args);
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
        node: probe_named("node", &["--version"]),
        deno: probe_named("deno", &["--version"]),
        brew_install_url: BREW_INSTALL_URL.into(),
        brew_install_cmd: BREW_INSTALL_CMD.into(),
        splash_install_cmd: SPLASH_BREW_INSTALL_CMD.into(),
        node_install_cmd: "brew install node".into(),
        deno_install_cmd: "brew install deno".into(),
        platform: probe_host_platform(),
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

fn count_yaml(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
                .unwrap_or(false)
        })
        .count()
}

pub fn tools_dirs_view(paths: &ToolsPaths) -> ToolsDirsView {
    let home = paths.home_dir.to_string_lossy().into_owned();
    let home_display = if paths.home_dir_source == "env" {
        home.clone()
    } else {
        DEFAULT_HOME_TOOLS_DISPLAY.into()
    };
    let data = paths.data_dir.to_string_lossy().into_owned();
    ToolsDirsView {
        builtin_dir: paths.builtin_dir.to_string_lossy().into_owned(),
        data_dir: data,
        data_exists: paths.data_dir.is_dir(),
        user_dir: home.clone(),
        user_dir_display: home_display.clone(),
        user_dir_source: paths.home_dir_source.into(),
        user_exists: paths.home_dir.is_dir(),
        home_dir: home,
        home_dir_display: home_display,
        home_exists: paths.home_dir.is_dir(),
        override_dir: paths
            .override_dir
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        override_only: paths.override_dir.is_some(),
        priority: "builtin < data-dir/tools < ~/.quickbar/tools".into(),
    }
}

pub fn doctor_tools(paths: &ToolsPaths) -> DoctorTools {
    let view = tools_dirs_view(paths);
    DoctorTools {
        builtin_dir: view.builtin_dir.clone(),
        builtin_exists: paths.builtin_dir.is_dir(),
        builtin_yaml_count: count_yaml(&paths.builtin_dir),
        data_dir: view.data_dir.clone(),
        data_exists: view.data_exists,
        data_yaml_count: count_yaml(&paths.data_dir),
        user_dir: view.user_dir.clone(),
        user_dir_display: view.user_dir_display.clone(),
        user_dir_source: view.user_dir_source.clone(),
        user_exists: view.user_exists,
        user_yaml_count: count_yaml(&paths.home_dir),
        home_dir: view.home_dir,
        home_dir_display: view.home_dir_display,
        home_exists: view.home_exists,
        home_yaml_count: count_yaml(&paths.home_dir),
        override_dir: view.override_dir,
        override_only: view.override_only,
        priority: view.priority,
    }
}

pub fn doctor_report(splash_tool: Option<&Tool>) -> DoctorReport {
    let deps = deps_status();
    let tools_paths = ToolsPaths::resolve();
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

    let load_errors = match crate::core::registry::load_tools_merged(&tools_paths) {
        Ok(reg) => reg
            .load_errors
            .into_iter()
            .map(|e| LoadErrorView {
                path: e.path,
                message: e.message,
            })
            .collect(),
        Err(_) => Vec::new(),
    };

    DoctorReport {
        deps,
        paths: DoctorPaths {
            models_root,
            draft_root,
            models_root_exists,
            draft_root_exists,
        },
        tools: doctor_tools(&tools_paths),
        daemon,
        prefs_path: Prefs::path().to_string_lossy().into_owned(),
        data_dir: Prefs::data_dir().to_string_lossy().into_owned(),
        splash_logs: splash::list_splash_log_paths(),
        load_errors,
        tool_count: 0,
        store: Some(crate::core::store::doctor_store()),
        health_summary: None,
    }
}

fn brew_env(cmd: &mut Command) {
    cmd.env("PATH", enriched_path())
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1");
}

fn run_brew(brew_path: &str, args: &[&str]) -> Result<std::process::Output, String> {
    let mut cmd = Command::new(brew_path);
    cmd.args(args);
    brew_env(&mut cmd);
    cmd.output().map_err(|e| format!("启动 brew 失败：{e}"))
}

fn looks_like_missing_formula(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("no available formula")
        || lower.contains("no formulae found")
        || lower.contains("did you mean")
        || lower.contains("is not tapped")
        || (lower.contains("error:") && lower.contains("formula") && !lower.contains("incoai/tap"))
}

fn brew_error_lines(text: &str, max_lines: usize) -> String {
    let mut hits: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| {
            let lower = l.to_ascii_lowercase();
            lower.starts_with("error:")
                || lower.starts_with("warning:")
                || lower.starts_with("fatal:")
                || lower.contains("macos")
                || lower.contains("requires")
                || lower.contains("permission denied")
                || lower.contains("could not resolve")
                || lower.contains("failed to download")
                || lower.contains("already installed")
                || lower.contains("x86_64")
                || lower.contains("arm64")
        })
        .collect();
    if hits.is_empty() {
        return tail_lines(text, max_lines.min(12));
    }
    if hits.len() > max_lines {
        hits = hits[hits.len() - max_lines..].to_vec();
    }
    hits.join("\n")
}

fn diagnose_brew_failure(combined: &str, platform: &HostPlatform) -> Option<String> {
    let lower = combined.to_ascii_lowercase();
    if !platform.splash_brew_supported {
        return platform.splash_brew_blocker.clone();
    }
    if lower.contains("macos")
        && (lower.contains(">= 26")
            || lower.contains("greater than or equal")
            || lower.contains("requires macos"))
    {
        return Some(format!(
            "当前系统不满足 Splash formula 的 macOS >= {SPLASH_BREW_MIN_MACOS_MAJOR} 要求；请升级 macOS，或手动安装 splash"
        ));
    }
    if (lower.contains("arm64") && (lower.contains("require") || lower.contains("only")))
        || lower.contains("not supported on this architecture")
        || (lower.contains("x86_64") && lower.contains("unsupported"))
    {
        return Some("当前架构不满足 Splash formula 的 arm64 要求".into());
    }
    if lower.contains("permission denied") || lower.contains("operation not permitted") {
        return Some("权限不足：请检查 Homebrew 目录权限，或在「终端」中手动执行安装命令".into());
    }
    if lower.contains("could not resolve host")
        || lower.contains("failed to download")
        || lower.contains("curl:")
        || lower.contains("proxy")
        || lower.contains("connection refused")
        || lower.contains("timed out")
        || lower.contains("network is unreachable")
    {
        return Some("网络/代理异常：请检查网络后重试，或配置好 Homebrew 可用的代理".into());
    }
    if lower.contains("already installed") {
        return Some(
            "Homebrew 显示已安装，但 PATH 里找不到 splash；请确认 /opt/homebrew/bin 在 PATH，或重开 Quickbar"
                .into(),
        );
    }
    None
}

fn friendly_install_failure(exit: i32, combined: &str, platform: &HostPlatform) -> String {
    let brew_bits = brew_error_lines(combined, 6);
    let mut parts = vec![format!("{SPLASH_BREW_INSTALL_CMD} 失败（exit {exit}）")];
    if !brew_bits.is_empty() {
        parts.push(format!("brew：{}", brew_bits.replace('\n', " | ")));
    }
    if let Some(diag) = diagnose_brew_failure(combined, platform) {
        parts.push(diag);
    } else if looks_like_missing_formula(combined)
        && !combined.to_ascii_lowercase().contains("incoai/tap/splash")
    {
        parts.push(format!(
            "若你手动敲的是 `brew install splash`，请改用：{SPLASH_BREW_INSTALL_CMD}（第三方 tap）"
        ));
    }
    parts.join("。")
}

pub fn install_splash_via_brew() -> InstallResult {
    let deps_now = deps_status();
    if deps_now.splash.found {
        return InstallResult {
            ok: true,
            message: format!(
                "Splash 已安装：{}",
                deps_now.splash.path.as_deref().unwrap_or("splash")
            ),
            output_tail: String::new(),
            deps: deps_now,
        };
    }

    let platform = deps_now.platform.clone();
    if !platform.splash_brew_supported {
        return InstallResult {
            ok: false,
            message: platform
                .splash_brew_blocker
                .clone()
                .unwrap_or_else(|| "当前系统不支持通过 Homebrew 安装 Splash".into()),
            output_tail: format!(
                "要求：arm64 + macOS >= {SPLASH_BREW_MIN_MACOS_MAJOR}\n当前：{} / {:?}",
                platform.arch, platform.os_version
            ),
            deps: deps_now,
        };
    }

    let brew = deps_now.brew.clone();
    if !brew.found {
        return InstallResult {
            ok: false,
            message: format!(
                "未找到 Homebrew，无法安装 Splash。请先安装 Homebrew：{BREW_INSTALL_URL}"
            ),
            output_tail: format!("提示命令：\n{BREW_INSTALL_CMD}\n然后：\n{SPLASH_BREW_INSTALL_CMD}"),
            deps: deps_now,
        };
    }
    let brew_path = brew.path.clone().unwrap_or_else(|| "brew".into());

    // Primary: fully-qualified formula (Homebrew auto-taps incoai/tap).
    let first = match run_brew(&brew_path, &["install", SPLASH_BREW_FORMULA]) {
        Ok(o) => o,
        Err(e) => {
            return InstallResult {
                ok: false,
                message: e,
                output_tail: String::new(),
                deps: deps_status(),
            };
        }
    };
    let mut combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );
    let mut last_ok = first.status.success();
    let mut last_code = first.status.code().unwrap_or(-1);
    if !last_ok && looks_like_missing_formula(&combined) {
        // Fallback: explicit tap then short name.
        let _ = run_brew(&brew_path, &["tap", SPLASH_BREW_TAP]);
        match run_brew(&brew_path, &["install", "splash"]) {
            Ok(o2) => {
                let part = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&o2.stdout),
                    String::from_utf8_lossy(&o2.stderr)
                );
                combined = format!(
                    "{combined}\n--- retry after brew tap {SPLASH_BREW_TAP} ---\n{part}"
                );
                last_ok = o2.status.success();
                last_code = o2.status.code().unwrap_or(-1);
            }
            Err(e) => {
                return InstallResult {
                    ok: false,
                    message: e,
                    output_tail: tail_lines(&combined, 40),
                    deps: deps_status(),
                };
            }
        }
    }

    let tail = tail_lines(&combined, 40);
    let deps = deps_status();
    if last_ok && deps.splash.found {
        InstallResult {
            ok: true,
            message: format!(
                "Splash 已安装：{}",
                deps.splash.path.as_deref().unwrap_or("splash")
            ),
            output_tail: tail,
            deps,
        }
    } else if last_ok {
        InstallResult {
            ok: false,
            message: format!(
                "{SPLASH_BREW_INSTALL_CMD} 退出码为 0，但仍找不到 splash；请确认 PATH 含 /opt/homebrew/bin 或重开应用"
            ),
            output_tail: tail,
            deps,
        }
    } else {
        InstallResult {
            ok: false,
            message: friendly_install_failure(last_code, &combined, &platform),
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

/// Install Homebrew via the official non-interactive script when possible.
/// Needs network + often admin rights; failures return the manual command.
pub fn install_homebrew() -> InstallResult {
    let deps_now = deps_status();
    if deps_now.brew.found {
        return InstallResult {
            ok: true,
            message: format!(
                "Homebrew 已安装：{}",
                deps_now.brew.path.as_deref().unwrap_or("brew")
            ),
            output_tail: String::new(),
            deps: deps_now,
        };
    }

    crate::core::logging::info(
        "deps.install",
        serde_json::json!({ "package": "brew", "mode": "noninteractive" }),
    );

    let script = format!(
        "NONINTERACTIVE=1 CI=1 /bin/bash -c \"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\""
    );
    let mut cmd = Command::new("/bin/bash");
    cmd.arg("-lc").arg(&script).env("PATH", enriched_path());
    let output = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            return InstallResult {
                ok: false,
                message: format!(
                    "无法启动 Homebrew 安装脚本：{e}。请在「终端」手动执行：{BREW_INSTALL_CMD}"
                ),
                output_tail: format!("官方说明：{BREW_INSTALL_URL}"),
                deps: deps_status(),
            };
        }
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let tail = tail_lines(&combined, 50);
    let deps = deps_status();
    if output.status.success() && deps.brew.found {
        return InstallResult {
            ok: true,
            message: format!(
                "Homebrew 已安装：{}",
                deps.brew.path.as_deref().unwrap_or("brew")
            ),
            output_tail: tail,
            deps,
        };
    }
    if output.status.success() {
        return InstallResult {
            ok: false,
            message: format!(
                "安装脚本退出码为 0，但 PATH 中仍找不到 brew。请新开终端或确认 /opt/homebrew/bin 在 PATH，也可打开 {BREW_INSTALL_URL}"
            ),
            output_tail: tail,
            deps,
        };
    }
    let code = output.status.code().unwrap_or(-1);
    let lower = combined.to_ascii_lowercase();
    let hint = if lower.contains("password")
        || lower.contains("sudo")
        || lower.contains("need the administrator")
        || lower.contains("permission")
    {
        format!(
            "需要管理员权限，无法在应用内非交互完成。请打开「终端」粘贴执行：\n{BREW_INSTALL_CMD}\n说明：{BREW_INSTALL_URL}"
        )
    } else {
        format!("请打开「终端」手动安装：\n{BREW_INSTALL_CMD}\n说明：{BREW_INSTALL_URL}")
    };
    InstallResult {
        ok: false,
        message: format!("Homebrew 安装失败（exit {code}）。{hint}"),
        output_tail: tail,
        deps,
    }
}

fn install_via_brew_formula(formula: &str, display_cmd: &str) -> InstallResult {
    let deps_now = deps_status();
    let already = match formula {
        "node" => deps_now.node.found,
        "deno" => deps_now.deno.found,
        _ => false,
    };
    if already {
        let probe = if formula == "node" {
            &deps_now.node
        } else {
            &deps_now.deno
        };
        return InstallResult {
            ok: true,
            message: format!(
                "{formula} 已安装：{}",
                probe.path.as_deref().unwrap_or(formula)
            ),
            output_tail: String::new(),
            deps: deps_now,
        };
    }
    if !deps_now.brew.found {
        return InstallResult {
            ok: false,
            message: format!(
                "未找到 Homebrew，无法安装 {formula}。请先安装 Homebrew：{BREW_INSTALL_URL}"
            ),
            output_tail: format!("提示命令：\n{BREW_INSTALL_CMD}\n然后：\n{display_cmd}"),
            deps: deps_now,
        };
    }
    let brew_path = deps_now.brew.path.clone().unwrap_or_else(|| "brew".into());
    crate::core::logging::info(
        "deps.install",
        serde_json::json!({ "package": formula, "cmd": display_cmd }),
    );
    let output = match run_brew(&brew_path, &["install", formula]) {
        Ok(o) => o,
        Err(e) => {
            return InstallResult {
                ok: false,
                message: e,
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
    let found = match formula {
        "node" => deps.node.found,
        "deno" => deps.deno.found,
        _ => false,
    };
    if output.status.success() && found {
        InstallResult {
            ok: true,
            message: format!("{formula} 已安装"),
            output_tail: tail,
            deps,
        }
    } else if output.status.success() {
        InstallResult {
            ok: false,
            message: format!(
                "{display_cmd} 退出码为 0，但仍找不到 {formula}；请确认 PATH 或重开 Quickbar"
            ),
            output_tail: tail,
            deps,
        }
    } else {
        let code = output.status.code().unwrap_or(-1);
        let brew_bits = brew_error_lines(&combined, 6);
        InstallResult {
            ok: false,
            message: format!(
                "{display_cmd} 失败（exit {code}）{}",
                if brew_bits.is_empty() {
                    String::new()
                } else {
                    format!("。brew：{}", brew_bits.replace('\n', " | "))
                }
            ),
            output_tail: tail,
            deps,
        }
    }
}

/// Install a supported dependency package: `splash` | `brew` | `node` | `deno`.
pub fn install_dep(package: &str) -> InstallResult {
    match package.trim().to_ascii_lowercase().as_str() {
        "splash" => install_splash_via_brew(),
        "brew" | "homebrew" => install_homebrew(),
        "node" => install_via_brew_formula("node", "brew install node"),
        "deno" => install_via_brew_formula("deno", "brew install deno"),
        other => InstallResult {
            ok: false,
            message: format!(
                "不支持的依赖 `{other}`（可选：splash / brew / node / deno）"
            ),
            output_tail: String::new(),
            deps: deps_status(),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WizardStatus {
    pub wizard_completed: bool,
    /// Auto-open when incomplete and core deps/models are missing.
    pub should_auto_open: bool,
    pub deps: DepsStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_root_source: Option<String>,
    pub models_count: usize,
    pub model_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_root: Option<String>,
    pub pi: crate::core::pi::PiStatus,
}

pub fn wizard_status_from(
    deps: DepsStatus,
    models_root: Option<String>,
    models_root_source: Option<String>,
    models_count: usize,
    model_names: Vec<String>,
    models_error: Option<String>,
    draft_root: Option<String>,
    pi: crate::core::pi::PiStatus,
) -> WizardStatus {
    let prefs = Prefs::load();
    let wizard_completed = prefs.wizard_completed.unwrap_or(false);
    let core_missing = !deps.brew.found
        || !deps.splash.found
        || models_count == 0
        || models_root.as_ref().is_none_or(|p| p.is_empty());
    let should_auto_open = !wizard_completed && core_missing;
    WizardStatus {
        wizard_completed,
        should_auto_open,
        deps,
        models_root,
        models_root_source,
        models_count,
        model_names,
        models_error,
        draft_root,
        pi,
    }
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
        // On Linux / unsupported hosts, install short-circuits with splash_brew_supported=false
        // (platform blocker) before the Homebrew-missing branch — assert that path too.
        let brew = probe_brew();
        if brew.found {
            assert!(brew.path.as_ref().is_some_and(|p| !p.is_empty()));
            return;
        }
        let result = install_splash_via_brew();
        assert!(!result.ok);
        assert!(
            result.message.contains("Homebrew")
                || result.message.contains("brew")
                || result.message.contains("不支持")
                || result.message.contains("仅支持"),
            "unexpected message: {}",
            result.message
        );
        assert!(
            !result.output_tail.is_empty(),
            "output_tail should explain brew install or platform blocker"
        );
        assert!(
            result.output_tail.contains("brew")
                || result.output_tail.contains("curl")
                || result.output_tail.contains("要求")
                || result.output_tail.contains("当前"),
            "unexpected output_tail: {}",
            result.output_tail
        );
    }

    #[test]
    fn deps_status_shape_when_splash_present() {
        let st = deps_status();
        // In the primary macOS dev environment splash should be installed.
        // Still assert structural fields either way.
        assert!(!st.brew_install_url.is_empty());
        assert!(st.brew_install_url.contains("brew.sh"));
        assert_eq!(st.splash_install_cmd, SPLASH_BREW_INSTALL_CMD);
        assert!(st.splash_install_cmd.contains("incoai/tap/splash"));
        if st.splash.found {
            assert!(st.splash.path.as_ref().is_some_and(|p| !p.is_empty()));
        }
    }

    #[test]
    fn missing_formula_hint_mentions_tap_only_when_wrong_formula() {
        let platform = HostPlatform {
            os: "macos".into(),
            arch: "arm64".into(),
            os_version: Some("26.0".into()),
            splash_brew_supported: true,
            splash_brew_blocker: None,
        };
        let msg = friendly_install_failure(
            1,
            "Error: No available formula with the name \"splash\". Did you mean espflash?",
            &platform,
        );
        assert!(msg.contains("incoai/tap/splash"));
        assert!(msg.contains("请改用") || msg.contains("第三方"));
    }

    #[test]
    fn correct_formula_failure_includes_brew_error_not_reuse_hint() {
        let platform = HostPlatform {
            os: "macos".into(),
            arch: "arm64".into(),
            os_version: Some("15.0".into()),
            splash_brew_supported: false,
            splash_brew_blocker: Some("macOS too old".into()),
        };
        let msg = friendly_install_failure(
            1,
            "Error: splash: unknown or unsupported macOS version: :15.0\nSplashmacos requires macOS >= 26",
            &platform,
        );
        assert!(msg.contains("Error:") || msg.contains("macOS"));
        assert!(!msg.contains("请改用"));
        assert!(msg.contains("macOS") || msg.contains("升级"));
    }

    #[test]
    fn already_installed_probe_short_circuits_install() {
        let st = deps_status();
        if !st.splash.found {
            assert!(!st.splash.found);
            return;
        }
        let result = install_splash_via_brew();
        assert!(result.ok);
        assert!(result.message.contains("已安装"));
        assert!(result.output_tail.is_empty() || result.deps.splash.found);
    }

    #[test]
    fn platform_probe_reports_arch() {
        let p = probe_host_platform();
        assert!(!p.arch.is_empty());
        assert!(!p.os.is_empty());
    }
}
