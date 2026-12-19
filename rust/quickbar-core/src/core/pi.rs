//! Detect and configure the `pi` coding agent to use Splash as a provider.

#[cfg(not(test))]
use crate::core::platform::enriched_path;
use crate::core::plugin::ModelListing;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const PI_SCHEMA: &str = "https://pi.dev/schemas/models.schema.json";
pub const ENV_PI_DIR: &str = "PI_CODING_AGENT_DIR";
pub const DEFAULT_CONTEXT_WINDOW: u64 = 262_144;
pub const LARGE_CONTEXT_WINDOW: u64 = 1_048_576;
pub const DEFAULT_MAX_TOKENS: u64 = 32_768;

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
pub struct PiStatus {
    pub pi: BinaryProbe,
    pub config_dir: String,
    pub config_dir_source: String,
    pub models_path: String,
    pub models_exists: bool,
    pub splash_configured: bool,
    pub splash_model_count: usize,
    pub splash_model_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiConfigureResult {
    pub ok: bool,
    pub message: String,
    pub models_path: String,
    pub created: bool,
    pub backed_up: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
    pub model_ids: Vec<String>,
    pub changed: bool,
    pub status: PiStatus,
}

#[cfg(not(test))]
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

/// True when `program` is the `pi` CLI (bare name or path ending in `pi`).
pub fn program_looks_like_pi(program: &OsStr) -> bool {
    Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|n| n == "pi" || n.eq_ignore_ascii_case("pi.exe"))
        .unwrap_or(false)
}

/// Build a `pi` process. Tests may inspect argv; spawning is rejected separately.
pub fn pi_command(bin: impl AsRef<OsStr>) -> Command {
    Command::new(bin.as_ref())
}

/// Panic in unit tests if a real `pi` process would be spawned.
pub fn guard_no_real_pi(cmd: &Command) {
    #[cfg(test)]
    {
        if program_looks_like_pi(cmd.get_program()) {
            panic!(
                "测试环境禁止调用真实 pi（program={}）",
                cmd.get_program().to_string_lossy()
            );
        }
    }
    #[cfg(not(test))]
    {
        let _ = cmd;
    }
}

#[cfg(not(test))]
fn run_version(bin: &Path) -> Option<String> {
    let mut cmd = pi_command(bin);
    cmd.arg("--version").env("PATH", enriched_path());
    guard_no_real_pi(&cmd);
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

pub fn probe_pi() -> BinaryProbe {
    #[cfg(test)]
    {
        return probe_pi_for_tests();
    }
    #[cfg(not(test))]
    {
        probe_pi_live()
    }
}

#[cfg(not(test))]
fn probe_pi_live() -> BinaryProbe {
    let Some(path) = which_in_enriched("pi") else {
        return BinaryProbe {
            found: false,
            path: None,
            version: None,
        };
    };
    BinaryProbe {
        found: true,
        version: run_version(&path),
        path: Some(path.to_string_lossy().into_owned()),
    }
}

/// Test probe never consults PATH / Homebrew / nvm and never runs `pi --version`.
#[cfg(test)]
fn probe_pi_for_tests() -> BinaryProbe {
    if let Ok(v) = env::var("QUICKBAR_AGENT_PROBE_PI") {
        let lower = v.to_ascii_lowercase();
        if lower == "missing" || lower == "not_installed" {
            return BinaryProbe {
                found: false,
                path: None,
                version: None,
            };
        }
        if lower == "installed" || lower == "available" {
            return BinaryProbe {
                found: true,
                path: Some("pi".into()),
                version: Some("fixture".into()),
            };
        }
    }
    // List/chat fixtures imply a fake installed agent without a host binary.
    if env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE").is_some()
        || env::var_os("QUICKBAR_PI_CHAT_FIXTURE").is_some()
    {
        return BinaryProbe {
            found: true,
            path: Some("pi".into()),
            version: Some("fixture".into()),
        };
    }
    BinaryProbe {
        found: false,
        path: None,
        version: None,
    }
}

/// Resolve pi agent config directory: `PI_CODING_AGENT_DIR` or `~/.pi/agent`.
pub fn resolve_config_dir() -> (PathBuf, &'static str) {
    if let Ok(v) = env::var(ENV_PI_DIR) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return (PathBuf::from(trimmed), "env");
        }
    }
    #[cfg(test)]
    {
        return (test_fallback_pi_dir(), "test");
    }
    #[cfg(not(test))]
    {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        (home.join(".pi").join("agent"), "default")
    }
}

#[cfg(test)]
fn test_fallback_pi_dir() -> PathBuf {
    use std::sync::OnceLock;
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = env::temp_dir().join(format!("qb-test-pi-agent-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

pub fn models_json_path() -> PathBuf {
    resolve_config_dir().0.join("models.json")
}

fn read_models_doc(path: &Path) -> Result<Option<Value>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(&raw).map_err(|e| {
        format!(
            "{} 不是合法 JSON，已拒绝覆盖以免损坏配置：{e}",
            path.display()
        )
    })
}

fn splash_model_ids_from_doc(doc: &Value) -> Vec<String> {
    doc.pointer("/providers/splash/models")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn status() -> PiStatus {
    let pi = probe_pi();
    let (dir, source) = resolve_config_dir();
    let models_path = dir.join("models.json");
    let models_exists = models_path.is_file();
    let mut splash_configured = false;
    let mut splash_model_ids = Vec::new();
    let mut error = None;

    if models_exists {
        match read_models_doc(&models_path) {
            Ok(Some(doc)) => {
                splash_configured = doc
                    .pointer("/providers/splash")
                    .map(|v| v.is_object())
                    .unwrap_or(false);
                splash_model_ids = splash_model_ids_from_doc(&doc);
            }
            Ok(None) => {}
            Err(e) => error = Some(e),
        }
    }

    PiStatus {
        pi,
        config_dir: dir.to_string_lossy().into_owned(),
        config_dir_source: source.into(),
        models_path: models_path.to_string_lossy().into_owned(),
        models_exists,
        splash_configured,
        splash_model_count: splash_model_ids.len(),
        splash_model_ids,
        error,
    }
}

fn default_context_window(model_id: &str, label: &str) -> u64 {
    let hay = format!("{model_id} {label}").to_ascii_lowercase();
    if hay.contains("qwen4") || hay.contains("1m") || hay.contains("1048576") {
        LARGE_CONTEXT_WINDOW
    } else {
        DEFAULT_CONTEXT_WINDOW
    }
}

fn splash_display_name(label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        "Splash model (Splash)".into()
    } else if trimmed.contains("(Splash)") {
        trimmed.to_string()
    } else {
        format!("{trimmed} (Splash)")
    }
}

fn pi_model_id(listing: &ModelListing) -> &str {
    // Panel listing.id is the short slug; pi / Splash API id is listing.model (`local/...`).
    if listing.model.starts_with("local/") {
        listing.model.as_str()
    } else if listing.id.starts_with("local/") {
        listing.id.as_str()
    } else {
        listing.model.as_str()
    }
}

fn build_model_entry(listing: &ModelListing, prior: Option<&Value>) -> Value {
    let mut obj = prior
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let id = pi_model_id(listing);
    obj.insert("id".into(), json!(id));
    obj.insert("name".into(), json!(splash_display_name(&listing.label)));
    obj.insert("reasoning".into(), json!(true));
    obj.entry("thinkingLevelMap".to_string())
        .or_insert_with(|| json!({ "off": "none" }));
    obj.insert("input".into(), json!(["text", "image"]));
    if !obj.contains_key("contextWindow") {
        obj.insert(
            "contextWindow".into(),
            json!(default_context_window(id, &listing.label)),
        );
    }
    obj.insert("maxTokens".into(), json!(DEFAULT_MAX_TOKENS));
    let compat = obj
        .entry("compat".to_string())
        .or_insert_with(|| json!({}));
    if let Some(map) = compat.as_object_mut() {
        map.insert("supportsMidConvoSystemMessages".into(), json!(true));
    }

    Value::Object(obj)
}

fn build_splash_provider(port: u16, models: &[ModelListing], prior: Option<&Value>) -> Value {
    let mut provider = prior
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    provider.insert("name".into(), json!("Splash (local)"));
    provider.insert(
        "baseUrl".into(),
        json!(format!("http://127.0.0.1:{port}/v1")),
    );
    provider.insert("api".into(), json!("openai-completions"));
    provider.insert("apiKey".into(), json!("local"));

    let prior_models: Vec<Value> = prior
        .and_then(|v| v.get("models"))
        .and_then(|m| m.as_array())
        .cloned()
        .unwrap_or_default();

    let built: Vec<Value> = models
        .iter()
        .map(|listing| {
            let want = pi_model_id(listing);
            let old = prior_models.iter().find(|m| {
                m.get("id")
                    .and_then(|x| x.as_str())
                    .map(|id| id == want)
                    .unwrap_or(false)
            });
            build_model_entry(listing, old)
        })
        .collect();
    provider.insert("models".into(), Value::Array(built));
    Value::Object(provider)
}

fn empty_root() -> Value {
    json!({
        "$schema": PI_SCHEMA,
        "providers": {}
    })
}

fn ensure_providers_object(root: &mut Value) -> Result<&mut Map<String, Value>, String> {
    if root.get("providers").is_none() {
        root.as_object_mut()
            .ok_or_else(|| "models.json 根节点必须是对象".to_string())?
            .insert("providers".into(), json!({}));
    }
    let providers = root
        .get_mut("providers")
        .ok_or_else(|| "models.json 缺少 providers".to_string())?;
    if !providers.is_object() {
        return Err("models.json 的 providers 必须是对象，已拒绝修改".into());
    }
    providers
        .as_object_mut()
        .ok_or_else(|| "models.json providers 无效".to_string())
}

fn backup_path_for(models_path: &Path) -> PathBuf {
    models_path.with_extension("json.quickbar.bak")
}

fn timestamped_backup_path(models_path: &Path) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = models_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("models.json");
    models_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{stem}.quickbar.bak.{ts}"))
}

fn atomic_write_json(path: &Path, doc: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let tmp = path.with_extension("json.quickbar.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("写临时文件失败：{e}"))?;
        let body = serde_json::to_vec_pretty(doc).map_err(|e| format!("序列化失败：{e}"))?;
        f.write_all(&body).map_err(|e| format!("写临时文件失败：{e}"))?;
        f.write_all(b"\n").map_err(|e| format!("写临时文件失败：{e}"))?;
        f.sync_all().ok();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("原子替换失败：{e}")
    })?;
    Ok(())
}

/// Configure `providers.splash` from discovered Splash models. Preserves other providers.
pub fn configure(port: u16, models: &[ModelListing]) -> Result<PiConfigureResult, String> {
    if models.is_empty() {
        return Err(
            "没有发现可用的 Splash 模型；请先在设置里选择模型目录并确认能扫到模型".into(),
        );
    }

    let models_path = models_json_path();
    let existed = models_path.is_file();
    let prior_raw = if existed {
        Some(fs::read_to_string(&models_path).map_err(|e| format!("读取失败：{e}"))?)
    } else {
        None
    };

    let mut root = match read_models_doc(&models_path)? {
        Some(v) => v,
        None => empty_root(),
    };
    if !root.is_object() {
        return Err("models.json 根节点必须是对象，已拒绝覆盖".into());
    }
    if root.get("$schema").and_then(|s| s.as_str()).is_none() {
        if let Some(obj) = root.as_object_mut() {
            obj.insert("$schema".into(), json!(PI_SCHEMA));
        }
    }

    let prior_splash = root.pointer("/providers/splash").cloned();
    let new_splash = build_splash_provider(port, models, prior_splash.as_ref());
    {
        let providers = ensure_providers_object(&mut root)?;
        providers.insert("splash".into(), new_splash);
    }

    let new_raw = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n";
    let changed = prior_raw.as_deref() != Some(new_raw.as_str());

    let mut backed_up = false;
    let mut backup_path = None;
    if existed && changed {
        let bak = backup_path_for(&models_path);
        // Keep a rolling primary bak; if that already differs and exists, also stamp a copy.
        if bak.is_file() {
            let stamped = timestamped_backup_path(&models_path);
            let _ = fs::copy(&bak, &stamped);
        }
        fs::copy(&models_path, &bak).map_err(|e| format!("备份失败：{e}"))?;
        backed_up = true;
        backup_path = Some(bak.to_string_lossy().into_owned());
    }

    if changed {
        atomic_write_json(&models_path, &root)?;
    }

    let model_ids: Vec<String> = models
        .iter()
        .map(|m| pi_model_id(m).to_string())
        .collect();
    let created = !existed;
    let message = if !changed {
        format!("已是最新（{} 个 Splash 模型），未改写 {}", model_ids.len(), models_path.display())
    } else if created {
        format!(
            "已新建 {}，写入 {} 个 Splash 模型",
            models_path.display(),
            model_ids.len()
        )
    } else {
        format!(
            "已更新 providers.splash（{} 个模型）→ {}",
            model_ids.len(),
            models_path.display()
        )
    };

    Ok(PiConfigureResult {
        ok: true,
        message,
        models_path: models_path.to_string_lossy().into_owned(),
        created,
        backed_up,
        backup_path,
        model_ids,
        changed,
        status: status(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn listing(api_id: &str, label: &str) -> ModelListing {
        let slug = api_id.strip_prefix("local/").unwrap_or(api_id);
        ModelListing {
            id: slug.into(),
            model: api_id.into(),
            label: label.into(),
            model_dir: "/tmp/models".into(),
            available: true,
            has_mmproj: true,
            has_draft: false,
            active: false,
            mmproj: None,
            draft_model: None,
        }
    }

    fn with_temp_pi_dir<F: FnOnce(&Path)>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = tempfile_dir();
        env::set_var(ENV_PI_DIR, &dir);
        f(&dir);
        env::remove_var(ENV_PI_DIR);
        let _ = fs::remove_dir_all(&dir);
    }

    fn tempfile_dir() -> PathBuf {
        let mut p = env::temp_dir();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        p.push(format!("quickbar-pi-test-{ts}"));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn creates_new_config_when_missing() {
        with_temp_pi_dir(|dir| {
            let models = vec![listing("local/qwen4-35b-a3b", "Qwen4 35B-A3B")];
            let r = configure(11435, &models).unwrap();
            assert!(r.ok);
            assert!(r.created);
            assert!(r.changed);
            let path = dir.join("models.json");
            assert!(path.is_file());
            let doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(
                doc["providers"]["splash"]["baseUrl"],
                "http://127.0.0.1:11435/v1"
            );
            assert_eq!(doc["providers"]["splash"]["models"][0]["id"], "local/qwen4-35b-a3b");
            assert_eq!(
                doc["providers"]["splash"]["models"][0]["contextWindow"],
                LARGE_CONTEXT_WINDOW
            );
        });
    }

    #[test]
    fn merges_without_dropping_other_providers() {
        with_temp_pi_dir(|dir| {
            let path = dir.join("models.json");
            let initial = json!({
                "$schema": PI_SCHEMA,
                "providers": {
                    "ollama": {
                        "name": "Ollama (local)",
                        "baseUrl": "http://localhost:11434/v1",
                        "api": "openai-completions",
                        "apiKey": "ollama",
                        "models": [{ "id": "qwen4:35b-a3b", "name": "Qwen4" }]
                    },
                    "splash": {
                        "name": "Splash (local)",
                        "baseUrl": "http://127.0.0.1:11435/v1",
                        "api": "openai-completions",
                        "apiKey": "local",
                        "models": [{
                            "id": "local/old",
                            "name": "Old (Splash)",
                            "customKeep": true,
                            "contextWindow": 111
                        }]
                    },
                    "deepseek": { "name": "DeepSeek", "apiKey": "x" }
                }
            });
            fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

            let models = vec![
                listing("local/qwen4-35b-a3b", "Qwen4 35B-A3B"),
                listing("local/qwen3.8-27b-q8", "Qwen3.8 27B Q8"),
            ];
            let r = configure(11435, &models).unwrap();
            assert!(r.ok);
            assert!(r.backed_up);
            let doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert!(doc["providers"]["ollama"].is_object());
            assert!(doc["providers"]["deepseek"].is_object());
            assert_eq!(doc["providers"]["ollama"]["models"][0]["id"], "qwen4:35b-a3b");
            let splash_models = doc["providers"]["splash"]["models"].as_array().unwrap();
            assert_eq!(splash_models.len(), 2);
            assert_eq!(splash_models[0]["id"], "local/qwen4-35b-a3b");
            assert_eq!(splash_models[1]["contextWindow"], DEFAULT_CONTEXT_WINDOW);
            // old model not in discovery list is dropped from splash models
            assert!(splash_models.iter().all(|m| m["id"] != "local/old"));
        });
    }

    #[test]
    fn idempotent_second_run_no_rewrite() {
        with_temp_pi_dir(|_dir| {
            let models = vec![listing("local/qwen3.8-27b-q8", "Qwen3.8 27B Q8")];
            let r1 = configure(11435, &models).unwrap();
            assert!(r1.changed);
            let r2 = configure(11435, &models).unwrap();
            assert!(!r2.changed);
            assert!(!r2.backed_up);
            assert!(r2.message.contains("已是最新"));
        });
    }

    #[test]
    fn invalid_json_refuses_overwrite() {
        with_temp_pi_dir(|dir| {
            let path = dir.join("models.json");
            fs::write(&path, "{ not json").unwrap();
            let before = fs::read_to_string(&path).unwrap();
            let err = configure(11435, &[listing("local/x", "X")]).unwrap_err();
            assert!(err.contains("合法 JSON") || err.contains("JSON"));
            let after = fs::read_to_string(&path).unwrap();
            assert_eq!(before, after);
        });
    }

    #[test]
    fn preserves_prior_context_window_on_same_id() {
        with_temp_pi_dir(|dir| {
            let path = dir.join("models.json");
            let initial = json!({
                "$schema": PI_SCHEMA,
                "providers": {
                    "splash": {
                        "name": "Splash (local)",
                        "baseUrl": "http://127.0.0.1:11435/v1",
                        "api": "openai-completions",
                        "apiKey": "local",
                        "models": [{
                            "id": "local/qwen3.8-27b-q8",
                            "name": "Custom name",
                            "contextWindow": 999999,
                            "extraField": "keep-me"
                        }]
                    }
                }
            });
            fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();
            let r = configure(11435, &[listing("local/qwen3.8-27b-q8", "Qwen3.8 27B Q8")]).unwrap();
            assert!(r.ok);
            let doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            let m = &doc["providers"]["splash"]["models"][0];
            assert_eq!(m["contextWindow"], 999999);
            assert_eq!(m["extraField"], "keep-me");
            assert_eq!(m["name"], "Qwen3.8 27B Q8 (Splash)");
        });
    }

    #[test]
    fn pi_command_records_program_without_spawning() {
        let cmd = pi_command("pi");
        assert_eq!(cmd.get_program(), "pi");
        assert!(program_looks_like_pi(cmd.get_program()));
    }

    #[test]
    #[should_panic(expected = "测试环境禁止调用真实 pi")]
    fn spawning_real_pi_panics_in_tests() {
        let mut cmd = pi_command("pi");
        cmd.arg("--version");
        guard_no_real_pi(&cmd);
        let _ = cmd.output();
    }

    #[test]
    fn probe_pi_ignores_host_install_without_fixture() {
        let _guard = ENV_LOCK.lock().unwrap();
        let prev = env::var_os("QUICKBAR_AGENT_PROBE_PI");
        let prev_models = env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let prev_chat = env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        env::remove_var("QUICKBAR_AGENT_PROBE_PI");
        env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        env::remove_var("QUICKBAR_PI_CHAT_FIXTURE");
        let probe = probe_pi();
        assert!(!probe.found, "tests must not treat a host pi install as present");
        match prev {
            Some(v) => env::set_var("QUICKBAR_AGENT_PROBE_PI", v),
            None => env::remove_var("QUICKBAR_AGENT_PROBE_PI"),
        }
        match prev_models {
            Some(v) => env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE"),
        }
        match prev_chat {
            Some(v) => env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
    }

    #[test]
    fn resolve_config_dir_does_not_use_real_home_in_tests() {
        let _guard = ENV_LOCK.lock().unwrap();
        let prev = env::var_os(ENV_PI_DIR);
        env::remove_var(ENV_PI_DIR);
        let (dir, source) = resolve_config_dir();
        assert_eq!(source, "test");
        if let Some(home) = env::var_os("HOME") {
            let real = PathBuf::from(home).join(".pi").join("agent");
            assert_ne!(dir, real, "tests must not read ~/.pi/agent");
        }
        match prev {
            Some(v) => env::set_var(ENV_PI_DIR, v),
            None => env::remove_var(ENV_PI_DIR),
        }
    }
}
