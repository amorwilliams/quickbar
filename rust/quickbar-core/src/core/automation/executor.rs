//! Automation run executor: prompt → agent → capability calls (permission-gated).

use super::model::{
    now_ms, Automation, AutomationRun, CapabilityCallRecord, ResultsTo, RunStatus,
};
use super::schedule::{refresh_trigger, should_catch_up};
use super::store::{
    latest_run, list_automations, load_automation, mark_run_status, new_run_id, save_automation,
    save_run,
};
use crate::core::capabilities::{
    build_ai_guide, is_capability_allowed, list_capabilities, show_capability, Capability,
};
use crate::core::daemon::Daemon;
use crate::core::platform::enriched_path;
use crate::core::registry::Tool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

// Process-wide cancel flags for in-flight automation runs.
fn cancel_map() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static MAP: std::sync::OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
        std::sync::OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register_cancel_flag(run_id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map().lock().insert(run_id.to_string(), flag.clone());
    flag
}

pub fn request_cancel_run(run_id: &str) -> bool {
    if let Some(flag) = cancel_map().lock().get(run_id) {
        flag.store(true, Ordering::SeqCst);
        true
    } else {
        false
    }
}

pub fn clear_cancel_flag(run_id: &str) {
    cancel_map().lock().remove(run_id);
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
pub fn invoke_capability(
    daemon: &Daemon,
    capability_id: &str,
    args: Value,
    allowed: Option<&[String]>,
    unattended: bool,
    confirmed: bool,
) -> InvokeResult {
    let started = now_ms();
    let tools = daemon.registry.read().tools.clone();

    if let Some(allowed) = allowed {
        if !is_capability_allowed(capability_id, allowed) {
            return InvokeResult {
                ok: false,
                capability_id: capability_id.into(),
                outcome: Some("denied".into()),
                result: None,
                error: Some(format!(
                    "capability `{capability_id}` not in allowedCapabilities"
                )),
                needs_confirmation: None,
                duration_ms: now_ms().saturating_sub(started),
            };
        }
    }

    let Some(cap) = show_capability(&tools, capability_id) else {
        return InvokeResult {
            ok: false,
            capability_id: capability_id.into(),
            outcome: Some("error".into()),
            result: None,
            error: Some(format!("unknown capability `{capability_id}`")),
            needs_confirmation: None,
            duration_ms: now_ms().saturating_sub(started),
        };
    };

    if cap.requires_confirmation && unattended && !confirmed {
        return InvokeResult {
            ok: false,
            capability_id: capability_id.into(),
            outcome: Some("needs_confirmation".into()),
            result: Some(json!({
                "message": "此能力需要确认，无人值守运行不会静默执行",
                "capability": cap.id,
                "name": cap.name,
            })),
            error: None,
            needs_confirmation: Some(true),
            duration_ms: now_ms().saturating_sub(started),
        };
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
        },
        Err(e) => InvokeResult {
            ok: false,
            capability_id: capability_id.into(),
            outcome: Some("error".into()),
            result: None,
            error: Some(e),
            needs_confirmation: None,
            duration_ms: now_ms().saturating_sub(started),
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

fn send_notification(title: &str, body: &str) -> Result<(), String> {
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        escape_applescript(body),
        escape_applescript(title)
    );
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

    // Concurrency lock: refuse if a run is already marked running.
    if let Some(prev) = latest_run(automation_id) {
        if matches!(prev.status, RunStatus::Running | RunStatus::Queued) {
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
                    };
                    save_run(&run)?;
                    advance_schedule_after_run(&mut automation);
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
    };
    save_run(&run)?;
    let cancel = {
        let flag = cancel.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        cancel_map()
            .lock()
            .insert(run.run_id.clone(), flag.clone());
        flag
    };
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

    let cancel_opt = Some(cancel.clone());
    let plan = match request_agent_plan(
        &automation,
        &allowed_caps,
        previous_summary.as_deref(),
        &cancel_opt,
    ) {
        Ok(p) => p,
        Err(e) => {
            // Fallback deterministic mini-agent: model-status + notify summary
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
                            "title": automation.name,
                            "body": format!("自动化已运行（agent 降级）：{}", e),
                        }),
                    },
                ],
                summary: Some(format!("agent 降级执行：{e}")),
            }
        }
    };

    if cancel.load(Ordering::SeqCst) {
        mark_run_status(&mut run, RunStatus::Cancelled);
        run.error = Some("cancelled".into());
        save_run(&run)?;
        clear_cancel_flag(&run.run_id);
        return Ok(run);
    }

    let mut needs_confirm = false;
    for call in &plan.calls {
        if cancel.load(Ordering::SeqCst) {
            mark_run_status(&mut run, RunStatus::Cancelled);
            save_run(&run)?;
            clear_cancel_flag(&run.run_id);
            return Ok(run);
        }
        let started = now_ms();
        let inv = invoke_capability(
            daemon,
            &call.capability,
            call.args.clone(),
            Some(&allowed),
            true,
            false,
        );
        if inv.needs_confirmation == Some(true) {
            needs_confirm = true;
        }
        run.capability_calls.push(CapabilityCallRecord {
            capability_id: call.capability.clone(),
            started_at: started,
            ended_at: now_ms(),
            duration_ms: inv.duration_ms,
            outcome: inv.outcome.clone().unwrap_or_else(|| "unknown".into()),
            summary: inv
                .result
                .as_ref()
                .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(|s| s.to_string()))
                .or_else(|| inv.error.clone()),
            error: inv.error.clone(),
            result: inv.result.clone(),
        });
    }

    let summary = plan
        .summary
        .unwrap_or_else(|| format!("完成 {} 次能力调用", run.capability_calls.len()));
    run.output_summary = Some(summary.clone());

    if needs_confirm {
        mark_run_status(&mut run, RunStatus::NeedsConfirmation);
        let _ = deliver_results(
            &automation,
            &format!("自动化「{}」需要确认后才能继续危险操作", automation.name),
        );
    } else if run
        .capability_calls
        .iter()
        .any(|c| c.outcome == "error" || c.outcome == "denied")
    {
        mark_run_status(&mut run, RunStatus::Failed);
        run.error = Some("one or more capability calls failed".into());
        let _ = deliver_results(&automation, &format!("自动化失败：{summary}"));
    } else {
        mark_run_status(&mut run, RunStatus::Succeeded);
        let _ = deliver_results(&automation, &summary);
    }

    save_run(&run)?;
    clear_cancel_flag(&run.run_id);
    if !manual {
        advance_schedule_after_run(&mut automation);
    } else {
        // still refresh nextRunAt for display
        refresh_trigger(&mut automation.trigger, None);
        let _ = save_automation(automation);
    }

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

fn advance_schedule_after_run(automation: &mut Automation) {
    let now = now_ms();
    // Move past the due slot then recompute.
    if let Some(due) = automation.trigger.next_run_at {
        if due <= now {
            refresh_trigger(&mut automation.trigger, Some(due));
        }
    }
    refresh_trigger(&mut automation.trigger, Some(now));
    let _ = save_automation(automation.clone());
}

fn deliver_results(automation: &Automation, summary: &str) -> Result<(), String> {
    match automation.results_to {
        ResultsTo::Notification | ResultsTo::Panel => {
            send_notification(&automation.name, summary)
        }
        ResultsTo::History | ResultsTo::None => Ok(()),
        ResultsTo::Reminder => {
            // Host EventKit path — fall back to notification.
            send_notification(&automation.name, &format!("提醒：{summary}"))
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
    cancel: &Option<Arc<AtomicBool>>,
) -> Result<AgentPlan, String> {
    if cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err("cancelled".into());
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

    let model_label = resolve_automation_model(automation)?;
    let (preferred_base, model_id) = if model_label.starts_with("ollama/")
        || model_label.starts_with("ollama:")
        || (!model_label.starts_with("local/") && model_label.contains(':'))
    {
        (
            "http://127.0.0.1:11434/v1",
            model_label
                .strip_prefix("ollama/")
                .or_else(|| model_label.strip_prefix("ollama:"))
                .unwrap_or(model_label.as_str())
                .to_string(),
        )
    } else {
        (
            "http://127.0.0.1:11435/v1",
            model_label
                .strip_prefix("splash/")
                .unwrap_or(model_label.as_str())
                .to_string(),
        )
    };
    if let Ok(plan) = chat_json_plan(preferred_base, &model_id, &system, &user, automation) {
        return Ok(plan);
    }
    // Fallback other local OpenAI-compatible base, then pi.
    let other = if preferred_base.contains("11435") {
        "http://127.0.0.1:11434/v1"
    } else {
        "http://127.0.0.1:11435/v1"
    };
    if let Ok(plan) = chat_json_plan(other, &model_id, &system, &user, automation) {
        return Ok(plan);
    }
    if let Ok(plan) = pi_print_plan(&system, &user, automation) {
        return Ok(plan);
    }
    Err("no local/pi agent available".into())
}

fn resolve_automation_model(automation: &Automation) -> Result<String, String> {
    let prefs = crate::core::prefs::Prefs::load();
    let explicit = automation.agent.model.as_deref().filter(|m| {
        !m.trim().is_empty() && !crate::core::intent::is_placeholder_model(m)
    });
    // Explicit override that is configured but currently unavailable → clear error
    // (do not silently fall through when the user named a concrete model).
    if let Some(m) = explicit {
        if let Some((label, src)) =
            crate::core::intent::resolve_model_label(Some(m), prefs.default_llm_model.as_deref())
        {
            if src == crate::core::intent::ModelSource::Override {
                return Ok(label);
            }
        }
        return Err(format!(
            "automation agent.model `{m}` 不可用：请确认 Splash/Ollama 已启动并已加载该模型，或改用设置中的默认本地模型"
        ));
    }
    crate::core::intent::resolve_model_label(None, prefs.default_llm_model.as_deref())
        .map(|(label, _)| label)
        .ok_or_else(|| {
            "无可用本地模型：自动化执行需要 Splash 或 Ollama 上的聊天模型，请在设置中选择默认本地模型或启动本地服务"
                .to_string()
        })
}

fn chat_json_plan(
    base: &str,
    model_id: &str,
    system: &str,
    user: &str,
    automation: &Automation,
) -> Result<AgentPlan, String> {
    if crate::core::intent::is_placeholder_model(model_id) {
        return Err("placeholder model".into());
    }
    let body = json!({
        "model": model_id,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    });
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let resp = ureq::post(&url)
        .timeout(Duration::from_secs(automation.timeout_secs.min(120).max(15)))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| format!("chat http: {e}"))?;
    let text = resp.into_string().map_err(|e| format!("read body: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("json: {e}"))?;
    let content = v
        .pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .ok_or_else(|| "no content".to_string())?;
    parse_plan_json(content)
}

fn pi_print_plan(system: &str, user: &str, automation: &Automation) -> Result<AgentPlan, String> {
    let probe = crate::core::pi::probe_pi();
    let bin = probe.path.ok_or_else(|| "pi missing".to_string())?;
    let mut cmd = Command::new(&bin);
    cmd.arg("--print")
        .arg("--no-session")
        .arg(format!("{system}\n\n{user}"))
        .env("PATH", enriched_path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(model) = &automation.agent.model {
        if let Some((provider, model_id)) = model.split_once('/') {
            cmd.arg("--provider").arg(provider);
            cmd.arg("--model").arg(model_id);
        }
    }
    let output = cmd
        .output()
        .map_err(|e| format!("pi spawn: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "pi exit {}: {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_plan_json(&stdout)
}

fn parse_plan_json(text: &str) -> Result<AgentPlan, String> {
    let trimmed = text.trim();
    // Extract first JSON object if model wrapped it in markdown.
    let json_str = if let Some(start) = trimmed.find('{') {
        let end = trimmed.rfind('}').ok_or_else(|| "no json end".to_string())?;
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str(json_str).map_err(|e| format!("parse plan: {e}"))
}

/// Tick scheduler: catch up due automations (single-threaded).
pub fn scheduler_tick(daemon: &Daemon) -> Vec<AutomationRun> {
    let now = now_ms();
    let Ok(list) = list_automations() else {
        return vec![];
    };
    let mut out = Vec::new();
    for mut a in list {
        if !a.enabled {
            continue;
        }
        if a.trigger.trigger_type != super::model::TriggerType::Schedule {
            continue;
        }
        refresh_trigger(&mut a.trigger, Some(now));
        let due = match a.trigger.next_run_at {
            Some(t) => t,
            None => {
                let _ = save_automation(a);
                continue;
            }
        };
        if due > now {
            let _ = save_automation(a);
            continue;
        }
        // Due now or overdue — honor missed-run policy.
        if due < now
            && !should_catch_up(
                Some(due),
                now,
                &a.missed_run_policy,
                a.missed_run_grace_minutes,
            )
        {
            // Skip missed slot and advance.
            advance_schedule_after_run(&mut a);
            continue;
        }
        match run_automation(daemon, &a.id, false, None) {
            Ok(run) => out.push(run),
            Err(e) => {
                eprintln!("quickbar: automation {} tick failed: {e}", a.id);
            }
        }
    }
    out
}

/// Background scheduler loop (15s tick).
pub fn spawn_scheduler(daemon: Arc<Daemon>, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("quickbar-automation-sched".into())
        .spawn(move || {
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
    use crate::core::automation::store::{create_automation, CreateAutomationInput};
    use crate::core::paths::{ToolsPaths, TEST_ENV_LOCK};
    use std::env;
    use std::fs;

    #[test]
    fn permission_gate_denies() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-exec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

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

        let needs = invoke_capability(
            &daemon,
            "reminder",
            json!({"title": "x"}),
            Some(&["reminder".into()]),
            true,
            false,
        );
        assert_eq!(needs.needs_confirmation, Some(true));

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

        let run = run_automation(&daemon, "env-check", true, None).unwrap();
        assert!(!run.capability_calls.is_empty());
        assert!(matches!(
            run.status,
            RunStatus::Succeeded | RunStatus::Failed | RunStatus::NeedsConfirmation
        ));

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
}
