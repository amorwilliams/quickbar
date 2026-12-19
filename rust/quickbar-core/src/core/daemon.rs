//! Shared daemon state used by the tray panel and the Unix socket IPC.
use crate::core::actions::{ActionError, ActionResult, ActionRunner};
use crate::core::audit::{
    self, args_summary, has_dangerous_permissions, permissions_summary, requires_confirm,
    ActionSource, AuditRecord,
};
use crate::core::autostart::{
    disable as autostart_disable, enable as autostart_enable, status_report as autostart_status,
    AutostartStatus,
};
use crate::core::events::EventBus;
use crate::core::icons::resolve_tool_icon;
use crate::core::logging;
use crate::core::plugin::{self, ActionView, ModelListing};
use crate::core::prefs::{
    record_usage, resolved_creator_shortcut, resolved_global_shortcut, sort_tools, Prefs,
    ToolScore, DEFAULT_CREATOR_SHORTCUT, DEFAULT_GLOBAL_SHORTCUT,
};
use crate::core::paths::{resolve_data_dir, ToolsPaths};
use crate::core::registry::{load_tools_merged, Tool, ToolRegistry, ToolType};
use crate::core::creator::{
    CreatorBootstrap, CreatorDraftView, CreatorService, ProviderContext, ProviderStatus,
};
use crate::core::deps::{self, DepsStatus, DoctorReport, InstallResult, ToolsDirsView};
use crate::core::pi::{self, PiConfigureResult, PiStatus};
use crate::core::rotate;
use crate::core::search::{SearchHit, SearchIndex};
use crate::core::status::{probe_tool_status, StatusKind, ToolRuntimeStatus};
use crate::core::history::{
    HistoryIndex, HistorySearchQuery, HistorySearchResult, HISTORY_MAX_ROWS,
};
use crate::core::suggest::{RelatedToolIndex, SemanticIndex, SuggestGate};
use crate::plugins::splash::{self, SplashConfigView};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub type NotifyFn = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutStatus {
    pub accelerator: Option<String>,
    pub display: String,
    pub default: String,
    pub enabled: bool,
}

fn shortcut_display(accel: Option<&str>) -> String {
    match accel {
        None => "已禁用".into(),
        Some(a) => a
            .replace("CommandOrControl", "Cmd/Ctrl")
            .replace("Command", "⌘")
            .replace("Control", "Ctrl")
            .replace("Shift", "⇧")
            .replace("Alt", "⌥")
            .replace('+', ""),
    }
}

pub struct Daemon {
    pub registry: RwLock<ToolRegistry>,
    pub search_index: RwLock<SearchIndex>,
    pub runner: ActionRunner,
    pub tools_paths: ToolsPaths,
    /// Legacy alias: builtin or QUICKBAR_TOOLS override directory.
    pub tools_dir: PathBuf,
    pub creator: Arc<CreatorService>,
    events: Arc<EventBus>,
    shutdown: Arc<AtomicBool>,
    notify: RwLock<Option<NotifyFn>>,
    started_at: Instant,
    started_unix: u64,
    actions_ok: AtomicU64,
    actions_fail: AtomicU64,
    actions_denied: AtomicU64,
    last_action_unix: Mutex<Option<u64>>,
    suggest_gate: SuggestGate,
    semantic_index: RwLock<SemanticIndex>,
    history_index: RwLock<HistoryIndex>,
    related_index: RwLock<RelatedToolIndex>,
}

#[derive(Clone, Serialize)]
pub struct ToolView {
    pub id: String,
    pub name: String,
    /// Panel group from YAML (`group`); omitted when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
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
    /// Script runtime name when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// Declared Deno/script permission grants (summary strings).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dangerous_permissions: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub permissions_acked: bool,
    /// Merge-layer origin: builtin | data | home | override.
    pub source: String,
    /// Tool blurb for settings / SearchIndex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// True when source is home/data (user-editable); builtin is read-only in settings.
    #[serde(default)]
    pub editable: bool,
}

#[derive(Clone, Serialize)]
pub struct MetricsReport {
    pub pid: u32,
    pub uptime_secs: u64,
    pub started_at: u64,
    pub socket: String,
    pub data_dir: String,
    pub tool_count: usize,
    pub actions_ok: u64,
    pub actions_fail: u64,
    pub actions_denied: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_action_at: Option<u64>,
    pub audit_path: String,
    pub audit_bytes: u64,
    pub daemon_log_path: String,
    pub daemon_log_bytes: u64,
    pub crash_log_path: String,
}

#[derive(Clone, Serialize)]
pub struct PermissionRow {
    pub tool_id: String,
    pub name: String,
    pub tool_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub permissions: Vec<String>,
    pub dangerous: bool,
    pub acked: bool,
    pub confirm_actions: Vec<String>,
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
                load_errors: vec![],
            }
        });
        if let Err(e) = crate::core::store::init() {
            logging::error("store_init_failed", json!({ "error": e }));
        }
        if let Err(e) = crate::core::chat::prune_old_sessions() {
            logging::error("chat_prune_failed", json!({ "error": e }));
        }
        if let Err(e) = crate::core::automation::store::expire_stale_pending_confirmations(
            crate::core::automation::now_ms(),
        ) {
            logging::error("pending_confirm_expire_failed", json!({ "error": e }));
        }
        if let Err(e) = crate::core::automation::store::recover_interrupted_runs() {
            logging::error("automation_recover_failed", json!({ "error": e }));
        }
        logging::info(
            "daemon_boot",
            json!({
                "tools": registry.tools.len(),
                "builtin": tools_paths.builtin_dir.display().to_string(),
            }),
        );
        let mut search_index = SearchIndex::new();
        Self::fill_search_index(&mut search_index, &registry.tools);
        let events = Arc::new(EventBus::new());
        let creator = Arc::new(CreatorService::new());
        {
            let bus = events.clone();
            creator.set_event_hook(Some(Arc::new(move |ev| {
                bus.broadcast(
                    "creator-event",
                    serde_json::to_value(&ev).unwrap_or(serde_json::Value::Null),
                );
            })));
        }
        {
            let bus = events.clone();
            let weak = Arc::downgrade(&creator);
            creator.set_state_hook(Some(Arc::new(move || {
                if let Some(svc) = weak.upgrade() {
                    bus.broadcast(
                        "creator-changed",
                        json!({ "draft": svc.current_draft() }),
                    );
                }
            })));
        }
        Self {
            registry: RwLock::new(registry),
            search_index: RwLock::new(search_index),
            runner: ActionRunner::new(),
            tools_paths,
            tools_dir,
            creator,
            events,
            shutdown: Arc::new(AtomicBool::new(false)),
            notify: RwLock::new(None),
            started_at: Instant::now(),
            started_unix: audit::now_secs(),
            actions_ok: AtomicU64::new(0),
            actions_fail: AtomicU64::new(0),
            actions_denied: AtomicU64::new(0),
            last_action_unix: Mutex::new(None),
            suggest_gate: SuggestGate::new(),
            semantic_index: RwLock::new(SemanticIndex::new()),
            history_index: RwLock::new(HistoryIndex::new()),
            related_index: RwLock::new(RelatedToolIndex::new()),
        }
    }

    pub fn events(&self) -> Arc<EventBus> {
        self.events.clone()
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        self.shutdown.clone()
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }

    pub fn is_shutdown_requested(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst)
    }

    fn emit_prefs_changed(&self, keys: &[&str]) {
        self.events.broadcast(
            "prefs-changed",
            json!({ "keys": keys }),
        );
    }

    fn emit_creator_changed(&self) {
        let draft = self.creator.current_draft();
        self.events.broadcast(
            "creator-changed",
            json!({ "draft": draft }),
        );
    }

    /// Reload notification for FS watcher / IPC (tools-changed + legacy notify).
    pub fn emit_tools_changed(&self) {
        self.bump();
    }

    /// Rebuild search extras from **cached** model listings only.
    /// Never calls blocking `list_models` / filesystem scans (boot must not
    /// hang on removable-volume TCC).
    fn fill_search_index(index: &mut SearchIndex, tools: &[Tool]) {
        let mut extra: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for tool in tools {
            if splash::is_splash_tool(tool) {
                splash::ensure_background_discover(tool);
                if let Some(models) = splash::cached_discovered_models(tool) {
                    let rows: Vec<(String, String)> = models
                        .into_iter()
                        .map(|m| (m.id, m.label))
                        .collect();
                    if !rows.is_empty() {
                        extra.insert(tool.id.clone(), rows);
                    }
                }
                continue;
            }
            // Non-Splash plugins currently have no model listings.
        }
        index.rebuild(tools, &extra);
    }

    /// After boot: probe Splash/Ollama once in the background and persist
    /// `<data>/engine-cache.json` (never blocks startup / IPC).
    pub fn schedule_engine_probe(&self) {
        crate::core::engine::schedule_startup_scan();
    }

    /// After boot: finish Splash model discovery in the background, then refresh
    /// the search index and notify listeners.
    pub fn schedule_model_discover(self: &Arc<Self>) {
        let daemon = Arc::clone(self);
        splash::set_discover_done_hook(Some(Arc::new({
            let daemon = Arc::clone(&daemon);
            move || {
                let tools = daemon.registry.read().tools.clone();
                {
                    let mut index = daemon.search_index.write();
                    Daemon::fill_search_index(&mut index, &tools);
                }
                daemon.bump();
            }
        })));
        let tool = self.registry.read().get("splash").cloned();
        if let Some(tool) = tool {
            splash::ensure_background_discover(&tool);
        }
    }

    pub fn search_tools(&self, query: &str, limit: Option<usize>) -> Vec<SearchHit> {
        let limit = limit.unwrap_or(40).min(100);
        let prefs = Prefs::load();
        let statuses: HashMap<String, ToolRuntimeStatus> = {
            let reg = self.registry.read();
            reg.tools
                .iter()
                .map(|t| (t.id.clone(), probe_tool_status(t)))
                .collect()
        };
        self.search_index
            .read()
            .search(query, limit, &prefs, &statuses)
    }

    pub fn suggest_tools(
        &self,
        query: &str,
    ) -> Result<Vec<crate::core::suggest::SuggestionCandidate>, String> {
        use crate::core::suggest::{
            catalog_summary, provider_for_target, resolved_target, run_suggest_pipeline,
            SuggestRequest, SuggestGate,
        };
        let q = query.trim();
        if q.is_empty() {
            self.suggest_cancel();
            return Ok(vec![]);
        }
        let prefs = Prefs::load();
        let target = resolved_target(&prefs);
        let (tools, pinned_top) = {
            let reg = self.registry.read();
            let pinned = prefs.pinned.iter().take(8).cloned().collect::<Vec<_>>();
            (reg.tools.clone(), pinned)
        };
        let index_hits = {
            let statuses: HashMap<String, ToolRuntimeStatus> = {
                let reg = self.registry.read();
                reg.tools
                    .iter()
                    .map(|t| (t.id.clone(), probe_tool_status(t)))
                    .collect()
            };
            self.search_index
                .read()
                .search(q, 8, &prefs, &statuses)
        };
        let recent: Vec<String> = audit::tail(12)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| {
                let tool = r.get("tool_id").or_else(|| r.get("toolId"))?.as_str()?;
                let action = r.get("action_id").or_else(|| r.get("actionId"))?.as_str()?;
                let outcome = r.get("outcome").and_then(|v| v.as_str()).unwrap_or("");
                if outcome == "ok" || outcome.is_empty() {
                    Some(format!("{tool}/{action}"))
                } else {
                    None
                }
            })
            .collect();
        let catalog = catalog_summary(&tools, 24);
        let cache_key = format!(
            "sem:{}|{}|{}",
            prefs.semantic_rerank.unwrap_or(true),
            prefs.embedding_model.as_deref().unwrap_or(""),
            SuggestGate::cache_key(
                &format!("{}|{}", target.as_storage_str(), q),
                &catalog,
                &pinned_top,
                &recent
            )
        );
        if let Some(hits) = self.suggest_gate.get_cached(&cache_key) {
            return Ok(hits);
        }
        let cancel = self.suggest_gate.begin();
        let req = SuggestRequest {
            query: q.to_string(),
            catalog_summary: catalog,
            pinned_top,
            recent_actions: recent,
            related_tools_summary: String::new(),
        };
        let provider = if target.is_off() {
            None
        } else {
            provider_for_target(&target, &prefs).ok()
        };
        let mut llm_calls = 0u32;
        let mut sem = self.semantic_index.write();
        let mut related = self.related_index.write();
        let hits = run_suggest_pipeline(
            q,
            &tools,
            &prefs,
            &index_hits,
            &mut sem,
            provider.as_deref(),
            &req,
            &cancel,
            &mut llm_calls,
            Some(&mut related),
        )?;
        drop(related);
        drop(sem);
        let _ = llm_calls;
        self.suggest_gate.put_cached(cache_key, hits.clone());
        Ok(hits)
    }

    pub fn suggest_cancel(&self) {
        self.suggest_gate.cancel_current();
    }

    pub fn suggestion_provider_status(
        &self,
    ) -> crate::core::suggest::SuggestionProviderStatus {
        crate::core::suggest::suggest_agent_status(&Prefs::load())
    }

    pub fn list_suggestion_models(&self) -> Vec<crate::core::suggest::SuggestionModelOption> {
        crate::core::suggest::list_suggestion_models()
    }

    pub fn get_ai_suggestions(&self) -> String {
        use crate::core::suggest::resolved_target;
        resolved_target(&Prefs::load()).as_storage_str()
    }

    pub fn set_ai_suggestions(&self, provider: &str) -> Result<String, String> {
        use crate::core::suggest::SuggestionTarget;
        let target = SuggestionTarget::parse(provider);
        // FollowDefault / Splash may soft-degrade at suggest time when no model is up.
        // Only hard-validate advanced pi targets so enabling the toggle always works.
        if matches!(target, SuggestionTarget::Pi { .. }) {
            let prefs = Prefs::load();
            let _ = crate::core::suggest::provider_for_target(&target, &prefs)?;
        }
        let stored = target.as_storage_str();
        let mut prefs = Prefs::load();
        prefs.ai_suggestions = Some(stored.clone());
        // Persist may also migrate legacy splash:* → on + default_llm_model.
        prefs.save().map_err(|e| e.to_string())?;
        let stored = crate::core::suggest::resolved_target(&Prefs::load()).as_storage_str();
        self.emit_prefs_changed(&["aiSuggestions", "defaultLlmModel"]);
        self.events.broadcast(
            "ai-suggestions-changed",
            json!({ "provider": stored }),
        );
        Ok(stored)
    }

    pub fn get_semantic_settings(&self) -> crate::core::SemanticSettingsView {
        crate::core::suggest::semantic_settings_view(&Prefs::load())
    }

    /// Re-detect: ensure Ollama + refresh lists (and light warmup when possible).
    pub fn refresh_semantic_settings(&self) -> crate::core::SemanticSettingsView {
        let prefs = Prefs::load();
        let view = crate::core::suggest::semantic_settings_view_ensuring(&prefs, true);
        if view.enabled && view.provider == "ollama" && !view.resolved_model.is_empty() {
            let model = view.resolved_model.clone();
            let ka = view.keep_alive.clone();
            std::thread::spawn(move || {
                let _ = crate::core::suggest::warmup_embedding(Some(&model), &ka);
            });
        }
        view
    }

    pub fn set_semantic_settings(
        &self,
        enabled: Option<bool>,
        embedding_model: Option<String>,
        embedding_keep_alive: Option<String>,
    ) -> Result<crate::core::SemanticSettingsView, String> {
        let mut prefs = Prefs::load();
        if let Some(on) = enabled {
            prefs.semantic_rerank = Some(on);
        }
        if let Some(model) = embedding_model {
            let trimmed = model.trim().to_string();
            if trimmed.is_empty() {
                prefs.embedding_model = None;
            } else {
                let validated = crate::core::suggest::validate_model_name(&trimmed)?;
                prefs.embedding_model = Some(validated);
            }
        }
        if let Some(ka) = embedding_keep_alive {
            let trimmed = ka.trim().to_string();
            prefs.embedding_keep_alive = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }
        prefs.save().map_err(|e| e.to_string())?;
        self.semantic_index.write().invalidate();
        self.history_index.write().invalidate();
        self.related_index.write().invalidate();
        self.emit_prefs_changed(&["semanticRerank", "embeddingModel", "embeddingKeepAlive"]);
        Ok(self.refresh_semantic_settings())
    }

    pub fn pull_embedding_model(
        &self,
        model: &str,
    ) -> Result<crate::core::suggest::OllamaPullResult, String> {
        let model_owned = model.to_string();
        self.events.broadcast(
            "ollama-pull-progress",
            json!({ "phase": "start", "model": model_owned }),
        );
        let events = self.events.clone();
        let model_cb = model_owned.clone();
        // Coalesce rapid ollama progress lines (~20Hz) so UI/subscribe sockets stay responsive.
        let mut throttle = crate::core::events::PullProgressThrottle::new(events, model_cb);
        let result = {
            let mut on_line = |line: &str| {
                throttle.push_line(line);
            };
            crate::core::suggest::pull_model(model, Some(&mut on_line))?
        };
        throttle.flush();
        drop(throttle);
        if result.ok {
            let mut prefs = Prefs::load();
            if prefs.embedding_model.as_deref().unwrap_or("").is_empty() {
                prefs.embedding_model = Some(result.model.clone());
                let _ = prefs.save();
            }
            self.semantic_index.write().invalidate();
            self.history_index.write().invalidate();
            self.related_index.write().invalidate();
            self.events.broadcast(
                "ollama-pull-progress",
                json!({ "phase": "done", "model": result.model, "ok": true }),
            );
        } else {
            self.events.broadcast(
                "ollama-pull-progress",
                json!({
                    "phase": "error",
                    "model": result.model,
                    "error": result.error,
                    "line": result.error,
                }),
            );
        }
        Ok(result)
    }

    /// Fire-and-forget warmup after daemon boot (does not download models).
    pub fn schedule_semantic_warmup(&self) {
        let prefs = Prefs::load();
        if !crate::core::suggest::semantic_rerank_enabled(&prefs) {
            return;
        }
        std::thread::spawn(move || {
            let ensure = crate::core::suggest::ensure_running();
            if !ensure.running {
                return;
            }
            let models = crate::core::suggest::OllamaEmbeddingProvider::list_embedding_models();
            let model = prefs
                .embedding_model
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| models.into_iter().next());
            let Some(model) = model else {
                return;
            };
            let ka = crate::core::suggest::ollama_keep_alive(prefs.embedding_keep_alive.as_deref());
            let _ = crate::core::suggest::warmup_embedding(Some(&model), &ka);
        });
    }

    pub fn creator_provider_context(&self) -> ProviderContext {
        let splash = self.registry.read().get("splash").cloned();
        let status = splash
            .as_ref()
            .map(|t| probe_tool_status(t))
            .unwrap_or_else(|| ToolRuntimeStatus {
                tool_id: "splash".into(),
                kind: StatusKind::Unknown,
                label: String::new(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            });
        let running = status.kind == StatusKind::Running;
        let prefs = Prefs::load();
        // Tool creation follows the agent provider (same model as chat /
        // automation). Splash/Ollama is only the legacy fallback when no agent
        // model resolves at all.
        let creator_agent = crate::core::agent::resolve_feature_agent(
            crate::core::agent::AiFeature::Creator,
            None,
            &prefs,
        );
        let ai_target = crate::core::agent::pi_target_for_agent(creator_agent.as_ref())
            .unwrap_or_else(|| crate::core::suggest::resolved_target(&prefs));
        let (default_model_label, default_model_provider) =
            match crate::core::intent::resolve_feature_endpoint(
                None,
                prefs.default_llm_model.as_deref(),
            ) {
                Some(r) => (
                    Some(r.label),
                    Some(r.backend.provider_kind().to_string()),
                ),
                None => (None, None),
            };
        ProviderContext {
            splash_running: running,
            splash_weights_released: status.weights_released,
            splash_model: status.model.clone(),
            splash_model_label: status.model.clone(),
            skill_path: crate::core::creator::resolve_skill_path(),
            ai_target,
            default_model_label,
            default_model_provider,
        }
    }

    pub fn creator_bootstrap(&self) -> CreatorBootstrap {
        self.creator
            .bootstrap(&self.creator_provider_context())
    }

    pub fn creator_providers(&self) -> Vec<ProviderStatus> {
        self.creator
            .list_providers(&self.creator_provider_context())
    }

    pub fn creator_draft(&self) -> Option<CreatorDraftView> {
        self.creator.current_draft()
    }

    pub fn creator_start(
        &self,
        provider: &str,
        prompt: &str,
        runtime_pref: Option<String>,
        tool_id_hint: Option<String>,
        name_hint: Option<String>,
        model: Option<String>,
        timeout_secs: Option<u64>,
        retry_errors: Option<String>,
    ) -> Result<CreatorDraftView, String> {
        let ctx = self.creator_provider_context();
        let status = self
            .creator
            .provider_status(provider, &ctx)
            .ok_or_else(|| format!("unknown provider `{provider}`"))?;
        if !status.available {
            let hint = status
                .hints
                .first()
                .map(|h| h.message.clone())
                .unwrap_or_else(|| "provider unavailable".into());
            return Err(hint);
        }
        let prefs = Prefs::load();
        let tools = self.registry.read().tools.clone();
        let related_tools = {
            let mut related = self.related_index.write();
            related.related(
                &tools,
                &prefs,
                prompt,
                crate::core::suggest::RELATED_TOP_K_CREATOR,
                crate::core::suggest::RELATED_MIN_SCORE,
            )
        };
        let view = self.creator.start_generate(
            provider,
            prompt,
            runtime_pref,
            tool_id_hint,
            name_hint,
            model,
            timeout_secs,
            retry_errors,
            related_tools,
            &ctx,
        )?;
        self.emit_creator_changed();
        Ok(view)
    }

    pub fn creator_cancel(&self) -> Option<CreatorDraftView> {
        let view = self.creator.cancel();
        self.emit_creator_changed();
        view
    }

    pub fn creator_discard(&self) -> Option<CreatorDraftView> {
        let view = self.creator.discard();
        self.emit_creator_changed();
        view
    }

    pub fn creator_retry(&self) -> Result<CreatorDraftView, String> {
        let view = self
            .creator
            .retry_with_errors(&self.creator_provider_context())?;
        self.emit_creator_changed();
        Ok(view)
    }

    pub fn creator_test(&self, action: Option<&str>) -> Result<CreatorDraftView, String> {
        let view = self.creator.test_draft(action)?;
        self.emit_creator_changed();
        Ok(view)
    }

    pub fn creator_install(&self, force: bool) -> Result<CreatorDraftView, String> {
        let view = self.creator.install_draft(&self.tools_paths, force)?;
        let _ = self.reload_registry();
        self.bump();
        self.emit_creator_changed();
        Ok(view)
    }

    pub fn set_notify(&self, f: NotifyFn) {
        *self.notify.write() = Some(f);
    }

    pub fn bump(&self) {
        self.events.broadcast(
            "tools-changed",
            json!({ "reason": "bump" }),
        );
        if let Some(f) = self.notify.read().as_ref() {
            f();
        }
    }

    pub fn shortcut_get(&self, kind: &str) -> Result<ShortcutStatus, String> {
        let prefs = Prefs::load();
        match kind {
            "global" => {
                let accelerator = resolved_global_shortcut(&prefs);
                Ok(ShortcutStatus {
                    display: shortcut_display(accelerator.as_deref()),
                    default: DEFAULT_GLOBAL_SHORTCUT.to_string(),
                    enabled: accelerator.is_some(),
                    accelerator,
                })
            }
            "creator" => {
                let accelerator = resolved_creator_shortcut(&prefs);
                Ok(ShortcutStatus {
                    display: shortcut_display(accelerator.as_deref()),
                    default: DEFAULT_CREATOR_SHORTCUT.to_string(),
                    enabled: accelerator.is_some(),
                    accelerator,
                })
            }
            other => Err(format!("unknown shortcut kind `{other}` (expected global|creator)")),
        }
    }

    /// Persist shortcut prefs. `accelerator` None + clear=false + restore_default=false keeps;
    /// clear disables; restore_default clears override; Some sets custom.
    pub fn shortcut_set(
        &self,
        kind: &str,
        accelerator: Option<String>,
        clear: bool,
        restore_default: bool,
    ) -> Result<ShortcutStatus, String> {
        let mut prefs = Prefs::load();
        let field = match kind {
            "global" => &mut prefs.global_shortcut,
            "creator" => &mut prefs.creator_shortcut,
            other => {
                return Err(format!(
                    "unknown shortcut kind `{other}` (expected global|creator)"
                ))
            }
        };
        if clear {
            *field = Some(String::new());
        } else if restore_default {
            *field = None;
        } else if let Some(raw) = accelerator {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                *field = Some(String::new());
            } else {
                *field = Some(trimmed);
            }
        } else {
            return Err("params.accelerator string, or clear/restoreDefault required".into());
        }
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&[if kind == "creator" {
            "creatorShortcut"
        } else {
            "globalShortcut"
        }]);
        self.shortcut_get(kind)
    }

    pub fn splash_config_set(
        &self,
        models_root: Option<String>,
        draft_root: Option<String>,
        clear_models_root: bool,
        clear_draft_root: bool,
    ) -> Result<SplashConfigView, String> {
        if clear_models_root {
            let _ = self.config_unset("models_root")?;
        } else if let Some(path) = models_root {
            let _ = self.config_set("models_root", &path)?;
        }
        if clear_draft_root {
            let _ = self.config_unset("draft_root")?;
        } else if let Some(path) = draft_root {
            let _ = self.config_set("draft_root", &path)?;
        }
        self.splash_config(None)
    }

    pub fn reload_registry(&self) -> Result<(), String> {
        let reg = load_tools_merged(&self.tools_paths).map_err(|e| e.to_string())?;
        {
            let mut index = self.search_index.write();
            Self::fill_search_index(&mut index, &reg.tools);
        }
        {
            self.semantic_index.write().invalidate();
            self.history_index.write().invalidate();
            self.related_index.write().invalidate();
        }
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
        plugin::runtime().list_models(&tool)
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
        let _ = crate::core::engine::migrate_engines_prefs(&mut prefs);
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
        let _ = crate::core::engine::migrate_engines_prefs(&mut prefs);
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
        let reg = self.registry.read();
        report.load_errors = reg
            .load_errors
            .iter()
            .map(|e| deps::LoadErrorView {
                path: e.path.clone(),
                message: e.message.clone(),
            })
            .collect();
        report.tool_count = reg.tools.len();
        report.store = Some(crate::core::store::doctor_store());
        report.health_summary = Some(self.health_summary());
        report
    }

    pub fn health_summary(&self) -> serde_json::Value {
        crate::core::health::collect(crate::core::health::DaemonIdentity::current(
            self.started_at.elapsed().as_secs(),
        ))
    }

    pub fn load_errors(&self) -> Vec<deps::LoadErrorView> {
        self.registry
            .read()
            .load_errors
            .iter()
            .map(|e| deps::LoadErrorView {
                path: e.path.clone(),
                message: e.message.clone(),
            })
            .collect()
    }

    pub fn tools_dirs(&self) -> ToolsDirsView {
        deps::tools_dirs_view(&self.tools_paths)
    }

    pub fn install_splash(&self) -> InstallResult {
        self.install_dep("splash")
    }

    pub fn install_dep(&self, package: &str) -> InstallResult {
        let result = deps::install_dep(package);
        crate::core::audit::append(&crate::core::audit::AuditRecord {
            ts_start: crate::core::audit::now_secs(),
            ts_end: crate::core::audit::now_secs(),
            duration_ms: 0,
            source: crate::core::audit::ActionSource::Internal,
            tool_id: "deps".into(),
            action_id: format!("install:{package}"),
            model: None,
            args_summary: vec![package.into()],
            runtime: Some("brew".into()),
            declared_permissions: vec![],
            requires_confirm: false,
            confirmed: true,
            outcome: if result.ok { "ok".into() } else { "error".into() },
            exit_code: None,
            error: if result.ok {
                None
            } else {
                Some(result.message.clone())
            },
            message: Some(result.message.clone()),
            ..Default::default()
        });
        if result.ok {
            self.bump();
        }
        result
    }

    pub fn wizard_status(&self) -> deps::WizardStatus {
        let deps = deps::deps_status();
        let config = self.splash_config(None).ok();
        let models_root = config
            .as_ref()
            .and_then(|c| c.splash_models_root.value.clone());
        let models_root_source = config
            .as_ref()
            .map(|c| c.splash_models_root.source.clone());
        let draft_root = config
            .as_ref()
            .and_then(|c| c.splash_draft_root.value.clone());
        let (models_count, model_names, models_error) = match self.list_models("splash") {
            Ok(list) => {
                let names: Vec<String> = list
                    .into_iter()
                    .map(|m| {
                        if m.label.is_empty() {
                            m.id
                        } else {
                            m.label
                        }
                    })
                    .collect();
                (names.len(), names, None)
            }
            Err(e) => (0, vec![], Some(e)),
        };
        let pi = pi::status();
        deps::wizard_status_from(
            deps,
            models_root,
            models_root_source,
            models_count,
            model_names,
            models_error,
            draft_root,
            pi,
        )
    }

    pub fn set_wizard_completed(&self, completed: bool) -> Result<deps::WizardStatus, String> {
        let mut prefs = Prefs::load();
        prefs.wizard_completed = Some(completed);
        prefs.save().map_err(|e| e.to_string())?;
        Ok(self.wizard_status())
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
        let models = plugin::runtime().list_models(&tool)?;
        let port = splash::port_of(&tool);
        pi::configure(port, &models)
    }

    /// Unified action entry (panel / CLI / IPC). Enforces confirm + writes audit.
    pub fn run(
        &self,
        tool_id: &str,
        action_id: &str,
        model: Option<&str>,
    ) -> Result<ActionResult, String> {
        self.run_with_options(tool_id, action_id, model, ActionSource::Internal, true)
    }

    pub fn run_with_options(
        &self,
        tool_id: &str,
        action_id: &str,
        model: Option<&str>,
        source: ActionSource,
        confirmed: bool,
    ) -> Result<ActionResult, String> {
        let tool = {
            let reg = self.registry.read();
            reg.get(tool_id)
                .cloned()
                .ok_or_else(|| format!("tool not found: {tool_id}"))?
        };
        let action = tool.actions.iter().find(|a| a.id == action_id);
        let prefs = Prefs::load();
        // Splash may use dynamic action ids (start / start:model) not listed in YAML.
        let need_confirm = if let Some(a) = action {
            requires_confirm(&tool, a, &prefs.acked_dangerous)
        } else {
            has_dangerous_permissions(tool.permissions.as_ref())
                && !prefs.has_acked_dangerous(&tool.id)
        };

        let ts_start = audit::now_secs();
        let t0 = audit::now_millis();
        let runtime = tool_runtime_label(&tool);
        let declared = permissions_summary(tool.permissions.as_ref());
        let args_sum = action
            .map(|a| args_summary(a, model))
            .unwrap_or_else(|| {
                model
                    .filter(|m| !m.is_empty())
                    .map(|m| vec![format!("model={m}")])
                    .unwrap_or_default()
            });

        logging::info(
            "action_start",
            json!({
                "source": source.as_str(),
                "tool": tool_id,
                "action": action_id,
                "confirmed": confirmed,
                "requires_confirm": need_confirm,
            }),
        );

        if need_confirm && !confirmed {
            let err = format!(
                "confirmation required for `{tool_id}/{action_id}` (pass confirmed / --yes)"
            );
            let ts_end = audit::now_secs();
            audit::append(&AuditRecord {
                ts_start,
                ts_end,
                duration_ms: (audit::now_millis().saturating_sub(t0)) as u64,
                source,
                tool_id: tool_id.into(),
                action_id: action_id.into(),
                model: model.map(|s| s.to_string()),
                args_summary: args_sum,
                runtime,
                declared_permissions: declared,
                requires_confirm: true,
                confirmed: false,
                outcome: "denied".into(),
                exit_code: None,
                error: Some(err.clone()),
                message: None,
                ..Default::default()
            });
            self.actions_denied.fetch_add(1, Ordering::Relaxed);
            *self.last_action_unix.lock() = Some(ts_end);
            logging::warn(
                "action_denied",
                json!({ "tool": tool_id, "action": action_id, "source": source.as_str() }),
            );
            return Err(err);
        }

        record_usage(tool_id, action_id);
        let result = self.runner.run(&tool, action_id, model);
        let ts_end = audit::now_secs();
        let duration_ms = (audit::now_millis().saturating_sub(t0)) as u64;
        *self.last_action_unix.lock() = Some(ts_end);

        match result {
            Ok(res) => {
                if need_confirm
                    && has_dangerous_permissions(tool.permissions.as_ref())
                    && !prefs.has_acked_dangerous(&tool.id)
                {
                    let mut p = Prefs::load();
                    p.ack_dangerous(&tool.id);
                    let _ = p.save();
                }
                audit::append(&AuditRecord {
                    ts_start,
                    ts_end,
                    duration_ms,
                    source,
                    tool_id: tool_id.into(),
                    action_id: action_id.into(),
                    model: model.map(|s| s.to_string()),
                    args_summary: args_sum,
                    runtime,
                    declared_permissions: declared,
                    requires_confirm: need_confirm,
                    confirmed,
                    outcome: "ok".into(),
                    exit_code: None,
                    error: None,
                    message: Some(res.message.clone()),
                    ..Default::default()
                });
                self.actions_ok.fetch_add(1, Ordering::Relaxed);
                logging::info(
                    "action_ok",
                    json!({
                        "tool": tool_id,
                        "action": action_id,
                        "duration_ms": duration_ms,
                    }),
                );
                self.bump();
                self.events.broadcast(
                    "status-changed",
                    json!({ "toolId": tool_id }),
                );
                Ok(res)
            }
            Err(e) => {
                let (exit_code, err_s) = match &e {
                    ActionError::ExitStatus(code, msg) => (Some(*code), format!("{msg}")),
                    other => (None, other.to_string()),
                };
                audit::append(&AuditRecord {
                    ts_start,
                    ts_end,
                    duration_ms,
                    source,
                    tool_id: tool_id.into(),
                    action_id: action_id.into(),
                    model: model.map(|s| s.to_string()),
                    args_summary: args_sum,
                    runtime,
                    declared_permissions: declared,
                    requires_confirm: need_confirm,
                    confirmed,
                    outcome: "error".into(),
                    exit_code,
                    error: Some(err_s.clone()),
                    message: None,
                    ..Default::default()
                });
                self.actions_fail.fetch_add(1, Ordering::Relaxed);
                logging::error(
                    "action_fail",
                    json!({
                        "tool": tool_id,
                        "action": action_id,
                        "error": err_s,
                        "duration_ms": duration_ms,
                    }),
                );
                self.events.broadcast(
                    "status-changed",
                    json!({ "toolId": tool_id }),
                );
                Err(e.to_string())
            }
        }
    }

    pub fn metrics(&self) -> MetricsReport {
        MetricsReport {
            pid: std::process::id(),
            uptime_secs: self.started_at.elapsed().as_secs(),
            started_at: self.started_unix,
            socket: crate::core::paths::socket_path()
                .to_string_lossy()
                .into_owned(),
            data_dir: resolve_data_dir().to_string_lossy().into_owned(),
            tool_count: self.registry.read().tools.len(),
            actions_ok: self.actions_ok.load(Ordering::Relaxed),
            actions_fail: self.actions_fail.load(Ordering::Relaxed),
            actions_denied: self.actions_denied.load(Ordering::Relaxed),
            last_action_at: *self.last_action_unix.lock(),
            audit_path: audit::audit_store_path().to_string_lossy().into_owned(),
            audit_bytes: rotate::file_size(&audit::audit_store_path()),
            daemon_log_path: logging::daemon_log_path().to_string_lossy().into_owned(),
            daemon_log_bytes: rotate::file_size(&logging::daemon_log_path()),
            crash_log_path: logging::crash_log_path().to_string_lossy().into_owned(),
        }
    }

    pub fn permissions_report(&self) -> Vec<PermissionRow> {
        let prefs = Prefs::load();
        self.registry
            .read()
            .tools
            .iter()
            .map(|t| {
                let dangerous = has_dangerous_permissions(t.permissions.as_ref());
                PermissionRow {
                    tool_id: t.id.clone(),
                    name: t.name.clone(),
                    tool_type: format!("{:?}", t.tool_type).to_ascii_lowercase(),
                    runtime: t.runtime.map(|r| format!("{r:?}").to_ascii_lowercase()),
                    permissions: permissions_summary(t.permissions.as_ref()),
                    dangerous,
                    acked: prefs.has_acked_dangerous(&t.id),
                    confirm_actions: t
                        .actions
                        .iter()
                        .filter(|a| requires_confirm(t, a, &prefs.acked_dangerous))
                        .map(|a| a.id.clone())
                        .collect(),
                }
            })
            .collect()
    }

    pub fn audit_tail(&self, limit: usize) -> Result<Vec<serde_json::Value>, String> {
        audit::tail(limit)
    }

    pub fn search_history(
        &self,
        query: &str,
        limit: Option<usize>,
        since_ts: Option<u64>,
    ) -> Result<HistorySearchResult, String> {
        let prefs = Prefs::load();
        let limit = limit.unwrap_or(20).clamp(1, 100);
        let q = HistorySearchQuery {
            query: query.to_string(),
            limit,
            since_ts,
            until_ts: None,
        };
        if query.trim().is_empty() {
            let records = audit::tail_records(limit)?;
            let tools = self.registry.read().tools.clone();
            let mut index = self.history_index.write();
            return Ok(index.search(&records, &tools, &prefs, &q));
        }
        let records = audit::tail_records(HISTORY_MAX_ROWS)?;
        let tools = self.registry.read().tools.clone();
        let mut index = self.history_index.write();
        Ok(index.search(&records, &tools, &prefs, &q))
    }

    pub fn audit_clear(&self) -> Result<(), String> {
        audit::clear()?;
        self.history_index.write().invalidate();
        logging::info("audit_cleared", json!({}));
        Ok(())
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
            ..Default::default()
        };
        prefs.save().map_err(|e| e.to_string())?;
        splash::invalidate_discover_cache();
        self.bump();
        self.emit_prefs_changed(&[
            "pinned",
            "usage",
            "theme",
            "globalShortcut",
            "creatorShortcut",
            "spotlightOpacity",
            "aiSuggestions",
            "defaultLlmModel",
            "semanticRerank",
        ]);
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
        if let Some(store) = &doctor.store {
            out.push_str(&format!("state_db: {}\n", store.path));
            out.push_str(&format!("schema: {}\n", store.schema));
            out.push_str(&format!(
                "store: automations={} runs={} meta={}\n",
                store.automations, store.runs, store.meta
            ));
        }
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
        out.push_str("\n== metrics ==\n");
        if let Ok(j) = serde_json::to_string_pretty(&self.metrics()) {
            out.push_str(&j);
            out.push('\n');
        }
        out.push_str("\n== permissions ==\n");
        if let Ok(j) = serde_json::to_string_pretty(&self.permissions_report()) {
            out.push_str(&j);
            out.push('\n');
        }
        out.push_str("\n== audit tail (40) ==\n");
        match self.audit_tail(40) {
            Ok(rows) if rows.is_empty() => out.push_str("(none)\n"),
            Ok(rows) => {
                for r in rows {
                    if let Ok(s) = serde_json::to_string(&r) {
                        out.push_str(&s);
                        out.push('\n');
                    }
                }
            }
            Err(e) => out.push_str(&format!("(error: {e})\n")),
        }
        out.push_str("\n== daemon log tail (80) ==\n");
        let dlog = logging::tail_daemon_log(80);
        if dlog.is_empty() {
            out.push_str("(none)\n");
        } else {
            for line in dlog {
                out.push_str(&line);
                out.push('\n');
            }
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
        let status = autostart_status().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["autostart"]);
        Ok(status)
    }

    pub fn get_theme(&self) -> Result<crate::core::prefs::ThemeStatus, String> {
        Ok(Prefs::load().theme_status())
    }

    pub fn set_theme(
        &self,
        preference: crate::core::prefs::ThemePreference,
    ) -> Result<crate::core::prefs::ThemeStatus, String> {
        let mut prefs = Prefs::load();
        prefs.theme = Some(preference);
        prefs.save().map_err(|e| e.to_string())?;
        let status = prefs.theme_status();
        self.emit_prefs_changed(&["theme"]);
        self.events.broadcast(
            "theme-changed",
            serde_json::to_value(&status).unwrap_or(serde_json::Value::Null),
        );
        Ok(status)
    }

    pub fn get_spotlight_opacity(&self) -> u8 {
        Prefs::load().spotlight_opacity_percent()
    }

    pub fn set_spotlight_opacity(&self, percent: u8) -> Result<u8, String> {
        let clamped = crate::core::prefs::clamp_spotlight_opacity(percent);
        let mut prefs = Prefs::load();
        prefs.spotlight_opacity = Some(clamped);
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["spotlightOpacity"]);
        self.events.broadcast(
            "spotlight-opacity-changed",
            json!({ "percent": clamped }),
        );
        Ok(clamped)
    }

    pub fn reload(&self) -> Result<Vec<ToolView>, String> {
        self.reload_registry()?;
        self.bump();
        Ok(self.list_tools())
    }

    pub fn tooldev_validate(
        &self,
        path: &std::path::Path,
    ) -> Result<crate::core::tooldev::ValidateReport, String> {
        crate::core::tooldev::validate_path(path)
    }

    pub fn tooldev_test(
        &self,
        path: &std::path::Path,
        opts: &crate::core::tooldev::TestOptions,
    ) -> Result<Vec<crate::core::tooldev::TestResult>, String> {
        crate::core::tooldev::test_tool(path, opts)
    }

    pub fn tooldev_install(
        &self,
        path: &std::path::Path,
        dir: &str,
        force: bool,
    ) -> Result<serde_json::Value, String> {
        let target = crate::core::tooldev::InstallTarget::parse(dir)?;
        let result = crate::core::tooldev::install_tool(path, &target, force)?;
        let (reloaded, reload_error) = match self.reload() {
            Ok(_) => (true, None::<String>),
            Err(e) => (false, Some(e)),
        };
        Ok(json!({
            "ok": result.ok,
            "id": result.id,
            "path": result.path,
            "target": result.target,
            "backup": result.backup,
            "next": result.next,
            "message": result.message,
            "reloaded": reloaded,
            "reloadError": reload_error,
        }))
    }

    pub fn tooldev_uninstall(
        &self,
        id: &str,
        force: bool,
    ) -> Result<serde_json::Value, String> {
        let result = crate::core::tooldev::uninstall_tool(id, force)?;
        let (reloaded, reload_error) = match self.reload() {
            Ok(_) => (true, None::<String>),
            Err(e) => (false, Some(e)),
        };
        Ok(json!({
            "ok": result.ok,
            "id": result.id,
            "removed": result.removed,
            "backup": result.backup,
            "source": result.source,
            "message": result.message,
            "reloaded": reloaded,
            "reloadError": reload_error,
        }))
    }

    pub fn update_tool_metadata(
        &self,
        id: &str,
        name: &str,
        group: Option<&str>,
        icon: Option<&str>,
        description: Option<&str>,
        keywords: Vec<String>,
        aliases: Vec<String>,
    ) -> Result<serde_json::Value, String> {
        let result = crate::core::tooldev::update_tool_metadata(
            id,
            crate::core::tooldev::MetadataPatch {
                name: name.to_string(),
                group: group.map(|s| s.to_string()),
                icon: icon.map(|s| s.to_string()),
                description: description.map(|s| s.to_string()),
                keywords,
                aliases,
            },
        )?;
        let (reloaded, reload_error) = match self.reload() {
            Ok(_) => (true, None::<String>),
            Err(e) => (false, Some(e)),
        };
        Ok(json!({
            "ok": result.ok,
            "id": result.id,
            "path": result.path,
            "source": result.source,
            "backup": result.backup,
            "reloaded": reloaded,
            "reloadError": reload_error,
        }))
    }

    pub fn tooldev_templates(&self) -> serde_json::Value {
        crate::core::tooldev::templates_json()
    }

    pub fn tooldev_scaffold(
        &self,
        name: &str,
        runtime: &str,
        dir: Option<&str>,
        force: bool,
    ) -> Result<serde_json::Value, String> {
        let runtime = crate::core::tooldev::RuntimeKind::parse(runtime)?;
        let parent_dir = match dir {
            Some(d) if !d.trim().is_empty() => std::path::PathBuf::from(d),
            _ => crate::core::tooldev::default_tools_dir(),
        };
        let result = crate::core::tooldev::scaffold(&crate::core::tooldev::ScaffoldRequest {
            name: name.to_string(),
            runtime,
            parent_dir,
            force,
        })?;
        let (reloaded, reload_error) = match self.reload() {
            Ok(_) => (true, None::<String>),
            Err(e) => (false, Some(e)),
        };
        Ok(json!({
            "ok": true,
            "tool_id": result.tool_id,
            "tool_dir": result.tool_dir,
            "runtime": result.runtime,
            "entry": result.entry,
            "yaml": result.yaml_path,
            "script": result.script_path,
            "action": result.action_id,
            "reloaded": reloaded,
            "reload_error": reload_error,
            "run": format!("quickbar run {} {} --yes", result.tool_id, result.action_id),
        }))
    }

    // --- v0.7: capabilities / automation / chat / intent -----------------

    pub fn capabilities_list(&self, query: Option<&str>) -> crate::core::capabilities::CapabilityList {
        let tools = self.registry.read().tools.clone();
        crate::core::capabilities::list_capabilities(&tools, query)
    }

    pub fn capabilities_show(
        &self,
        id: &str,
    ) -> Result<crate::core::capabilities::Capability, String> {
        let tools = self.registry.read().tools.clone();
        crate::core::capabilities::show_capability(&tools, id)
            .ok_or_else(|| format!("capability not found: {id}"))
    }

    pub fn capability_ai_guide(&self) -> crate::core::capabilities::AiGuideReport {
        let tools = self.registry.read().tools.clone();
        crate::core::capabilities::build_ai_guide(&tools)
    }

    pub fn capability_invoke(
        &self,
        id: &str,
        args: serde_json::Value,
        allowed: Option<&[String]>,
        unattended: bool,
        confirmed: bool,
    ) -> crate::core::automation::InvokeResult {
        self.capability_invoke_with_provider(id, args, allowed, unattended, confirmed, None)
    }

    pub fn capability_invoke_with_provider(
        &self,
        id: &str,
        args: serde_json::Value,
        allowed: Option<&[String]>,
        unattended: bool,
        confirmed: bool,
        provider_id: Option<&str>,
    ) -> crate::core::automation::InvokeResult {
        self.capability_invoke_full(
            id,
            args,
            allowed,
            unattended,
            confirmed,
            provider_id,
            crate::core::automation::InvokeExtras::default(),
        )
    }

    pub fn capability_invoke_full(
        &self,
        id: &str,
        args: serde_json::Value,
        allowed: Option<&[String]>,
        unattended: bool,
        confirmed: bool,
        provider_id: Option<&str>,
        extras: crate::core::automation::InvokeExtras<'_>,
    ) -> crate::core::automation::InvokeResult {
        crate::core::automation::invoke_capability_full(
            self,
            id,
            args,
            allowed,
            unattended,
            confirmed,
            provider_id,
            extras,
        )
    }

    pub fn chat_context(&self) -> serde_json::Value {
        let tools = self.registry.read().tools.clone();
        crate::core::chat_context::chat_context_json(&tools)
    }

    pub fn get_agent_permissions(&self) -> serde_json::Value {
        let prefs = Prefs::load();
        crate::core::agent::AgentPermissionsView::from_prefs(&prefs).to_json()
    }

    pub fn set_agent_permissions(
        &self,
        default_mode: Option<&str>,
        overrides: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        let mut prefs = Prefs::load();
        let view =
            crate::core::agent::apply_agent_permissions(&mut prefs, default_mode, overrides)?;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["agentPermissionDefault", "agentPermissionOverrides"]);
        Ok(view.to_json())
    }

    pub fn automation_list(&self) -> Result<Vec<crate::core::automation::Automation>, String> {
        crate::core::automation::list_automations()
    }

    pub fn automation_show(
        &self,
        id: &str,
    ) -> Result<crate::core::automation::Automation, String> {
        crate::core::automation::load_automation(id)
    }

    pub fn automation_create(
        &self,
        input: crate::core::automation::CreateAutomationInput,
    ) -> Result<crate::core::automation::Automation, String> {
        let a = crate::core::automation::create_automation(input)?;
        self.events.broadcast(
            "automations-changed",
            json!({ "op": "create", "id": a.id }),
        );
        Ok(a)
    }

    pub fn automation_update(
        &self,
        id: &str,
        patch: serde_json::Value,
    ) -> Result<crate::core::automation::Automation, String> {
        let a = crate::core::automation::update_automation(id, patch)?;
        self.events.broadcast(
            "automations-changed",
            json!({ "op": "update", "id": a.id }),
        );
        Ok(a)
    }

    pub fn automation_delete(&self, id: &str) -> Result<bool, String> {
        let ok = crate::core::automation::delete_automation(id)?;
        if ok {
            self.events.broadcast(
                "automations-changed",
                json!({ "op": "delete", "id": id }),
            );
        }
        Ok(ok)
    }

    pub fn automation_set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<crate::core::automation::Automation, String> {
        let a = crate::core::automation::set_enabled(id, enabled)?;
        self.events.broadcast(
            "automations-changed",
            json!({ "op": if enabled { "enable" } else { "disable" }, "id": a.id }),
        );
        Ok(a)
    }

    pub fn automation_run(
        &self,
        id: &str,
        manual: bool,
    ) -> Result<crate::core::automation::AutomationRun, String> {
        crate::core::automation::run_automation(self, id, manual, None)
    }

    pub fn automation_cancel_run(&self, run_id: &str) -> Result<serde_json::Value, String> {
        crate::core::automation::cancel_run(run_id)
    }

    pub fn automation_confirm_run(
        &self,
        run_id: &str,
        capability_id: &str,
        confirmation_token: &str,
    ) -> Result<crate::core::automation::AutomationRun, String> {
        crate::core::automation::confirm_run(self, run_id, capability_id, confirmation_token)
    }

    pub fn automation_runs(
        &self,
        automation_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<crate::core::automation::AutomationRun>, String> {
        crate::core::automation::list_runs(automation_id, limit)
    }

    pub fn list_llm_models(&self) -> Vec<crate::core::intent::LlmModelOption> {
        // IPC listing stays cache-first so Settings never hangs on discovery.
        crate::core::intent::list_llm_model_options_cached()
    }

    pub fn get_default_llm_model(&self) -> serde_json::Value {
        let prefs = Prefs::load();
        let configured = prefs
            .default_llm_model
            .clone()
            .unwrap_or_default();
        let resolved = crate::core::intent::resolve_model_label(
            None,
            prefs.default_llm_model.as_deref(),
        );
        let (effective, source) = match resolved {
            Some((label, src)) => (
                Some(label),
                match src {
                    crate::core::intent::ModelSource::Override => "override",
                    crate::core::intent::ModelSource::Prefs => "prefs",
                    crate::core::intent::ModelSource::Discovered => "discovered",
                },
            ),
            None => (None, "none"),
        };
        json!({
            "configured": configured,
            "effective": effective,
            "source": source,
            "models": self.list_llm_models(),
        })
    }

    pub fn set_default_llm_model(&self, model: &str) -> Result<serde_json::Value, String> {
        let stored = crate::core::agent::normalize_storage_label(model);
        let mut prefs = Prefs::load();
        prefs.default_llm_model = stored;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["defaultLlmModel"]);
        self.events.broadcast(
            "default-llm-model-changed",
            json!({ "configured": prefs.default_llm_model.clone().unwrap_or_default() }),
        );
        Ok(self.get_default_llm_model())
    }

    pub fn get_agents_status(&self) -> serde_json::Value {
        let mut v = crate::core::agent::agents_status_json();
        if let Some(obj) = v.as_object_mut() {
            obj.insert(
                "modules".into(),
                crate::core::agent::module_agent_prefs_json(&Prefs::load()),
            );
        }
        v
    }

    pub fn set_module_agent(
        &self,
        module: &str,
        value: &str,
    ) -> Result<serde_json::Value, String> {
        let stored = crate::core::agent::normalize_module_override(value);
        let mut prefs = Prefs::load();
        match module.trim().to_ascii_lowercase().as_str() {
            "suggest" | "suggestions" | "ai_suggestions" => prefs.agent_suggest = stored,
            "chat" => prefs.agent_chat = stored,
            "automation" => prefs.agent_automation = stored,
            "creator" | "create" => prefs.agent_creator = stored,
            other => return Err(format!("unknown module `{other}` (suggest|chat|automation|creator)")),
        }
        let _ = crate::core::agent::migrate_agents_prefs(&mut prefs);
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["agentModules"]);
        // Cheap reply: listing agent models here can take seconds (pi CLI
        // discovery) and made the settings picker time out.
        Ok(serde_json::json!({
            "modules": crate::core::agent::module_agent_prefs_json(&prefs),
        }))
    }

    /// Set a module's reasoning effort (`default` clears it).
    pub fn set_module_agent_effort(
        &self,
        module: &str,
        effort: &str,
    ) -> Result<serde_json::Value, String> {
        let raw = effort.trim().to_ascii_lowercase();
        let stored = if raw.is_empty() || raw == "default" {
            None
        } else {
            Some(raw)
        };
        let mut prefs = Prefs::load();
        match module.trim().to_ascii_lowercase().as_str() {
            "suggest" | "suggestions" | "ai_suggestions" => prefs.agent_suggest_effort = stored,
            "chat" => prefs.agent_chat_effort = stored,
            "automation" => prefs.agent_automation_effort = stored,
            "creator" | "create" => prefs.agent_creator_effort = stored,
            other => {
                return Err(format!(
                    "unknown module `{other}` (suggest|chat|automation|creator)"
                ))
            }
        }
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["agentModules"]);
        Ok(serde_json::json!({
            "modules": crate::core::agent::module_agent_prefs_json(&prefs),
        }))
    }

    pub fn set_default_agent(&self, agent_id: &str) -> Result<serde_json::Value, String> {
        let trimmed = agent_id.trim();
        let stored = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
        let mut prefs = Prefs::load();
        prefs.default_agent = stored;
        let _ = crate::core::agent::migrate_agents_prefs(&mut prefs);
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["defaultAgent"]);
        Ok(self.get_agents_status())
    }

    pub fn set_default_effort(&self, effort: &str) -> Result<serde_json::Value, String> {
        let t = effort.trim();
        let stored = if t.is_empty() || t.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(t.to_string())
        };
        let mut prefs = Prefs::load();
        prefs.default_effort = stored;
        let _ = crate::core::agent::migrate_agents_prefs(&mut prefs);
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["defaultEffort"]);
        Ok(self.get_agents_status())
    }

    pub fn set_agent_pi_enabled(&self, enabled: bool) -> Result<serde_json::Value, String> {
        self.set_agent_enabled("pi", enabled)
    }

    pub fn set_agent_enabled(
        &self,
        provider_id: &str,
        enabled: bool,
    ) -> Result<serde_json::Value, String> {
        let mut prefs = Prefs::load();
        crate::core::agent::apply_provider_config(
            &mut prefs,
            provider_id.trim(),
            crate::core::agent::ProviderConfigPatch {
                enabled: Some(enabled),
                ..Default::default()
            },
        )?;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["agentEnabled", "agentPiEnabled"]);
        Ok(self.get_agents_status())
    }

    pub fn get_agent_catalog(&self) -> serde_json::Value {
        crate::core::agent::AgentCatalog::catalog_json()
    }

    pub fn probe_agent(&self, provider_id: &str) -> Result<serde_json::Value, String> {
        let id = provider_id.trim();
        if id.is_empty() {
            return Err("provider id required".into());
        }
        let probe = crate::core::agent::default_registry()
            .probe(id)
            .ok_or_else(|| format!("unknown agent `{id}`"))?;
        Ok(json!({
            "providerId": id,
            "probe": probe.to_json(),
            "agents": self.get_agents_status(),
        }))
    }

    pub fn list_agent_models(&self, provider_id: &str) -> Result<serde_json::Value, String> {
        let id = provider_id.trim();
        if id.is_empty() {
            return Err("provider id required".into());
        }
        let models = crate::core::agent::default_registry().list_models_for(id)?;
        Ok(json!({
            "providerId": id,
            "models": models,
        }))
    }

    pub fn agent_effort_options(
        &self,
        provider_id: &str,
        model: &str,
    ) -> serde_json::Value {
        let options = crate::core::agent::default_registry()
            .effort_options_for(provider_id.trim(), model.trim());
        json!({
            "providerId": provider_id,
            "model": model,
            "options": options,
        })
    }

    pub fn test_agent_connection(&self, provider_id: &str) -> Result<serde_json::Value, String> {
        let id = provider_id.trim();
        if id.is_empty() {
            return Err("provider id required".into());
        }
        let result = crate::core::agent::default_registry()
            .test_connection(id)
            .ok_or_else(|| format!("unknown agent `{id}`"))?;
        Ok(json!({
            "providerId": id,
            "result": result.to_json(),
        }))
    }

    pub fn update_agent_provider_config(
        &self,
        provider_id: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let id = provider_id.trim();
        if id.is_empty() {
            return Err("provider id required".into());
        }
        let extra_args = params
            .get("extraArgs")
            .or_else(|| params.get("extra_args"))
            .and_then(|v| {
                if let Some(arr) = v.as_array() {
                    Some(
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect::<Vec<_>>(),
                    )
                } else {
                    v.as_str().map(|s| {
                        s.split_whitespace()
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                }
            });
        let timeout_secs = params
            .get("timeoutSecs")
            .or_else(|| params.get("timeout_secs"))
            .and_then(|v| v.as_u64());
        let patch = crate::core::agent::ProviderConfigPatch {
            enabled: params.get("enabled").and_then(|v| v.as_bool()),
            command: params
                .get("command")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            extra_args,
            env_text: params
                .get("envText")
                .or_else(|| params.get("env_text"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            default_model: params
                .get("defaultModel")
                .or_else(|| params.get("default_model"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            default_effort: params
                .get("defaultEffort")
                .or_else(|| params.get("default_effort"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            timeout_secs,
            permissions: params
                .get("permissions")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            env: None,
        };
        let mut prefs = Prefs::load();
        crate::core::agent::apply_provider_config(&mut prefs, id, patch)?;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["agentProviderConfig"]);
        Ok(self.get_agents_status())
    }

    pub fn refresh_agents(&self) -> serde_json::Value {
        let mut v = crate::core::agent::refresh_agents_status_json();
        if let Some(obj) = v.as_object_mut() {
            obj.insert(
                "modules".into(),
                crate::core::agent::module_agent_prefs_json(&Prefs::load()),
            );
        }
        v
    }

    // ── Model engines (Splash / Ollama / …) ──────────────────────────────

    pub fn get_engines_status(&self) -> serde_json::Value {
        crate::core::engine::engines_status_json()
    }

    pub fn refresh_engines(&self) -> serde_json::Value {
        crate::core::engine::refresh_engines_status_json()
    }

    pub fn get_engine_catalog(&self) -> serde_json::Value {
        crate::core::engine::EngineCatalog::catalog_json()
    }

    pub fn probe_engine(&self, engine_id: &str) -> Result<serde_json::Value, String> {
        let id = engine_id.trim();
        if id.is_empty() {
            return Err("engine id required".into());
        }
        let status = crate::core::engine::default_registry()
            .probe(id)
            .ok_or_else(|| format!("unknown engine `{id}`"))?;
        Ok(json!({
            "engineId": id,
            "status": status.to_json(),
            "engines": self.get_engines_status(),
        }))
    }

    pub fn list_engine_models(&self, engine_id: &str) -> Result<serde_json::Value, String> {
        let id = engine_id.trim();
        if id.is_empty() {
            return Err("engine id required".into());
        }
        let models = crate::core::engine::default_registry().list_models_for(id)?;
        Ok(json!({
            "engineId": id,
            "models": models,
        }))
    }

    pub fn engine_action(
        &self,
        engine_id: &str,
        action: &str,
        model: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let id = engine_id.trim();
        if id.is_empty() {
            return Err("engine id required".into());
        }
        // Persist preferred model on switch.
        if action.trim().eq_ignore_ascii_case("switch") {
            if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
                let mut prefs = Prefs::load();
                crate::core::engine::apply_engine_config(
                    &mut prefs,
                    id,
                    crate::core::engine::EngineConfigPatch {
                        preferred_model: Some(m.to_string()),
                        ..Default::default()
                    },
                )?;
                // Embedding selection also updates semantic prefs when on ollama.
                if id == "ollama"
                    && crate::core::embed::ollama::is_embedding_model_name(m)
                {
                    prefs.embedding_model = Some(m.to_string());
                }
                prefs.save().map_err(|e| e.to_string())?;
            }
        }
        let result = crate::core::engine::default_registry().action(id, action, model)?;
        if id == "splash" {
            splash::invalidate_discover_cache();
            self.bump();
        }
        Ok(json!({
            "result": result.to_json(),
            "engines": self.get_engines_status(),
        }))
    }

    pub fn set_engine_enabled(
        &self,
        engine_id: &str,
        enabled: bool,
    ) -> Result<serde_json::Value, String> {
        let mut prefs = Prefs::load();
        crate::core::engine::apply_engine_config(
            &mut prefs,
            engine_id.trim(),
            crate::core::engine::EngineConfigPatch {
                enabled: Some(enabled),
                ..Default::default()
            },
        )?;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["engineEnabled"]);
        Ok(self.get_engines_status())
    }

    pub fn set_engine_auto_start(
        &self,
        engine_id: &str,
        auto_start: bool,
    ) -> Result<serde_json::Value, String> {
        let mut prefs = Prefs::load();
        crate::core::engine::apply_engine_config(
            &mut prefs,
            engine_id.trim(),
            crate::core::engine::EngineConfigPatch {
                auto_start: Some(auto_start),
                ..Default::default()
            },
        )?;
        prefs.save().map_err(|e| e.to_string())?;
        self.emit_prefs_changed(&["engineAutoStart"]);
        Ok(self.get_engines_status())
    }

    pub fn update_engine_config(
        &self,
        engine_id: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let id = engine_id.trim();
        if id.is_empty() {
            return Err("engine id required".into());
        }
        let extra_args = params
            .get("extraArgs")
            .or_else(|| params.get("extra_args"))
            .and_then(|v| {
                if let Some(arr) = v.as_array() {
                    Some(
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect::<Vec<_>>(),
                    )
                } else {
                    v.as_str().map(|s| {
                        s.split_whitespace()
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                }
            });
        let port = params
            .get("port")
            .and_then(|v| v.as_u64())
            .and_then(|n| u16::try_from(n).ok());
        let models_root = if params
            .get("clearModelsRoot")
            .or_else(|| params.get("clear_models_root"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            Some(None)
        } else {
            params
                .get("modelsRoot")
                .or_else(|| params.get("models_root"))
                .and_then(|v| v.as_str())
                .map(|s| splash::expand_user_path(s))
        };
        let draft_root = if params
            .get("clearDraftRoot")
            .or_else(|| params.get("clear_draft_root"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            Some(None)
        } else {
            params
                .get("draftRoot")
                .or_else(|| params.get("draft_root"))
                .and_then(|v| v.as_str())
                .map(|s| splash::expand_user_path(s))
        };
        let patch = crate::core::engine::EngineConfigPatch {
            enabled: params.get("enabled").and_then(|v| v.as_bool()),
            auto_start: params
                .get("autoStart")
                .or_else(|| params.get("auto_start"))
                .and_then(|v| v.as_bool()),
            command: params
                .get("command")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            port,
            base_url: params
                .get("baseUrl")
                .or_else(|| params.get("base_url"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            models_root,
            draft_root,
            extra_args,
            env_text: params
                .get("envText")
                .or_else(|| params.get("env_text"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            preferred_model: params
                .get("preferredModel")
                .or_else(|| params.get("preferred_model"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            env: None,
        };
        let mut prefs = Prefs::load();
        crate::core::engine::apply_engine_config(&mut prefs, id, patch)?;
        prefs.save().map_err(|e| e.to_string())?;
        if id == "splash" {
            splash::invalidate_discover_cache();
            self.bump();
        }
        self.emit_prefs_changed(&["engineConfig"]);
        Ok(self.get_engines_status())
    }

    pub fn engine_logs_path(&self, engine_id: &str) -> serde_json::Value {
        let path = crate::core::engine::default_registry()
            .logs_path(engine_id.trim())
            .map(|p| p.to_string_lossy().into_owned());
        json!({ "engineId": engine_id, "path": path })
    }

    pub fn automation_draft(&self, query: &str) -> serde_json::Value {
        let prefs = Prefs::load();
        let tools = self.registry.read().tools.clone();
        let catalog =
            crate::core::capabilities::compact_capabilities_summary(&tools, 3500);
        let drafted = crate::core::intent::draft_automation_tab_mode(
            query,
            prefs.default_llm_model.as_deref(),
            Some(&catalog),
            &tools,
        );
        let mut draft = drafted.value;
        // Error / clarification: ensure source and return as-is (no schedule enrich).
        if draft.get("error").is_some() || draft.get("needsClarification").is_some() {
            if let Some(obj) = draft.as_object_mut() {
                obj.insert("source".into(), json!(drafted.source));
                if let Some(w) = drafted.warning {
                    obj.insert("warning".into(), json!(w));
                }
            }
            return draft;
        }
        if let Some(trigger_val) = draft.get("trigger").cloned() {
            match serde_json::from_value::<crate::core::automation::AutomationTrigger>(
                trigger_val.clone(),
            ) {
                Ok(mut t) => {
                    crate::core::automation::refresh_trigger(&mut t, None);
                    let (summary, next) = crate::core::automation::describe_schedule(&t, 3);
                    if let Some(obj) = draft.as_object_mut() {
                        let refreshed = serde_json::to_value(&t).unwrap_or(trigger_val);
                        obj.insert("trigger".into(), refreshed);
                        obj.insert("scheduleSummary".into(), json!(summary));
                        obj.insert("nextRunsPreview".into(), json!(next));
                        obj.insert("source".into(), json!(drafted.source));
                        if let Some(w) = drafted.warning {
                            obj.insert("warning".into(), json!(w));
                        }
                    }
                }
                Err(_) => {
                    if let Some(obj) = draft.as_object_mut() {
                        obj.insert("source".into(), json!(drafted.source));
                        if let Some(w) = drafted.warning {
                            obj.insert("warning".into(), json!(w));
                        }
                    }
                }
            }
        } else if let Some(obj) = draft.as_object_mut() {
            obj.insert("source".into(), json!(drafted.source));
            if let Some(w) = drafted.warning {
                obj.insert("warning".into(), json!(w));
            }
        }
        draft
    }

    pub fn route_intent(&self, query: &str) -> crate::core::intent::IntentRoute {
        let prefs = Prefs::load();
        let tools = self.registry.read().tools.clone();
        let catalog =
            crate::core::capabilities::compact_capabilities_summary(&tools, 3500);
        crate::core::intent::route_intent_with_ai_and_tools(
            query,
            prefs.default_llm_model.as_deref(),
            Some(&catalog),
        )
    }

    pub fn chat_list(
        &self,
        query: Option<&str>,
    ) -> Result<Vec<crate::core::chat::ChatSessionSummary>, String> {
        let mut sessions = crate::core::chat::list_sessions(query)?;
        for s in &mut sessions {
            hydrate_chat_summary(s);
        }
        Ok(sessions)
    }

    pub fn chat_show(
        &self,
        id: &str,
        include_superseded: bool,
    ) -> Result<crate::core::chat::ChatSession, String> {
        let mut session = crate::core::chat::load_session_opts(id, include_superseded)?;
        hydrate_chat_session(&mut session);
        Ok(session)
    }

    pub fn chat_supersede_message(
        &self,
        id: &str,
        ordinal: i64,
        superseded_by: i64,
    ) -> Result<(), String> {
        crate::core::chat::supersede_message(id, ordinal, superseded_by)
    }

    pub fn chat_new(
        &self,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<crate::core::chat::ChatSession, String> {
        let model = model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(crate::core::chat::default_chat_model);
        let effort = effort
            .map(|s| crate::core::chat::normalize_effort(&s))
            .or_else(|| Some(crate::core::chat::default_chat_effort()));
        let s = crate::core::chat::create_session(model, effort)?;
        self.events
            .broadcast("chats-changed", json!({ "op": "create", "id": s.id }));
        Ok(s)
    }

    pub fn chat_delete(&self, id: &str) -> Result<bool, String> {
        let ok = crate::core::chat::delete_session(id)?;
        if ok {
            self.events
                .broadcast("chats-changed", json!({ "op": "delete", "id": id }));
        }
        Ok(ok)
    }

    pub fn chat_rename(
        &self,
        id: &str,
        title: &str,
    ) -> Result<crate::core::chat::ChatSession, String> {
        let mut s = crate::core::chat::rename_session(id, title)?;
        hydrate_chat_session(&mut s);
        self.events
            .broadcast("chats-changed", json!({ "op": "rename", "id": s.id }));
        Ok(s)
    }

    pub fn chat_clear(&self, id: &str) -> Result<crate::core::chat::ChatSession, String> {
        let mut session = crate::core::chat::clear_session(id)?;
        hydrate_chat_session(&mut session);
        Ok(session)
    }

    pub fn chat_set_model(
        &self,
        id: &str,
        model: &str,
    ) -> Result<crate::core::chat::ChatSession, String> {
        let mut session = crate::core::chat::set_session_model(id, model)?;
        hydrate_chat_session(&mut session);
        Ok(session)
    }

    pub fn chat_set_effort(
        &self,
        id: &str,
        effort: &str,
    ) -> Result<crate::core::chat::ChatSession, String> {
        let mut session = crate::core::chat::set_session_effort(id, effort)?;
        hydrate_chat_session(&mut session);
        self.events
            .broadcast("chats-changed", json!({ "op": "effort", "id": session.id }));
        Ok(session)
    }

    pub fn chat_search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<crate::core::store::history::ChatSearchHit>, String> {
        crate::core::chat::search_sessions(query, limit)
    }

    pub fn chat_log_event(
        &self,
        id: &str,
        kind: &str,
        role: Option<&str>,
        content: Option<&str>,
        payload: Option<&serde_json::Value>,
    ) -> Result<crate::core::chat::ChatLogEventResult, String> {
        crate::core::chat::log_event(id, kind, role, content, payload)
    }

    pub fn chat_append(
        &self,
        id: &str,
        role: &str,
        content: &str,
    ) -> Result<crate::core::chat::ChatMessage, String> {
        let role = match role {
            "assistant" => crate::core::chat::ChatRole::Assistant,
            "system" => crate::core::chat::ChatRole::System,
            _ => crate::core::chat::ChatRole::User,
        };
        crate::core::chat::append_message(id, role, content.to_string(), None)
    }

    pub fn chat_complete(
        &self,
        session_id: &str,
        user_message: &str,
        model: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let mut session = crate::core::chat::load_session(session_id)?;
        let prefs = Prefs::load();
        let model_name = model
            .map(|s| s.to_string())
            .or(session.model.clone())
            .filter(|m| !crate::core::intent::is_placeholder_model(m))
            .or_else(|| {
                crate::core::intent::effective_model_label(prefs.default_llm_model.as_deref())
            })
            .ok_or_else(crate::core::agent::no_agent_model_error)?;
        if crate::core::intent::is_placeholder_model(&model_name) {
            return Err(format!(
                "chat model `{model_name}` is a placeholder; pick a Pi agent model from settings"
            ));
        }
        crate::core::chat::append_message(
            session_id,
            crate::core::chat::ChatRole::User,
            user_message.to_string(),
            None,
        )?;
        session = crate::core::chat::load_session(session_id)?;
        let route = crate::core::chat::resolve_chat_route(&model_name);
        let locality = route.locality();
        let reply = match route {
            crate::core::chat::ChatRoute::Agent {
                agent_id,
                provider,
                model,
                ..
            } => {
                if agent_id != "pi" {
                    return Err(format!(
                        "智能体 `{agent_id}` 尚未接入聊天（当前仅支持 Pi）"
                    ));
                }
                if crate::core::intent::is_placeholder_model(&model) {
                    return Err(format!(
                        "resolved chat model `{model}` is still a placeholder"
                    ));
                }
                let base_system = session
                    .messages
                    .iter()
                    .find(|m| matches!(m.role, crate::core::chat::ChatRole::System))
                    .map(|m| m.content.as_str())
                    .unwrap_or("You are a helpful Quickbar assistant.");
                let tools = self.registry.read().tools.clone();
                let catalog =
                    crate::core::capabilities::compact_capabilities_summary(&tools, 2500);
                let system = format!(
                    "{base_system}\n\nQuickbar has these installed tools/capabilities — prefer them; never claim they are unknown:\n{catalog}"
                );
                let user = session
                    .messages
                    .iter()
                    .rev()
                    .find(|m| matches!(m.role, crate::core::chat::ChatRole::User))
                    .map(|m| m.content.as_str())
                    .unwrap_or(user_message);
                // Include brief prior turns for context without requiring HTTP.
                let mut transcript = String::new();
                for m in session.messages.iter().rev().take(8).collect::<Vec<_>>().into_iter().rev()
                {
                    let role = match m.role {
                        crate::core::chat::ChatRole::User => "user",
                        crate::core::chat::ChatRole::Assistant => "assistant",
                        crate::core::chat::ChatRole::System => "system",
                    };
                    if role == "system" {
                        continue;
                    }
                    transcript.push_str(&format!("{role}: {}\n", m.content));
                }
                let prompt = if transcript.trim().is_empty() {
                    user.to_string()
                } else {
                    transcript
                };
                crate::core::intent::pi_chat_completion(&provider, &model, &system, &prompt)
                    .map_err(|e| format!("chat complete failed ({locality}): {e}"))?
            }
        };
        let assistant = crate::core::chat::append_message(
            session_id,
            crate::core::chat::ChatRole::Assistant,
            reply.clone(),
            None,
        )?;
        let mut session = crate::core::chat::load_session(session_id)?;
        hydrate_chat_session(&mut session);
        Ok(json!({
            "session": session,
            "assistant": assistant,
            "model": model_name,
            "locality": locality,
        }))
    }
}

fn hydrate_chat_session(session: &mut crate::core::chat::ChatSession) {
    if session
        .effort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        session.effort = Some(crate::core::chat::default_chat_effort());
    }
    if session
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        session.model = crate::core::chat::default_chat_model();
    }
}

fn hydrate_chat_summary(session: &mut crate::core::chat::ChatSessionSummary) {
    if session
        .effort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        session.effort = Some(crate::core::chat::default_chat_effort());
    }
    if session
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        session.model = crate::core::chat::default_chat_model();
    }
}

fn tool_view(
    tool: &Tool,
    busy: bool,
    prefs: &Prefs,
    status: ToolRuntimeStatus,
    tools_dir: &std::path::Path,
) -> ToolView {
    let dangerous = has_dangerous_permissions(tool.permissions.as_ref());
    let acked = prefs.has_acked_dangerous(&tool.id);
    let actions: Vec<ActionView> = tool
        .actions
        .iter()
        .map(|a| ActionView {
            id: a.id.clone(),
            label: a.label.clone(),
            model: a.model.clone(),
            confirm: a.confirm,
            requires_confirm: requires_confirm(tool, a, &prefs.acked_dangerous),
        })
        .collect();

    let icon = resolve_tool_icon(tool, tools_dir);
    let group = tool
        .group
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut view = ToolView {
        id: tool.id.clone(),
        name: tool.name.clone(),
        group,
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
        log_path: None,
        actions,
        models: Vec::new(),
        models_hint: None,
        status,
        busy,
        pinned: prefs.is_pinned(&tool.id),
        pin_index: prefs.pin_index(&tool.id),
        usage_score: prefs.score_for(&tool.id),
        runtime: tool_runtime_label(tool),
        permissions: permissions_summary(tool.permissions.as_ref()),
        dangerous_permissions: dangerous,
        permissions_acked: acked,
        source: tool.source.as_str().into(),
        description: tool.description.clone(),
        keywords: tool.keywords.clone(),
        aliases: tool.aliases.clone(),
        editable: matches!(
            tool.source,
            crate::core::registry::ToolSource::Home | crate::core::registry::ToolSource::Data
        ),
    };

    let enrich = plugin::runtime().enrich_view(tool, &view.status);
    view.models = enrich.models;
    view.models_hint = enrich.models_hint;
    view.log_path = enrich.log_path;
    for action in enrich.extra_actions {
        if !view.actions.iter().any(|a| a.id == action.id) {
            if action.id == "start" {
                view.actions.insert(0, action);
            } else {
                view.actions.push(action);
            }
        }
    }
    view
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

fn tool_runtime_label(tool: &Tool) -> Option<String> {
    use crate::core::registry::ScriptRuntime;
    if let Some(r) = tool.runtime {
        return Some(match r {
            ScriptRuntime::Bash => "bash".into(),
            ScriptRuntime::Node => "node".into(),
            ScriptRuntime::Deno => "deno".into(),
        });
    }
    tool.plugin.clone()
}

#[cfg(test)]
mod boot_tests {
    use super::*;
    use crate::core::paths::{ToolsPaths, TEST_ENV_LOCK};
    use crate::plugins::splash;
    use std::env;
    use std::fs;
    use std::time::{Duration, Instant, SystemTime};

    #[test]
    fn daemon_new_does_not_block_on_model_directory() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_data = env::var_os("QUICKBAR_DATA");
        let prev_models = env::var_os("QUICKBAR_SPLASH_MODELS_ROOT");
        let tmp = env::temp_dir().join(format!(
            "qb-boot-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let models = tmp.join("models");
        fs::create_dir_all(models.join("Demo")).unwrap();
        fs::write(models.join("Demo/weights.gguf"), b"gguf").unwrap();

        env::set_var("QUICKBAR_DATA", &tmp);
        env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", &models);
        splash::invalidate_discover_cache();

        let started = Instant::now();
        let _daemon = Daemon::new(ToolsPaths::resolve());
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "Daemon::new must not block on model directory scans"
        );

        match prev_data {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        match prev_models {
            Some(v) => env::set_var("QUICKBAR_SPLASH_MODELS_ROOT", v),
            None => env::remove_var("QUICKBAR_SPLASH_MODELS_ROOT"),
        }
        splash::invalidate_discover_cache();
        let _ = fs::remove_dir_all(&tmp);
    }
}
