//! OllamaEngine — wraps embed::ollama for the EngineProvider trait.

use super::config::EngineConfig;
use super::descriptor::{EngineCatalog, EngineDescriptor};
use super::provider::EngineProvider;
use super::types::{
    EngineActionResult, EngineDetectStatus, EngineModel, EngineModelKind, EngineRunState,
    EngineStatus,
};
use crate::core::embed::ollama::{
    ensure_running_with, find_ollama_bin, is_embedding_model_name, ollama_base, probe_reachable,
    pull_model, validate_model_name, EnsureOpts,
};
use crate::core::platform::enriched_path;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub struct OllamaEngine;

impl OllamaEngine {
    pub fn new() -> Self {
        Self
    }

    fn base_url(cfg: &EngineConfig) -> String {
        if let Some(u) = cfg
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return u.trim_end_matches('/').to_string();
        }
        let port = cfg.port_or(11434);
        if port != 11434 {
            return format!("http://127.0.0.1:{port}");
        }
        ollama_base()
    }

    fn bin(cfg: &EngineConfig) -> Option<PathBuf> {
        if let Some(cmd) = cfg.command.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let pb = PathBuf::from(cmd);
            if pb.is_file() {
                return Some(pb);
            }
            return which_named(cmd);
        }
        find_ollama_bin()
    }

    fn version(bin: &Path) -> Option<String> {
        let out = Command::new(bin)
            .arg("--version")
            .env("PATH", enriched_path())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.lines().next().unwrap_or("").trim();
        if line.is_empty() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().next().unwrap_or("").trim();
            if line.is_empty() {
                return None;
            }
            return Some(line.to_string());
        }
        Some(line.to_string())
    }

    fn list_all_tags(base: &str) -> Vec<(String, EngineModelKind)> {
        let url = format!("{}/api/tags", base.trim_end_matches('/'));
        let Ok(resp) = ureq::get(&url)
            .set("Accept", "application/json")
            .timeout(Duration::from_secs(2))
            .call()
        else {
            return vec![];
        };
        let Ok(text) = resp.into_string() else {
            return vec![];
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return vec![];
        };
        let mut out = Vec::new();
        if let Some(arr) = v.get("models").and_then(|m| m.as_array()) {
            for m in arr {
                let name = m
                    .get("name")
                    .or_else(|| m.get("model"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                let kind = if is_embedding_model_name(name) {
                    EngineModelKind::Embedding
                } else {
                    EngineModelKind::Chat
                };
                out.push((name.to_string(), kind));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    }

    fn current_loaded(base: &str) -> Option<String> {
        let url = format!("{}/api/ps", base.trim_end_matches('/'));
        let Ok(resp) = ureq::get(&url)
            .set("Accept", "application/json")
            .timeout(Duration::from_secs(2))
            .call()
        else {
            return None;
        };
        let Ok(text) = resp.into_string() else {
            return None;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return None;
        };
        v.get("models")
            .and_then(|m| m.as_array())
            .and_then(|arr| arr.first())
            .and_then(|m| {
                m.get("name")
                    .or_else(|| m.get("model"))
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            })
    }

    fn logs_file() -> PathBuf {
        crate::core::logging::logs_dir().join("ollama.log")
    }
}

impl Default for OllamaEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn which_named(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let sep = ';';
    #[cfg(not(target_os = "windows"))]
    let sep = ':';
    for dir in enriched_path().split(sep) {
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

impl EngineProvider for OllamaEngine {
    fn id(&self) -> &'static str {
        "ollama"
    }

    fn descriptor(&self) -> EngineDescriptor {
        EngineCatalog::get("ollama").unwrap_or_else(|| EngineDescriptor {
            id: "ollama".into(),
            name: "Ollama".into(),
            icon: "cylinder.split.1x2".into(),
            executable: "ollama".into(),
            default_port: 11434,
            docs_url: Some("https://ollama.com".into()),
            capabilities: super::descriptor::EngineCapabilities::ollama(),
            config_fields: super::descriptor::EngineConfigField::ollama_fields(),
            placeholder: false,
            install_hint: None,
        })
    }

    fn probe(&self, cfg: &EngineConfig) -> EngineStatus {
        let desc = self.descriptor();
        let bin = Self::bin(cfg);
        let installed = bin.is_some();
        let base = Self::base_url(cfg);
        let running = probe_reachable(&base);
        let enabled = cfg.is_enabled();
        let detect = if !installed && !running {
            EngineDetectStatus::NotInstalled
        } else if !enabled {
            EngineDetectStatus::Disabled
        } else {
            EngineDetectStatus::Available
        };
        let run_state = if running {
            EngineRunState::Running
        } else if installed {
            EngineRunState::Stopped
        } else {
            EngineRunState::Unknown
        };
        let models = if running {
            Self::list_all_tags(&base)
        } else {
            vec![]
        };
        let current = if running {
            Self::current_loaded(&base).or_else(|| cfg.preferred_model.clone())
        } else {
            cfg.preferred_model.clone()
        };
        let port = cfg.port_or(11434);
        let caps_json = desc.capabilities_json();
        let fields_json = desc.config_fields_json();
        let badges: Vec<String> = desc
            .capabilities
            .badge_labels()
            .into_iter()
            .map(str::to_string)
            .collect();
        EngineStatus {
            id: "ollama".into(),
            name: desc.name.clone(),
            installed: installed || running,
            available: (installed || running) && enabled,
            enabled,
            auto_start: cfg.auto_start(),
            run_state,
            detect_status: detect,
            command_path: bin.as_ref().map(|p| p.display().to_string()),
            version: bin.as_ref().and_then(|b| Self::version(b)),
            port,
            base_url: Some(base.clone()),
            current_model: current,
            model_count: Some(models.len()),
            detail: if running {
                Some(format!("{} 个模型 · {}", models.len(), base))
            } else if !installed {
                desc.install_hint.clone()
            } else {
                Some("已停止".into())
            },
            placeholder: false,
            logs_path: Some(Self::logs_file().to_string_lossy().into_owned()),
            icon: Some(desc.icon.clone()),
            docs_url: desc.docs_url.clone(),
            badges,
            capabilities: Some(caps_json),
            config_fields: Some(fields_json),
            diagnostics: format!(
                "ollama found={} running={} base={}",
                installed, running, base
            ),
        }
    }

    fn list_models(&self, cfg: &EngineConfig) -> Result<Vec<EngineModel>, String> {
        let base = Self::base_url(cfg);
        if !probe_reachable(&base) {
            // Soft empty list when stopped — Settings can still show recommended pulls.
            return Ok(vec![]);
        }
        let active = Self::current_loaded(&base);
        let preferred = cfg.preferred_model.clone();
        Ok(Self::list_all_tags(&base)
            .into_iter()
            .map(|(name, kind)| {
                let active = active
                    .as_deref()
                    .map(|a| a == name)
                    .unwrap_or(false)
                    || preferred.as_deref() == Some(name.as_str());
                EngineModel {
                    id: name.clone(),
                    label: name,
                    engine_id: "ollama".into(),
                    kind,
                    available: true,
                    installed: true,
                    downloadable: true,
                    active,
                    detail: None,
                    size_hint: None,
                }
            })
            .collect())
    }

    fn start(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String> {
        let base = Self::base_url(cfg);
        let bin = Self::bin(cfg);
        let result = ensure_running_with(EnsureOpts {
            base: Some(base),
            bin_override: Some(bin),
            allow_spawn: Some(true),
        });
        if result.running {
            Ok(EngineActionResult::ok(
                "ollama",
                "start",
                result
                    .detail
                    .unwrap_or_else(|| "Ollama 已运行".into()),
            ))
        } else {
            Err(result
                .detail
                .unwrap_or_else(|| "无法启动 Ollama".into()))
        }
    }

    fn stop(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String> {
        let _ = cfg;
        // Never kill a user/system Ollama App. Best-effort: unload models via `ollama stop`.
        let Some(bin) = Self::bin(cfg) else {
            return Err("未找到 ollama 命令；系统 Ollama App 请手动退出".into());
        };
        let base = Self::base_url(cfg);
        let loaded: Vec<String> = Self::list_all_tags(&base)
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        // Prefer /api/ps names when reachable.
        if let Some(current) = Self::current_loaded(&base) {
            let _ = Command::new(&bin)
                .arg("stop")
                .arg(&current)
                .env("PATH", enriched_path())
                .output();
            return Ok(EngineActionResult::ok(
                "ollama",
                "stop",
                format!("已请求卸载模型 {current}（服务进程保持运行）"),
            ));
        }
        let _ = loaded;
        Ok(EngineActionResult::ok(
            "ollama",
            "stop",
            "无已加载模型；Ollama 服务进程未由 Quickbar 托管，请在系统中退出 App 以完全停止",
        ))
    }

    fn switch_model(&self, cfg: &EngineConfig, model: &str) -> Result<EngineActionResult, String> {
        let name = validate_model_name(model)?;
        let base = Self::base_url(cfg);
        if !probe_reachable(&base) {
            let _ = self.start(cfg)?;
        }
        // Warm / load via a no-op generate with keep_alive so /api/ps shows it.
        let url = format!("{}/api/generate", base.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": name,
            "prompt": "",
            "stream": false,
            "keep_alive": "30m",
        });
        match ureq::post(&url)
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(8))
            .send_string(&body.to_string())
        {
            Ok(_) => Ok(EngineActionResult::ok(
                "ollama",
                "switch",
                format!("已切换/加载 {name}"),
            )),
            Err(e) => {
                // Embedding models may reject generate — still record as preferred.
                if is_embedding_model_name(&name) {
                    return Ok(EngineActionResult::ok(
                        "ollama",
                        "switch",
                        format!("已选择 embedding 模型 {name}"),
                    ));
                }
                Err(format!("切换模型失败: {e}"))
            }
        }
    }

    fn pull_model(&self, cfg: &EngineConfig, model: &str) -> Result<EngineActionResult, String> {
        let _ = self.start(cfg);
        let result = pull_model(model, None)?;
        if result.ok {
            Ok(EngineActionResult::ok(
                "ollama",
                "pull",
                format!("已下载 {}", result.model),
            ))
        } else {
            Err(result.error.unwrap_or_else(|| "下载失败".into()))
        }
    }

    fn logs_path(&self, cfg: &EngineConfig) -> Option<PathBuf> {
        let _ = cfg;
        Some(Self::logs_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_returns_ollama_id() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("QUICKBAR_DATA");
        let tmp = std::env::temp_dir().join(format!("qb-ollama-probe-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        std::env::set_var("QUICKBAR_DATA", &tmp);
        let eng = OllamaEngine::new();
        let status = eng.probe(&EngineConfig::default());
        assert_eq!(status.id, "ollama");
        assert!(!status.placeholder);
        assert_eq!(status.base_url.as_deref(), Some("http://127.0.0.1:1"));
        assert_ne!(status.run_state, super::super::types::EngineRunState::Running);
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn base_url_respects_port_override() {
        let cfg = EngineConfig {
            port: Some(18080),
            ..Default::default()
        };
        assert_eq!(
            OllamaEngine::base_url(&cfg),
            "http://127.0.0.1:18080"
        );
    }

    #[test]
    fn list_models_empty_when_unreachable() {
        let eng = OllamaEngine::new();
        let cfg = EngineConfig {
            base_url: Some("http://127.0.0.1:1".into()),
            ..Default::default()
        };
        let models = eng.list_models(&cfg).unwrap();
        assert!(models.is_empty());
    }
}
