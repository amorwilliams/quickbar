//! Native Splash service management with runtime model discovery.
//! Built-in Rust plugin (`plugin: splash`). Never launches `pi` or shell wrappers.

use crate::core::actions::{ActionError, ActionResult};
use crate::core::plugin::{ActionParams, ActionView, ModelListing, ToolPlugin};
use crate::core::prefs::Prefs;
use crate::core::registry::{SplashModel, Tool, ToolType};
use crate::core::status::{StatusKind, ToolRuntimeStatus};
use parking_lot::Mutex;
use serde::Serialize;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use thiserror::Error;

const ENV_MODELS_ROOT: &str = "QUICKBAR_SPLASH_MODELS_ROOT";
const ENV_DRAFT_ROOT: &str = "QUICKBAR_SPLASH_DRAFT_ROOT";

struct DiscoverCache {
    models_root: String,
    draft_root: Option<String>,
    models_mtime: Option<SystemTime>,
    draft_mtime: Option<SystemTime>,
    models: Vec<SplashModel>,
}

static DISCOVER_CACHE: Mutex<Option<DiscoverCache>> = Mutex::new(None);

#[cfg(test)]
static DISCOVER_SCAN_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Drop cached `discover_models` results (call after models_root / draft_root changes).
pub fn invalidate_discover_cache() {
    *DISCOVER_CACHE.lock() = None;
}

fn path_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[derive(Debug, Clone, Serialize)]
pub struct PathResolution {
    /// Effective absolute/expanded path, if any.
    pub value: Option<String>,
    /// `env` | `prefs` | `yaml` | `unset`
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplashConfigView {
    pub splash_models_root: PathResolution,
    pub splash_draft_root: PathResolution,
    pub yaml_models_root: Option<String>,
    pub yaml_draft_root: Option<String>,
    pub prefs_path: String,
    pub binary: Option<String>,
    pub binary_found: bool,
}

const DEFAULT_PORT: u16 = 11435;
const PID_FILE: &str = "/tmp/quickbar-splash.pid";
const READY_TIMEOUT: Duration = Duration::from_secs(240);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

static MANAGED_PID: Mutex<Option<u32>> = Mutex::new(None);

#[derive(Debug, Error)]
pub enum SplashError {
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct SplashInfo {
    pub running: bool,
    pub port: u16,
    /// Idle / POST /v1/memory/release unloaded weights; process + /v1/models still up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weights_released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_limit_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_share_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_pressure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thermal_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pids: Option<Vec<u32>>,
}

pub fn is_splash_tool(tool: &Tool) -> bool {
    tool.plugin.as_deref() == Some("splash")
        || (tool.tool_type == ToolType::Builtin && tool.id == "splash")
}

/// Built-in Splash plugin registered in [`crate::plugins`].
pub struct SplashPlugin;

impl ToolPlugin for SplashPlugin {
    fn id(&self) -> &'static str {
        "splash"
    }

    fn matches(&self, tool: &Tool) -> bool {
        is_splash_tool(tool)
    }

    fn run_action(
        &self,
        tool: &Tool,
        action_id: &str,
        params: &ActionParams<'_>,
    ) -> Result<ActionResult, ActionError> {
        run_action(tool, action_id, params.model)
            .map(|message| ActionResult {
                tool_id: tool.id.clone(),
                action_id: action_id.to_string(),
                ok: true,
                message,
            })
            .map_err(|e| ActionError::Exec(e.to_string()))
    }

    fn probe_status(&self, tool: &Tool) -> Option<ToolRuntimeStatus> {
        Some(probe(tool))
    }

    fn provides_status(&self, _tool: &Tool) -> bool {
        true
    }

    fn supports_models(&self, _tool: &Tool) -> bool {
        true
    }

    fn list_models(&self, tool: &Tool) -> Result<Vec<ModelListing>, String> {
        list_models(tool).map_err(|e| e.to_string())
    }

    fn models_hint(&self, tool: &Tool, _models: &[ModelListing]) -> Option<String> {
        let cfg = splash_config_view(tool);
        if !cfg.binary_found {
            Some(
                "未安装 splash。请打开设置安装，或执行：brew install incoai/tap/splash".into(),
            )
        } else {
            None
        }
    }

    fn extra_actions(&self, tool: &Tool) -> Vec<ActionView> {
        let mut out = Vec::new();
        if !tool.actions.iter().any(|a| a.id == "start") {
            out.push(ActionView {
                id: "start".into(),
                label: "启动/切换模型".into(),
                model: None,
                confirm: false,
                requires_confirm: false,
            });
        }
        if !tool.actions.iter().any(|a| a.id == "stop") {
            out.push(ActionView {
                id: "stop".into(),
                label: "停止".into(),
                model: None,
                confirm: false,
                requires_confirm: false,
            });
        }
        out
    }

    fn log_path(&self, tool: &Tool, status: &ToolRuntimeStatus) -> Option<String> {
        status
            .extras
            .as_ref()
            .and_then(|v| v.get("log_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| splash_log_path_for(tool, status.model.as_deref()))
    }
}

pub fn port_of(tool: &Tool) -> u16 {
    tool.port.unwrap_or(DEFAULT_PORT)
}

/// Expand `~` / `$HOME` prefix; trim whitespace. Empty → None.
pub fn expand_user_path(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if s == "~" {
        return env::var_os("HOME").map(|h| PathBuf::from(h).to_string_lossy().into_owned());
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME") {
            return Some(PathBuf::from(home).join(rest).to_string_lossy().into_owned());
        }
    }
    Some(s.to_string())
}

fn first_nonempty<'a>(candidates: &[(&'static str, Option<&'a str>)]) -> PathResolution {
    for (source, raw) in candidates {
        if let Some(v) = raw.and_then(|s| expand_user_path(s)) {
            return PathResolution {
                value: Some(v),
                source: (*source).into(),
            };
        }
    }
    PathResolution {
        value: None,
        source: "unset".into(),
    }
}

pub fn resolve_models_root(tool: &Tool) -> PathResolution {
    let prefs = Prefs::load();
    let env_v = env::var(ENV_MODELS_ROOT).ok();
    first_nonempty(&[
        ("env", env_v.as_deref()),
        ("prefs", prefs.splash_models_root.as_deref()),
        ("yaml", tool.models_root.as_deref()),
    ])
}

pub fn resolve_draft_root(tool: &Tool) -> PathResolution {
    let prefs = Prefs::load();
    let env_v = env::var(ENV_DRAFT_ROOT).ok();
    first_nonempty(&[
        ("env", env_v.as_deref()),
        ("prefs", prefs.splash_draft_root.as_deref()),
        ("yaml", tool.draft_root.as_deref()),
    ])
}

/// Clone tool with env/prefs/yaml-resolved models_root and draft_root.
pub fn with_effective_paths(tool: &Tool) -> Tool {
    let mut t = tool.clone();
    t.models_root = resolve_models_root(tool).value;
    t.draft_root = resolve_draft_root(tool).value;
    t
}

pub fn no_models_hint(models_root: Option<&str>) -> String {
    let cur = models_root.unwrap_or("(未设置)");
    format!(
        "未找到模型，请打开设置选择模型目录（当前: {cur}）。也可执行：quickbar config set splash-models-root <路径>"
    )
}

pub fn splash_config_view(tool: &Tool) -> SplashConfigView {
    let models = resolve_models_root(tool);
    let draft = resolve_draft_root(tool);
    let binary = match resolve_splash_binary(tool) {
        Ok(p) => Some(p),
        Err(_) => None,
    };
    SplashConfigView {
        splash_models_root: models,
        splash_draft_root: draft,
        yaml_models_root: tool.models_root.clone(),
        yaml_draft_root: tool.draft_root.clone(),
        prefs_path: Prefs::path().to_string_lossy().into_owned(),
        binary: binary.clone(),
        binary_found: binary.is_some(),
    }
}

/// Scan effective `models_root` for local GGUF model directories.
/// Cached while models_root / draft_root directory mtimes are unchanged.
pub fn discover_models(tool: &Tool) -> Result<Vec<SplashModel>, SplashError> {
    let tool = with_effective_paths(tool);
    let root = tool.models_root.as_deref().ok_or_else(|| {
        SplashError::Message(no_models_hint(None))
    })?;
    let root_path = PathBuf::from(root);
    if !root_path.is_dir() {
        invalidate_discover_cache();
        return Err(SplashError::Message(format!(
            "未找到模型，请设置模型目录（当前: {}，路径不存在或不是目录）",
            root_path.display()
        )));
    }

    let draft_root_str = tool.draft_root.clone();
    let draft_root = draft_root_str.as_deref().map(PathBuf::from);
    let models_mtime = path_mtime(&root_path);
    let draft_mtime = draft_root.as_ref().and_then(|p| path_mtime(p));

    {
        let cache = DISCOVER_CACHE.lock();
        if let Some(c) = cache.as_ref() {
            if c.models_root == root
                && c.draft_root == draft_root_str
                && c.models_mtime == models_mtime
                && c.draft_mtime == draft_mtime
            {
                return Ok(c.models.clone());
            }
        }
    }

    #[cfg(test)]
    DISCOVER_SCAN_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    let mut models = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(&root_path)
        .map_err(|e| SplashError::Message(format!("read {}: {e}", root_path.display())))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    entries.sort();

    for dir in entries {
        let label = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if label.is_empty() || label.starts_with('.') {
            continue;
        }
        if !dir_has_weight_gguf(&dir) {
            continue;
        }

        let slug = slugify_dir_name(&label);
        let api_id = format!("local/{slug}");
        let mmproj = find_mmproj(&dir);
        let draft = draft_root
            .as_ref()
            .and_then(|dr| find_draft_snapshot(dr, &label));

        models.push(SplashModel {
            id: slug,
            label: label.clone(),
            model: api_id,
            model_dir: dir.to_string_lossy().into_owned(),
            mmproj: mmproj.map(|p| p.to_string_lossy().into_owned()),
            draft_model: draft.map(|p| p.to_string_lossy().into_owned()),
        });
    }

    // Fall back to any statically declared models if discovery found nothing
    // but YAML still lists them (optional escape hatch).
    if models.is_empty() && !tool.models.is_empty() {
        return Ok(tool.models.clone());
    }

    if models.is_empty() {
        return Err(SplashError::Message(no_models_hint(Some(root))));
    }

    *DISCOVER_CACHE.lock() = Some(DiscoverCache {
        models_root: root.to_string(),
        draft_root: draft_root_str,
        models_mtime,
        draft_mtime,
        models: models.clone(),
    });

    Ok(models)
}

/// Resolve log path for the active (or named) Splash model slug.
pub fn splash_log_path_for(tool: &Tool, slug_hint: Option<&str>) -> Option<String> {
    let short = slug_hint
        .map(|s| s.trim_start_matches("local/").to_string())
        .or_else(|| {
            let port = port_of(tool);
            current_model(port, tool).map(|m| {
                m.rsplit('/')
                    .next()
                    .unwrap_or("splash")
                    .to_string()
            })
        })
        .unwrap_or_else(|| "splash".into());
    let p = format!("/tmp/splash-{short}.log");
    if Path::new(&p).exists() {
        Some(p)
    } else {
        // Fall back to any splash-*.log
        let mut logs: Vec<_> = fs::read_dir("/tmp")
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("splash-") && n.ends_with(".log"))
                    .unwrap_or(false)
            })
            .collect();
        logs.sort();
        logs.pop().map(|p| p.to_string_lossy().into_owned())
    }
}

pub fn list_splash_log_paths() -> Vec<String> {
    let mut logs: Vec<_> = fs::read_dir("/tmp")
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("splash-") && n.ends_with(".log"))
                .unwrap_or(false)
        })
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    logs.sort();
    logs
}

pub fn list_models(tool: &Tool) -> Result<Vec<ModelListing>, SplashError> {
    let tool = with_effective_paths(tool);
    let port = port_of(&tool);
    let active = current_model(port, &tool);
    let models = discover_models(&tool)?;
    Ok(models
        .into_iter()
        .map(|m| {
            let active = active
                .as_ref()
                .map(|a| model_matches(a, &m, &tool))
                .unwrap_or(false);
            ModelListing {
                id: m.id.clone(),
                model: m.model.clone(),
                label: m.label.clone(),
                model_dir: m.model_dir.clone(),
                available: true,
                has_mmproj: m.mmproj.is_some(),
                has_draft: m.draft_model.is_some(),
                active,
                mmproj: m.mmproj,
                draft_model: m.draft_model,
            }
        })
        .collect())
}

pub fn probe(tool: &Tool) -> ToolRuntimeStatus {
    let tool = with_effective_paths(tool);
    let info = probe_info(&tool);
    if info.running {
        let mut detail_parts = Vec::new();
        if let Some(m) = &info.model {
            detail_parts.push(m.clone());
        }
        if let Some(ctx) = info.context_length {
            detail_parts.push(format!("{}K ctx", ctx / 1024));
        }
        if let Some(mem) = info.memory_gb {
            detail_parts.push(format!("{mem:.1} GB"));
        }
        if info.weights_released {
            detail_parts.push("权重已释放".into());
        }
        let model = info.model.clone();
        // Still Running: /v1/models is up and the next request restores weights.
        let label = if info.weights_released {
            "已休眠".into()
        } else {
            "运行中".into()
        };
        ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Running,
            label,
            detail: if detail_parts.is_empty() {
                None
            } else {
                Some(detail_parts.join(" · "))
            },
            model,
            weights_released: info.weights_released,
            extras: Some(serde_json::to_value(&info).unwrap_or_default()),
        }
    } else {
        ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Stopped,
            label: "已停止".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: Some(serde_json::to_value(&info).unwrap_or_default()),
        }
    }
}

pub fn probe_info(tool: &Tool) -> SplashInfo {
    let port = port_of(tool);
    let base = format!("http://127.0.0.1:{port}");
    let models_body = http_get_noproxy(&format!("{base}/v1/models"), Duration::from_secs(2));
    let Ok(models_body) = models_body else {
        return SplashInfo {
            running: false,
            port,
            weights_released: false,
            model: None,
            model_label: None,
            context_length: None,
            memory_gb: None,
            memory_limit_gb: None,
            gpu_share_percent: None,
            memory_pressure: None,
            thermal_state: None,
            log_path: None,
            pids: find_splash_pids().ok().filter(|p| !p.is_empty()),
        };
    };

    let discovered_early = discover_models(tool).unwrap_or_default();
    let model = extract_primary_model_id(&models_body, &discovered_early);
    let context_from_models = extract_context_length(&models_body);
    let status_body = http_get_noproxy(&format!("{base}/status"), Duration::from_secs(2)).ok();
    let status_json: Option<serde_json::Value> =
        status_body.and_then(|b| serde_json::from_str(&b).ok());

    let context_length = context_from_models.or_else(|| {
        status_json
            .as_ref()
            .and_then(|v| v.get("maximum_context_tokens"))
            .and_then(|v| v.as_u64())
    });

    let memory_bytes = status_json
        .as_ref()
        .and_then(|v| v.pointer("/memory_actual/current_bytes"))
        .and_then(|v| v.as_f64());
    let memory_gb = memory_bytes.map(|b| b / 1e9);
    let memory_limit_gb = status_json
        .as_ref()
        .and_then(|v| v.pointer("/memory_governor/limit_bytes"))
        .and_then(|v| v.as_f64())
        .map(|b| b / 1e9);
    let gpu_share_percent = status_json
        .as_ref()
        .and_then(|v| v.pointer("/gpu_share/percent"))
        .and_then(|v| v.as_f64());
    let memory_pressure = status_json
        .as_ref()
        .and_then(|v| v.get("memory_pressure"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let thermal_state = status_json
        .as_ref()
        .and_then(|v| v.get("thermal_state"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let weights_released =
        detect_weights_released(status_json.as_ref(), memory_bytes);

    let short = model
        .as_ref()
        .and_then(|m| m.rsplit('/').next())
        .unwrap_or("splash");
    let log_path = {
        let p = format!("/tmp/splash-{short}.log");
        if Path::new(&p).exists() {
            Some(p)
        } else {
            None
        }
    };

    let discovered = discovered_early;
    let model_label = model.as_ref().and_then(|mid| {
        discovered
            .iter()
            .find(|m| model_matches(mid, m, tool))
            .map(|m| m.label.clone())
    });

    SplashInfo {
        running: true,
        port,
        weights_released,
        model,
        model_label,
        context_length,
        memory_gb,
        memory_limit_gb,
        gpu_share_percent,
        memory_pressure,
        thermal_state,
        log_path,
        pids: find_splash_pids().ok().filter(|p| !p.is_empty()),
    }
}

/// Prefer `/status.weights` (`released` and not `restoring`); if that object is
/// absent, treat a clearly tiny `memory_actual.current_bytes` as released.
fn detect_weights_released(
    status: Option<&serde_json::Value>,
    memory_bytes: Option<f64>,
) -> bool {
    let Some(status) = status else {
        return false;
    };
    if let Some(weights) = status.get("weights") {
        if weights.is_object() {
            let released = weights
                .get("released")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let restoring = weights
                .get("restoring")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            return released && !restoring;
        }
    }
    // Fallback when older Splash builds omit `weights`.
    match memory_bytes {
        Some(b) if b > 0.0 && b < 4.0e9 => true,
        _ => false,
    }
}

/// Handle splash actions. `model_key` is used for `start` (optional).
pub fn run_action(
    tool: &Tool,
    action_id: &str,
    model_key: Option<&str>,
) -> Result<String, SplashError> {
    let tool = with_effective_paths(tool);
    match action_id {
        "stop" => {
            stop(&tool)?;
            Ok("Splash 服务已停止。".into())
        }
        "start" | "run" => start(&tool, model_key),
        other if other.starts_with("start:") => {
            let key = other.trim_start_matches("start:");
            start(&tool, Some(key))
        }
        other => Err(SplashError::Message(format!(
            "unknown splash action: {other} (use start|stop)"
        ))),
    }
}

pub fn start(tool: &Tool, model_key: Option<&str>) -> Result<String, SplashError> {
    let tool = with_effective_paths(tool);
    let models = discover_models(&tool)?;
    if models.is_empty() {
        return Err(SplashError::Message(no_models_hint(
            tool.models_root.as_deref(),
        )));
    }

    let port = port_of(&tool);
    let current = current_model(port, &tool);

    let spec = match model_key {
        None | Some("") => {
            if let Some(cur) = &current {
                if let Some(m) = models.iter().find(|m| model_matches(cur, m, &tool)) {
                    return Ok(format!(
                        "Splash already running ({}) — pass a model id to switch",
                        m.model
                    ));
                }
                return Ok(format!(
                    "Splash already running ({cur}) — pass a model id to switch"
                ));
            }
            models
                .first()
                .cloned()
                .ok_or_else(|| SplashError::Message("no models".into()))?
        }
        Some(key) => models
            .iter()
            .find(|m| model_key_matches(key, m, &tool))
            .cloned()
            .ok_or_else(|| {
                let ids: Vec<_> = models.iter().map(|m| m.id.as_str()).collect();
                SplashError::Message(format!(
                    "unknown splash model `{key}` (available: {})",
                    ids.join(", ")
                ))
            })?,
    };

    if current
        .as_ref()
        .is_some_and(|c| model_matches(c, &spec, &tool))
    {
        return Ok(format!("Splash already running ({})", spec.model));
    }

    if current.is_some() {
        stop_with_reason(&tool, "switch-model")?;
        thread::sleep(Duration::from_millis(400));
    }

    let binary = resolve_splash_binary(&tool)?;
    let short = spec
        .model
        .rsplit('/')
        .next()
        .unwrap_or(spec.id.as_str())
        .to_string();
    let log_path = format!("/tmp/splash-{short}.log");

    {
        let mut header = File::create(&log_path)
            .map_err(|e| SplashError::Message(format!("truncate log {log_path}: {e}")))?;
        let _ = writeln!(
            header,
            "===== quickbar splash start {} @ {} =====\nsource=quickbar-daemon pid={} parent={} port={} detach=setsid",
            spec.model,
            chrono_like_now(),
            std::process::id(),
            std::os::unix::process::parent_id(),
            port
        );
    }
    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| SplashError::Message(format!("open log {log_path}: {e}")))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| SplashError::Message(format!("clone log: {e}")))?;

    let mut cmd = Command::new(&binary);
    cmd.arg("serve")
        .arg("--port")
        .arg(port.to_string())
        .arg("--model")
        .arg(&spec.model)
        .arg("--model-dir")
        .arg(&spec.model_dir);

    match &spec.mmproj {
        Some(mm) => {
            cmd.arg("--mmproj").arg(mm);
        }
        None => {
            cmd.arg("--language-only");
        }
    }
    if let Some(draft) = &spec.draft_model {
        cmd.arg("--draft-model").arg(draft);
    }
    // Extra API alias for legacy clients (e.g. local/qwen4). Primary id stays --model.
    if let Some(alias) = served_alias_for(&tool, &spec) {
        cmd.arg("--served-model-name").arg(alias);
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err))
        .env("PATH", enriched_path())
        .env("SPLASH_PORT", port.to_string());

    // Own session so Splash survives daemon exit / launcher session cleanup.
    crate::core::detach::detach_session(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| SplashError::Message(format!("spawn `{binary}`: {e}")))?;
    let pid = child.id();
    *MANAGED_PID.lock() = Some(pid);
    let _ = fs::write(PID_FILE, pid.to_string());
    eprintln!(
        "quickbar: spawned splash pid={pid} model={} log={log_path} (setsid)",
        spec.model
    );
    append_log_line(
        &log_path,
        &format!("spawned child_pid={pid} (setsid); waiting for Ready"),
    );

    thread::spawn(move || {
        let status = child.wait();
        eprintln!("quickbar: splash child pid exited: {status:?}");
    });

    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if Instant::now() > deadline {
            let tail = read_log_tail(&log_path, 40);
            let _ = stop_with_reason(&tool, "ready-timeout");
            return Err(SplashError::Message(format!(
                "Splash Ready timeout for {} (log {log_path}).\n{tail}",
                spec.model
            )));
        }

        if !pid_alive(pid)
            && !current_model(port, &tool)
                .as_ref()
                .is_some_and(|c| model_matches(c, &spec, &tool))
        {
            thread::sleep(POLL_INTERVAL);
            if current_model(port, &tool)
                .as_ref()
                .is_some_and(|c| model_matches(c, &spec, &tool))
            {
                return Ok(format!("Splash Ready ({})", spec.model));
            }
            if find_splash_pids().unwrap_or_default().is_empty() {
                let tail = read_log_tail(&log_path, 40);
                return Err(SplashError::Message(format!(
                    "Splash process exited before Ready (log {log_path}).\n{tail}"
                )));
            }
        }

        if current_model(port, &tool)
            .as_ref()
            .is_some_and(|c| model_matches(c, &spec, &tool))
        {
            return Ok(format!("Splash Ready ({})", spec.model));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn stop(tool: &Tool) -> Result<(), SplashError> {
    stop_with_reason(tool, "explicit")
}

fn stop_with_reason(tool: &Tool, reason: &str) -> Result<(), SplashError> {
    let port = port_of(tool);
    let model = current_model(port, tool);
    if let Some(m) = &model {
        let short = m.rsplit('/').next().unwrap_or("splash");
        let log_path = format!("/tmp/splash-{short}.log");
        append_log_line(
            &log_path,
            &format!(
                "===== quickbar splash stop ({reason}) @ {} =====\nsource=quickbar-daemon pid={}",
                chrono_like_now(),
                std::process::id()
            ),
        );
    }
    eprintln!(
        "quickbar: stopping splash ({reason}) model={:?} daemon_pid={}",
        model,
        std::process::id()
    );

    let mut pids = find_splash_pids().unwrap_or_default();
    if let Some(pid) = MANAGED_PID.lock().take() {
        pids.push(pid);
    }
    if let Ok(raw) = fs::read_to_string(PID_FILE) {
        if let Ok(pid) = raw.trim().parse::<u32>() {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids.dedup();

    for pid in &pids {
        let _ = signal_pid(*pid, false);
    }

    for _ in 0..20 {
        if current_model(port, tool).is_none() && !http_up(port) {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }

    let remaining = find_splash_pids().unwrap_or_default();
    for pid in remaining {
        let _ = signal_pid(pid, true);
    }
    thread::sleep(Duration::from_millis(500));

    let _ = fs::remove_file(PID_FILE);
    *MANAGED_PID.lock() = None;

    if http_up(port) {
        return Err(SplashError::Message(
            "Splash still responding after stop attempts".into(),
        ));
    }
    Ok(())
}

fn model_matches(api_or_key: &str, spec: &SplashModel, tool: &Tool) -> bool {
    model_key_matches(api_or_key, spec, tool)
}

fn model_key_matches(key: &str, spec: &SplashModel, tool: &Tool) -> bool {
    let k = key.trim();
    if k.eq_ignore_ascii_case(&spec.id)
        || k.eq_ignore_ascii_case(&spec.model)
        || k.eq_ignore_ascii_case(&spec.label)
        || spec.model.eq_ignore_ascii_case(&format!("local/{k}"))
        || spec
            .model
            .rsplit('/')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case(k))
    {
        return true;
    }
    // Accept configured served aliases (e.g. local/qwen4 → qwen4-35b-a3b).
    if let Some(alias) = served_alias_for(tool, spec) {
        if k.eq_ignore_ascii_case(&alias)
            || alias.eq_ignore_ascii_case(&format!("local/{k}"))
            || alias
                .rsplit('/')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(k))
        {
            return true;
        }
    }
    false
}

/// Look up `served_aliases` by slug id, `local/<slug>`, or label.
fn served_alias_for(tool: &Tool, spec: &SplashModel) -> Option<String> {
    let map = &tool.served_aliases;
    if map.is_empty() {
        return None;
    }
    let keys = [
        spec.id.as_str(),
        spec.model.as_str(),
        spec.model.strip_prefix("local/").unwrap_or(""),
        spec.label.as_str(),
    ];
    for key in keys {
        if key.is_empty() {
            continue;
        }
        if let Some(v) = map.get(key) {
            let alias = v.trim();
            if !alias.is_empty() {
                return Some(alias.to_string());
            }
        }
    }
    None
}

fn slugify_dir_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Strip trailing quantization tags like `-Q8`, `-Q4_K_M`, `-UD-Q8_K_L`.
fn strip_quant_suffix(name: &str) -> String {
    let mut parts: Vec<&str> = name.split('-').collect();
    while let Some(last) = parts.last() {
        if looks_like_quant(last) {
            parts.pop();
        } else {
            break;
        }
    }
    if parts.is_empty() {
        name.to_string()
    } else {
        parts.join("-")
    }
}

fn looks_like_quant(s: &str) -> bool {
    let u = s.to_ascii_uppercase();
    if u == "UD" {
        return true;
    }
    if let Some(rest) = u.strip_prefix("UD") {
        if rest.is_empty() {
            return true;
        }
        // UD-Q8_K_L might be one token if somehow joined
        return looks_like_quant(rest.trim_start_matches(|c| c == '-' || c == '_'));
    }
    u.starts_with('Q')
        && u.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

fn dir_has_weight_gguf(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.filter_map(|e| e.ok())
        .any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.ends_with(".gguf") && !name.starts_with("mmproj")
        })
}

fn find_mmproj(dir: &Path) -> Option<PathBuf> {
    let mut matches: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| {
                    let lower = n.to_ascii_lowercase();
                    lower.starts_with("mmproj") && lower.ends_with(".gguf")
                })
                .unwrap_or(false)
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

fn find_draft_snapshot(draft_root: &Path, dir_label: &str) -> Option<PathBuf> {
    let base = strip_quant_suffix(dir_label);
    let needle = format!("{base}-DFlash2");
    let Ok(rd) = fs::read_dir(draft_root) else {
        return None;
    };

    let mut candidates: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.contains(&needle))
                .unwrap_or(false)
        })
        .collect();
    candidates.sort();
    // Prefer incoai org if present.
    candidates.sort_by_key(|p| {
        let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if n.contains("models--incoai--") {
            0
        } else {
            1
        }
    });

    let repo = candidates.into_iter().next()?;
    let snapshots = repo.join("snapshots");
    let mut snaps: Vec<PathBuf> = fs::read_dir(&snapshots)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    snaps.sort();
    // Prefer the lexicographically last snapshot hash (usually the only one).
    snaps.pop()
}

fn resolve_splash_binary(tool: &Tool) -> Result<String, SplashError> {
    let name = tool.binary.as_deref().unwrap_or("splash");
    if Path::new(name).is_file() {
        return Ok(name.to_string());
    }
    for dir in enriched_path().split(':') {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_file() {
            return Ok(candidate.to_string_lossy().into_owned());
        }
    }
    Err(SplashError::Message(format!(
        "未安装 splash（找不到 `{name}`）。可在设置里安装，或执行：brew install incoai/tap/splash"
    )))
}

fn current_model(port: u16, tool: &Tool) -> Option<String> {
    let body = http_get_noproxy(
        &format!("http://127.0.0.1:{port}/v1/models"),
        Duration::from_secs(2),
    )
    .ok()?;
    let discovered = discover_models(tool).unwrap_or_default();
    extract_primary_model_id(&body, &discovered)
}

fn http_up(port: u16) -> bool {
    http_get_noproxy(
        &format!("http://127.0.0.1:{port}/v1/models"),
        Duration::from_secs(1),
    )
    .is_ok()
}

fn http_get_noproxy(url: &str, timeout: Duration) -> Result<String, String> {
    let url = url.strip_prefix("http://").ok_or("only http supported")?;
    let (hostport, path) = match url.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (url, "/".to_string()),
    };
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| format!("resolve failed: {hostport}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;

    let host = hostport;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (header, body) = text.split_once("\r\n\r\n").ok_or("bad http response")?;
    let status = header.lines().next().unwrap_or("");
    if !status.contains("200") {
        return Err(format!("http status: {status}"));
    }
    Ok(body.trim().to_string())
}

/// Prefer a `/v1/models` id that matches a discovered primary model, so
/// `--served-model-name` aliases do not become the reported "current" model.
fn extract_primary_model_id(body: &str, discovered: &[SplashModel]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let arr = v.get("data")?.as_array()?;
    for item in arr {
        let Some(id) = item.get("id").and_then(|x| x.as_str()) else {
            continue;
        };
        if discovered.iter().any(|m| {
            m.model.eq_ignore_ascii_case(id)
                || m.id.eq_ignore_ascii_case(id)
                || m.model.eq_ignore_ascii_case(&format!("local/{id}"))
                || id.eq_ignore_ascii_case(&format!("local/{}", m.id))
        }) {
            return Some(id.to_string());
        }
    }
    arr.first()?
        .get("id")?
        .as_str()
        .map(|s| s.to_string())
}

fn extract_context_length(body: &str) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let first = v.get("data")?.as_array()?.first()?;
    first
        .get("context_length")
        .or_else(|| first.get("max_model_len"))
        .and_then(|x| x.as_u64())
}

fn find_splash_pids() -> Result<Vec<u32>, String> {
    let output = Command::new("pgrep")
        .args([
            "-f",
            r"splash serve|splash serve-native|server\.server.*--model local/",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() && output.stdout.is_empty() {
        return Ok(vec![]);
    }
    let mut pids = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Ok(pid) = line.trim().parse::<u32>() {
            if pid != std::process::id() {
                pids.push(pid);
            }
        }
    }
    Ok(pids)
}

fn signal_pid(pid: u32, kill: bool) -> Result<(), String> {
    let sig = if kill { "-9" } else { "-TERM" };
    let status = Command::new("kill")
        .args([sig, &pid.to_string()])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() || !pid_alive(pid) {
        Ok(())
    } else {
        Err(format!("kill {pid} failed"))
    }
}

fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn read_log_tail(path: &str, lines: usize) -> String {
    let Ok(content) = fs::read_to_string(path) else {
        return String::new();
    };
    let all: Vec<&str> = content.lines().collect();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n")
}

fn enriched_path() -> String {
    crate::core::platform::enriched_path()
}

fn chrono_like_now() -> String {
    Command::new("date")
        .arg("+%Y-%m-%d %H:%M:%S")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "now".into())
}

fn append_log_line(path: &str, line: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(test)]
mod discover_cache_tests {
    use super::*;
    use crate::core::registry::{Tool, ToolType};
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;
    use std::time::{Duration, SystemTime};

    static CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn sample_tool(root: &Path) -> Tool {
        Tool {
            id: "splash".into(),
            name: "Splash".into(),
            group: None,
            icon: None,
            tool_type: ToolType::Builtin,
            plugin: Some("splash".into()),
            port: Some(11435),
            binary: None,
            models_root: Some(root.to_string_lossy().into_owned()),
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![],
            status: None,
            runtime: None,
            entry: None,
            permissions: None,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: None,
            source: Default::default(),
        }
    }

    fn write_model_dir(root: &Path, name: &str) {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("weights.gguf"), b"gguf").unwrap();
    }

    #[test]
    fn discover_models_reuses_mtime_cache() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap();
        // Prefer YAML models_root over ambient env/prefs from the host machine.
        let prev_env = std::env::var_os("QUICKBAR_SPLASH_MODELS_ROOT");
        std::env::remove_var("QUICKBAR_SPLASH_MODELS_ROOT");
        let tmp = std::env::temp_dir().join(format!(
            "quickbar-discover-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        write_model_dir(&tmp, "Demo-Model");

        invalidate_discover_cache();
        DISCOVER_SCAN_COUNT.store(0, Ordering::SeqCst);

        let tool = sample_tool(&tmp);
        // Bypass prefs by setting env to our temp root for the duration of the test.
        std::env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", &tmp);
        let first = discover_models(&tool).expect("first scan");
        assert_eq!(first.len(), 1, "models={:?}", first.iter().map(|m| &m.id).collect::<Vec<_>>());
        assert_eq!(DISCOVER_SCAN_COUNT.load(Ordering::SeqCst), 1);

        let second = discover_models(&tool).expect("cached scan");
        assert_eq!(second.len(), 1);
        assert_eq!(
            DISCOVER_SCAN_COUNT.load(Ordering::SeqCst),
            1,
            "unchanged mtime must not rescan"
        );

        invalidate_discover_cache();
        let third = discover_models(&tool).expect("after invalidate");
        assert_eq!(third.len(), 1);
        assert_eq!(DISCOVER_SCAN_COUNT.load(Ordering::SeqCst), 2);

        // New subdirectory changes models_root mtime → cache miss.
        std::thread::sleep(Duration::from_millis(20));
        write_model_dir(&tmp, "Another-Model");
        let fourth = discover_models(&tool).expect("after new model dir");
        assert_eq!(fourth.len(), 2);
        assert_eq!(DISCOVER_SCAN_COUNT.load(Ordering::SeqCst), 3);

        let _ = fs::remove_dir_all(&tmp);
        invalidate_discover_cache();
        if let Some(v) = prev_env {
            std::env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", v);
        } else {
            std::env::remove_var("QUICKBAR_SPLASH_MODELS_ROOT");
        }
    }
}
