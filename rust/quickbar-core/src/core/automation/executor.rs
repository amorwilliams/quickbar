//! Automation run executor: prompt → agent → capability calls (permission-gated).

use super::control::{
    self, output_interruptible, read_file_interruptible, start_timeout_watch, wait_interruptible,
    AbortReason, RunControl,
};
use super::model::{
    now_ms, Automation, AutomationRun, CapabilityCallRecord, PendingConfirmation,
    PlannedCapabilityCall, ResultsTo, RunStatus,
};
use super::retry::{classify_automation_failure, FailureClass};
use super::schedule::{refresh_trigger, schedule_due_at, should_catch_up};
use super::store::{
    latest_run, list_automations, load_automation, load_run_by_id, mark_run_status, new_run_id,
    save_automation, save_run, save_run_and_automation, CONFIRMATION_EXPIRED_ERROR,
};
use crate::core::capabilities::{
    build_ai_guide, is_capability_allowed, list_capabilities, show_capability, Capability,
};
use crate::core::daemon::Daemon;
use crate::core::platform::enriched_path;
use crate::core::registry::Tool;
#[cfg(test)]
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Pause before re-running a transient failure on the same `runId`.
pub const AUTOMATION_RETRY_DELAY: Duration = Duration::from_secs(2);
/// Prefix stored on `error` when the single automatic retry still fails.
pub const RETRY_FAILED_PREFIX: &str = "重试后仍失败：";
/// Terminal error stored after a user/IPC cancel.
pub const CANCELLED_ERROR: &str = "已取消";
/// Prefix stored on `error` when a run exceeds the hard timeout.
pub const TIMEOUT_ERROR_PREFIX: &str = "运行超时：";

#[cfg(test)]
static TEST_PLAN_QUEUE: Mutex<Vec<Result<String, String>>> = Mutex::new(Vec::new());

#[cfg(test)]
static TEST_PLAN_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
static TEST_TIMEOUT_SECS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
pub(crate) fn set_test_plan_queue(items: Vec<Result<String, String>>) {
    *TEST_PLAN_QUEUE.lock() = items;
}

#[cfg(test)]
pub(crate) fn set_test_plan_delay_ms(ms: u64) {
    TEST_PLAN_DELAY_MS.store(ms, Ordering::SeqCst);
}

#[cfg(test)]
pub(crate) fn set_test_timeout_secs(secs: u64) {
    TEST_TIMEOUT_SECS.store(secs, Ordering::SeqCst);
}

pub fn register_cancel_flag(run_id: &str) -> Arc<AtomicBool> {
    control::register_cancel_flag(run_id)
}

pub fn request_cancel_run(run_id: &str) -> bool {
    control::request_cancel_run(run_id)
}

pub fn clear_cancel_flag(run_id: &str) {
    control::clear_cancel_flag(run_id);
}

fn abort_error(reason: AbortReason) -> String {
    match reason {
        AbortReason::Cancelled => "cancelled".into(),
        AbortReason::TimedOut => "timed out".into(),
    }
}

fn timeout_error_text(timeout_secs: u64) -> String {
    format!("{TIMEOUT_ERROR_PREFIX}已超过 {timeout_secs} 秒上限（不重试）")
}

fn status_label(status: &RunStatus) -> &'static str {
    match status {
        RunStatus::Queued => "queued",
        RunStatus::Running => "running",
        RunStatus::Succeeded => "succeeded",
        RunStatus::Failed => "failed",
        RunStatus::Cancelled => "cancelled",
        RunStatus::SkippedPrecheck => "skipped_precheck",
        RunStatus::NeedsConfirmation => "needs_confirmation",
    }
}

fn revoke_pending_tokens(run: &AutomationRun) {
    for pending in &run.pending_confirmations {
        let _ = crate::core::confirm_token::revoke(&pending.confirmation_token);
    }
}

fn apply_cancelled(run: &mut AutomationRun) -> Result<(), String> {
    let already = load_run_by_id(&run.run_id)
        .ok()
        .is_some_and(|stored| stored.status == RunStatus::Cancelled);
    revoke_pending_tokens(run);
    run.pending_confirmations.clear();
    run.remaining_calls.clear();
    mark_run_status(run, RunStatus::Cancelled);
    run.error = Some(CANCELLED_ERROR.into());
    save_run(run)?;
    if !already {
        audit_run_event(run, "automation.cancel", "cancelled", CANCELLED_ERROR);
    }
    Ok(())
}

fn apply_timeout(run: &mut AutomationRun, timeout_secs: u64) -> Result<(), String> {
    let error = timeout_error_text(timeout_secs);
    let already = load_run_by_id(&run.run_id).ok().is_some_and(|stored| {
        stored.status == RunStatus::Failed
            && stored
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with(TIMEOUT_ERROR_PREFIX))
    });
    mark_run_status(run, RunStatus::Failed);
    run.error = Some(error.clone());
    save_run(run)?;
    if !already {
        audit_run_event(run, "automation.timeout", "error", &error);
    }
    Ok(())
}

fn audit_run_event(run: &AutomationRun, action_id: &str, outcome: &str, error: &str) {
    crate::core::audit::append(&crate::core::audit::AuditRecord {
        ts_start: crate::core::audit::now_secs(),
        ts_end: crate::core::audit::now_secs(),
        duration_ms: 0,
        source: crate::core::audit::ActionSource::Internal,
        tool_id: run.automation_id.clone(),
        action_id: action_id.into(),
        args_summary: vec![format!("runId={}", run.run_id)],
        requires_confirm: false,
        confirmed: false,
        outcome: outcome.into(),
        error: Some(error.into()),
        message: Some(error.into()),
        ai_initiated: Some(true),
        run_id: Some(run.run_id.clone()),
        ..Default::default()
    });
}

/// Cancel a run that is `running` or `needs_confirmation`.
pub fn cancel_run(run_id: &str) -> Result<serde_json::Value, String> {
    let mut run = load_run_by_id(run_id).map_err(|_| format!("找不到运行 `{run_id}`"))?;
    match run.status {
        RunStatus::Running => {
            let live = request_cancel_run(run_id);
            control::kill_child(run_id);
            if live {
                let deadline = std::time::Instant::now() + Duration::from_secs(8);
                while std::time::Instant::now() < deadline {
                    if let Ok(latest) = load_run_by_id(run_id) {
                        if latest.status != RunStatus::Running {
                            run = latest;
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            if run.status == RunStatus::Running {
                if let Ok(latest) = load_run_by_id(run_id) {
                    run = latest;
                }
            }
            if run.status == RunStatus::Running {
                apply_cancelled(&mut run)?;
                clear_cancel_flag(run_id);
            } else if run.status != RunStatus::Cancelled {
                return Err(format!(
                    "运行当前状态为 {}，无法取消",
                    status_label(&run.status)
                ));
            }
            Ok(serde_json::json!({ "ok": true }))
        }
        RunStatus::NeedsConfirmation => {
            apply_cancelled(&mut run)?;
            clear_cancel_flag(run_id);
            Ok(serde_json::json!({ "ok": true }))
        }
        RunStatus::Succeeded => Err("运行已成功结束，无法取消".into()),
        RunStatus::Failed => Err("运行已失败，无法取消".into()),
        RunStatus::Cancelled => Err("运行已取消，无法再次取消".into()),
        other => Err(format!(
            "运行当前状态为 {}，无法取消（仅 running / needs_confirmation 可取消）",
            status_label(&other)
        )),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokeResult {
    pub ok: bool,
    pub capability_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_confirmation: Option<bool>,
    pub duration_ms: u64,
    /// Effective agent permission mode used for AI-initiated gating (diagnostic).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<String>,
    /// allow | needs_confirmation | deny (diagnostic).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_decision: Option<String>,
    /// One-time confirmation token plaintext; only present on `needs_confirmation`.
    #[serde(rename = "confirmationToken", skip_serializing_if = "Option::is_none")]
    pub confirmation_token: Option<String>,
    /// Token id for audit / UI; never the plaintext.
    #[serde(rename = "tokenId", skip_serializing_if = "Option::is_none")]
    pub token_id: Option<String>,
}

/// Extra AI invoke context: confirmation token + automation/run binding.
#[derive(Debug, Clone, Copy, Default)]
pub struct InvokeExtras<'a> {
    pub confirmation_token: Option<&'a str>,
    pub automation_id: Option<&'a str>,
    pub run_id: Option<&'a str>,
    /// Automation executor: apply the AI permission gate even when an
    /// allow-list is present, and turn out-of-list confirmable calls into
    /// `needs_confirmation` instead of a silent deny.
    pub automation_gate: bool,
}

#[derive(Debug, Deserialize)]
struct AgentPlan {
    #[serde(default)]
    calls: Vec<AgentCall>,
    #[serde(default)]
    summary: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AgentCall {
    capability: String,
    #[serde(default)]
    args: Value,
}

/// Invoke a single capability with optional automation permission scope.
///
/// When `allowed` is `Some(...)` and the capability matches that list, the
/// caller (typically a user-created automation) has already authorized the
/// call — the AI permission gate does not demand a second confirmation.
/// Capabilities outside the list are denied with a recorded reason.
///
/// When `allowed` is `None` and `unattended` is true, agent permission modes
/// apply. Manual user runs should pass `unattended=false`.
pub fn invoke_capability(
    daemon: &Daemon,
    capability_id: &str,
    args: Value,
    allowed: Option<&[String]>,
    unattended: bool,
    confirmed: bool,
) -> InvokeResult {
    invoke_capability_with_provider(
        daemon,
        capability_id,
        args,
        allowed,
        unattended,
        confirmed,
        None,
    )
}

pub fn invoke_capability_with_provider(
    daemon: &Daemon,
    capability_id: &str,
    args: Value,
    allowed: Option<&[String]>,
    unattended: bool,
    confirmed: bool,
    provider_id: Option<&str>,
) -> InvokeResult {
    invoke_capability_full(
        daemon,
        capability_id,
        args,
        allowed,
        unattended,
        confirmed,
        provider_id,
        InvokeExtras::default(),
    )
}

fn audit_permission_decision(
    capability_id: &str,
    ai_initiated: bool,
    permission_mode: Option<&str>,
    decision: &str,
    token_id: Option<&str>,
    error: Option<String>,
    run_id: Option<&str>,
) {
    crate::core::audit::append(&crate::core::audit::AuditRecord {
        ts_start: crate::core::audit::now_secs(),
        ts_end: crate::core::audit::now_secs(),
        duration_ms: 0,
        source: if ai_initiated {
            crate::core::audit::ActionSource::Ai
        } else {
            crate::core::audit::ActionSource::Ipc
        },
        tool_id: capability_id.into(),
        action_id: "capability_invoke".into(),
        requires_confirm: decision == "needs_confirmation",
        confirmed: decision == "allow",
        outcome: decision.into(),
        error,
        permission_mode: permission_mode.map(|s| s.to_string()),
        decision: Some(decision.into()),
        token_id: token_id.map(|s| s.to_string()),
        ai_initiated: Some(ai_initiated),
        run_id: run_id.map(|s| s.to_string()),
        ..Default::default()
    });
}

fn deny_result(
    capability_id: &str,
    started: u64,
    error: String,
    permission_mode: Option<String>,
    ai_initiated: bool,
    token_id: Option<String>,
    run_id: Option<&str>,
) -> InvokeResult {
    audit_permission_decision(
        capability_id,
        ai_initiated,
        permission_mode.as_deref(),
        "deny",
        token_id.as_deref(),
        Some(error.clone()),
        run_id,
    );
    InvokeResult {
        ok: false,
        capability_id: capability_id.into(),
        outcome: Some("denied".into()),
        result: Some(json!({ "message": error, "reason": "denied" })),
        error: Some(error),
        needs_confirmation: None,
        duration_ms: now_ms().saturating_sub(started),
        permission_mode,
        permission_decision: Some("deny".into()),
        confirmation_token: None,
        token_id,
    }
}

pub fn invoke_capability_full(
    daemon: &Daemon,
    capability_id: &str,
    args: Value,
    allowed: Option<&[String]>,
    unattended: bool,
    confirmed: bool,
    provider_id: Option<&str>,
    extras: InvokeExtras<'_>,
) -> InvokeResult {
    let started = now_ms();
    let tools = daemon.registry.read().tools.clone();
    let ai_initiated = unattended;
    let context = crate::core::confirm_token::bind_context(extras.automation_id, extras.run_id);

    let scoped_allow_list = allowed.is_some();
    let in_allow_list = allowed
        .map(|list| is_capability_allowed(capability_id, list))
        .unwrap_or(true);
    if let Some(allowed_list) = allowed {
        if !is_capability_allowed(capability_id, allowed_list) && !extras.automation_gate {
            let error = format!("capability `{capability_id}` not in allowedCapabilities");
            audit_permission_decision(
                capability_id,
                ai_initiated,
                None,
                "deny",
                None,
                Some(error.clone()),
                extras.run_id,
            );
            return InvokeResult {
                ok: false,
                capability_id: capability_id.into(),
                outcome: Some("denied".into()),
                result: Some(json!({
                    "message": error,
                    "reason": "not_in_allowed_capabilities",
                })),
                error: Some(error),
                needs_confirmation: None,
                duration_ms: now_ms().saturating_sub(started),
                permission_mode: None,
                permission_decision: Some("denied".into()),
                confirmation_token: None,
                token_id: None,
            };
        }
    }

    let Some(cap) = show_capability(&tools, capability_id) else {
        if ai_initiated {
            return deny_result(
                capability_id,
                started,
                format!("unknown capability `{capability_id}`"),
                None,
                true,
                None,
                extras.run_id,
            );
        }
        return InvokeResult {
            ok: false,
            capability_id: capability_id.into(),
            outcome: Some("error".into()),
            result: None,
            error: Some(format!("unknown capability `{capability_id}`")),
            needs_confirmation: None,
            duration_ms: now_ms().saturating_sub(started),
            permission_mode: None,
            permission_decision: None,
            confirmation_token: None,
            token_id: None,
        };
    };

    if ai_initiated {
        if let Some(reason) =
            crate::core::capability_bridge::deny_reason(&tools, &cap, &args, allowed)
        {
            return deny_result(
                capability_id,
                started,
                reason,
                None,
                true,
                None,
                extras.run_id,
            );
        }
    }

    let mut permission_mode: Option<String> = None;
    let mut permission_decision: Option<String> = None;
    let mut token_id: Option<String> = None;

    if unattended {
        let prefs = crate::core::prefs::Prefs::load();
        let pid = provider_id
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("pi");
        let mode = crate::core::agent::resolve_effective_for_provider(&prefs, pid);
        permission_mode = Some(mode.as_str().into());
        // Non-automation callers still treat an explicit allow-list as approval.
        // Automation runs apply the AI permission gate even inside the list, and
        // convert out-of-list confirmable calls into needs_confirmation.
        let apply_gate = extras.automation_gate || !scoped_allow_list;
        if !apply_gate {
            permission_decision = Some("allow".into());
            audit_permission_decision(
                capability_id,
                true,
                permission_mode.as_deref(),
                "allow",
                None,
                None,
                extras.run_id,
            );
        } else {
            // Do not treat bare `confirmed=true` as approval; require a live token.
            let decision = crate::core::agent::decide_capability_permission(mode, &cap, false);
            if decision == crate::core::agent::PermissionDecision::NeedsConfirmation {
                if confirmed {
                    let token = extras.confirmation_token.unwrap_or("");
                    match crate::core::confirm_token::consume(token, capability_id, &args, &context)
                    {
                        Ok(id) => {
                            token_id = Some(id);
                            permission_decision = Some("allow".into());
                            audit_permission_decision(
                                capability_id,
                                true,
                                permission_mode.as_deref(),
                                "allow",
                                token_id.as_deref(),
                                None,
                                extras.run_id,
                            );
                        }
                        Err(e) => {
                            return deny_result(
                                capability_id,
                                started,
                                e.message().into(),
                                permission_mode,
                                true,
                                None,
                                extras.run_id,
                            );
                        }
                    }
                } else {
                    permission_decision = Some("needs_confirmation".into());
                    let issued = crate::core::confirm_token::issue(capability_id, &args, &context);
                    let issued = match issued {
                        Ok(t) => t,
                        Err(e) => {
                            return deny_result(
                                capability_id,
                                started,
                                format!("failed to issue confirmation token: {e}"),
                                permission_mode,
                                true,
                                None,
                                extras.run_id,
                            );
                        }
                    };
                    let confirmation_token = Some(issued.token.clone());
                    let issued_id = Some(issued.token_id.clone());
                    audit_permission_decision(
                        capability_id,
                        true,
                        permission_mode.as_deref(),
                        "needs_confirmation",
                        issued_id.as_deref(),
                        None,
                        extras.run_id,
                    );
                    return InvokeResult {
                        ok: false,
                        capability_id: capability_id.into(),
                        outcome: Some("needs_confirmation".into()),
                        result: Some(json!({
                            "message": "此能力需要确认（AI 权限策略）",
                            "capability": cap.id,
                            "name": cap.name,
                            "permissionMode": mode.as_str(),
                            "readonly": cap.readonly,
                            "requiresConfirmation": cap.requires_confirmation,
                            "confirmationToken": confirmation_token,
                            "tokenId": issued_id,
                            "argsHash": crate::core::store::history::args_hash(&args),
                            "argsJson": args,
                            "issuedAt": issued.issued_at,
                            "expiresAt": issued.expires_at,
                        })),
                        error: None,
                        needs_confirmation: Some(true),
                        duration_ms: now_ms().saturating_sub(started),
                        permission_mode,
                        permission_decision,
                        confirmation_token,
                        token_id: issued_id,
                    };
                }
            } else if extras.automation_gate && !in_allow_list {
                let error = format!("capability `{capability_id}` not in allowedCapabilities");
                return deny_result(
                    capability_id,
                    started,
                    error,
                    permission_mode,
                    true,
                    None,
                    extras.run_id,
                );
            } else {
                permission_decision = Some(decision.as_str().into());
                audit_permission_decision(
                    capability_id,
                    true,
                    permission_mode.as_deref(),
                    "allow",
                    None,
                    None,
                    extras.run_id,
                );
            }
        }
    } else if cap.requires_confirmation && !confirmed {
        // Non-AI path: keep legacy confirm for dangerous capabilities when caller
        // marks unattended=false but still wants confirm (manual host flows).
        // Most manual tool runs go through daemon.run_with_options instead.
    }

    let result = match execute_capability(daemon, &tools, &cap, args) {
        Ok(v) => InvokeResult {
            ok: true,
            capability_id: capability_id.into(),
            outcome: Some("ok".into()),
            result: Some(v),
            error: None,
            needs_confirmation: None,
            duration_ms: now_ms().saturating_sub(started),
            permission_mode,
            permission_decision,
            confirmation_token: None,
            token_id,
        },
        Err(e) => InvokeResult {
            ok: false,
            capability_id: capability_id.into(),
            outcome: Some("error".into()),
            result: None,
            error: Some(e),
            needs_confirmation: None,
            duration_ms: now_ms().saturating_sub(started),
            permission_mode,
            permission_decision,
            confirmation_token: None,
            token_id,
        },
    };
    result
}

fn execute_capability(
    daemon: &Daemon,
    tools: &[Tool],
    cap: &Capability,
    args: Value,
) -> Result<Value, String> {
    match cap.id.as_str() {
        "notify" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Quickbar");
            let body = args
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            send_notification(title, body)?;
            Ok(json!({ "notified": true, "title": title, "body": body }))
        }
        "reminder" | "calendar" => Err(
            "reminder/calendar 需由 macOS EventKit 宿主写入；当前返回 needs_host。请在 Swift 侧确认后写入。"
                .into(),
        ),
        "model-status" => Ok(json!({
            "pi": crate::core::pi::status(),
            "splash": daemon.tool_status(Some("splash")).ok(),
            "suggestion": daemon.suggestion_provider_status(),
        })),
        "model-start" => {
            let target = args
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("splash");
            match target {
                "splash" => {
                    let out = daemon.run_with_options(
                        "splash",
                        "start",
                        None,
                        crate::core::audit::ActionSource::Internal,
                        true,
                    );
                    match out {
                        Ok(r) => Ok(json!({ "started": "splash", "result": r })),
                        Err(e) => Err(e.to_string()),
                    }
                }
                "ollama" => {
                    let ensure = crate::core::embed::ensure_running();
                    Ok(json!({ "started": "ollama", "ok": ensure.running, "detail": ensure }))
                }
                other => Err(format!("unknown model-start target: {other}")),
            }
        }
        "audit.search" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(20) as usize;
            Ok(serde_json::to_value(
                daemon.search_history(query, Some(limit), None)?,
            )
            .unwrap_or(Value::Null))
        }
        "history" => {
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(30) as usize;
            Ok(serde_json::to_value(daemon.audit_tail(limit)?).unwrap_or(Value::Null))
        }
        "context" => Ok(build_run_context(daemon, tools, None)),
        "tool.create" | "tool.edit" | "tool.test" | "tool.install" => Err(format!(
            "capability `{}` 需经确认的交互流程；自动化中请改为 notify 用户手动操作",
            cap.id
        )),
        id if id.starts_with("tool:") => {
            let parts: Vec<_> = id.split(':').collect();
            if parts.len() < 3 {
                return Err(format!("bad tool capability id: {id}"));
            }
            let tool = parts[1];
            let action = parts[2];
            let model = args
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let confirmed = args
                .get("confirmed")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let result = daemon.run_with_options(
                tool,
                action,
                model.as_deref(),
                crate::core::audit::ActionSource::Ai,
                confirmed,
            )?;
            Ok(serde_json::to_value(result).unwrap_or(Value::Null))
        }
        other => Err(format!("capability `{other}` not executable in daemon yet")),
    }
}

#[cfg(test)]
type NotifyHook = fn(&str, &str) -> Result<(), String>;

#[cfg(test)]
static NOTIFY_HOOK: Mutex<Option<NotifyHook>> = Mutex::new(None);

fn notify_user(title: &str, body: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        if let Some(hook) = *NOTIFY_HOOK.lock() {
            return hook(title, body);
        }
    }
    send_notification(title, body)
}

fn send_notification(title: &str, body: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        if let Some(hook) = *NOTIFY_HOOK.lock() {
            return hook(title, body);
        }
    }
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        escape_applescript(body),
        escape_applescript(title)
    );
    #[cfg(test)]
    {
        let _ = (title, body, script);
        return Err("测试环境禁止调用 osascript / 真实通知".into());
    }
    #[cfg(not(test))]
    {
    let status = Command::new("osascript")
        .args(["-e", &script])
        .env("PATH", enriched_path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("osascript: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("osascript exit {:?}", status.code()))
    }
    }
}

fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn build_run_context(_daemon: &Daemon, tools: &[Tool], previous: Option<&str>) -> Value {
    json!({
        "nowMs": now_ms(),
        "timezoneHint": "Asia/Shanghai",
        "toolsCount": tools.len(),
        "capabilitiesCount": list_capabilities(tools, None).count,
        "pi": crate::core::pi::probe_pi(),
        "previousRunSummary": previous,
        "aiGuideVersion": build_ai_guide(tools).version,
    })
}

/// Manually or scheduler-triggered automation run.
pub fn run_automation(
    daemon: &Daemon,
    automation_id: &str,
    manual: bool,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<AutomationRun, String> {
    let mut automation = load_automation(automation_id)?;
    if !manual && !automation.enabled {
        return Err(format!("automation `{automation_id}` is disabled"));
    }

    // Concurrency lock: refuse if a run is already active or waiting on confirmation.
    if let Some(prev) = latest_run(automation_id) {
        if matches!(
            prev.status,
            RunStatus::Running | RunStatus::Queued | RunStatus::NeedsConfirmation
        ) {
            return Err(format!(
                "automation `{automation_id}` already has an active run {}",
                prev.run_id
            ));
        }
    }

    let previous_summary = latest_run(automation_id).and_then(|r| r.output_summary);

    // Precheck (skipped for manual)
    if !manual {
        if let Some(cmd) = automation.precheck.clone() {
            if !cmd.trim().is_empty() {
                let ok = run_precheck(&cmd);
                if !ok {
                    let run = AutomationRun {
                        run_id: new_run_id(),
                        automation_id: automation.id.clone(),
                        status: RunStatus::SkippedPrecheck,
                        prompt: automation.prompt.clone(),
                        model: automation.agent.model.clone(),
                        triggered_at: now_ms(),
                        started_at: Some(now_ms()),
                        ended_at: Some(now_ms()),
                        capability_calls: vec![],
                        output_summary: Some("skipped_precheck".into()),
                        error: Some("precheck failed".into()),
                        manual,
                        previous_run_summary: previous_summary.clone(),
                        pending_confirmations: vec![],
                        remaining_calls: vec![],
                        retry_count: 0,
                        retried: false,
                        last_retry_at: None,
                    };
                    apply_schedule_after_run(&mut automation);
                    let _ = save_run_and_automation(&run, automation)?;
                    return Ok(run);
                }
            }
        }
    }

    let mut run = AutomationRun {
        run_id: new_run_id(),
        automation_id: automation.id.clone(),
        status: RunStatus::Running,
        prompt: automation.prompt.clone(),
        model: automation.agent.model.clone(),
        triggered_at: now_ms(),
        started_at: Some(now_ms()),
        ended_at: None,
        capability_calls: vec![],
        output_summary: None,
        error: None,
        manual,
        previous_run_summary: previous_summary.clone(),
        pending_confirmations: vec![],
        remaining_calls: vec![],
        retry_count: 0,
        retried: false,
        last_retry_at: None,
    };
    save_run(&run)?;
    let control = control::register_run(&run.run_id);
    if let Some(flag) = cancel {
        if flag.load(Ordering::SeqCst) {
            control.cancel.store(true, Ordering::SeqCst);
        }
    }
    let timeout_secs = resolved_run_timeout_secs();
    let watch_stop = start_timeout_watch(&run.run_id, Duration::from_secs(timeout_secs));
    crate::core::logging::info(
        "automation.run.start",
        json!({
            "automationId": automation.id,
            "runId": run.run_id,
            "manual": manual,
            "status": "running",
        }),
    );
    daemon.events().broadcast(
        "automation-run-started",
        json!({ "runId": run.run_id, "automationId": automation.id }),
    );

    let tools = daemon.registry.read().tools.clone();
    let allowed = automation.agent.allowed_capabilities.clone();
    let catalog = list_capabilities(&tools, None);
    let allowed_caps: Vec<_> = catalog
        .capabilities
        .iter()
        .filter(|c| is_capability_allowed(&c.id, &allowed))
        .cloned()
        .collect();

    loop {
        match execute_run_attempt(
            daemon,
            &automation,
            &mut run,
            &allowed,
            &allowed_caps,
            previous_summary.as_deref(),
            &control,
        )? {
            AttemptOutcome::Cancelled => {
                watch_stop.store(true, Ordering::SeqCst);
                apply_cancelled(&mut run)?;
                clear_cancel_flag(&run.run_id);
                return Ok(run);
            }
            AttemptOutcome::TimedOut => {
                watch_stop.store(true, Ordering::SeqCst);
                apply_timeout(&mut run, timeout_secs)?;
                return finish_or_pause_run(daemon, &mut automation, run, manual);
            }
            AttemptOutcome::NeedsConfirmation | AttemptOutcome::Succeeded => {
                watch_stop.store(true, Ordering::SeqCst);
                return finish_or_pause_run(daemon, &mut automation, run, manual);
            }
            AttemptOutcome::Failed => {
                if should_retry_run(&run) {
                    let first_error = run
                        .error
                        .clone()
                        .unwrap_or_else(|| "automation failed".into());
                    begin_retry(&mut run, &first_error)?;
                    match wait_retry_delay(&control) {
                        Some(AbortReason::Cancelled) => {
                            watch_stop.store(true, Ordering::SeqCst);
                            apply_cancelled(&mut run)?;
                            clear_cancel_flag(&run.run_id);
                            return Ok(run);
                        }
                        Some(AbortReason::TimedOut) => {
                            watch_stop.store(true, Ordering::SeqCst);
                            apply_timeout(&mut run, timeout_secs)?;
                            clear_cancel_flag(&run.run_id);
                            return Ok(run);
                        }
                        None => {}
                    }
                    reset_run_for_retry(&mut run);
                    save_run(&run)?;
                    continue;
                }
                watch_stop.store(true, Ordering::SeqCst);
                if run.retried {
                    let raw = run
                        .error
                        .clone()
                        .unwrap_or_else(|| "automation failed".into());
                    if !raw.starts_with(RETRY_FAILED_PREFIX) {
                        run.error = Some(format!("{RETRY_FAILED_PREFIX}{raw}"));
                    }
                }
                return finish_or_pause_run(daemon, &mut automation, run, manual);
            }
        }
    }
}

fn resolved_run_timeout_secs() -> u64 {
    #[cfg(test)]
    {
        let override_secs = TEST_TIMEOUT_SECS.load(Ordering::SeqCst);
        if override_secs > 0 {
            return override_secs;
        }
    }
    crate::core::prefs::automation_timeout_secs(&crate::core::prefs::Prefs::load())
}

enum AttemptOutcome {
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
    NeedsConfirmation,
}

fn retry_pref_enabled() -> bool {
    crate::core::prefs::automation_retry_enabled(&crate::core::prefs::Prefs::load())
}

fn should_retry_run(run: &AutomationRun) -> bool {
    if !retry_pref_enabled() || run.retry_count > 0 {
        return false;
    }
    classify_automation_failure(&run.status, run.error.as_deref(), &run.capability_calls)
        == FailureClass::Retryable
}

fn begin_retry(run: &mut AutomationRun, first_error: &str) -> Result<(), String> {
    run.retry_count = 1;
    run.retried = true;
    run.last_retry_at = Some(now_ms());
    run.status = RunStatus::Running;
    run.ended_at = None;
    save_run(run)?;
    audit_automation_retry(run, first_error);
    crate::core::logging::info(
        "automation.run.retry",
        json!({
            "automationId": run.automation_id,
            "runId": run.run_id,
            "retryCount": run.retry_count,
            "error": first_error,
        }),
    );
    Ok(())
}

fn audit_automation_retry(run: &AutomationRun, first_error: &str) {
    let summary: String = first_error.chars().take(240).collect();
    crate::core::audit::append(&crate::core::audit::AuditRecord {
        ts_start: crate::core::audit::now_secs(),
        ts_end: crate::core::audit::now_secs(),
        duration_ms: 0,
        source: crate::core::audit::ActionSource::Internal,
        tool_id: run.automation_id.clone(),
        action_id: "automation.retry".into(),
        args_summary: vec![
            format!("runId={}", run.run_id),
            format!("retryCount={}", run.retry_count),
            format!("firstError={summary}"),
        ],
        requires_confirm: false,
        confirmed: false,
        outcome: "retry".into(),
        error: Some(summary),
        message: Some(format!(
            "retry automation run {} retryCount={}",
            run.run_id, run.retry_count
        )),
        ai_initiated: Some(true),
        run_id: Some(run.run_id.clone()),
        ..Default::default()
    });
}

fn reset_run_for_retry(run: &mut AutomationRun) {
    run.status = RunStatus::Running;
    run.ended_at = None;
    run.capability_calls.clear();
    run.pending_confirmations.clear();
    run.remaining_calls.clear();
    run.output_summary = None;
    run.error = None;
}

fn retry_delay() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(0)
    }
    #[cfg(not(test))]
    {
        AUTOMATION_RETRY_DELAY
    }
}

/// Sleep the retry delay in short slices so cancel / timeout can interrupt.
fn wait_retry_delay(control: &RunControl) -> Option<AbortReason> {
    wait_interruptible(control, retry_delay())
}

fn fallback_agent_plan(automation: &Automation, err: &str) -> AgentPlan {
    // Deterministic mini-agent used whenever the live agent cannot produce a plan.
    AgentPlan {
        calls: vec![
            AgentCall {
                capability: "model-status".into(),
                args: json!({}),
            },
            AgentCall {
                capability: "context".into(),
                args: json!({}),
            },
            AgentCall {
                capability: "notify".into(),
                args: json!({
                    "title": automation.name.clone(),
                    "body": format!("自动化已运行（agent 降级）：{}", err),
                }),
            },
        ],
        summary: Some(format!("agent 降级执行：{err}")),
    }
}

fn execute_run_attempt(
    daemon: &Daemon,
    automation: &Automation,
    run: &mut AutomationRun,
    allowed: &[String],
    allowed_caps: &[Capability],
    previous_summary: Option<&str>,
    control: &RunControl,
) -> Result<AttemptOutcome, String> {
    let plan = match request_agent_plan(automation, allowed_caps, previous_summary, control) {
        Ok(p) => p,
        Err(e) if e == "cancelled" || control.cancelled() => {
            return Ok(AttemptOutcome::Cancelled);
        }
        Err(e) if e == "timed out" || control.timed_out() => {
            return Ok(AttemptOutcome::TimedOut);
        }
        Err(e) => {
            // Always finish the existing mini-agent fallback before considering
            // retry. A missing/unavailable model is not a terminal failure while
            // this fallback can still run; retry only happens if the attempt
            // (including fallback capability calls) then fails with a transient
            // error.
            fallback_agent_plan(automation, &e)
        }
    };

    if control.cancelled() {
        return Ok(AttemptOutcome::Cancelled);
    }
    if control.timed_out() {
        return Ok(AttemptOutcome::TimedOut);
    }

    let planned: Vec<PlannedCapabilityCall> = plan
        .calls
        .into_iter()
        .map(|c| PlannedCapabilityCall {
            capability: c.capability,
            args: c.args,
        })
        .collect();
    let summary = plan
        .summary
        .unwrap_or_else(|| format!("完成 {} 次能力调用", planned.len()));
    run.output_summary = Some(summary);

    execute_planned_calls(daemon, automation, run, &planned, allowed, control)?;

    if run.status == RunStatus::Cancelled || control.cancelled() {
        return Ok(AttemptOutcome::Cancelled);
    }
    if control.timed_out()
        || run
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with(TIMEOUT_ERROR_PREFIX))
    {
        return Ok(AttemptOutcome::TimedOut);
    }
    if !run.pending_confirmations.is_empty() || run.status == RunStatus::NeedsConfirmation {
        return Ok(AttemptOutcome::NeedsConfirmation);
    }
    if run
        .capability_calls
        .iter()
        .any(|c| c.outcome == "error" || c.outcome == "denied")
    {
        mark_run_status(run, RunStatus::Failed);
        let reason = run
            .capability_calls
            .iter()
            .find(|c| c.outcome == "error" || c.outcome == "denied")
            .and_then(|c| c.error.clone().or_else(|| c.summary.clone()))
            .unwrap_or_else(|| "one or more capability calls failed".into());
        run.error = Some(reason);
        return Ok(AttemptOutcome::Failed);
    }
    Ok(AttemptOutcome::Succeeded)
}

/// Confirm one pending capability on a paused run and resume remaining work.
pub fn confirm_run(
    daemon: &Daemon,
    run_id: &str,
    capability_id: &str,
    confirmation_token: &str,
) -> Result<AutomationRun, String> {
    let mut run = load_run_by_id(run_id)?;
    let token = confirmation_token.trim();
    let context = crate::core::confirm_token::bind_context(
        Some(run.automation_id.as_str()),
        Some(run.run_id.as_str()),
    );
    if confirmation_was_expired(&run, capability_id) {
        return Err(format!("{CONFIRMATION_EXPIRED_ERROR}（确认已过期）"));
    }
    if run.status != RunStatus::NeedsConfirmation {
        // Surface used/expired/mismatch even after the run has already finished.
        let args = run
            .pending_confirmations
            .iter()
            .find(|p| p.capability_id == capability_id)
            .map(|p| p.args_json.clone())
            .unwrap_or_else(|| json!({}));
        return Err(
            crate::core::confirm_token::consume(token, capability_id, &args, &context)
                .err()
                .map(|e| e.message().to_string())
                .unwrap_or_else(|| {
                    format!(
                        "run `{run_id}` is not waiting for confirmation (status={:?})",
                        run.status
                    )
                }),
        );
    }
    let pending_idx = run
        .pending_confirmations
        .iter()
        .position(|p| p.capability_id == capability_id && p.confirmation_token == token)
        .or_else(|| {
            run.pending_confirmations
                .iter()
                .position(|p| p.capability_id == capability_id)
        })
        .ok_or_else(|| {
            format!("run `{run_id}` has no pending confirmation for `{capability_id}`")
        })?;
    let pending = run.pending_confirmations[pending_idx].clone();
    if pending.confirmation_token != token {
        return Err("confirmation token does not match capability, arguments, or context".into());
    }

    let mut automation = load_automation(&run.automation_id)?;
    let allowed = automation.agent.allowed_capabilities.clone();
    let token_id = crate::core::confirm_token::consume(
        confirmation_token,
        capability_id,
        &pending.args_json,
        &context,
    )
    .map_err(|e| e.message().to_string())?;

    let prefs = crate::core::prefs::Prefs::load();
    let mode = crate::core::agent::resolve_effective_for_provider(
        &prefs,
        automation.agent.provider.as_str(),
    );
    audit_permission_decision(
        capability_id,
        true,
        Some(mode.as_str()),
        "allow",
        Some(&token_id),
        None,
        Some(run.run_id.as_str()),
    );

    let started = now_ms();
    let tools = daemon.registry.read().tools.clone();
    let exec = match show_capability(&tools, capability_id) {
        Some(cap) => execute_capability(daemon, &tools, &cap, pending.args_json.clone()),
        None => Err(format!("unknown capability `{capability_id}`")),
    };
    let ended = now_ms();
    let record = capability_record_from_exec(capability_id, started, ended, exec);
    if let Some(existing) = run
        .capability_calls
        .iter_mut()
        .rev()
        .find(|c| c.capability_id == capability_id && c.outcome == "needs_confirmation")
    {
        *existing = record;
    } else {
        run.capability_calls.push(record);
    }
    run.pending_confirmations.remove(pending_idx);

    if !run.pending_confirmations.is_empty() {
        run.status = RunStatus::NeedsConfirmation;
        save_run(&run)?;
        return Ok(run);
    }

    run.status = RunStatus::Running;
    run.error = None;
    let remaining = std::mem::take(&mut run.remaining_calls);
    let manual = run.manual;
    if !remaining.is_empty() {
        let control = control::register_run(&run.run_id);
        let timeout_secs = resolved_run_timeout_secs();
        let watch_stop = start_timeout_watch(&run.run_id, Duration::from_secs(timeout_secs));
        execute_planned_calls(daemon, &automation, &mut run, &remaining, &allowed, &control)?;
        watch_stop.store(true, Ordering::SeqCst);
        clear_cancel_flag(&run.run_id);
        if control.cancelled() || run.status == RunStatus::Cancelled {
            apply_cancelled(&mut run)?;
            return Ok(run);
        }
        if control.timed_out() {
            apply_timeout(&mut run, timeout_secs)?;
        }
    }

    finish_or_pause_run(daemon, &mut automation, run, manual)
}

fn confirmation_was_expired(run: &AutomationRun, capability_id: &str) -> bool {
    if run.error.as_deref() == Some(CONFIRMATION_EXPIRED_ERROR) {
        return true;
    }
    let still_pending = run
        .pending_confirmations
        .iter()
        .any(|p| p.capability_id == capability_id);
    if still_pending {
        return false;
    }
    // After a partial expiry the run stays `needs_confirmation`, but the
    // cleaned capability is no longer confirmable.
    run.status == RunStatus::NeedsConfirmation
        && run
            .capability_calls
            .iter()
            .any(|c| c.capability_id == capability_id && c.outcome == "needs_confirmation")
}

fn capability_record_from_invoke(
    capability_id: &str,
    started: u64,
    inv: &InvokeResult,
) -> CapabilityCallRecord {
    CapabilityCallRecord {
        capability_id: capability_id.into(),
        started_at: started,
        ended_at: now_ms(),
        duration_ms: inv.duration_ms,
        outcome: inv.outcome.clone().unwrap_or_else(|| "unknown".into()),
        summary: inv
            .result
            .as_ref()
            .and_then(|v| {
                v.get("message")
                    .and_then(|m| m.as_str())
                    .map(|s| s.to_string())
            })
            .or_else(|| inv.error.clone()),
        error: inv.error.clone(),
        result: inv.result.clone(),
    }
}

fn capability_record_from_exec(
    capability_id: &str,
    started: u64,
    ended: u64,
    exec: Result<Value, String>,
) -> CapabilityCallRecord {
    match exec {
        Ok(v) => CapabilityCallRecord {
            capability_id: capability_id.into(),
            started_at: started,
            ended_at: ended,
            duration_ms: ended.saturating_sub(started),
            outcome: "ok".into(),
            summary: v
                .get("message")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .or_else(|| Some(v.to_string())),
            error: None,
            result: Some(v),
        },
        Err(e) => CapabilityCallRecord {
            capability_id: capability_id.into(),
            started_at: started,
            ended_at: ended,
            duration_ms: ended.saturating_sub(started),
            outcome: "error".into(),
            summary: Some(e.clone()),
            error: Some(e),
            result: None,
        },
    }
}

fn pending_from_invoke(call: &PlannedCapabilityCall, inv: &InvokeResult) -> PendingConfirmation {
    let result = inv.result.clone().unwrap_or(json!({}));
    PendingConfirmation {
        capability_id: call.capability.clone(),
        args_hash: result
            .get("argsHash")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::core::store::history::args_hash(&call.args)),
        args_json: call.args.clone(),
        token_id: inv.token_id.clone().unwrap_or_default(),
        confirmation_token: inv.confirmation_token.clone().unwrap_or_default(),
        issued_at: result
            .get("issuedAt")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(now_ms),
        expires_at: result
            .get("expiresAt")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| now_ms() + crate::core::store::history::TOKEN_TTL_MS as u64),
        outcome: Some("needs_confirmation".into()),
    }
}

fn call_needs_confirmation(
    daemon: &Daemon,
    automation: &Automation,
    call: &PlannedCapabilityCall,
    allowed: &[String],
) -> bool {
    let tools = daemon.registry.read().tools.clone();
    let Some(cap) = show_capability(&tools, &call.capability) else {
        return false;
    };
    if crate::core::capability_bridge::deny_reason(&tools, &cap, &call.args, Some(allowed))
        .is_some()
    {
        return false;
    }
    let prefs = crate::core::prefs::Prefs::load();
    let mode = crate::core::agent::resolve_effective_for_provider(
        &prefs,
        automation.agent.provider.as_str(),
    );
    crate::core::agent::decide_capability_permission(mode, &cap, false)
        == crate::core::agent::PermissionDecision::NeedsConfirmation
}

fn execute_planned_calls(
    daemon: &Daemon,
    automation: &Automation,
    run: &mut AutomationRun,
    calls: &[PlannedCapabilityCall],
    allowed: &[String],
    control: &RunControl,
) -> Result<(), String> {
    for (idx, call) in calls.iter().enumerate() {
        if control.cancelled() {
            mark_run_status(run, RunStatus::Cancelled);
            run.error = Some(CANCELLED_ERROR.into());
            save_run(run)?;
            return Ok(());
        }
        if control.timed_out() {
            mark_run_status(run, RunStatus::Failed);
            run.error = Some(timeout_error_text(resolved_run_timeout_secs()));
            save_run(run)?;
            return Ok(());
        }
        let started = now_ms();
        let inv = invoke_capability_full(
            daemon,
            &call.capability,
            call.args.clone(),
            Some(allowed),
            true,
            false,
            Some(automation.agent.provider.as_str()),
            InvokeExtras {
                confirmation_token: None,
                automation_id: Some(automation.id.as_str()),
                run_id: Some(run.run_id.as_str()),
                automation_gate: true,
            },
        );
        run.capability_calls.push(capability_record_from_invoke(
            &call.capability,
            started,
            &inv,
        ));
        if inv.needs_confirmation == Some(true) {
            run.pending_confirmations
                .push(pending_from_invoke(call, &inv));
            // Stop executing later calls. Queue any later confirmable calls as
            // pending so the panel can confirm them independently.
            let mut remaining = Vec::new();
            for later in calls.iter().skip(idx + 1) {
                if call_needs_confirmation(daemon, automation, later, allowed) {
                    let later_started = now_ms();
                    let later_inv = invoke_capability_full(
                        daemon,
                        &later.capability,
                        later.args.clone(),
                        Some(allowed),
                        true,
                        false,
                        Some(automation.agent.provider.as_str()),
                        InvokeExtras {
                            confirmation_token: None,
                            automation_id: Some(automation.id.as_str()),
                            run_id: Some(run.run_id.as_str()),
                            automation_gate: true,
                        },
                    );
                    run.capability_calls.push(capability_record_from_invoke(
                        &later.capability,
                        later_started,
                        &later_inv,
                    ));
                    if later_inv.needs_confirmation == Some(true) {
                        run.pending_confirmations
                            .push(pending_from_invoke(later, &later_inv));
                    } else {
                        remaining.push(later.clone());
                    }
                } else {
                    remaining.push(later.clone());
                }
            }
            run.remaining_calls = remaining;
            mark_run_status(run, RunStatus::NeedsConfirmation);
            let reason = run
                .pending_confirmations
                .first()
                .map(|p| format!("capability `{}` needs confirmation", p.capability_id))
                .unwrap_or_else(|| "capability needs confirmation".into());
            run.error = Some(reason);
            return Ok(());
        }
    }
    Ok(())
}

fn finish_or_pause_run(
    daemon: &Daemon,
    automation: &mut Automation,
    mut run: AutomationRun,
    manual: bool,
) -> Result<AutomationRun, String> {
    if run.status == RunStatus::Cancelled {
        clear_cancel_flag(&run.run_id);
        save_run(&run)?;
        return Ok(run);
    }
    if run
        .error
        .as_deref()
        .is_some_and(|e| e.starts_with(TIMEOUT_ERROR_PREFIX))
        && run.status != RunStatus::Succeeded
    {
        mark_run_status(&mut run, RunStatus::Failed);
    }

    if !run.pending_confirmations.is_empty() {
        mark_run_status(&mut run, RunStatus::NeedsConfirmation);
        let _ = deliver_results(
            automation,
            &format!("自动化「{}」需要确认后才能继续危险操作", automation.name),
        );
        save_run(&run)?;
        crate::core::logging::info(
            "automation.run.needs_confirmation",
            json!({
                "automationId": run.automation_id,
                "runId": run.run_id,
                "pending": run.pending_confirmations.len(),
            }),
        );
        daemon.events().broadcast(
            "automation-run-finished",
            json!({
                "runId": run.run_id,
                "automationId": run.automation_id,
                "status": run.status,
            }),
        );
        clear_cancel_flag(&run.run_id);
        return Ok(run);
    }

    let summary = run
        .output_summary
        .clone()
        .unwrap_or_else(|| format!("完成 {} 次能力调用", run.capability_calls.len()));

    let call_failed = run
        .capability_calls
        .iter()
        .any(|c| c.outcome == "error" || c.outcome == "denied");
    if run.status == RunStatus::Failed || call_failed {
        mark_run_status(&mut run, RunStatus::Failed);
        let reason = run.error.clone().unwrap_or_else(|| {
            run.capability_calls
                .iter()
                .find(|c| c.outcome == "error" || c.outcome == "denied")
                .and_then(|c| c.error.clone().or_else(|| c.summary.clone()))
                .unwrap_or_else(|| "one or more capability calls failed".into())
        });
        let _ = deliver_results(automation, &format!("自动化失败：{reason}"));
        run.error = Some(reason);
    } else {
        mark_run_status(&mut run, RunStatus::Succeeded);
        run.error = None;
        let delivered = result_summary(&run).unwrap_or(summary);
        let _ = deliver_results(automation, &delivered);
    }

    run.remaining_calls.clear();
    clear_cancel_flag(&run.run_id);
    if !manual {
        apply_schedule_after_run(automation);
    } else {
        refresh_trigger(&mut automation.trigger, None);
    }
    let _ = save_run_and_automation(&run, automation.clone())?;

    crate::core::logging::info(
        "automation.run.finish",
        json!({
            "automationId": run.automation_id,
            "runId": run.run_id,
            "status": run.status,
            "error": run.error,
            "manual": manual,
        }),
    );
    daemon.events().broadcast(
        "automation-run-finished",
        json!({
            "runId": run.run_id,
            "automationId": run.automation_id,
            "status": run.status,
        }),
    );
    Ok(run)
}

fn apply_schedule_after_run(automation: &mut Automation) {
    let now = now_ms();
    let is_once = matches!(
        automation.trigger.kind,
        Some(super::model::ScheduleKind::Once)
    );
    if is_once {
        // One-shot: clear next fire and disable so it never repeats.
        automation.trigger.next_run_at = None;
        automation.enabled = false;
        automation.updated_at = now;
        return;
    }
    // Move past the due slot then recompute.
    if let Some(due) = automation.trigger.next_run_at {
        if due <= now {
            refresh_trigger(&mut automation.trigger, Some(due));
        }
    }
    refresh_trigger(&mut automation.trigger, Some(now));
}

fn advance_schedule_after_run(automation: &mut Automation) {
    apply_schedule_after_run(automation);
    let _ = save_automation(automation.clone());
}

/// Real output of the run: the last successful capability call's summary.
///
/// The agent's `output_summary` describes what it intends to do ("调用只读纽约
/// 时间工具获取当前纽约时间…"), so pushing that as the result reads like
/// process text. Prefer the actual tool output; fall back only when no call
/// produced one.
fn result_summary(run: &AutomationRun) -> Option<String> {
    run.capability_calls
        .iter()
        .rev()
        .filter(|c| matches!(c.outcome.as_str(), "ok" | "success" | "succeeded"))
        .filter_map(|c| c.summary.as_ref())
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty())
}

fn deliver_results(automation: &Automation, summary: &str) -> Result<(), String> {
    match automation.results_to {
        ResultsTo::Notification => {
            // The tray app posts UNUserNotificationCenter banners for completed
            // runs (click jumps to that run). Daemon is the app child process,
            // so the app is always running when automations execute — do not
            // also fire osascript or the user gets two toasts.
            Ok(())
        }
        // Panel results stay in the run record / Spotlight panel; do not also toast.
        ResultsTo::Panel | ResultsTo::History | ResultsTo::None => Ok(()),
        ResultsTo::Reminder => {
            // App currently only handles ResultsTo::Notification locally.
            // Keep osascript for reminders until EventKit / app delivery lands.
            notify_user(&automation.name, &format!("提醒：{summary}"))
        }
    }
}

fn run_precheck(cmd: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .env("PATH", enriched_path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn request_agent_plan(
    automation: &Automation,
    allowed_caps: &[Capability],
    previous: Option<&str>,
    control: &RunControl,
) -> Result<AgentPlan, String> {
    if let Some(reason) = control.abort_reason() {
        return Err(abort_error(reason));
    }
    #[cfg(test)]
    {
        let delay_ms = TEST_PLAN_DELAY_MS.load(Ordering::SeqCst);
        if delay_ms > 0 {
            if let Some(reason) = wait_interruptible(control, Duration::from_millis(delay_ms)) {
                return Err(abort_error(reason));
            }
        }
        let mut queue = TEST_PLAN_QUEUE.lock();
        if !queue.is_empty() {
            let next = queue.remove(0);
            return match next {
                Ok(text) => parse_plan_json(&text),
                Err(e) => Err(e),
            };
        }
    }
    // Honor the test fixture before resolving a live agent backend so plans
    // stay deterministic on machines without Pi.
    if let Ok(fixture) = std::env::var("QUICKBAR_PI_CHAT_FIXTURE") {
        let text = read_file_interruptible(fixture.trim(), control)?;
        return parse_plan_json(&text);
    }
    let caps_json = serde_json::to_string_pretty(
        &allowed_caps
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "name": c.name,
                    "description": c.description,
                    "requiresConfirmation": c.requires_confirmation,
                    "readonly": c.readonly,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".into());

    let system = format!(
        "You are the Quickbar automation execution agent.\n\
         Decide which capabilities to call for the user prompt.\n\
         Only use capability ids from the provided allow-list.\n\
         Reply with ONLY JSON: {{\"calls\":[{{\"capability\":\"id\",\"args\":{{}}}}],\"summary\":\"...\"}}\n\
         Prefer readonly diagnostics first; use notify for user-visible results.\n\
         Allowed capabilities:\n{caps_json}"
    );
    let user = format!(
        "Automation: {}\nPrompt:\n{}\nPrevious run summary:\n{}\nModel preference: {:?}",
        automation.name,
        automation.prompt,
        previous.unwrap_or("(none)"),
        automation.agent.model
    );

    let backend = resolve_automation_backend(automation)?;
    match &backend {
        crate::core::intent::ModelBackend::Agent {
            agent_id,
            provider,
            model,
        } => {
            if agent_id != "pi" {
                return Err(format!(
                    "智能体 `{agent_id}` 尚未接入自动化执行（当前仅支持 Pi）"
                ));
            }
            match pi_print_plan(&system, &user, Some((provider, model)), automation, control) {
                Ok(plan) => Ok(plan),
                Err(e) if e == "cancelled" || e == "timed out" => Err(e),
                Err(e) => Err(format!(
                    "Pi 模型 {provider}/{model} 不可用：{e}。请确认 pi 已安装、模型在 pi --list-models 中，且凭证已在 pi 中配置（Quickbar 不保存 API key）"
                )),
            }
        }
    }
}

fn resolve_automation_backend(
    automation: &Automation,
) -> Result<crate::core::intent::ModelBackend, String> {
    let prefs = crate::core::prefs::Prefs::load();
    let explicit = automation
        .agent
        .model
        .as_deref()
        .filter(|m| !m.trim().is_empty() && !crate::core::intent::is_placeholder_model(m));
    let resolved = crate::core::agent::resolve_feature_agent(
        crate::core::agent::AiFeature::Automation,
        explicit,
        &prefs,
    )
    .ok_or_else(|| {
        if let Some(m) = explicit {
            crate::core::agent::unavailable_override_error(m)
        } else {
            crate::core::agent::no_agent_model_error()
        }
    })?;
    if explicit.is_some() && resolved.source != crate::core::agent::ModelSource::Override {
        return Err(crate::core::agent::unavailable_override_error(
            explicit.unwrap_or(""),
        ));
    }
    Ok(crate::core::intent::ModelBackend::from_resolved(&resolved))
}

/// Parse automation `agent.model` into pi `(provider, model)` without the `pi:` prefix.
/// Supports `pi:provider/model`, `pi/provider/model`, legacy `local/…` / `ollama/…`
/// mapped via Pi catalog, and bare `provider/model` when listed.
pub fn parse_automation_pi_model(raw: &str) -> Option<(String, String)> {
    let t = raw.trim();
    if t.is_empty() || crate::core::intent::is_placeholder_model(t) {
        return None;
    }
    if let Some(pair) = crate::core::intent::parse_pi_model_ref(t) {
        return Some(pair);
    }
    match crate::core::intent::backend_for_configured_label(t)? {
        crate::core::intent::ModelBackend::Agent {
            agent_id,
            provider,
            model,
        } if agent_id == "pi" => Some((provider, model)),
        _ => None,
    }
}

fn pi_print_plan(
    system: &str,
    user: &str,
    model: Option<(&str, &str)>,
    automation: &Automation,
    control: &RunControl,
) -> Result<AgentPlan, String> {
    if let Ok(fixture) = std::env::var("QUICKBAR_PI_CHAT_FIXTURE") {
        let text = read_file_interruptible(fixture.trim(), control)?;
        return parse_plan_json(&text);
    }
    let probe = crate::core::pi::probe_pi();
    let bin = probe.path.ok_or_else(|| "未找到 pi".to_string())?;
    let resolved = model
        .map(|(p, m)| (p.to_string(), m.to_string()))
        .or_else(|| {
            automation
                .agent
                .model
                .as_deref()
                .and_then(parse_automation_pi_model)
        });
    let mut cmd = crate::core::pi::pi_command(&bin);
    cmd.arg("--print")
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
        .env("PATH", enriched_path())
        .env("PI_OFFLINE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some((provider, model_id)) = &resolved {
        // Never pass a `pi:` storage prefix to the CLI.
        cmd.arg("--model").arg(format!("{provider}/{model_id}"));
    }
    cmd.arg("--").arg(format!("{system}\n\n{user}"));
    crate::core::pi::guard_no_real_pi(&cmd);
    let output = output_interruptible(cmd, control)?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let truncated: String = err.chars().take(240).collect();
        return Err(format!(
            "pi exit {}: {}",
            output.status.code().unwrap_or(-1),
            truncated
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_plan_json(&stdout)
}

fn parse_plan_json(text: &str) -> Result<AgentPlan, String> {
    let trimmed = text.trim();
    // Extract first JSON object if model wrapped it in markdown.
    let json_str = if let Some(start) = trimmed.find('{') {
        let end = trimmed
            .rfind('}')
            .ok_or_else(|| "no json end".to_string())?;
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str(json_str).map_err(|e| format!("parse plan: {e}"))
}

/// Tick scheduler: fire due automations and catch up missed ones (single-threaded).
pub fn scheduler_tick(daemon: &Daemon) -> Vec<AutomationRun> {
    scheduler_tick_at(daemon, now_ms())
}

/// Testable scheduler tick with an injected clock (`now` unix ms).
pub fn scheduler_tick_at(daemon: &Daemon, now: u64) -> Vec<AutomationRun> {
    let Ok(list) = list_automations() else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut due_work = Vec::new();

    for a in &list {
        if !a.enabled {
            continue;
        }
        if a.trigger.trigger_type != super::model::TriggerType::Schedule {
            continue;
        }
        if let Some(due) = schedule_due_at(&a.trigger) {
            if due <= now {
                due_work.push((a.id.clone(), due));
            }
        }
    }
    if !due_work.is_empty() {
        crate::core::logging::info(
            "automation.scheduler.tick",
            json!({
                "now": now,
                "dueCount": due_work.len(),
                "due": due_work,
            }),
        );
    }

    for mut a in list {
        if !a.enabled {
            continue;
        }
        if a.trigger.trigger_type != super::model::TriggerType::Schedule {
            continue;
        }

        // Read due *before* refresh: refresh_trigger clears next_run_at for
        // past-due once schedules, which previously made them invisible.
        let due = match schedule_due_at(&a.trigger) {
            Some(t) => t,
            None => {
                refresh_trigger(&mut a.trigger, Some(now));
                let _ = save_automation(a);
                continue;
            }
        };

        if due > now {
            refresh_trigger(&mut a.trigger, Some(now));
            let _ = save_automation(a);
            continue;
        }

        let overdue = due < now;
        if overdue
            && !should_catch_up(
                Some(due),
                now,
                &a.missed_run_policy,
                a.missed_run_grace_minutes,
            )
        {
            crate::core::logging::info(
                "automation.scheduler.missed_skip",
                json!({
                    "automationId": a.id,
                    "due": due,
                    "now": now,
                    "policy": format!("{:?}", a.missed_run_policy),
                    "graceMinutes": a.missed_run_grace_minutes,
                }),
            );
            // Skip missed slot and advance (once → disable / mark completed).
            advance_schedule_after_run(&mut a);
            continue;
        }

        let catch_up = overdue;
        crate::core::logging::info(
            if catch_up {
                "automation.scheduler.catch_up"
            } else {
                "automation.scheduler.trigger"
            },
            json!({
                "automationId": a.id,
                "due": due,
                "now": now,
                "catchUp": catch_up,
                "kind": a.trigger.kind,
            }),
        );

        match run_automation(daemon, &a.id, false, None) {
            Ok(run) => out.push(run),
            Err(e) => {
                crate::core::logging::error(
                    "automation.scheduler.run_failed",
                    json!({
                        "automationId": a.id,
                        "error": e,
                    }),
                );
            }
        }
    }
    out
}

/// Background scheduler loop (~15s tick).
pub fn spawn_scheduler(daemon: Arc<Daemon>, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("quickbar-automation-sched".into())
        .spawn(move || {
            crate::core::logging::info("automation.scheduler.started", json!({ "tickMs": 15_000 }));
            while !stop.load(Ordering::SeqCst) && !daemon.is_shutdown_requested() {
                let _ = scheduler_tick(&daemon);
                for _ in 0..30 {
                    if stop.load(Ordering::SeqCst) || daemon.is_shutdown_requested() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        })
        .expect("spawn automation scheduler")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::automation::store::{
        create_automation, load_automation, CreateAutomationInput,
    };
    use crate::core::paths::{ToolsPaths, TEST_ENV_LOCK};
    use std::env;
    use std::fs;

    #[test]
    fn delivered_summary_prefers_capability_output() {
        let mut run = AutomationRun {
            run_id: "run-test".into(),
            automation_id: "a-test".into(),
            status: RunStatus::Running,
            prompt: "p".into(),
            model: None,
            triggered_at: 1,
            started_at: Some(1),
            ended_at: None,
            capability_calls: vec![],
            output_summary: Some(
                "调用只读纽约时间工具获取当前纽约时间，然后用系统通知把结果告知用户。".into(),
            ),
            error: None,
            manual: true,
            previous_run_summary: None,
            pending_confirmations: vec![],
            remaining_calls: vec![],
            retry_count: 0,
            retried: false,
            last_retry_at: None,
        };
        // No capability calls yet: nothing better than the plan text.
        assert_eq!(result_summary(&run), None);

        run.capability_calls.push(CapabilityCallRecord {
            capability_id: "tool:us-time-notify:notify-ny".into(),
            started_at: 1,
            ended_at: 2,
            duration_ms: 1,
            outcome: "error".into(),
            summary: Some("failed".into()),
            error: Some("boom".into()),
            result: None,
        });
        assert_eq!(result_summary(&run), None);

        run.capability_calls.push(CapabilityCallRecord {
            capability_id: "tool:us-time-notify:notify-ny".into(),
            started_at: 2,
            ended_at: 3,
            duration_ms: 1,
            outcome: "ok".into(),
            summary: Some("纽约 (美东) 2026-12-18 15:00:53".into()),
            error: None,
            result: None,
        });
        // The real tool output wins over the agent plan text.
        assert_eq!(
            result_summary(&run).as_deref(),
            Some("纽约 (美东) 2026-12-18 15:00:53")
        );
    }

    #[test]
    fn permission_gate_denies_outside_allow_list() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-exec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let daemon = Daemon::new(ToolsPaths::resolve());
        let denied = invoke_capability(
            &daemon,
            "tool.install",
            json!({}),
            Some(&["notify".into()]),
            true,
            false,
        );
        assert_eq!(denied.outcome.as_deref(), Some("denied"));
        assert!(
            denied
                .error
                .as_deref()
                .unwrap_or("")
                .contains("not in allowedCapabilities"),
            "{denied:?}"
        );
        assert_eq!(denied.permission_decision.as_deref(), Some("denied"));

        // Allow-list authorizes even write/confirm caps (automation approval).
        let allowed_write = invoke_capability(
            &daemon,
            "notify",
            json!({"title": "t", "body": "b"}),
            Some(&["notify".into()]),
            true,
            false,
        );
        assert_ne!(
            allowed_write.needs_confirmation,
            Some(true),
            "{allowed_write:?}"
        );
        assert_eq!(allowed_write.permission_decision.as_deref(), Some("allow"));
        assert_eq!(allowed_write.outcome.as_deref(), Some("ok"), "{allowed_write:?}");

        // Without allow-list, ask mode still gates writes.
        use crate::core::agent::apply_agent_permissions;
        use crate::core::prefs::Prefs;
        let mut prefs = Prefs::load();
        apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
        prefs.save().unwrap();
        let needs = invoke_capability(
            &daemon,
            "notify",
            json!({"title": "t", "body": "b"}),
            None,
            true,
            false,
        );
        assert_eq!(needs.needs_confirmation, Some(true));
        assert_eq!(needs.permission_mode.as_deref(), Some("ask"));

        *super::NOTIFY_HOOK.lock() = None;
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn allow_list_executes_without_confirmation_and_denies_outside() {
        use crate::core::agent::apply_agent_permissions;
        use crate::core::prefs::Prefs;

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-allow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let daemon = Daemon::new(ToolsPaths::resolve());
        let mut prefs = Prefs::load();
        apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
        prefs.save().unwrap();

        let allowed = ["model-status".into(), "context".into()];
        let ok = invoke_capability(
            &daemon,
            "model-status",
            json!({}),
            Some(&allowed),
            true,
            false,
        );
        assert_eq!(ok.outcome.as_deref(), Some("ok"), "{ok:?}");
        assert_ne!(ok.needs_confirmation, Some(true));

        let denied = invoke_capability(
            &daemon,
            "notify",
            json!({"title": "t", "body": "b"}),
            Some(&allowed),
            true,
            false,
        );
        assert_eq!(denied.outcome.as_deref(), Some("denied"));
        assert!(denied.error.as_ref().is_some());

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn permission_modes_ask_auto_full_and_override() {
        use crate::core::agent::apply_agent_permissions;
        use crate::core::prefs::Prefs;

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-perm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let daemon = Daemon::new(ToolsPaths::resolve());
        // No allow-list → AI permission modes apply.
        // context is readonly+safe; notify is non-readonly (gate only).

        // ask: readonly model-status / context ok; notify (write) needs confirm
        {
            let mut prefs = Prefs::load();
            apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
            prefs.save().unwrap();
            let ro = invoke_capability(&daemon, "model-status", json!({}), None, true, false);
            assert_eq!(ro.outcome.as_deref(), Some("ok"), "{ro:?}");
            assert_eq!(ro.permission_decision.as_deref(), Some("allow"));
            let write = invoke_capability(
                &daemon,
                "notify",
                json!({"title": "t", "body": "b"}),
                None,
                true,
                false,
            );
            assert_eq!(write.needs_confirmation, Some(true));
            assert_eq!(write.permission_mode.as_deref(), Some("ask"));
            assert_eq!(
                write.permission_decision.as_deref(),
                Some("needs_confirmation")
            );
            assert_eq!(write.outcome.as_deref(), Some("needs_confirmation"));
        }

        // auto: notify permission-allowed; reminder still needs confirm
        {
            let mut prefs = Prefs::load();
            apply_agent_permissions(&mut prefs, Some("auto"), None).unwrap();
            prefs.save().unwrap();
            let write = invoke_capability(
                &daemon,
                "notify",
                json!({"title": "t", "body": "b"}),
                None,
                true,
                false,
            );
            assert_ne!(write.needs_confirmation, Some(true), "{write:?}");
            assert_eq!(write.permission_mode.as_deref(), Some("auto"));
            assert_eq!(write.permission_decision.as_deref(), Some("allow"));
            assert_eq!(write.outcome.as_deref(), Some("ok"), "{write:?}");
            let ctx = invoke_capability(&daemon, "context", json!({}), None, true, false);
            assert_eq!(ctx.outcome.as_deref(), Some("ok"), "{ctx:?}");
            let danger = invoke_capability(
                &daemon,
                "reminder",
                json!({"title": "x"}),
                None,
                true,
                false,
            );
            assert_eq!(danger.needs_confirmation, Some(true));
            assert_eq!(danger.permission_mode.as_deref(), Some("auto"));
        }

        // full-access: reminder allowed past gate
        {
            let mut prefs = Prefs::load();
            apply_agent_permissions(&mut prefs, Some("full-access"), None).unwrap();
            prefs.save().unwrap();
            let danger = invoke_capability(
                &daemon,
                "reminder",
                json!({"title": "x"}),
                None,
                true,
                false,
            );
            assert_ne!(danger.needs_confirmation, Some(true));
            assert_eq!(danger.permission_mode.as_deref(), Some("full-access"));
            assert_eq!(danger.permission_decision.as_deref(), Some("allow"));
        }

        // own + provider override auto
        {
            let mut prefs = Prefs::load();
            apply_agent_permissions(&mut prefs, Some("own"), Some(&json!({"pi": "auto"}))).unwrap();
            prefs.save().unwrap();
            let write = invoke_capability_with_provider(
                &daemon,
                "notify",
                json!({"title": "t", "body": "b"}),
                None,
                true,
                false,
                Some("pi"),
            );
            assert_ne!(write.needs_confirmation, Some(true), "{write:?}");
            assert_eq!(write.permission_mode.as_deref(), Some("auto"));
            assert_eq!(write.permission_decision.as_deref(), Some("allow"));

            // missing override → ask
            let other = invoke_capability_with_provider(
                &daemon,
                "notify",
                json!({"title": "t", "body": "b"}),
                None,
                true,
                false,
                Some("other-agent"),
            );
            assert_eq!(other.needs_confirmation, Some(true));
            assert_eq!(other.permission_mode.as_deref(), Some("ask"));
            assert_eq!(
                other.permission_decision.as_deref(),
                Some("needs_confirmation")
            );
        }

        // Manual (unattended=false) skips AI permission gate
        {
            let mut prefs = Prefs::load();
            apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
            prefs.save().unwrap();
            let manual = invoke_capability(
                &daemon,
                "notify",
                json!({"title": "t", "body": "b"}),
                None,
                false,
                false,
            );
            assert!(manual.permission_mode.is_none());
            assert!(manual.permission_decision.is_none());
            assert_ne!(manual.needs_confirmation, Some(true));
            assert_eq!(manual.outcome.as_deref(), Some("ok"), "{manual:?}");
            let manual_ctx = invoke_capability(&daemon, "context", json!({}), None, false, false);
            assert_eq!(manual_ctx.outcome.as_deref(), Some("ok"), "{manual_ctx:?}");
            assert!(manual_ctx.permission_mode.is_none());
        }

        *super::NOTIFY_HOOK.lock() = None;
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn run_with_fallback_agent() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-exec2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let daemon = Daemon::new(ToolsPaths::resolve());
        create_automation(CreateAutomationInput {
            id: Some("env-check".into()),
            name: "环境检查".into(),
            prompt: "检查模型状态并通知我".into(),
            agent: Some(super::super::model::AutomationAgent {
                provider: "local".into(),
                model: None,
                allowed_capabilities: vec![
                    "notify".into(),
                    "model-status".into(),
                    "context".into(),
                ],
                effort: None,
            }),
            ..Default::default()
        })
        .unwrap();

        // Simulate CI hosts without Pi: empty model catalog so resolve fails
        // and the existing mini-agent fallback must run before any retry.
        let models = tmp.join("empty-models.txt");
        fs::write(&models, "provider  model\n").unwrap();
        let prev_models = env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let prev_chat = env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &models);
        env::remove_var("QUICKBAR_PI_CHAT_FIXTURE");
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let run = run_automation(&daemon, "env-check", true, None).unwrap();
        assert!(!run.capability_calls.is_empty(), "{run:?}");
        assert_eq!(run.retry_count, 0, "{run:?}");
        assert!(!run.retried, "{run:?}");
        assert!(
            run.output_summary
                .as_deref()
                .unwrap_or("")
                .contains("agent 降级"),
            "{run:?}"
        );
        assert!(matches!(
            run.status,
            RunStatus::Succeeded | RunStatus::Failed | RunStatus::NeedsConfirmation
        ));

        *super::NOTIFY_HOOK.lock() = None;
        match prev_models {
            Some(v) => env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE"),
        }
        match prev_chat {
            Some(v) => env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_plan_from_markdown() {
        let plan = parse_plan_json(
            "Here you go:\n```json\n{\"calls\":[{\"capability\":\"notify\",\"args\":{\"title\":\"a\",\"body\":\"b\"}}],\"summary\":\"done\"}\n```\n",
        )
        .unwrap();
        assert_eq!(plan.calls.len(), 1);
        assert_eq!(plan.calls[0].capability, "notify");
    }

    #[test]
    fn parse_automation_pi_model_strips_prefix() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = env::temp_dir().join(format!(
            "qb-auto-pi-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        fs::write(
            &path,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        )
        .unwrap();
        env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        assert_eq!(
            parse_automation_pi_model("pi:bailian/qwen3.8-max"),
            Some(("bailian".into(), "qwen3.8-max".into()))
        );
        assert_eq!(
            parse_automation_pi_model("pi/bailian/qwen3.8-max"),
            Some(("bailian".into(), "qwen3.8-max".into()))
        );
        assert_eq!(
            parse_automation_pi_model("bailian/qwen3.8-max"),
            Some(("bailian".into(), "qwen3.8-max".into()))
        );
        // With this fixture, splash local ids are absent → not treated as Pi.
        assert!(parse_automation_pi_model("local/qwen4-35b-a3b").is_none());
        // When splash models are listed, legacy local ids map through Pi.
        fs::write(
            &path,
            "provider  model\nsplash  local/qwen4-35b-a3b  1M  32K  yes  yes\n",
        )
        .unwrap();
        assert_eq!(
            parse_automation_pi_model("local/qwen4-35b-a3b"),
            Some(("splash".into(), "local/qwen4-35b-a3b".into()))
        );
        env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn once_scheduler_fires_at_then_disables() {
        use super::super::model::{
            AutomationAgent, AutomationTrigger, MissedRunPolicy, ScheduleKind, TriggerType,
        };

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-once-sched-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let fixture = tmp.join("plan.json");
        fs::write(
            &fixture,
            r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"ok"}"#,
        )
        .unwrap();
        let prev_fix = env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &fixture);
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let at = 1_900_000_000_000u64;
        create_automation(CreateAutomationInput {
            id: Some("once-fire".into()),
            name: "once fire".into(),
            prompt: "status".into(),
            enabled: Some(true),
            trigger: Some(AutomationTrigger {
                trigger_type: TriggerType::Schedule,
                kind: Some(ScheduleKind::Once),
                at: Some(at),
                next_run_at: Some(at),
                timezone: "UTC".into(),
                ..AutomationTrigger::default()
            }),
            agent: Some(AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: vec![
                    "model-status".into(),
                    "context".into(),
                    "notify".into(),
                ],
                effort: None,
            }),
            missed_run_policy: Some(MissedRunPolicy::RunOnceWithinGrace),
            missed_run_grace_minutes: Some(720),
            ..Default::default()
        })
        .unwrap();

        let daemon = Daemon::new(ToolsPaths::resolve());

        // Before due: no runs.
        let early = scheduler_tick_at(&daemon, at - 1_000);
        assert!(early.is_empty());
        let still = load_automation("once-fire").unwrap();
        assert!(still.enabled);
        assert_eq!(still.trigger.next_run_at, Some(at));

        // Exactly at: fire once and disable.
        let fired = scheduler_tick_at(&daemon, at);
        assert_eq!(fired.len(), 1, "{fired:?}");
        assert_ne!(
            fired[0].status,
            RunStatus::NeedsConfirmation,
            "allow-list must authorize: {:?}",
            fired[0]
        );
        let after = load_automation("once-fire").unwrap();
        assert!(!after.enabled, "once must disable after fire");
        assert!(after.trigger.next_run_at.is_none());

        // Second tick must not re-fire.
        let again = scheduler_tick_at(&daemon, at + 1_000);
        assert!(again.is_empty());

        *super::NOTIFY_HOOK.lock() = None;
        match prev_fix {
            Some(v) => env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missed_once_within_grace_catch_up_outside_skips() {
        use super::super::model::{
            AutomationAgent, AutomationTrigger, MissedRunPolicy, ScheduleKind, TriggerType,
        };

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-once-miss-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let fixture = tmp.join("plan.json");
        fs::write(
            &fixture,
            r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"catchup"}"#,
        )
        .unwrap();
        let prev_fix = env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &fixture);
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let at = 1_900_000_100_000u64;
        let grace_min = 60u64;
        create_automation(CreateAutomationInput {
            id: Some("once-grace".into()),
            name: "once grace".into(),
            prompt: "status".into(),
            enabled: Some(true),
            trigger: Some(AutomationTrigger {
                trigger_type: TriggerType::Schedule,
                kind: Some(ScheduleKind::Once),
                at: Some(at),
                next_run_at: None, // refresh would clear this; due_at still uses `at`
                timezone: "UTC".into(),
                ..AutomationTrigger::default()
            }),
            agent: Some(AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: vec![
                    "model-status".into(),
                    "context".into(),
                    "notify".into(),
                ],
                effort: None,
            }),
            missed_run_policy: Some(MissedRunPolicy::RunOnceWithinGrace),
            missed_run_grace_minutes: Some(grace_min),
            ..Default::default()
        })
        .unwrap();

        let daemon = Daemon::new(ToolsPaths::resolve());

        // Within grace → catch up once.
        let within = at + 10 * 60_000;
        let runs = scheduler_tick_at(&daemon, within);
        assert_eq!(runs.len(), 1, "{runs:?}");
        let done = load_automation("once-grace").unwrap();
        assert!(!done.enabled);

        // Outside grace → skip + disable, no run.
        create_automation(CreateAutomationInput {
            id: Some("once-stale".into()),
            name: "once stale".into(),
            prompt: "status".into(),
            enabled: Some(true),
            overwrite: true,
            trigger: Some(AutomationTrigger {
                trigger_type: TriggerType::Schedule,
                kind: Some(ScheduleKind::Once),
                at: Some(at),
                timezone: "UTC".into(),
                ..AutomationTrigger::default()
            }),
            agent: Some(AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: vec![
                    "model-status".into(),
                    "context".into(),
                    "notify".into(),
                ],
                effort: None,
            }),
            missed_run_policy: Some(MissedRunPolicy::RunOnceWithinGrace),
            missed_run_grace_minutes: Some(grace_min),
            ..Default::default()
        })
        .unwrap();
        let outside = at + (grace_min + 30) * 60_000;
        let skipped = scheduler_tick_at(&daemon, outside);
        assert!(skipped.is_empty(), "{skipped:?}");
        let stale = load_automation("once-stale").unwrap();
        assert!(!stale.enabled, "outside grace must mark/disable once");

        *super::NOTIFY_HOOK.lock() = None;
        match prev_fix {
            Some(v) => env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn confirmation_token_roundtrip_and_reuse_rejected() {
        use crate::core::agent::apply_agent_permissions;
        use crate::core::prefs::Prefs;

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-token-invoke-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        crate::core::store::sqlite::reset_for_tests();
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let daemon = Daemon::new(ToolsPaths::resolve());
        let mut prefs = Prefs::load();
        apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
        prefs.save().unwrap();

        let args = json!({"title": "t", "body": "b"});
        let needs = invoke_capability(&daemon, "notify", args.clone(), None, true, false);
        assert_eq!(needs.needs_confirmation, Some(true), "{needs:?}");
        let token = needs
            .confirmation_token
            .clone()
            .expect("needs_confirmation must return confirmationToken");
        assert!(needs.token_id.is_some());

        let bare_yes = invoke_capability(&daemon, "notify", args.clone(), None, true, true);
        assert_eq!(bare_yes.outcome.as_deref(), Some("denied"), "{bare_yes:?}");
        assert!(
            bare_yes
                .error
                .as_deref()
                .unwrap_or("")
                .contains("confirmation token"),
            "{bare_yes:?}"
        );

        let ok = invoke_capability_full(
            &daemon,
            "notify",
            args.clone(),
            None,
            true,
            true,
            None,
            InvokeExtras {
                confirmation_token: Some(token.as_str()),
                automation_id: None,
                run_id: None,
                automation_gate: false,
            },
        );
        assert_ne!(ok.needs_confirmation, Some(true), "{ok:?}");
        assert_eq!(ok.permission_decision.as_deref(), Some("allow"));
        assert_eq!(ok.outcome.as_deref(), Some("ok"), "{ok:?}");

        let reuse = invoke_capability_full(
            &daemon,
            "notify",
            args,
            None,
            true,
            true,
            None,
            InvokeExtras {
                confirmation_token: Some(token.as_str()),
                automation_id: None,
                run_id: None,
                automation_gate: false,
            },
        );
        assert_eq!(reuse.outcome.as_deref(), Some("denied"), "{reuse:?}");
        assert!(
            reuse
                .error
                .as_deref()
                .unwrap_or("")
                .contains("already used"),
            "{reuse:?}"
        );

        *super::NOTIFY_HOOK.lock() = None;
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        crate::core::store::sqlite::reset_for_tests();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ai_bridge_denies_shell_user_path_unchanged() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-bridge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        crate::core::store::sqlite::reset_for_tests();
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));

        let tool_dir = tmp.join("tools").join("hello-bridge");
        fs::create_dir_all(&tool_dir).unwrap();
        fs::write(
            tool_dir.join("tool.yaml"),
            "id: hello-bridge\nname: Hello\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n",
        )
        .unwrap();
        fs::write(tool_dir.join("run.sh"), "#!/bin/bash\necho hi\n").unwrap();

        let daemon = Daemon::new(ToolsPaths::resolve());
        let denied = invoke_capability(
            &daemon,
            "notify",
            json!({"title": "sh -c id", "body": "x"}),
            None,
            true,
            false,
        );
        assert_eq!(denied.outcome.as_deref(), Some("denied"), "{denied:?}");
        assert!(
            denied.error.as_deref().unwrap_or("").contains("shell"),
            "{denied:?}"
        );

        let script_denied = invoke_capability(
            &daemon,
            "tool:hello-bridge:run",
            json!({}),
            None,
            true,
            false,
        );
        assert_eq!(
            script_denied.outcome.as_deref(),
            Some("denied"),
            "{script_denied:?}"
        );

        let user = invoke_capability(
            &daemon,
            "notify",
            json!({"title": "sh -c id", "body": "x"}),
            None,
            false,
            false,
        );
        assert_eq!(user.outcome.as_deref(), Some("ok"), "{user:?}");
        assert!(user.permission_decision.is_none());

        *super::NOTIFY_HOOK.lock() = None;
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        crate::core::store::sqlite::reset_for_tests();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn panel_results_do_not_send_notification() {
        use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

        static NOTIFY_CALLS: AtomicUsize = AtomicUsize::new(0);
        fn counting_notify(_title: &str, _body: &str) -> Result<(), String> {
            NOTIFY_CALLS.fetch_add(1, AtomicOrdering::SeqCst);
            Ok(())
        }
        struct NotifyHookGuard;
        impl Drop for NotifyHookGuard {
            fn drop(&mut self) {
                *super::NOTIFY_HOOK.lock() = None;
            }
        }

        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        NOTIFY_CALLS.store(0, AtomicOrdering::SeqCst);
        *super::NOTIFY_HOOK.lock() = Some(counting_notify);
        let _hook = NotifyHookGuard;

        let mut automation = Automation::new("panel-auto", "面板任务", "do stuff");
        automation.results_to = ResultsTo::Panel;
        deliver_results(&automation, "done").unwrap();
        assert_eq!(
            NOTIFY_CALLS.load(AtomicOrdering::SeqCst),
            0,
            "ResultsTo::Panel must not send a system notification"
        );

        automation.results_to = ResultsTo::History;
        deliver_results(&automation, "done").unwrap();
        automation.results_to = ResultsTo::None;
        deliver_results(&automation, "done").unwrap();
        assert_eq!(NOTIFY_CALLS.load(AtomicOrdering::SeqCst), 0);

        automation.results_to = ResultsTo::Notification;
        deliver_results(&automation, "done").unwrap();
        assert_eq!(
            NOTIFY_CALLS.load(AtomicOrdering::SeqCst),
            0,
            "ResultsTo::Notification is shown by the app; daemon must not osascript"
        );

        automation.results_to = ResultsTo::Reminder;
        deliver_results(&automation, "done").unwrap();
        assert_eq!(
            NOTIFY_CALLS.load(AtomicOrdering::SeqCst),
            1,
            "ResultsTo::Reminder still uses osascript until the app handles it"
        );
    }

    struct PendingEnv {
        tmp: std::path::PathBuf,
        prev_data: Option<std::ffi::OsString>,
        prev_fix: Option<std::ffi::OsString>,
    }

    impl Drop for PendingEnv {
        fn drop(&mut self) {
            match self.prev_fix.take() {
                Some(v) => env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
                None => env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
            }
            crate::core::store::sqlite::reset_for_tests();
            match self.prev_data.take() {
                Some(v) => env::set_var("QUICKBAR_DATA", v),
                None => env::remove_var("QUICKBAR_DATA"),
            }
            let _ = fs::remove_dir_all(&self.tmp);
            *super::NOTIFY_HOOK.lock() = None;
        }
    }

    fn setup_pending_env(label: &str, plan: &str) -> (PendingEnv, Daemon) {
        let tmp = env::temp_dir().join(format!(
            "qb-pending-{label}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev_data = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        crate::core::store::sqlite::reset_for_tests();
        set_test_plan_queue(vec![]);
        set_test_plan_delay_ms(0);
        set_test_timeout_secs(0);
        let fixture = tmp.join("plan.json");
        fs::write(&fixture, plan).unwrap();
        let prev_fix = env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &fixture);
        *super::NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));
        use crate::core::agent::apply_agent_permissions;
        use crate::core::prefs::Prefs;
        let mut prefs = Prefs::load();
        apply_agent_permissions(&mut prefs, Some("ask"), None).unwrap();
        prefs.save().unwrap();
        let daemon = Daemon::new(ToolsPaths::resolve());
        (
            PendingEnv {
                tmp,
                prev_data,
                prev_fix,
            },
            daemon,
        )
    }

    fn create_pending_automation(id: &str, allowed: Vec<String>) {
        create_automation(CreateAutomationInput {
            id: Some(id.into()),
            name: id.into(),
            prompt: "notify me".into(),
            agent: Some(super::super::model::AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: allowed,
                effort: None,
            }),
            results_to: Some(ResultsTo::None),
            overwrite: true,
            ..Default::default()
        })
        .unwrap();
    }

    fn pending_notify_plan() -> &'static str {
        r#"{"calls":[{"capability":"notify","args":{"title":"t","body":"b"}}],"summary":"n"}"#
    }

    #[test]
    fn needs_confirmation_persists_pending_token() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("persist", pending_notify_plan());
        create_pending_automation("needs-confirm", vec!["notify".into()]);
        let run = run_automation(&daemon, "needs-confirm", true, None).unwrap();
        assert_eq!(run.status, RunStatus::NeedsConfirmation, "{run:?}");
        assert_eq!(run.pending_confirmations.len(), 1, "{run:?}");
        let pending = &run.pending_confirmations[0];
        assert_eq!(pending.capability_id, "notify");
        assert!(!pending.token_id.is_empty());
        assert!(!pending.confirmation_token.is_empty());
        assert!(pending.expires_at > pending.issued_at);
        assert!(run
            .capability_calls
            .iter()
            .any(|c| c.outcome == "needs_confirmation"));
        assert!(!run.capability_calls.iter().any(|c| c.outcome == "denied"));
        assert!(run.remaining_calls.is_empty(), "{run:?}");
        let loaded = crate::core::automation::store::load_run_by_id(&run.run_id).unwrap();
        assert_eq!(loaded.pending_confirmations.len(), 1);
        assert_eq!(loaded.pending_confirmations[0].token_id, pending.token_id);
    }

    #[test]
    fn confirm_run_executes_and_finishes() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("confirm-ok", pending_notify_plan());
        create_pending_automation("confirm-ok", vec!["notify".into()]);
        let run = run_automation(&daemon, "confirm-ok", true, None).unwrap();
        assert_eq!(run.status, RunStatus::NeedsConfirmation, "{run:?}");
        let pending = run.pending_confirmations[0].clone();
        let done = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap();
        assert!(done.pending_confirmations.is_empty(), "{done:?}");
        assert!(done.remaining_calls.is_empty(), "{done:?}");
        assert_eq!(done.status, RunStatus::Succeeded, "{done:?}");
        assert!(done
            .capability_calls
            .iter()
            .any(|c| c.capability_id == "notify" && c.outcome == "ok"));
    }

    #[test]
    fn confirm_run_rejects_reused_token() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("reuse", pending_notify_plan());
        create_pending_automation("reuse-token", vec!["notify".into()]);
        let run = run_automation(&daemon, "reuse-token", true, None).unwrap();
        let pending = run.pending_confirmations[0].clone();
        confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap();
        let err = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap_err();
        assert!(
            err.contains("already used") || err.contains("已用"),
            "{err}"
        );
        let loaded = crate::core::automation::store::load_run_by_id(&run.run_id).unwrap();
        assert!(loaded.pending_confirmations.is_empty());
        assert_eq!(loaded.status, RunStatus::Succeeded);
    }

    #[test]
    fn confirm_run_reuse_before_finish_keeps_pending() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env(
            "reuse-pending",
            r#"{"calls":[{"capability":"notify","args":{"title":"a","body":"1"}},{"capability":"notify","args":{"title":"b","body":"2"}}],"summary":"n"}"#,
        );
        create_pending_automation("reuse-pending", vec!["notify".into()]);
        let run = run_automation(&daemon, "reuse-pending", true, None).unwrap();
        assert_eq!(run.pending_confirmations.len(), 2, "{run:?}");
        let first = run.pending_confirmations[0].clone();
        confirm_run(
            &daemon,
            &run.run_id,
            &first.capability_id,
            &first.confirmation_token,
        )
        .unwrap();
        let err = confirm_run(
            &daemon,
            &run.run_id,
            &first.capability_id,
            &first.confirmation_token,
        )
        .unwrap_err();
        assert!(
            err.contains("already used") || err.contains("does not match"),
            "{err}"
        );
        let loaded = crate::core::automation::store::load_run_by_id(&run.run_id).unwrap();
        assert_eq!(loaded.status, RunStatus::NeedsConfirmation, "{loaded:?}");
        assert_eq!(loaded.pending_confirmations.len(), 1, "{loaded:?}");
    }

    #[test]
    fn confirm_run_rejects_expired_token() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("expired", pending_notify_plan());
        create_pending_automation("expired-token", vec!["notify".into()]);
        let run = run_automation(&daemon, "expired-token", true, None).unwrap();
        let pending = run.pending_confirmations[0].clone();
        crate::core::store::history::force_expire_token(&pending.confirmation_token).unwrap();
        let err = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap_err();
        assert!(err.contains("expired"), "{err}");
        let loaded = crate::core::automation::store::load_run_by_id(&run.run_id).unwrap();
        assert_eq!(loaded.status, RunStatus::NeedsConfirmation);
        assert_eq!(loaded.pending_confirmations.len(), 1);
        assert_eq!(
            loaded.pending_confirmations[0].confirmation_token,
            pending.confirmation_token
        );
    }

    #[test]
    fn two_pending_confirmations_finish_after_both() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env(
            "two",
            r#"{"calls":[{"capability":"notify","args":{"title":"a","body":"1"}},{"capability":"notify","args":{"title":"b","body":"2"}}],"summary":"n"}"#,
        );
        create_pending_automation("two-pending", vec!["notify".into()]);
        let run = run_automation(&daemon, "two-pending", true, None).unwrap();
        assert_eq!(run.status, RunStatus::NeedsConfirmation, "{run:?}");
        assert_eq!(run.pending_confirmations.len(), 2, "{run:?}");
        let first = run.pending_confirmations[0].clone();
        let mid = confirm_run(
            &daemon,
            &run.run_id,
            &first.capability_id,
            &first.confirmation_token,
        )
        .unwrap();
        assert_eq!(mid.status, RunStatus::NeedsConfirmation, "{mid:?}");
        assert_eq!(mid.pending_confirmations.len(), 1, "{mid:?}");
        let second = mid.pending_confirmations[0].clone();
        let done = confirm_run(
            &daemon,
            &run.run_id,
            &second.capability_id,
            &second.confirmation_token,
        )
        .unwrap();
        assert!(done.pending_confirmations.is_empty(), "{done:?}");
        assert!(done.remaining_calls.is_empty(), "{done:?}");
        assert_eq!(done.status, RunStatus::Succeeded, "{done:?}");
    }

    #[test]
    fn once_automation_disables_only_after_confirm() {
        use super::super::model::{AutomationAgent, AutomationTrigger, ScheduleKind, TriggerType};
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("once", pending_notify_plan());
        let at = now_ms() + 60_000;
        create_automation(CreateAutomationInput {
            id: Some("once-confirm".into()),
            name: "once confirm".into(),
            prompt: "notify".into(),
            enabled: Some(true),
            trigger: Some(AutomationTrigger {
                trigger_type: TriggerType::Schedule,
                kind: Some(ScheduleKind::Once),
                at: Some(at),
                next_run_at: Some(at),
                timezone: "UTC".into(),
                ..AutomationTrigger::default()
            }),
            agent: Some(AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: vec!["notify".into()],
                effort: None,
            }),
            results_to: Some(ResultsTo::None),
            overwrite: true,
            ..Default::default()
        })
        .unwrap();
        let run = run_automation(&daemon, "once-confirm", false, None).unwrap();
        assert_eq!(run.status, RunStatus::NeedsConfirmation, "{run:?}");
        let paused = load_automation("once-confirm").unwrap();
        assert!(paused.enabled, "once must stay enabled while waiting");
        assert_eq!(paused.trigger.next_run_at, Some(at));
        let pending = run.pending_confirmations[0].clone();
        let done = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap();
        assert!(done.pending_confirmations.is_empty(), "{done:?}");
        assert_eq!(done.status, RunStatus::Succeeded, "{done:?}");
        let after = load_automation("once-confirm").unwrap();
        assert!(!after.enabled, "once must disable after confirmation");
        assert!(after.trigger.next_run_at.is_none());
    }

    fn patch_run_payload(run_id: &str, f: impl FnOnce(&mut AutomationRun)) {
        let payload = crate::core::store::get_run_payload(run_id)
            .unwrap()
            .expect("run payload");
        let mut run: AutomationRun = serde_json::from_str(&payload).unwrap();
        f(&mut run);
        crate::core::automation::store::save_run(&run).unwrap();
    }

    #[test]
    fn expire_keeps_valid_pending_and_needs_confirmation() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env(
            "expire-partial",
            r#"{"calls":[{"capability":"notify","args":{"title":"a","body":"1"}},{"capability":"notify","args":{"title":"b","body":"2"}}],"summary":"n"}"#,
        );
        create_pending_automation("expire-partial", vec!["notify".into()]);
        let run = run_automation(&daemon, "expire-partial", true, None).unwrap();
        assert_eq!(run.pending_confirmations.len(), 2, "{run:?}");
        let valid_token = run.pending_confirmations[1].confirmation_token.clone();
        let now = now_ms();
        patch_run_payload(&run.run_id, |run| {
            run.pending_confirmations[0].expires_at = now.saturating_sub(1);
            run.pending_confirmations[1].expires_at = now + 60_000;
        });
        let listed = crate::core::automation::list_runs(Some("expire-partial"), 10).unwrap();
        let listed_run = listed.iter().find(|r| r.run_id == run.run_id).unwrap();
        assert_eq!(
            listed_run.status,
            RunStatus::NeedsConfirmation,
            "{listed_run:?}"
        );
        assert_eq!(listed_run.pending_confirmations.len(), 1, "{listed_run:?}");
        assert_eq!(
            listed_run.pending_confirmations[0].confirmation_token,
            valid_token
        );
        let audits = crate::core::audit::tail_records(20).unwrap();
        assert!(
            audits.iter().any(|a| {
                a.decision.as_deref() == Some("expired")
                    && a.run_id.as_deref() == Some(run.run_id.as_str())
                    && a.tool_id == "notify"
            }),
            "{audits:?}"
        );
    }

    #[test]
    fn expire_all_pending_fails_run_and_rejects_confirm() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("expire-all", pending_notify_plan());
        create_pending_automation("expire-all", vec!["notify".into()]);
        let run = run_automation(&daemon, "expire-all", true, None).unwrap();
        let pending = run.pending_confirmations[0].clone();
        patch_run_payload(&run.run_id, |run| {
            run.pending_confirmations[0].expires_at = now_ms().saturating_sub(1);
        });
        let listed = crate::core::automation::list_runs(Some("expire-all"), 10).unwrap();
        let listed_run = listed.iter().find(|r| r.run_id == run.run_id).unwrap();
        assert_eq!(listed_run.status, RunStatus::Failed, "{listed_run:?}");
        assert!(
            listed_run.pending_confirmations.is_empty(),
            "{listed_run:?}"
        );
        assert!(
            listed_run
                .error
                .as_deref()
                .unwrap_or("")
                .contains("expired"),
            "{listed_run:?}"
        );
        let err = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap_err();
        assert!(err.contains("expired") || err.contains("过期"), "{err}");
    }

    fn retry_test_automation(id: &str, allowed: Vec<String>) {
        create_automation(CreateAutomationInput {
            id: Some(id.into()),
            name: id.into(),
            prompt: "status".into(),
            agent: Some(super::super::model::AutomationAgent {
                provider: "pi".into(),
                model: None,
                allowed_capabilities: allowed,
                effort: None,
            }),
            ..Default::default()
        })
        .unwrap();
    }

    struct RetryEnvGuard {
        prev: Option<std::ffi::OsString>,
        tmp: std::path::PathBuf,
    }

    impl Drop for RetryEnvGuard {
        fn drop(&mut self) {
            set_test_plan_queue(vec![]);
            set_test_plan_delay_ms(0);
            set_test_timeout_secs(0);
            *super::NOTIFY_HOOK.lock() = None;
            match self.prev.take() {
                Some(v) => env::set_var("QUICKBAR_DATA", v),
                None => env::remove_var("QUICKBAR_DATA"),
            }
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    fn with_retry_env<T>(label: &str, f: impl FnOnce(&Daemon) -> T) -> T {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-retry-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        crate::core::store::sqlite::reset_for_tests();
        set_test_plan_queue(vec![]);
        set_test_plan_delay_ms(0);
        set_test_timeout_secs(0);
        let _cleanup = RetryEnvGuard {
            prev,
            tmp: tmp.clone(),
        };
        let daemon = Daemon::new(ToolsPaths::resolve());
        f(&daemon)
    }

    static NOTIFY_CALLS_RETRY: std::sync::atomic::AtomicU32 =
        std::sync::atomic::AtomicU32::new(0);

    fn notify_network_fail_once(_title: &str, _body: &str) -> Result<(), String> {
        let n = NOTIFY_CALLS_RETRY.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            Err("connection refused (network)".into())
        } else {
            Ok(())
        }
    }

    fn notify_network_always(_title: &str, _body: &str) -> Result<(), String> {
        Err("connection refused (network)".into())
    }

    fn notify_plan() -> String {
        r#"{"calls":[{"capability":"notify","args":{"title":"t","body":"b"}}],"summary":"n"}"#
            .into()
    }

    fn allow_unattended_writes() {
        let mut prefs = crate::core::prefs::Prefs::load();
        crate::core::agent::apply_agent_permissions(&mut prefs, Some("full-access"), None).unwrap();
        prefs.save().unwrap();
    }

    #[test]
    fn fallback_succeeds_without_retry_when_first_agent_fails() {
        with_retry_env("fallback", |daemon| {
            retry_test_automation(
                "retry-fallback",
                vec!["model-status".into(), "context".into(), "notify".into()],
            );
            *NOTIFY_HOOK.lock() = Some(|_, _| Ok(()));
            set_test_plan_queue(vec![
                Err("pi exit 1: timeout".into()),
                Ok(r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"should-not-run"}"#.into()),
            ]);
            let run = run_automation(daemon, "retry-fallback", true, None).unwrap();
            assert_eq!(run.retry_count, 0, "{run:?}");
            assert!(!run.retried, "{run:?}");
            assert!(!run.capability_calls.is_empty(), "{run:?}");
            assert!(
                run.output_summary
                    .as_deref()
                    .unwrap_or("")
                    .contains("agent 降级"),
                "{run:?}"
            );
            assert_eq!(
                TEST_PLAN_QUEUE.lock().len(),
                1,
                "fallback must not consume a retry plan"
            );
        });
    }

    #[test]
    fn retryable_failure_keeps_run_id_and_succeeds_on_second_attempt() {
        with_retry_env("ok", |daemon| {
            retry_test_automation("retry-ok", vec!["notify".into()]);
            allow_unattended_writes();
            NOTIFY_CALLS_RETRY.store(0, std::sync::atomic::Ordering::SeqCst);
            *NOTIFY_HOOK.lock() = Some(notify_network_fail_once);
            set_test_plan_queue(vec![Ok(notify_plan()), Ok(notify_plan())]);
            let run = run_automation(daemon, "retry-ok", true, None).unwrap();
            assert_eq!(run.status, RunStatus::Succeeded, "{run:?}");
            assert_eq!(run.retry_count, 1);
            assert!(run.retried);
            assert!(run.last_retry_at.is_some());
            let stored = crate::core::automation::load_run_by_id(&run.run_id).unwrap();
            assert_eq!(stored.run_id, run.run_id);
            assert_eq!(stored.retry_count, 1);
            let audits = crate::core::audit::tail_records(20).unwrap();
            assert!(
                audits.iter().any(|a| {
                    a.action_id == "automation.retry"
                        && a.run_id.as_deref() == Some(run.run_id.as_str())
                        && a.args_summary.iter().any(|s| s.contains("retryCount=1"))
                }),
                "{audits:?}"
            );
        });
    }

    #[test]
    fn retryable_failure_twice_marks_failed_with_prefix() {
        with_retry_env("fail", |daemon| {
            retry_test_automation("retry-fail", vec!["notify".into()]);
            allow_unattended_writes();
            *NOTIFY_HOOK.lock() = Some(notify_network_always);
            set_test_plan_queue(vec![Ok(notify_plan()), Ok(notify_plan())]);
            let run = run_automation(daemon, "retry-fail", true, None).unwrap();
            assert_eq!(run.status, RunStatus::Failed, "{run:?}");
            assert_eq!(run.retry_count, 1);
            assert!(run.retried);
            let err = run.error.as_deref().unwrap_or("");
            assert!(err.starts_with(RETRY_FAILED_PREFIX), "{err}");
        });
    }

    #[test]
    fn denied_failure_does_not_retry() {
        with_retry_env("deny", |daemon| {
            retry_test_automation("retry-deny", vec!["model-status".into()]);
            set_test_plan_queue(vec![
                Ok(r#"{"calls":[{"capability":"definitely-missing-cap","args":{}}],"summary":"n"}"#.into()),
                Ok(r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"should-not-run"}"#.into()),
            ]);
            let run = run_automation(daemon, "retry-deny", true, None).unwrap();
            assert_eq!(run.status, RunStatus::Failed, "{run:?}");
            assert_eq!(run.retry_count, 0);
            assert!(!run.retried);
            assert!(
                run.capability_calls.iter().any(|c| c.outcome == "denied"),
                "{run:?}"
            );
            assert_eq!(
                TEST_PLAN_QUEUE.lock().len(),
                1,
                "denied must not consume retry plan"
            );
        });
    }

    #[test]
    fn prefs_disable_skips_retry_and_keeps_fallback() {
        with_retry_env("off", |daemon| {
            let mut prefs = crate::core::prefs::Prefs::load();
            prefs.automation_retry_enabled = Some(false);
            prefs.save().unwrap();
            retry_test_automation(
                "retry-off",
                vec!["model-status".into(), "context".into(), "notify".into()],
            );
            set_test_plan_queue(vec![
                Err("pi exit 1: timeout".into()),
                Ok(r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"should-not-run"}"#.into()),
            ]);
            let run = run_automation(daemon, "retry-off", true, None).unwrap();
            assert_eq!(run.retry_count, 0, "{run:?}");
            assert!(!run.retried);
            assert_eq!(TEST_PLAN_QUEUE.lock().len(), 1, "prefs off must not retry");
            assert!(
                run.output_summary
                    .as_deref()
                    .unwrap_or("")
                    .contains("agent 降级"),
                "{run:?}"
            );
        });
    }

    fn persist_terminal_run(automation_id: &str, run_id: &str, status: RunStatus) -> AutomationRun {
        let mut run = AutomationRun {
            run_id: run_id.into(),
            automation_id: automation_id.into(),
            status,
            prompt: "p".into(),
            model: None,
            triggered_at: now_ms(),
            started_at: Some(now_ms()),
            ended_at: if status == RunStatus::Running {
                None
            } else {
                Some(now_ms())
            },
            capability_calls: vec![],
            output_summary: None,
            error: None,
            manual: true,
            previous_run_summary: None,
            pending_confirmations: vec![],
            remaining_calls: vec![],
            retry_count: 0,
            retried: false,
            last_retry_at: None,
        };
        if status == RunStatus::Failed {
            run.error = Some("boom".into());
        }
        crate::core::automation::store::save_run(&run).unwrap();
        run
    }

    fn wait_until_running(automation_id: &str) -> AutomationRun {
        for _ in 0..80 {
            if let Some(run) = crate::core::automation::latest_run(automation_id) {
                if run.status == RunStatus::Running {
                    return run;
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("run for {automation_id} never entered running");
    }

    #[test]
    fn cancel_running_and_needs_confirmation_succeed_terminal_states_error() {
        with_retry_env("cancel-states", |daemon| {
            retry_test_automation("cancel-ok", vec!["model-status".into()]);
            set_test_plan_queue(vec![Ok(
                r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"ok"}"#.into(),
            )]);
            let done = run_automation(daemon, "cancel-ok", true, None).unwrap();
            assert_eq!(done.status, RunStatus::Succeeded, "{done:?}");
            let err = cancel_run(&done.run_id).unwrap_err();
            assert!(err.contains("无法取消"), "{err}");

            retry_test_automation("cancel-fail", vec!["model-status".into()]);
            persist_terminal_run("cancel-fail", "run-failed-1", RunStatus::Failed);
            let err = cancel_run("run-failed-1").unwrap_err();
            assert!(err.contains("无法取消"), "{err}");

            persist_terminal_run("cancel-fail", "run-cancelled-1", RunStatus::Cancelled);
            let err = cancel_run("run-cancelled-1").unwrap_err();
            assert!(err.contains("无法取消") || err.contains("已取消"), "{err}");

            retry_test_automation("cancel-live", vec!["model-status".into()]);
            set_test_plan_delay_ms(1500);
            set_test_plan_queue(vec![Ok(
                r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"slow"}"#.into(),
            )]);
            let daemon = std::sync::Arc::new(Daemon::new(ToolsPaths::resolve()));
            let daemon_t = daemon.clone();
            let handle = std::thread::spawn(move || {
                run_automation(&daemon_t, "cancel-live", true, None)
            });
            let running = wait_until_running("cancel-live");
            let cancelled = cancel_run(&running.run_id).unwrap();
            assert_eq!(cancelled["ok"], true);
            let finished = handle.join().unwrap().unwrap();
            assert_eq!(finished.status, RunStatus::Cancelled, "{finished:?}");
            assert_eq!(finished.error.as_deref(), Some(CANCELLED_ERROR));
            let stored = crate::core::automation::load_run_by_id(&running.run_id).unwrap();
            assert_eq!(stored.status, RunStatus::Cancelled);
            let audits = crate::core::audit::tail_records(20).unwrap();
            assert!(
                audits.iter().any(|a| a.action_id == "automation.cancel"
                    && a.run_id.as_deref() == Some(running.run_id.as_str())),
                "{audits:?}"
            );
            set_test_plan_delay_ms(0);
        });
    }

    #[test]
    fn cancel_needs_confirmation_clears_pending_and_revokes_token() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_env, daemon) = setup_pending_env("cancel-pending", pending_notify_plan());
        create_pending_automation("cancel-pending", vec!["notify".into()]);
        let run = run_automation(&daemon, "cancel-pending", true, None).unwrap();
        assert_eq!(run.status, RunStatus::NeedsConfirmation, "{run:?}");
        let pending = run.pending_confirmations[0].clone();
        let cancelled = cancel_run(&run.run_id).unwrap();
        assert_eq!(cancelled["ok"], true);
        let stored = crate::core::automation::load_run_by_id(&run.run_id).unwrap();
        assert_eq!(stored.status, RunStatus::Cancelled, "{stored:?}");
        assert!(stored.pending_confirmations.is_empty(), "{stored:?}");
        assert_eq!(stored.error.as_deref(), Some(CANCELLED_ERROR));
        let ctx = crate::core::confirm_token::bind_context(
            Some(run.automation_id.as_str()),
            Some(run.run_id.as_str()),
        );
        let consume = crate::core::confirm_token::consume(
            &pending.confirmation_token,
            &pending.capability_id,
            &pending.args_json,
            &ctx,
        );
        assert!(consume.is_err(), "{consume:?}");
        let confirm_err = confirm_run(
            &daemon,
            &run.run_id,
            &pending.capability_id,
            &pending.confirmation_token,
        )
        .unwrap_err();
        assert!(!confirm_err.is_empty(), "{confirm_err}");
        let audits = crate::core::audit::tail_records(20).unwrap();
        assert!(
            audits
                .iter()
                .any(|a| a.action_id == "automation.cancel"
                    && a.run_id.as_deref() == Some(run.run_id.as_str())),
            "{audits:?}"
        );
    }

    #[test]
    fn hard_timeout_fails_without_retry_and_audits() {
        with_retry_env("timeout", |daemon| {
            retry_test_automation("timeout-run", vec!["model-status".into()]);
            set_test_timeout_secs(1);
            set_test_plan_delay_ms(2500);
            set_test_plan_queue(vec![
                Ok(r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"late"}"#.into()),
                Ok(r#"{"calls":[{"capability":"model-status","args":{}}],"summary":"retry"}"#.into()),
            ]);
            let run = run_automation(daemon, "timeout-run", true, None).unwrap();
            assert_eq!(run.status, RunStatus::Failed, "{run:?}");
            let err = run.error.as_deref().unwrap_or("");
            assert!(err.starts_with(TIMEOUT_ERROR_PREFIX), "{err}");
            assert!(err.contains("不重试"), "{err}");
            assert_eq!(run.retry_count, 0, "{run:?}");
            assert!(!run.retried, "{run:?}");
            assert!(
                !TEST_PLAN_QUEUE.lock().is_empty(),
                "timeout must not start a retry attempt"
            );
            let audits = crate::core::audit::tail_records(20).unwrap();
            assert!(
                audits.iter().any(|a| a.action_id == "automation.timeout"
                    && a.run_id.as_deref() == Some(run.run_id.as_str())),
                "{audits:?}"
            );
            set_test_timeout_secs(0);
            set_test_plan_delay_ms(0);
        });
    }

    #[test]
    fn daemon_restart_marks_leftover_running_failed() {
        with_retry_env("restart", |_daemon| {
            retry_test_automation("restart-run", vec!["model-status".into()]);
            persist_terminal_run("restart-run", "run-leftover", RunStatus::Running);
            let _restarted = Daemon::new(ToolsPaths::resolve());
            let stored = crate::core::automation::load_run_by_id("run-leftover").unwrap();
            assert_eq!(stored.status, RunStatus::Failed, "{stored:?}");
            assert_eq!(
                stored.error.as_deref(),
                Some(crate::core::automation::INTERRUPTED_BY_RESTART_ERROR)
            );
            let audits = crate::core::audit::tail_records(20).unwrap();
            assert!(
                audits.iter().any(|a| a.action_id == "automation.interrupt"
                    && a.run_id.as_deref() == Some("run-leftover")),
                "{audits:?}"
            );
        });
    }
}
