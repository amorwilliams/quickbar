//! Generic CLI agent adapter skeleton.
//!
//! Detection / probe / test-connection work for any catalog descriptor.
//! Model listing and completion remain provider-specific (override or use
//! fixture env vars). Adding Claude/Codex/Gemini later: descriptor + thin
//! adapter that reuses this probe path.

use super::config::{effort_options_for_model, provider_config_from_prefs, ProviderConfig};
use super::descriptor::{AgentCatalog, AgentDescriptor, DetectStatus};
use super::process::{run_command_with_timeout, DETECT_TIMEOUT};
use super::provider::{AgentProvider, ProviderProbe, ProviderTestResult};
use super::types::{AgentModel, AgentProviderMeta};
use crate::core::platform::{enriched_path, resolve_binary};
use crate::core::prefs::Prefs;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// Shared CLI probe / test helpers used by Pi and future adapters.
pub struct CliAgentAdapter {
    pub(crate) descriptor_id: &'static str,
}

impl CliAgentAdapter {
    pub fn new(descriptor_id: &'static str) -> Self {
        Self { descriptor_id }
    }

    pub fn descriptor(&self) -> AgentDescriptor {
        AgentCatalog::get(self.descriptor_id).unwrap_or_else(|| AgentDescriptor {
            id: self.descriptor_id.into(),
            name: self.descriptor_id.into(),
            icon: "terminal".into(),
            executable: self.descriptor_id.into(),
            detect_args: vec!["--version".into()],
            docs_url: None,
            capabilities: super::descriptor::AgentCapabilities::chat_only(),
            config_fields: super::descriptor::AgentConfigField::standard_cli_fields(),
            placeholder: true,
            install_hint: None,
        })
    }

    pub fn resolve_command(&self, cfg: &ProviderConfig) -> String {
        let desc = self.descriptor();
        cfg.command_or(&desc.executable).to_string()
    }

    /// Probe binary presence using descriptor detect_args (or `--version`).
    pub fn probe_with_config(&self, cfg: &ProviderConfig) -> ProviderProbe {
        self.probe_with_config_opts(cfg, true)
    }

    /// Fast presence-only probe (no `--version` spawn). Used for catalog rows on
    /// Settings snapshots so a hanging CLI cannot block IPC.
    pub fn probe_presence(&self, cfg: &ProviderConfig) -> ProviderProbe {
        self.probe_with_config_opts(cfg, false)
    }

    fn probe_with_config_opts(&self, cfg: &ProviderConfig, run_version: bool) -> ProviderProbe {
        let desc = self.descriptor();
        let command = self.resolve_command(cfg);
        if command.trim().is_empty() {
            return ProviderProbe {
                status: DetectStatus::NotInstalled,
                installed: false,
                available: false,
                command_path: None,
                version: None,
                detail: Some("未配置命令".into()),
                diagnostics: "command empty".into(),
            };
        }
        // Resolve binary without running it; version uses a bounded detect.
        let path_candidate = PathBuf::from(&command);
        let resolved_path = if path_candidate.is_file()
            || (command.contains('/') && path_candidate.exists())
        {
            Some(command.clone())
        } else {
            // Unit tests must not discover a host `pi` via PATH / nvm / Homebrew.
            #[cfg(test)]
            if command == "pi" || crate::core::pi::program_looks_like_pi(std::ffi::OsStr::new(&command))
            {
                None
            } else {
                resolve_binary(&command).map(|p| p.to_string_lossy().into_owned())
            }
            #[cfg(not(test))]
            {
                resolve_binary(&command).map(|p| p.to_string_lossy().into_owned())
            }
        };
        let probe = if let Some(path) = resolved_path {
            let version = if run_version {
                run_detect(&path, &desc.detect_args)
            } else {
                None
            };
            crate::core::deps::BinaryProbe {
                found: true,
                path: Some(path),
                version,
            }
        } else {
            crate::core::deps::BinaryProbe {
                found: false,
                path: None,
                version: None,
            }
        };

        // Fixture override for CI: QUICKBAR_AGENT_PROBE_<ID>=installed|missing
        let fixture_key = format!(
            "QUICKBAR_AGENT_PROBE_{}",
            self.descriptor_id.to_ascii_uppercase()
        );
        if let Ok(v) = std::env::var(&fixture_key) {
            let lower = v.to_ascii_lowercase();
            if lower == "missing" || lower == "not_installed" {
                return ProviderProbe {
                    status: DetectStatus::NotInstalled,
                    installed: false,
                    available: false,
                    command_path: None,
                    version: None,
                    detail: desc.install_hint.clone(),
                    diagnostics: format!("fixture {fixture_key}=missing"),
                };
            }
            if lower == "installed" || lower == "available" {
                let enabled = cfg.is_enabled();
                return ProviderProbe {
                    status: if enabled {
                        DetectStatus::Available
                    } else {
                        DetectStatus::Disabled
                    },
                    installed: true,
                    available: enabled,
                    command_path: Some(command),
                    version: Some("fixture".into()),
                    detail: None,
                    diagnostics: format!("fixture {fixture_key}=installed"),
                };
            }
        }

        let installed = probe.found;
        let enabled = cfg.is_enabled();
        let (status, detail) = if !installed {
            (
                DetectStatus::NotInstalled,
                desc.install_hint
                    .clone()
                    .or_else(|| Some(format!("未安装：{}", desc.executable))),
            )
        } else if !enabled {
            (DetectStatus::Disabled, Some("已禁用".into()))
        } else {
            (DetectStatus::Available, None)
        };
        let version = probe.version;
        ProviderProbe {
            status,
            installed,
            available: installed && enabled,
            command_path: probe.path,
            version: version.clone(),
            detail,
            diagnostics: format!(
                "id={} command={} found={} version={}",
                self.descriptor_id,
                command,
                installed,
                version.as_deref().unwrap_or("-")
            ),
        }
    }

    pub fn meta_from_probe(&self, probe: &ProviderProbe, cfg: &ProviderConfig) -> AgentProviderMeta {
        let desc = self.descriptor();
        AgentProviderMeta {
            id: desc.id.clone(),
            name: desc.name.clone(),
            installed: probe.installed,
            available: probe.available,
            enabled: cfg.is_enabled(),
            command_path: probe.command_path.clone(),
            version: probe.version.clone(),
            detail: probe.detail.clone().or_else(|| {
                if desc.placeholder {
                    Some("尚未接入；可检测命令后启用".into())
                } else {
                    None
                }
            }),
            placeholder: desc.placeholder,
            detect_status: Some(probe.status.as_str().into()),
            capabilities: Some(desc.capabilities_json()),
            config_fields: Some(desc.config_fields_json()),
            docs_url: desc.docs_url.clone(),
            icon: Some(desc.icon.clone()),
            badges: Some(
                desc.capabilities
                    .badge_labels()
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
            ),
        }
    }

    pub fn test_connection(&self, cfg: &ProviderConfig) -> ProviderTestResult {
        let probe = self.probe_with_config(cfg);
        if !probe.installed {
            return ProviderTestResult {
                ok: false,
                message: probe
                    .detail
                    .unwrap_or_else(|| "未安装".into()),
                diagnostics: probe.diagnostics,
            };
        }
        let cmd = probe
            .command_path
            .clone()
            .unwrap_or_else(|| self.resolve_command(cfg));
        let desc = self.descriptor();
        let args: Vec<&str> = if desc.detect_args.is_empty() {
            vec!["--version"]
        } else {
            desc.detect_args.iter().map(String::as_str).collect()
        };
        match run_detect_output(&cmd, &args) {
            Ok(out) => ProviderTestResult {
                ok: true,
                message: format!(
                    "连接成功 · {}",
                    out.lines().next().unwrap_or("ok").trim()
                ),
                diagnostics: probe.diagnostics,
            },
            Err(e) => ProviderTestResult {
                ok: false,
                message: e,
                diagnostics: probe.diagnostics,
            },
        }
    }
}

fn run_detect(bin: &str, detect_args: &[String]) -> Option<String> {
    let args: Vec<&str> = if detect_args.is_empty() {
        vec!["--version"]
    } else {
        detect_args.iter().map(String::as_str).collect()
    };
    run_detect_output(bin, &args).ok().and_then(|s| {
        let line = s.lines().next()?.trim();
        if line.is_empty() {
            None
        } else {
            Some(line.chars().take(80).collect())
        }
    })
}

fn run_detect_output(bin: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = if crate::core::pi::program_looks_like_pi(std::ffi::OsStr::new(bin)) {
        crate::core::pi::pi_command(bin)
    } else {
        Command::new(bin)
    };
    cmd.args(args).env("PATH", enriched_path());
    crate::core::pi::guard_no_real_pi(&cmd);
    let (code, stdout, stderr) = run_command_with_timeout(cmd, DETECT_TIMEOUT)?;
    if code != 0 {
        return Err(format!(
            "exit {}: {}",
            code,
            stderr.trim().chars().take(160).collect::<String>()
        ));
    }
    Ok(stdout)
}

/// Placeholder CLI provider: detect + catalog only (no complete yet).
pub struct PlaceholderCliProvider {
    adapter: CliAgentAdapter,
}

impl PlaceholderCliProvider {
    pub fn new(descriptor_id: &'static str) -> Self {
        Self {
            adapter: CliAgentAdapter::new(descriptor_id),
        }
    }
}

impl AgentProvider for PlaceholderCliProvider {
    fn id(&self) -> &'static str {
        self.adapter.descriptor_id
    }

    fn descriptor(&self) -> AgentDescriptor {
        self.adapter.descriptor()
    }

    fn meta(&self) -> AgentProviderMeta {
        let prefs = Prefs::load();
        let cfg = provider_config_from_prefs(&prefs, self.id());
        let probe = self.adapter.probe_with_config(&cfg);
        self.adapter.meta_from_probe(&probe, &cfg)
    }

    fn probe(&self, cfg: &ProviderConfig) -> ProviderProbe {
        self.adapter.probe_with_config(cfg)
    }

    fn list_models(&self, _cfg: &ProviderConfig) -> Result<Vec<AgentModel>, String> {
        // Optional fixture for future adapters in tests.
        let key = format!(
            "QUICKBAR_{}_LIST_MODELS_FIXTURE",
            self.id().to_ascii_uppercase()
        );
        if let Ok(path) = std::env::var(&key) {
            let raw = fs::read_to_string(path.trim())
                .map_err(|e| format!("read {key}: {e}"))?;
            return Ok(parse_simple_model_lines(self.id(), &raw));
        }
        Err(format!(
            "{} 尚未接入模型发现；请先安装并等待适配器实现",
            self.adapter.descriptor().name
        ))
    }

    fn effort_options(&self, model: &str) -> Vec<String> {
        effort_options_for_model(self.id(), model)
    }

    fn test_connection(&self, cfg: &ProviderConfig) -> ProviderTestResult {
        self.adapter.test_connection(cfg)
    }

    fn complete(
        &self,
        _nested_provider: &str,
        _model: &str,
        _system: &str,
        _user: &str,
        _cancel: Option<&Arc<AtomicBool>>,
    ) -> Result<String, String> {
        Err(format!(
            "{} 尚未接入完成接口",
            self.adapter.descriptor().name
        ))
    }
}

fn parse_simple_model_lines(agent_id: &str, raw: &str) -> Vec<AgentModel> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let (nested, model) = t.split_once('/').unwrap_or(("default", t));
        let id = format!("{agent_id}:{nested}/{model}");
        out.push(AgentModel {
            id: id.clone(),
            label: format!("{nested}/{model}"),
            agent_id: agent_id.into(),
            nested_provider: nested.into(),
            model: model.into(),
            locality: super::types::ModelLocality::Cloud,
            available: true,
            group: Some(nested.into()),
            detail: None,
            context: None,
        });
    }
    out
}

/// Sleep helper kept for future timeout loops (adapters may use).
#[allow(dead_code)]
pub fn sleep_poll(timeout: Duration, step: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if done() {
            return true;
        }
        std::thread::sleep(step);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_fixture_missing() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::env::set_var("QUICKBAR_AGENT_PROBE_CLAUDE", "missing");
        let p = PlaceholderCliProvider::new("claude");
        let probe = p.probe(&ProviderConfig::default());
        assert!(!probe.installed);
        assert_eq!(probe.status, DetectStatus::NotInstalled);
        std::env::remove_var("QUICKBAR_AGENT_PROBE_CLAUDE");
    }

    #[test]
    fn probe_fixture_installed() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::env::set_var("QUICKBAR_AGENT_PROBE_CODEX", "installed");
        let p = PlaceholderCliProvider::new("codex");
        let mut cfg = ProviderConfig::default();
        cfg.enabled = Some(true);
        let probe = p.probe(&cfg);
        assert!(probe.installed);
        assert!(probe.available);
        assert_eq!(probe.status, DetectStatus::Available);
        std::env::remove_var("QUICKBAR_AGENT_PROBE_CODEX");
    }

    #[test]
    fn list_models_fixture_for_placeholder() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-cli-models-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.txt");
        fs::write(&path, "anthropic/claude-sonnet\n").unwrap();
        std::env::set_var("QUICKBAR_CLAUDE_LIST_MODELS_FIXTURE", &path);
        let p = PlaceholderCliProvider::new("claude");
        let models = p.list_models(&ProviderConfig::default()).unwrap();
        assert!(models.iter().any(|m| m.id == "claude:anthropic/claude-sonnet"));
        std::env::remove_var("QUICKBAR_CLAUDE_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(dir);
    }
}
