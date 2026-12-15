//! Shared daemon state used by the tray panel and the Unix socket IPC.
use crate::core::actions::{ActionResult, ActionRunner};
use crate::core::autostart::{
    disable as autostart_disable, enable as autostart_enable, status_report as autostart_status,
    AutostartStatus,
};
use crate::core::icons::resolve_tool_icon;
use crate::core::prefs::{record_usage, sort_tools, Prefs, ToolScore};
use crate::core::paths::ToolsPaths;
use crate::core::registry::{load_tools_merged, Tool, ToolRegistry, ToolType};
use crate::core::deps::{self, DepsStatus, DoctorReport, InstallResult, ToolsDirsView};
use crate::core::pi::{self, PiConfigureResult, PiStatus};
use crate::core::splash::{self, ModelListing, SplashConfigView};
use crate::core::status::{probe_tool_status, ToolRuntimeStatus};
use parking_lot::RwLock;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;

pub type NotifyFn = Arc<dyn Fn() + Send + Sync>;

pub struct Daemon {
    pub registry: RwLock<ToolRegistry>,
    pub runner: ActionRunner,
    pub tools_paths: ToolsPaths,
    /// Legacy alias: builtin or QUICKBAR_TOOLS override directory.
    pub tools_dir: PathBuf,
    notify: RwLock<Option<NotifyFn>>,
}

#[derive(Clone, Serialize)]
pub struct ToolView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Emoji / short glyph when `icon` is not a file or URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_glyph: Option<String>,
    #[serde(rename = "type")]
    pub tool_type: String,
    pub actions: Vec<ActionView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelListing>,
    /// When Splash has no scannable models / bad path / missing binary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_hint: Option<String>,
    /// Splash serve log path when available (`/tmp/splash-<slug>.log`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    pub status: ToolRuntimeStatus,
    pub busy: bool,
    pub pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_index: Option<usize>,
    pub usage_score: f64,
}

#[derive(Clone, Serialize)]
pub struct ActionView {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm: bool,
}

#[derive(Clone, Serialize)]
pub struct PrefsInfo {
    pub data_dir: String,
    pub prefs: String,
}

impl Daemon {
    pub fn new(tools_paths: ToolsPaths) -> Self {
        let tools_dir = tools_paths.primary_dir().to_path_buf();
        let registry = load_tools_merged(&tools_paths).unwrap_or_else(|e| {
            eprintln!(
                "quickbar: failed to load tools (builtin {}): {e}",
                tools_paths.builtin_dir.display()
            );
            ToolRegistry {
                tools: vec![],
                tools_dir: tools_dir.clone(),
                data_tools_dir: Some(tools_paths.data_dir.clone()),
                user_tools_dir: Some(tools_paths.home_dir.clone()),
                override_only: tools_paths.override_dir.is_some(),
            }
        });
        Self {
            registry: RwLock::new(registry),
            runner: ActionRunner::new(),
            tools_paths,
            tools_dir,
            notify: RwLock::new(None),
        }
    }

    pub fn set_notify(&self, f: NotifyFn) {
        *self.notify.write() = Some(f);
    }

    pub fn bump(&self) {
        if let Some(f) = self.notify.read().as_ref() {
            f();
        }
    }

    pub fn reload_registry(&self) -> Result<(), String> {
        let reg = load_tools_merged(&self.tools_paths).map_err(|e| e.to_string())?;
        *self.registry.write() = reg;
        Ok(())
    }

    pub fn list_tools(&self) -> Vec<ToolView> {
        let prefs = Prefs::load();
        let mut tools = {
            let reg = self.registry.read();
            reg.tools.clone()
        };
        let statuses: Vec<ToolRuntimeStatus> = tools.iter().map(probe_tool_status).collect();
        sort_tools(&mut tools, &prefs, &statuses);
        tools
            .iter()
            .map(|t| {
                let status = statuses
                    .iter()
                    .find(|s| s.tool_id == t.id)
                    .cloned()
                    .unwrap_or_else(|| probe_tool_status(t));
                tool_view(t, self.runner.is_busy(&t.id), &prefs, status, &self.tools_dir)
            })
            .collect()
    }

    pub fn tool_status(&self, tool_id: Option<&str>) -> Result<Vec<ToolRuntimeStatus>, String> {
        let reg = self.registry.read();
        let tools: Vec<Tool> = match tool_id {
            Some(id) => {
                let t = reg
                    .get(id)
                    .ok_or_else(|| format!("tool not found: {id}"))?;
                vec![t.clone()]
            }
            None => reg.tools.clone(),
        };
        Ok(tools.iter().map(probe_tool_status).collect())
    }

    pub fn list_models(&self, tool_id: &str) -> Result<Vec<ModelListing>, String> {
        let reg = self.registry.read();
        let tool = reg
            .get(tool_id)
            .ok_or_else(|| format!("tool not found: {tool_id}"))?
            .clone();
        drop(reg);
        if !splash::is_splash_tool(&tool) {
            return Err(format!("tool `{tool_id}` is not splash"));
        }
        splash::list_models(&tool).map_err(|e| e.to_string())
    }

    pub fn splash_config(&self, tool_id: Option<&str>) -> Result<SplashConfigView, String> {
        let id = tool_id.unwrap_or("splash");
        let reg = self.registry.read();
        let tool = reg
            .get(id)
            .ok_or_else(|| format!("tool not found: {id}"))?
            .clone();
        drop(reg);
        if !splash::is_splash_tool(&tool) {
            return Err(format!("tool `{id}` is not splash"));
        }
        Ok(splash::splash_config_view(&tool))
    }

    pub fn config_set(&self, key: &str, value: &str) -> Result<SplashConfigView, String> {
        let mut prefs = Prefs::load();
        match normalize_config_key(key)? {
            ConfigKey::SplashModelsRoot => {
                prefs.splash_models_root = splash::expand_user_path(value);
            }
            ConfigKey::SplashDraftRoot => {
                prefs.splash_draft_root = splash::expand_user_path(value);
            }
        }
        prefs.save().map_err(|e| e.to_string())?;
        splash::invalidate_discover_cache();
        self.bump();
        self.splash_config(None)
    }

    pub fn config_unset(&self, key: &str) -> Result<SplashConfigView, String> {
        let mut prefs = Prefs::load();
        match normalize_config_key(key)? {
            ConfigKey::SplashModelsRoot => {
                prefs.splash_models_root = None;
            }
            ConfigKey::SplashDraftRoot => {
                prefs.splash_draft_root = None;
            }
        }
        prefs.save().map_err(|e| e.to_string())?;
        splash::invalidate_discover_cache();
        self.bump();
        self.splash_config(None)
    }

    pub fn deps_status(&self) -> DepsStatus {
        deps::deps_status()
    }

    pub fn doctor(&self) -> DoctorReport {
        let tool = self.registry.read().get("splash").cloned();
        let mut report = deps::doctor_report(tool.as_ref());
        // Prefer the daemon's resolved tools paths (same as live registry).
        report.tools = deps::doctor_tools(&self.tools_paths);
        report
    }

    pub fn tools_dirs(&self) -> ToolsDirsView {
        deps::tools_dirs_view(&self.tools_paths)
    }

    pub fn install_splash(&self) -> InstallResult {
        let result = deps::install_splash_via_brew();
        if result.ok {
            self.bump();
        }
        result
    }

    pub fn pi_status(&self) -> PiStatus {
        pi::status()
    }

    pub fn pi_configure(&self) -> Result<PiConfigureResult, String> {
        let tool = {
            let reg = self.registry.read();
            reg.get("splash")
                .cloned()
                .ok_or_else(|| "未找到 splash 工具定义".to_string())?
        };
        let models = splash::list_models(&tool).map_err(|e| e.to_string())?;
        let port = splash::port_of(&tool);
        pi::configure(port, &models)
    }

    pub fn run(
        &self,
        tool_id: &str,
        action_id: &str,
        model: Option<&str>,
    ) -> Result<ActionResult, String> {
        let tool = {
            let reg = self.registry.read();
            reg.get(tool_id)
                .cloned()
                .ok_or_else(|| format!("tool not found: {tool_id}"))?
        };
        record_usage(tool_id, action_id);
        let result = self
            .runner
            .run(&tool, action_id, model)
            .map_err(|e| e.to_string())?;
        self.bump();
        Ok(result)
    }

    pub fn pin(&self, tool_id: &str) -> Result<Vec<ToolView>, String> {
        let mut prefs = Prefs::load();
        if self.registry.read().get(tool_id).is_none() {
            return Err(format!("tool not found: {tool_id}"));
        }
        prefs.pin(tool_id);
        prefs.save().map_err(|e| e.to_string())?;
        self.bump();
        Ok(self.list_tools())
    }

    pub fn unpin(&self, tool_id: &str) -> Result<Vec<ToolView>, String> {
        let mut prefs = Prefs::load();
        prefs.unpin(tool_id);
        prefs.save().map_err(|e| e.to_string())?;
        self.bump();
        Ok(self.list_tools())
    }

    pub fn move_pin(&self, tool_id: &str, direction: &str) -> Result<Vec<ToolView>, String> {
        let delta = match direction {
            "up" => -1,
            "down" => 1,
            other => return Err(format!("direction must be up|down, got {other}")),
        };
        let mut prefs = Prefs::load();
        prefs.move_pin(tool_id, delta).map_err(|e| e.to_string())?;
        prefs.save().map_err(|e| e.to_string())?;
        self.bump();
        Ok(self.list_tools())
    }

    pub fn stats(&self) -> Vec<ToolScore> {
        let prefs = Prefs::load();
        let mut ids: Vec<String> = self
            .registry
            .read()
            .tools
            .iter()
            .map(|t| t.id.clone())
            .collect();
        for id in &prefs.pinned {
            if !ids.iter().any(|x| x == id) {
                ids.push(id.clone());
            }
        }
        for e in &prefs.usage {
            if !ids.iter().any(|id| id == &e.tool) {
                ids.push(e.tool.clone());
            }
        }
        prefs.scores_summary(&ids)
    }

    pub fn clear_stats(&self) -> Result<(), String> {
        let mut prefs = Prefs::load();
        prefs.clear_usage();
        prefs.save().map_err(|e| e.to_string())?;
        self.bump();
        Ok(())
    }

    /// Reset Quickbar preferences (pins, usage, Splash path overrides, shortcut).
    /// Does not touch pi config, tool YAML files, or running Splash.
    pub fn reset_prefs(&self) -> Result<(), String> {
        let prefs = Prefs {
            version: 1,
            pinned: vec![],
            usage: vec![],
            splash_models_root: None,
            splash_draft_root: None,
            global_shortcut: None,
        };
        prefs.save().map_err(|e| e.to_string())?;
        splash::invalidate_discover_cache();
        self.bump();
        Ok(())
    }

    /// Build a plain-text diagnostics dump (no secrets / keys).
    pub fn diagnostics_text(&self, app_version: &str) -> String {
        let doctor = self.doctor();
        let tools = self.list_tools();
        let cfg = self.splash_config(None).ok();
        let mut out = String::new();
        out.push_str(&format!("Quickbar diagnostics\n"));
        out.push_str(&format!("version: {app_version}\n"));
        out.push_str(&format!(
            "arch: {}\n",
            std::env::consts::ARCH
        ));
        out.push_str(&format!(
            "os: {} {}\n",
            std::env::consts::OS,
            doctor
                .deps
                .platform
                .os_version
                .clone()
                .unwrap_or_else(|| "?".into())
        ));
        out.push_str(&format!("data_dir: {}\n", doctor.data_dir));
        out.push_str(&format!("prefs: {}\n", doctor.prefs_path));
        out.push_str(&format!(
            "home_tools: {}\n",
            doctor.tools.home_dir_display
        ));
        out.push_str(&format!("data_tools: {}\n", doctor.tools.data_dir));
        out.push_str("\n== doctor (json) ==\n");
        if let Ok(j) = serde_json::to_string_pretty(&doctor) {
            out.push_str(&j);
            out.push('\n');
        }
        out.push_str("\n== tools (summary) ==\n");
        for t in &tools {
            out.push_str(&format!(
                "- {} ({}) pinned={} status={:?}\n",
                t.id,
                t.name,
                t.pinned,
                t.status.kind
            ));
        }
        if let Some(cfg) = cfg {
            out.push_str("\n== splash config ==\n");
            if let Ok(j) = serde_json::to_string_pretty(&cfg) {
                out.push_str(&j);
                out.push('\n');
            }
        }
        out.push_str("\n== splash logs (tail) ==\n");
        for path in &doctor.splash_logs {
            out.push_str(&format!("--- {path} ---\n"));
            match std::fs::read_to_string(path) {
                Ok(content) => {
                    let lines: Vec<&str> = content.lines().collect();
                    let start = lines.len().saturating_sub(80);
                    out.push_str(&lines[start..].join("\n"));
                    out.push('\n');
                }
                Err(e) => out.push_str(&format!("(unreadable: {e})\n")),
            }
        }
        if doctor.splash_logs.is_empty() {
            out.push_str("(none)\n");
        }
        out
    }

    pub fn prefs_info(&self) -> PrefsInfo {
        PrefsInfo {
            data_dir: crate::core::paths::resolve_data_dir()
                .to_string_lossy()
                .into(),
            prefs: Prefs::path().to_string_lossy().into(),
        }
    }

    pub fn get_autostart(&self) -> Result<AutostartStatus, String> {
        autostart_status().map_err(|e| e.to_string())
    }

    pub fn set_autostart(&self, enabled: bool) -> Result<AutostartStatus, String> {
        if enabled {
            autostart_enable().map_err(|e| e.to_string())?;
        } else {
            autostart_disable().map_err(|e| e.to_string())?;
        }
        autostart_status().map_err(|e| e.to_string())
    }

    pub fn reload(&self) -> Result<Vec<ToolView>, String> {
        self.reload_registry()?;
        self.bump();
        Ok(self.list_tools())
    }
}

fn tool_view(
    tool: &Tool,
    busy: bool,
    prefs: &Prefs,
    status: ToolRuntimeStatus,
    tools_dir: &std::path::Path,
) -> ToolView {
    let mut actions: Vec<ActionView> = tool
        .actions
        .iter()
        .map(|a| ActionView {
            id: a.id.clone(),
            label: a.label.clone(),
            model: a.model.clone(),
            confirm: a.confirm,
        })
        .collect();

    let mut models_hint = None;
    let models = if splash::is_splash_tool(tool) {
        match splash::list_models(tool) {
            Ok(m) => m,
            Err(e) => {
                models_hint = Some(e.to_string());
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    if splash::is_splash_tool(tool) {
        if models_hint.is_none() {
            let cfg = splash::splash_config_view(tool);
            if !cfg.binary_found {
                models_hint = Some(
                    "未安装 splash。请打开设置安装，或执行：brew install incoai/tap/splash".into(),
                );
            }
        }
        if !actions.iter().any(|a| a.id == "start") {
            actions.insert(
                0,
                ActionView {
                    id: "start".into(),
                    label: "启动/切换模型".into(),
                    model: None,
                    confirm: false,
                },
            );
        }
        if !actions.iter().any(|a| a.id == "stop") {
            actions.push(ActionView {
                id: "stop".into(),
                label: "停止".into(),
                model: None,
                confirm: false,
            });
        }
    }

    let icon = resolve_tool_icon(tool, tools_dir);
    ToolView {
        id: tool.id.clone(),
        name: tool.name.clone(),
        icon: tool.icon.clone(),
        icon_url: icon.url,
        icon_glyph: icon.glyph,
        tool_type: match tool.tool_type {
            ToolType::Command => "command",
            ToolType::App => "app",
            ToolType::Url => "url",
            ToolType::Builtin => "builtin",
            ToolType::Script => "script",
            ToolType::Unknown => "unknown",
        }
        .into(),
        log_path: if splash::is_splash_tool(tool) {
            status
                .extras
                .as_ref()
                .and_then(|v| v.get("log_path"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| splash::splash_log_path_for(tool, status.model.as_deref()))
        } else {
            None
        },
        actions,
        models,
        models_hint,
        status,
        busy,
        pinned: prefs.is_pinned(&tool.id),
        pin_index: prefs.pin_index(&tool.id),
        usage_score: prefs.score_for(&tool.id),
    }
}

enum ConfigKey {
    SplashModelsRoot,
    SplashDraftRoot,
}

fn normalize_config_key(key: &str) -> Result<ConfigKey, String> {
    match key.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "splash-models-root" | "models-root" | "splash-models" => Ok(ConfigKey::SplashModelsRoot),
        "splash-draft-root" | "draft-root" | "splash-draft" => Ok(ConfigKey::SplashDraftRoot),
        other => Err(format!(
            "unknown config key `{other}` (use splash-models-root | splash-draft-root)"
        )),
    }
}
