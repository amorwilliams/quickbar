//! SplashEngine — wraps `plugins/splash` for the EngineProvider trait.

use super::config::EngineConfig;
use super::descriptor::{EngineCatalog, EngineDescriptor};
use super::provider::EngineProvider;
use super::types::{
    EngineActionResult, EngineDetectStatus, EngineModel, EngineModelKind, EngineRunState,
    EngineStatus,
};
use crate::core::deps;
use crate::core::paths::ToolsPaths;
use crate::core::registry::{load_tools_merged, Tool};
use crate::plugins::splash;
use std::path::PathBuf;

pub struct SplashEngine;

impl SplashEngine {
    pub fn new() -> Self {
        Self
    }

    fn resolve_tool(cfg: &EngineConfig) -> Tool {
        let mut tool = load_splash_tool().unwrap_or_else(minimal_splash_tool);
        if let Some(port) = cfg.port {
            tool.port = Some(port);
        }
        if let Some(cmd) = cfg.command.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            tool.binary = Some(cmd.to_string());
        }
        // Prefs/env still win via splash::with_effective_paths; nested models_root
        // is synced to flat prefs by migrate/apply_engine_config.
        if let Some(root) = cfg.models_root.clone() {
            tool.models_root = Some(root);
        }
        if let Some(root) = cfg.draft_root.clone() {
            tool.draft_root = Some(root);
        }
        splash::with_effective_paths(&tool)
    }
}

impl Default for SplashEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn load_splash_tool() -> Option<Tool> {
    let paths = ToolsPaths::resolve();
    let reg = load_tools_merged(&paths).ok()?;
    reg.get("splash").cloned()
}

fn minimal_splash_tool() -> Tool {
    Tool {
        id: "splash".into(),
        name: "Splash".into(),
        group: Some("AI".into()),
        icon: Some("waveform".into()),
        tool_type: crate::core::registry::ToolType::Builtin,
        plugin: Some("splash".into()),
        port: Some(11435),
        binary: Some("splash".into()),
        models_root: None,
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
        source: crate::core::registry::ToolSource::Builtin,
    }
}

impl EngineProvider for SplashEngine {
    fn id(&self) -> &'static str {
        "splash"
    }

    fn descriptor(&self) -> EngineDescriptor {
        EngineCatalog::get("splash").unwrap_or_else(|| EngineDescriptor {
            id: "splash".into(),
            name: "Splash".into(),
            icon: "waveform".into(),
            executable: "splash".into(),
            default_port: 11435,
            docs_url: None,
            capabilities: super::descriptor::EngineCapabilities::splash(),
            config_fields: super::descriptor::EngineConfigField::splash_fields(),
            placeholder: false,
            install_hint: None,
        })
    }

    fn probe(&self, cfg: &EngineConfig) -> EngineStatus {
        let desc = self.descriptor();
        let probe = deps::probe_splash(cfg.command_or("splash"));
        let tool = Self::resolve_tool(cfg);
        let info = splash::probe_info(&tool);
        let installed = probe.found;
        let running = info.running;
        let enabled = cfg.is_enabled();
        let detect = if !installed {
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
        let models = splash::cached_discovered_models(&tool).unwrap_or_default();
        splash::ensure_background_discover(&tool);
        let caps_json = desc.capabilities_json();
        let fields_json = desc.config_fields_json();
        let badges: Vec<String> = desc
            .capabilities
            .badge_labels()
            .into_iter()
            .map(str::to_string)
            .collect();
        EngineStatus {
            id: "splash".into(),
            name: desc.name.clone(),
            installed,
            available: installed && enabled,
            enabled,
            auto_start: cfg.auto_start(),
            run_state,
            detect_status: detect,
            command_path: probe.path.clone(),
            version: probe.version.clone(),
            port: info.port,
            base_url: Some(format!("http://127.0.0.1:{}", info.port)),
            current_model: info.model.clone().or_else(|| cfg.preferred_model.clone()),
            model_count: Some(models.len()),
            detail: if running {
                info.model_label
                    .clone()
                    .or(info.model.clone())
                    .or_else(|| Some("运行中".into()))
            } else if !installed {
                desc.install_hint.clone()
            } else {
                Some("已停止".into())
            },
            placeholder: false,
            logs_path: splash::splash_log_path_for(&tool, info.model.as_deref()),
            icon: Some(desc.icon.clone()),
            docs_url: desc.docs_url.clone(),
            badges,
            capabilities: Some(caps_json),
            config_fields: Some(fields_json),
            diagnostics: format!(
                "splash found={} running={} port={} path={}",
                installed,
                running,
                info.port,
                probe.path.as_deref().unwrap_or("-")
            ),
        }
    }

    fn list_models(&self, cfg: &EngineConfig) -> Result<Vec<EngineModel>, String> {
        let tool = Self::resolve_tool(cfg);
        // Prefer cache; kick background scan; bounded wait via discover_models_quick.
        splash::ensure_background_discover(&tool);
        let models = splash::discover_models_quick(&tool).map_err(|e| e.to_string())?;
        let info = splash::probe_info(&tool);
        let active = info.model.as_deref();
        Ok(models
            .into_iter()
            .map(|m| {
                let on_disk = splash::model_dir_ready(&m.model_dir);
                EngineModel {
                    id: m.model.clone(),
                    label: m.label.clone(),
                    engine_id: "splash".into(),
                    kind: EngineModelKind::Chat,
                    available: on_disk,
                    installed: on_disk,
                    downloadable: false,
                    active: active.map(|a| a == m.model || a == m.id).unwrap_or(false),
                    detail: Some(m.model_dir),
                    size_hint: None,
                }
            })
            .collect())
    }

    fn start(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String> {
        let tool = Self::resolve_tool(cfg);
        let model = cfg.preferred_model.as_deref();
        let msg = splash::start(&tool, model).map_err(|e| e.to_string())?;
        Ok(EngineActionResult::ok("splash", "start", msg))
    }

    fn stop(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String> {
        let tool = Self::resolve_tool(cfg);
        splash::stop(&tool).map_err(|e| e.to_string())?;
        Ok(EngineActionResult::ok("splash", "stop", "已停止 Splash"))
    }

    fn switch_model(&self, cfg: &EngineConfig, model: &str) -> Result<EngineActionResult, String> {
        let tool = Self::resolve_tool(cfg);
        let msg = splash::start(&tool, Some(model)).map_err(|e| e.to_string())?;
        Ok(EngineActionResult::ok("splash", "switch", msg))
    }

    fn logs_path(&self, cfg: &EngineConfig) -> Option<PathBuf> {
        let tool = Self::resolve_tool(cfg);
        splash::splash_log_path_for(&tool, None).map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_returns_splash_id() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("QUICKBAR_DATA");
        let tmp = std::env::temp_dir().join(format!("qb-splash-probe-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        std::env::set_var("QUICKBAR_DATA", &tmp);
        let eng = SplashEngine::new();
        let status = eng.probe(&EngineConfig::default());
        assert_eq!(status.id, "splash");
        assert!(!status.placeholder);
        assert_eq!(status.port, 1, "tests must not probe live :11435");
        assert_ne!(status.run_state, super::super::types::EngineRunState::Running);
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn list_models_does_not_panic_without_root() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_data = std::env::var_os("QUICKBAR_DATA");
        let prev_models = std::env::var_os("QUICKBAR_SPLASH_MODELS_ROOT");
        let tmp = std::env::temp_dir().join(format!("qb-splash-models-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("QUICKBAR_DATA", &tmp);
        std::env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", &tmp);
        crate::plugins::splash::invalidate_discover_cache();
        let eng = SplashEngine::new();
        match eng.list_models(&EngineConfig::default()) {
            Ok(models) => assert!(models.is_empty(), "{models:?}"),
            Err(e) => assert!(
                e.contains("未找到模型") || e.contains("模型目录"),
                "{e}"
            ),
        }
        crate::plugins::splash::invalidate_discover_cache();
        match prev_data {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        match prev_models {
            Some(v) => std::env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", v),
            None => std::env::remove_var("QUICKBAR_SPLASH_MODELS_ROOT"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
