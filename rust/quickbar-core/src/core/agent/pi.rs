//! Pi coding-agent adapter: `pi --list-models` + `pi --print`.
//!
//! Quickbar does not store cloud API keys; Pi uses its own config
//! (`~/.pi/agent/models.json`, env vars such as `DASHSCOPE_API_KEY`).

use super::cli_adapter::CliAgentAdapter;
use super::config::{effort_options_for_model, provider_config_from_prefs, ProviderConfig};
use super::descriptor::{AgentCatalog, AgentDescriptor, DetectStatus};
use super::process::{run_command_with_timeout, LIST_MODELS_TIMEOUT};
use super::provider::{AgentProvider, ProviderProbe, ProviderTestResult};
use super::types::{
    pi_storage_label, title_case_provider, AgentModel, AgentProviderMeta, ModelLocality,
};
use crate::core::pi::{guard_no_real_pi, pi_command, probe_pi};
use crate::core::platform::enriched_path;
use crate::core::prefs::Prefs;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const COMPLETE_TIMEOUT_SECS: u64 = 120;

/// Whether the Pi agent is enabled in prefs (default: true when unset).
pub fn pi_enabled_in_prefs(prefs: &Prefs) -> bool {
    provider_config_from_prefs(prefs, "pi").is_enabled()
}

#[derive(Debug, Default, Clone)]
pub struct PiAgentProvider;

impl PiAgentProvider {
    pub fn new() -> Self {
        Self
    }

    fn adapter() -> CliAgentAdapter {
        CliAgentAdapter::new("pi")
    }

    fn prefs_config() -> ProviderConfig {
        provider_config_from_prefs(&Prefs::load(), "pi")
    }

    /// Parse `pi --list-models` table stdout into [`AgentModel`] rows.
    pub fn parse_list_models_output(stdout: &str) -> Vec<AgentModel> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("provider") && lower.contains("model") {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let Some(provider) = parts.next() else {
                continue;
            };
            let Some(model) = parts.next() else {
                continue;
            };
            if provider.contains('/') || model.is_empty() {
                continue;
            }
            let context = parts.next().map(|s| s.to_string());
            let group = title_case_provider(provider);
            let locality = ModelLocality::infer_from_nested_provider(provider);
            out.push(AgentModel {
                id: pi_storage_label(provider, model),
                label: format!("{group}/{model}"),
                agent_id: "pi".into(),
                nested_provider: provider.to_string(),
                model: model.to_string(),
                locality,
                available: true,
                group: Some(group),
                detail: Some(format!(
                    "Pi · {} · {}",
                    title_case_provider(provider),
                    locality.label_zh()
                )),
                context,
            });
        }
        out
    }

    pub fn run_list_models_cli() -> Result<String, String> {
        if let Ok(fixture) = std::env::var("QUICKBAR_PI_LIST_MODELS_FIXTURE") {
            let path = PathBuf::from(fixture.trim());
            return fs::read_to_string(&path)
                .map_err(|e| format!("read QUICKBAR_PI_LIST_MODELS_FIXTURE: {e}"));
        }
        let probe = probe_pi();
        let bin = probe
            .path
            .ok_or_else(|| "未找到 pi（请安装 pi 或检查 PATH / nvm）".to_string())?;
        let mut cmd = pi_command(&bin);
        cmd.arg("--list-models")
            .env("PATH", enriched_path())
            .env("PI_OFFLINE", "1");
        guard_no_real_pi(&cmd);
        let (code, stdout, stderr) = run_command_with_timeout(cmd, LIST_MODELS_TIMEOUT)
            .map_err(|e| format!("pi --list-models 失败: {e}"))?;
        if code != 0 {
            return Err(format!(
                "pi --list-models exit {}: {}",
                code,
                stderr.trim()
            ));
        }
        Ok(stdout)
    }

    fn write_system_snapshot(system: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join("quickbar-agent");
        fs::create_dir_all(&dir).map_err(|e| format!("pi temp dir: {e}"))?;
        let path = dir.join(format!("system-{}.md", std::process::id()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true).mode(0o600);
            let mut f = opts
                .open(&path)
                .map_err(|e| format!("create pi snapshot: {e}"))?;
            f.write_all(system.as_bytes())
                .map_err(|e| format!("write pi snapshot: {e}"))?;
        }
        #[cfg(not(unix))]
        {
            let mut f = fs::File::create(&path).map_err(|e| format!("create pi snapshot: {e}"))?;
            f.write_all(system.as_bytes())
                .map_err(|e| format!("write pi snapshot: {e}"))?;
        }
        Ok(path)
    }

    fn sanitize_stderr(err: &str) -> String {
        let truncated: String = err.chars().take(240).collect();
        let mut out = truncated;
        for needle in ["sk-", "api_key", "apiKey", "Bearer ", "Authorization:"] {
            if let Some(idx) = out.to_ascii_lowercase().find(&needle.to_ascii_lowercase()) {
                out = format!("{}[redacted]", &out[..idx]);
                break;
            }
        }
        out
    }

    fn map_cli_error(provider: &str, model: &str, stderr: &str, code: i32) -> String {
        let msg = Self::sanitize_stderr(stderr.trim());
        let lower = msg.to_ascii_lowercase();
        if lower.contains("api key")
            || lower.contains("apikey")
            || lower.contains("unauthorized")
            || lower.contains("401")
            || lower.contains("missing key")
        {
            return format!(
                "Pi 模型 {provider}/{model} 缺少有效密钥：请在 pi 中配置该 provider 的凭证（Quickbar 不保存 API key）"
            );
        }
        if lower.contains("not found") || lower.contains("unknown model") {
            return format!("Pi 模型不存在：{provider}/{model}。请运行 pi --list-models 确认后重选");
        }
        format!("pi exit {code}: {msg}")
    }

    /// Build argv for unit tests (no spawn).
    pub fn complete_argv_for_test(
        provider: &str,
        model: &str,
        snapshot: &Path,
        user_message: &str,
    ) -> Vec<String> {
        let probe = probe_pi();
        let bin = probe.path.unwrap_or_else(|| "pi".into());
        vec![
            bin,
            "--print".into(),
            "--mode".into(),
            "text".into(),
            "--no-session".into(),
            "--no-tools".into(),
            "--no-extensions".into(),
            "--no-mcp".into(),
            "--no-skills".into(),
            "--no-context-files".into(),
            "--offline".into(),
            "--thinking".into(),
            "off".into(),
            "--model".into(),
            format!("{provider}/{model}"),
            "--append-system-prompt".into(),
            snapshot.display().to_string(),
            "--".into(),
            user_message.to_string(),
        ]
    }

    fn run_complete_cli(
        provider: &str,
        model: &str,
        snapshot: &Path,
        user_message: &str,
        cancel: Option<&Arc<AtomicBool>>,
    ) -> Result<String, String> {
        if let Ok(fixture) = std::env::var("QUICKBAR_PI_CHAT_FIXTURE") {
            let path = PathBuf::from(fixture.trim());
            return fs::read_to_string(&path)
                .map_err(|e| format!("read QUICKBAR_PI_CHAT_FIXTURE: {e}"));
        }
        let probe = probe_pi();
        let bin = probe
            .path
            .ok_or_else(|| "未找到 pi（请安装 pi 或检查 PATH / nvm）".to_string())?;
        let mut cmd = pi_command(&bin);
        cmd.env("PATH", enriched_path())
            .env("PI_OFFLINE", "1")
            .arg("--print")
            .arg("--mode")
            .arg("text")
            .arg("--no-session")
            .arg("--no-tools")
            .arg("--no-extensions")
            .arg("--no-mcp")
            .arg("--no-skills")
            .arg("--no-context-files")
            .arg("--offline")
            .arg("--thinking")
            .arg("off")
            .arg("--model")
            .arg(format!("{provider}/{model}"))
            .arg("--append-system-prompt")
            .arg(snapshot)
            .arg("--")
            .arg(user_message)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        guard_no_real_pi(&cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spawn pi: {e}"))?;
        let started = Instant::now();
        let timeout = Duration::from_secs(COMPLETE_TIMEOUT_SECS);
        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("cancelled".into());
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if started.elapsed() > timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("pi 超时（{COMPLETE_TIMEOUT_SECS}s）"));
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(e) => return Err(format!("pi wait: {e}")),
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("pi output: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(Self::map_cli_error(
                provider,
                model,
                &err,
                output.status.code().unwrap_or(-1),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            Err(format!("pi {provider}/{model} 无输出"))
        } else {
            Ok(text)
        }
    }
}

impl AgentProvider for PiAgentProvider {
    fn id(&self) -> &'static str {
        "pi"
    }

    fn descriptor(&self) -> AgentDescriptor {
        AgentCatalog::get("pi").expect("pi descriptor")
    }

    fn meta(&self) -> AgentProviderMeta {
        let cfg = Self::prefs_config();
        let probe = self.probe(&cfg);
        let desc = self.descriptor();
        AgentProviderMeta {
            id: "pi".into(),
            name: "Pi".into(),
            installed: probe.installed,
            available: probe.available,
            enabled: cfg.is_enabled(),
            command_path: probe.command_path,
            version: probe.version,
            detail: probe.detail.or_else(|| {
                Some("通过 pi CLI；密钥由 pi 自身配置，Quickbar 不保存 API key".into())
            }),
            placeholder: false,
            detect_status: Some(probe.status.as_str().into()),
            capabilities: Some(desc.capabilities_json()),
            config_fields: Some(desc.config_fields_json()),
            docs_url: desc.docs_url,
            icon: Some(desc.icon),
            badges: Some(
                desc.capabilities
                    .badge_labels()
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
            ),
        }
    }

    fn probe(&self, cfg: &ProviderConfig) -> ProviderProbe {
        // Prefer shared CLI adapter (honors command override + fixtures), but
        // fall back to legacy probe_pi when command is default "pi".
        let mut probe = Self::adapter().probe_with_config(cfg);
        if cfg.command.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_none() {
            let legacy = probe_pi();
            if legacy.found {
                probe.installed = true;
                probe.command_path = legacy.path.or(probe.command_path);
                probe.version = legacy.version.or(probe.version);
            } else if !probe.installed {
                // keep adapter result
            }
            let enabled = cfg.is_enabled();
            if !probe.installed {
                probe.status = DetectStatus::NotInstalled;
                probe.available = false;
                probe.detail = Some("未安装：npm i -g @mariozechner/pi-coding-agent".into());
            } else if !enabled {
                probe.status = DetectStatus::Disabled;
                probe.available = false;
                probe.detail = Some("已禁用（设置 → 智能体）".into());
            } else {
                probe.status = DetectStatus::Available;
                probe.available = true;
                probe.detail =
                    Some("通过 pi CLI；密钥由 pi 自身配置，Quickbar 不保存 API key".into());
            }
        }
        probe
    }

    fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<AgentModel>, String> {
        if !cfg.is_enabled() {
            return Err("Pi 智能体已禁用".into());
        }
        let probe = self.probe(cfg);
        let using_fixture = std::env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE").is_some();
        if !probe.installed && !using_fixture {
            return Err("未找到 pi（请安装 pi 或检查 PATH / nvm）".into());
        }
        let stdout = Self::run_list_models_cli()?;
        Ok(Self::parse_list_models_output(&stdout))
    }

    fn effort_options(&self, model: &str) -> Vec<String> {
        effort_options_for_model("pi", model)
    }

    fn test_connection(&self, cfg: &ProviderConfig) -> ProviderTestResult {
        Self::adapter().test_connection(cfg)
    }

    fn complete(
        &self,
        nested_provider: &str,
        model: &str,
        system: &str,
        user: &str,
        cancel: Option<&Arc<AtomicBool>>,
    ) -> Result<String, String> {
        let cfg = Self::prefs_config();
        if !cfg.is_enabled() {
            return Err("Pi 智能体已禁用".into());
        }
        let using_fixture = std::env::var_os("QUICKBAR_PI_CHAT_FIXTURE").is_some();
        let probe = self.probe(&cfg);
        if !probe.installed && !using_fixture {
            return Err("未找到 pi（请安装 pi 或检查 PATH / nvm）".into());
        }
        let snapshot = Self::write_system_snapshot(system)?;
        let result = Self::run_complete_cli(nested_provider, model, &snapshot, user, cancel);
        let _ = fs::remove_file(&snapshot);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_list_models_table() {
        let sample = r#"provider  model                 context  max-out  thinking  images
bailian   qwen3.8-max           128K     16.4K    yes       no    
deepseek  deepseek-flash        1M       384K     yes       yes   
ollama    qwen4:35b-a3b         262.1K   16.4K    no        no    
splash    local/qwen3.8-27b-q8  262.1K   32.8K    yes       yes   
"#;
        let opts = PiAgentProvider::parse_list_models_output(sample);
        assert!(opts.iter().any(|o| o.id == "pi:bailian/qwen3.8-max"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
        assert!(opts.iter().any(|o| o.id == "pi:ollama/qwen4:35b-a3b"));
        assert!(opts.iter().any(|o| o.id == "pi:splash/local/qwen3.8-27b-q8"));
        let splash = opts
            .iter()
            .find(|o| o.id == "pi:splash/local/qwen3.8-27b-q8")
            .unwrap();
        assert_eq!(splash.locality, ModelLocality::Local);
        assert_eq!(splash.nested_provider, "splash");
        assert_eq!(splash.model, "local/qwen3.8-27b-q8");
        let cloud = opts
            .iter()
            .find(|o| o.id == "pi:bailian/qwen3.8-max")
            .unwrap();
        assert_eq!(cloud.locality, ModelLocality::Cloud);
    }

    #[test]
    fn list_models_fixture_env() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-agent-pi-list-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        fs::write(
            &path,
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let opts = PiAgentProvider
            .list_models(&ProviderConfig::default())
            .unwrap();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
    }

    #[test]
    fn complete_argv_includes_model() {
        let snap = PathBuf::from("/tmp/qb-agent-test.md");
        let argv = PiAgentProvider::complete_argv_for_test(
            "deepseek",
            "deepseek-flash",
            &snap,
            "hello",
        );
        let joined = argv.join(" ");
        assert!(joined.contains("--print"));
        assert!(joined.contains("--no-tools"));
        assert!(joined.contains("deepseek/deepseek-flash"));
    }

    #[test]
    fn chat_fixture_completion() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-agent-pi-chat-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.txt");
        fs::write(&path, "{\"ok\":true}").unwrap();
        std::env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &path);
        let text = PiAgentProvider
            .complete("bailian", "qwen3.8-max", "sys", "user", None)
            .unwrap();
        std::env::remove_var("QUICKBAR_PI_CHAT_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert!(text.contains("ok"));
    }
}
