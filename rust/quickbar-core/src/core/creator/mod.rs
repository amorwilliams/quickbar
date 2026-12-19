//! AI tool creator: provider abstraction, draft lifecycle, validate/install.

mod install;
mod pi;
mod prompt;
mod provider;
mod validate;

pub use install::{install_draft_to_home, CreatorInstallResult};
pub use pi::{build_pi_command, pi_argv_for_test, PiProvider};
pub use prompt::{
    load_template, resolve_prompts_dir, resolve_skill_path, write_prompt_snapshot, AssembledPrompt,
    PromptHints,
};
pub use provider::{
    CreatorEvent, EventSink, GenerateRequest, JobHandle, ProviderCapabilities, ProviderContext,
    ProviderHint, ProviderStatus, ToolGenerationProvider,
};
pub use validate::{
    preview_draft_dir, validate_draft_dir, DraftFile, DraftPreview, PreviewAction, ValidateSummary,
};

use crate::core::audit::{self, ActionSource, AuditRecord};
use crate::core::paths::{resolve_data_dir, ToolsPaths};
use parking_lot::Mutex;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DraftPhase {
    Idle,
    Running,
    Validating,
    Ready,
    Failed,
    Installed,
    Discarded,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSummary {
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorDraftView {
    pub id: String,
    pub provider: String,
    pub prompt: String,
    pub phase: DraftPhase,
    pub events: Vec<CreatorEvent>,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validate: Option<ValidateSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<DraftPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<TestSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<CreatorInstallResult>,
    pub draft_dir: String,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_pref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_tools: Vec<crate::core::suggest::RelatedToolContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct LiveDraft {
    view: CreatorDraftView,
    cancel: Arc<AtomicBool>,
}

/// In-memory creator session (one active draft).
pub type StateHook = Arc<dyn Fn() + Send + Sync>;

pub struct CreatorService {
    draft: Mutex<Option<LiveDraft>>,
    providers: Vec<Arc<dyn ToolGenerationProvider>>,
    event_hook: Mutex<Option<EventSink>>,
    state_hook: Mutex<Option<StateHook>>,
}

impl Default for CreatorService {
    fn default() -> Self {
        Self::new()
    }
}

impl CreatorService {
    pub fn new() -> Self {
        Self {
            draft: Mutex::new(None),
            providers: vec![Arc::new(PiProvider)],
            event_hook: Mutex::new(None),
            state_hook: Mutex::new(None),
        }
    }

    pub fn set_event_hook(&self, hook: Option<EventSink>) {
        *self.event_hook.lock() = hook;
    }

    pub fn set_state_hook(&self, hook: Option<StateHook>) {
        *self.state_hook.lock() = hook;
    }

    fn notify_state_changed(&self) {
        if let Some(hook) = self.state_hook.lock().as_ref() {
            hook();
        }
    }

    pub fn list_providers(&self, ctx: &ProviderContext) -> Vec<ProviderStatus> {
        self.providers.iter().map(|p| p.status(ctx)).collect()
    }

    pub fn provider_status(&self, id: &str, ctx: &ProviderContext) -> Option<ProviderStatus> {
        self.providers
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.status(ctx))
    }

    pub fn current_draft(&self) -> Option<CreatorDraftView> {
        self.draft.lock().as_ref().map(|d| d.view.clone())
    }

    pub fn bootstrap(&self, ctx: &ProviderContext) -> CreatorBootstrap {
        CreatorBootstrap {
            providers: self.list_providers(ctx),
            default_provider: "pi".into(),
            draft: self.current_draft(),
            skill_path: resolve_skill_path().map(|p| p.display().to_string()),
            example_prompts: vec![
                "帮我做一个清理 Xcode DerivedData 的工具，先显示占用再确认清理".into(),
                "做一个把剪贴板文本转为二维码并打开的工具".into(),
                "写一个查看本机常用端口占用的脚本工具".into(),
            ],
            default_timeout_secs: 180,
            creator_shortcut_default: crate::core::prefs::DEFAULT_CREATOR_SHORTCUT.into(),
        }
    }

    pub fn start_generate(
        self: &Arc<Self>,
        provider_id: &str,
        prompt: &str,
        runtime_pref: Option<String>,
        tool_id_hint: Option<String>,
        name_hint: Option<String>,
        model: Option<String>,
        timeout_secs: Option<u64>,
        retry_errors: Option<String>,
        related_tools: Vec<crate::core::suggest::RelatedToolContext>,
        ctx: &ProviderContext,
    ) -> Result<CreatorDraftView, String> {
        let provider = self
            .providers
            .iter()
            .find(|p| p.id() == provider_id)
            .cloned()
            .ok_or_else(|| format!("unknown provider `{provider_id}`"))?;

        let status = provider.status(ctx);
        if !status.available {
            let hint = status
                .hints
                .first()
                .map(|h| h.message.clone())
                .unwrap_or_else(|| "provider unavailable".into());
            return Err(hint);
        }

        // Cancel previous if running
        if let Some(prev) = self.draft.lock().as_ref() {
            if prev.view.phase == DraftPhase::Running {
                prev.cancel.store(true, Ordering::SeqCst);
            }
        }

        let draft_id = new_draft_id();
        let draft_dir = drafts_root().join(&draft_id);
        // Clean older drafts (keep last 5)
        cleanup_old_drafts(5);
        if draft_dir.exists() {
            let _ = fs::remove_dir_all(&draft_dir);
        }
        fs::create_dir_all(&draft_dir).map_err(|e| format!("create draft dir: {e}"))?;

        let related_tools_summary = crate::core::suggest::render_related_tools(
            &related_tools,
            crate::core::suggest::RELATED_MAX_CHARS,
        );
        let now = now_secs();
        let cancel = Arc::new(AtomicBool::new(false));
        let view = CreatorDraftView {
            id: draft_id.clone(),
            provider: provider_id.into(),
            prompt: prompt.to_string(),
            phase: DraftPhase::Running,
            events: vec![CreatorEvent::status("准备生成…")],
            files: vec![],
            validate: None,
            preview: None,
            test: None,
            install: None,
            draft_dir: draft_dir.display().to_string(),
            created_at: now,
            updated_at: now,
            runtime_pref: runtime_pref.clone(),
            tool_id_hint: tool_id_hint.clone(),
            name_hint: name_hint.clone(),
            related_tools: related_tools.clone(),
            error: None,
        };

        *self.draft.lock() = Some(LiveDraft {
            view: view.clone(),
            cancel: cancel.clone(),
        });

        let (model_provider, model) = match &ctx.ai_target {
            crate::core::suggest::SuggestionTarget::Pi { provider, model } => {
                (Some(provider.clone()), Some(model.clone()))
            }
            _ => {
                // Follow unified default local model; fall back to Splash status model.
                let provider = ctx
                    .default_model_provider
                    .clone()
                    .unwrap_or_else(|| "splash".into());
                let resolved = ctx
                    .default_model_label
                    .clone()
                    .or(model)
                    .or_else(|| ctx.splash_model.clone());
                (Some(provider), resolved)
            }
        };
        let req = GenerateRequest {
            draft_id: draft_id.clone(),
            draft_dir: draft_dir.clone(),
            prompt: prompt.to_string(),
            retry_errors,
            runtime_pref,
            tool_id_hint,
            name_hint,
            related_tools_summary,
            model_provider,
            model,
            timeout_secs: timeout_secs.unwrap_or(180),
            cancel: cancel.clone(),
        };

        let svc = Arc::clone(self);
        let sink: EventSink = Arc::new(move |ev| {
            svc.push_event(ev);
        });

        provider.start_generate(req, sink)?;
        // Watcher thread: when Done/Error arrives and phase still Running, validate
        let svc2 = Arc::clone(self);
        let draft_watch = draft_id.clone();
        std::thread::spawn(move || {
            // Poll until phase leaves Running (events update it)
            for _ in 0..6000 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let phase = svc2
                    .draft
                    .lock()
                    .as_ref()
                    .filter(|d| d.view.id == draft_watch)
                    .map(|d| d.view.phase);
                match phase {
                    Some(DraftPhase::Running) => {
                        // Check last event
                        let last = svc2
                            .draft
                            .lock()
                            .as_ref()
                            .and_then(|d| d.view.events.last().cloned());
                        match last {
                            Some(CreatorEvent::Done { .. }) => {
                                let _ = svc2.finish_and_validate(&draft_watch);
                                return;
                            }
                            Some(CreatorEvent::Error { message }) => {
                                svc2.mark_failed(&draft_watch, &message);
                                return;
                            }
                            _ => {}
                        }
                    }
                    Some(_) | None => return,
                }
            }
            svc2.mark_failed(&draft_watch, "watch timeout");
        });

        audit::append(&AuditRecord {
            ts_start: now,
            ts_end: now,
            duration_ms: 0,
            source: ActionSource::Ai,
            tool_id: "creator".into(),
            action_id: "start_generate".into(),
            model: ctx.splash_model.clone(),
            args_summary: vec![provider_id.into(), prompt.chars().take(80).collect()],
            runtime: Some(provider_id.into()),
            declared_permissions: vec![],
            requires_confirm: false,
            confirmed: true,
            outcome: "ok".into(),
            exit_code: None,
            error: None,
            message: Some(format!("draft {draft_id}")),
            ..Default::default()
        });

        Ok(view)
    }

    pub fn cancel(&self) -> Option<CreatorDraftView> {
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            d.cancel.store(true, Ordering::SeqCst);
            d.view.phase = DraftPhase::Failed;
            d.view.error = Some("已取消".into());
            d.view.updated_at = now_secs();
            d.view.events.push(CreatorEvent::error("已取消"));
            return Some(d.view.clone());
        }
        None
    }

    pub fn discard(&self) -> Option<CreatorDraftView> {
        let mut guard = self.draft.lock();
        if let Some(mut d) = guard.take() {
            d.cancel.store(true, Ordering::SeqCst);
            let dir = PathBuf::from(&d.view.draft_dir);
            let _ = fs::remove_dir_all(dir);
            d.view.phase = DraftPhase::Discarded;
            d.view.updated_at = now_secs();
            Some(d.view)
        } else {
            None
        }
    }

    pub fn retry_with_errors(
        self: &Arc<Self>,
        ctx: &ProviderContext,
    ) -> Result<CreatorDraftView, String> {
        let (provider, prompt, runtime, id_hint, name_hint, related, errs) = {
            let guard = self.draft.lock();
            let d = guard.as_ref().ok_or_else(|| "no draft".to_string())?;
            let errs = d
                .view
                .validate
                .as_ref()
                .map(|v| v.errors.join("\n"))
                .filter(|s| !s.is_empty())
                .or_else(|| d.view.error.clone())
                .ok_or_else(|| "no validation errors to retry".to_string())?;
            (
                d.view.provider.clone(),
                d.view.prompt.clone(),
                d.view.runtime_pref.clone(),
                d.view.tool_id_hint.clone(),
                d.view.name_hint.clone(),
                d.view.related_tools.clone(),
                errs,
            )
        };
        self.start_generate(
            &provider,
            &prompt,
            runtime,
            id_hint,
            name_hint,
            None,
            None,
            Some(errs),
            related,
            ctx,
        )
    }

    pub fn test_draft(&self, action: Option<&str>) -> Result<CreatorDraftView, String> {
        let draft_dir = {
            let guard = self.draft.lock();
            let d = guard.as_ref().ok_or_else(|| "no draft".to_string())?;
            if d.view.phase != DraftPhase::Ready && d.view.phase != DraftPhase::Installed {
                return Err("draft not ready".into());
            }
            PathBuf::from(&d.view.draft_dir)
        };
        let summary = run_draft_test(&draft_dir, action)?;
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            d.view.test = Some(summary);
            d.view.updated_at = now_secs();
            return Ok(d.view.clone());
        }
        Err("draft gone".into())
    }

    pub fn install_draft(
        &self,
        paths: &ToolsPaths,
        force: bool,
    ) -> Result<CreatorDraftView, String> {
        let (draft_dir, tool_id) = {
            let guard = self.draft.lock();
            let d = guard.as_ref().ok_or_else(|| "no draft".to_string())?;
            let v = d
                .view
                .validate
                .as_ref()
                .ok_or_else(|| "validate first".to_string())?;
            if !v.ok {
                return Err("validate failed — refuse install".into());
            }
            let id = v
                .tool_id
                .clone()
                .ok_or_else(|| "missing tool id".to_string())?;
            (PathBuf::from(&d.view.draft_dir), id)
        };
        // Re-validate
        let report = validate_draft_dir(&draft_dir);
        if !report.ok {
            return Err(format!("validate failed: {}", report.errors.join("; ")));
        }
        let result = install_draft_to_home(&draft_dir, &tool_id, paths, force)?;
        let now = now_secs();
        audit::append(&AuditRecord {
            ts_start: now,
            ts_end: now,
            duration_ms: 0,
            source: ActionSource::Ai,
            tool_id: tool_id.clone(),
            action_id: "creator_install".into(),
            model: None,
            args_summary: vec![result.path.clone()],
            runtime: None,
            declared_permissions: vec![],
            requires_confirm: true,
            confirmed: true,
            outcome: "ok".into(),
            exit_code: None,
            error: None,
            message: Some("installed from creator".into()),
            ..Default::default()
        });
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            d.view.install = Some(result);
            d.view.phase = DraftPhase::Installed;
            d.view.updated_at = now;
            return Ok(d.view.clone());
        }
        Err("draft gone".into())
    }

    fn push_event(&self, ev: CreatorEvent) {
        if let Some(hook) = self.event_hook.lock().as_ref() {
            hook(ev.clone());
        }
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            // Track files
            if let CreatorEvent::FileWritten { path } = &ev {
                if !d.view.files.iter().any(|f| f == path) {
                    d.view.files.push(path.clone());
                }
            }
            d.view.events.push(ev);
            if d.view.events.len() > 500 {
                let drain = d.view.events.len() - 500;
                d.view.events.drain(0..drain);
            }
            d.view.updated_at = now_secs();
        }
    }

    fn finish_and_validate(&self, draft_id: &str) -> Result<(), String> {
        let draft_dir = {
            let mut guard = self.draft.lock();
            let d = guard.as_mut().ok_or_else(|| "no draft".to_string())?;
            if d.view.id != draft_id {
                return Ok(());
            }
            d.view.phase = DraftPhase::Validating;
            d.view.updated_at = now_secs();
            PathBuf::from(&d.view.draft_dir)
        };
        self.push_event(CreatorEvent::status("正在校验…"));
        let report = validate_draft_dir(&draft_dir);
        let preview = preview_draft_dir(&draft_dir).ok();
        self.push_event(CreatorEvent::Validation {
            ok: report.ok,
            errors: report.errors.clone(),
            warnings: report.warnings.clone(),
        });
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            if d.view.id != draft_id {
                return Ok(());
            }
            d.view.validate = Some(report.clone());
            d.view.preview = preview;
            d.view.files = report.files.clone();
            d.view.phase = if report.ok {
                DraftPhase::Ready
            } else {
                DraftPhase::Failed
            };
            if !report.ok {
                d.view.error = Some(report.errors.join("; "));
            }
            d.view.updated_at = now_secs();
        }
        drop(guard);
        self.notify_state_changed();
        Ok(())
    }

    fn mark_failed(&self, draft_id: &str, message: &str) {
        let mut guard = self.draft.lock();
        if let Some(d) = guard.as_mut() {
            if d.view.id != draft_id {
                return;
            }
            d.view.phase = DraftPhase::Failed;
            d.view.error = Some(message.into());
            d.view.updated_at = now_secs();
        }
        drop(guard);
        self.notify_state_changed();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorBootstrap {
    pub providers: Vec<ProviderStatus>,
    pub default_provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<CreatorDraftView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    pub example_prompts: Vec<String>,
    pub default_timeout_secs: u64,
    pub creator_shortcut_default: String,
}

fn drafts_root() -> PathBuf {
    resolve_data_dir().join("drafts")
}

fn new_draft_id() -> String {
    let ts = now_secs();
    let n = (ts % 100_000) as u32;
    format!("d{ts}-{n}")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cleanup_old_drafts(keep: usize) {
    let root = drafts_root();
    let Ok(rd) = fs::read_dir(&root) else {
        return;
    };
    let mut dirs: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by_key(|p| {
        std::cmp::Reverse(
            fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0),
        )
    });
    for old in dirs.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(old);
    }
}

fn run_draft_test(dir: &PathBuf, action: Option<&str>) -> Result<TestSummary, String> {
    // Lightweight: run bash/node/deno entry like CLI test for script tools.
    let report = validate_draft_dir(dir);
    if !report.ok {
        return Err(format!("validate failed: {}", report.errors.join("; ")));
    }
    let preview = preview_draft_dir(dir)?;
    if preview.tool_type != "script" && preview.runtime.is_none() {
        return Err("only script tools can be tested here".into());
    }
    let yaml = dir.join("tool.yaml");
    let raw = fs::read_to_string(&yaml).map_err(|e| e.to_string())?;
    // Parse entry/runtime/actions via yaml value
    let v: serde_yaml::Value = serde_yaml::from_str(&raw).map_err(|e| e.to_string())?;
    let runtime = v
        .get("runtime")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "missing runtime".to_string())?;
    let entry = v
        .get("entry")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "missing entry".to_string())?;
    let actions = v
        .get("actions")
        .and_then(|x| x.as_sequence())
        .cloned()
        .unwrap_or_default();
    let action_id = if let Some(a) = action {
        a.to_string()
    } else {
        actions
            .iter()
            .find(|a| a.get("confirm").and_then(|c| c.as_bool()) != Some(true))
            .or_else(|| actions.first())
            .and_then(|a| a.get("id"))
            .and_then(|x| x.as_str())
            .ok_or_else(|| "no actions".to_string())?
            .to_string()
    };
    let args: Vec<String> = actions
        .iter()
        .find(|a| a.get("id").and_then(|x| x.as_str()) == Some(action_id.as_str()))
        .and_then(|a| a.get("args"))
        .and_then(|x| x.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let entry_path = dir.join(entry);
    let start = std::time::Instant::now();
    let mut cmd = match runtime {
        "bash" => {
            let mut c = std::process::Command::new("bash");
            c.arg(&entry_path);
            c
        }
        "node" => {
            let mut c = std::process::Command::new("node");
            c.arg(&entry_path);
            c
        }
        "deno" => {
            let mut c = std::process::Command::new("deno");
            c.args(["run", "--no-prompt"]);
            c.arg(&entry_path);
            c
        }
        other => return Err(format!("unsupported runtime {other}")),
    };
    for a in &args {
        cmd.arg(a);
    }
    cmd.current_dir(dir)
        .env("QUICKBAR_TOOL_ID", preview.id)
        .env("QUICKBAR_TOOL_DIR", dir)
        .env("QUICKBAR_ACTION_ID", &action_id);
    let output = cmd
        .output()
        .map_err(|e| format!("spawn failed: {e}"))?;
    let duration_ms = start.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let ok = output.status.success();
    Ok(TestSummary {
        ok,
        message: if ok {
            if stdout.is_empty() {
                "ok".into()
            } else {
                stdout.clone()
            }
        } else if !stderr.is_empty() {
            stderr.clone()
        } else {
            format!("exit {}", output.status.code().unwrap_or(-1))
        },
        output: if stdout.is_empty() { None } else { Some(stdout) },
        error: if ok || stderr.is_empty() {
            None
        } else {
            Some(stderr)
        },
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_rejects_missing_yaml() {
        let dir = std::env::temp_dir().join(format!("qb-cval-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let r = validate_draft_dir(&dir);
        assert!(!r.ok);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_accepts_minimal_bash_tool() {
        let dir = std::env::temp_dir().join(format!("qb-cok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("tool.yaml"),
            "id: demo\nname: Demo\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n",
        )
        .unwrap();
        fs::write(dir.join("run.sh"), "#!/bin/bash\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut p = fs::metadata(dir.join("run.sh")).unwrap().permissions();
            p.set_mode(0o755);
            fs::set_permissions(dir.join("run.sh"), p).unwrap();
        }
        let r = validate_draft_dir(&dir);
        assert!(r.ok, "{:?}", r.errors);
        let preview = preview_draft_dir(&dir).unwrap();
        assert_eq!(preview.id, "demo");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_copies_and_backs_up() {
        let root = std::env::temp_dir().join(format!("qb-cinst-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let draft = root.join("draft");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&draft).unwrap();
        fs::write(
            draft.join("tool.yaml"),
            "id: t1\nname: T1\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n",
        )
        .unwrap();
        fs::write(draft.join("run.sh"), "#!/bin/bash\necho hi\n").unwrap();
        let paths = ToolsPaths {
            override_dir: None,
            builtin_dir: root.join("builtin"),
            data_dir: root.join("data"),
            home_dir: home.clone(),
            home_dir_source: "test",
        };
        let r1 = install_draft_to_home(&draft, "t1", &paths, false).unwrap();
        assert!(r1.ok);
        assert!(home.join("t1/tool.yaml").is_file());
        assert!(install_draft_to_home(&draft, "t1", &paths, false).is_err());
        let r2 = install_draft_to_home(&draft, "t1", &paths, true).unwrap();
        assert!(r2.backup.is_some());
        let _ = fs::remove_dir_all(&root);
    }
}
