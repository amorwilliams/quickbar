//! Automation config + run history persistence (SQLite).
//!
//! Both automations and runs live in `<data>/state.db`. Legacy JSON under
//! `<data>/automations/` and `<data>/automation-runs/` is imported on first
//! start and archived. The function signatures stay the same as the JSON store
//! so IPC / CLI / UI keep their existing contract.

use super::model::{
    now_ms, sanitize_id, Automation, AutomationRun, PendingConfirmation, RunStatus,
};
use super::schedule::refresh_trigger;
use crate::core::paths::resolve_data_dir;
use crate::core::store;
use serde_json::Value;
use std::path::PathBuf;

/// Run error stored when every pending confirmation token has expired.
pub const CONFIRMATION_EXPIRED_ERROR: &str = "confirmation expired";
/// Run error stored when daemon startup finds leftover `running` records.
pub const INTERRUPTED_BY_RESTART_ERROR: &str = "运行被中断（daemon 重启）";

pub fn automations_dir() -> PathBuf {
    resolve_data_dir().join("automations")
}

pub fn runs_root_dir() -> PathBuf {
    resolve_data_dir().join("automation-runs")
}

pub fn automation_path(id: &str) -> PathBuf {
    automations_dir().join(format!("{}.json", sanitize_id(id)))
}

pub fn runs_dir_for(automation_id: &str) -> PathBuf {
    runs_root_dir().join(sanitize_id(automation_id))
}

fn ensure_store() -> Result<(), String> {
    store::init()
}

fn refresh_automation_on_load(a: &mut Automation) {
    if a.enabled {
        refresh_trigger(&mut a.trigger, None);
    } else if matches!(a.trigger.kind, Some(super::model::ScheduleKind::Once)) {
        a.trigger.next_run_at = None;
    } else {
        refresh_trigger(&mut a.trigger, None);
    }
}

fn prepare_automation_for_save(automation: &mut Automation) -> Result<(), String> {
    automation.id = sanitize_id(&automation.id);
    automation.updated_at = now_ms();
    if automation.created_at == 0 {
        automation.created_at = automation.updated_at;
    }
    if automation.enabled {
        refresh_trigger(&mut automation.trigger, None);
    } else if matches!(
        automation.trigger.kind,
        Some(super::model::ScheduleKind::Once)
    ) {
        // Completed/disabled once must not be re-armed by refresh (e.g. when
        // `at` is still in the future under an injected test clock).
        automation.trigger.next_run_at = None;
    } else {
        refresh_trigger(&mut automation.trigger, None);
    }
    Ok(())
}

fn serialize_automation(automation: &Automation) -> Result<String, String> {
    serde_json::to_string(automation).map_err(|e| format!("serialize automation: {e}"))
}

fn serialize_run(run: &AutomationRun) -> Result<String, String> {
    serde_json::to_string(run).map_err(|e| format!("serialize run: {e}"))
}

fn parse_automation(id: &str, payload: &str) -> Result<Automation, String> {
    let mut a: Automation =
        serde_json::from_str(payload).map_err(|e| format!("parse automation `{id}`: {e}"))?;
    refresh_automation_on_load(&mut a);
    Ok(a)
}

pub fn list_automations() -> Result<Vec<Automation>, String> {
    ensure_store()?;
    let mut out = Vec::new();
    for id in store::list_automation_ids()? {
        match store::get_automation_payload(&id)? {
            Some(payload) => match parse_automation(&id, &payload) {
                Ok(a) => out.push(a),
                Err(e) => eprintln!("quickbar: skip automation {id}: {e}"),
            },
            None => {}
        }
    }
    Ok(out)
}

pub fn load_automation(id: &str) -> Result<Automation, String> {
    ensure_store()?;
    let id = sanitize_id(id);
    match store::get_automation_payload(&id)? {
        Some(payload) => parse_automation(&id, &payload),
        None => Err(format!("automation `{id}` not found")),
    }
}

pub fn save_automation(mut automation: Automation) -> Result<Automation, String> {
    ensure_store()?;
    prepare_automation_for_save(&mut automation)?;
    let payload = serialize_automation(&automation)?;
    store::upsert_automation_payload(&automation.id, &payload)?;
    Ok(automation)
}

pub fn delete_automation(id: &str) -> Result<bool, String> {
    ensure_store()?;
    store::delete_automation(&sanitize_id(id))
}

pub fn create_automation(input: CreateAutomationInput) -> Result<Automation, String> {
    ensure_store()?;
    let id = if let Some(id) = input.id.filter(|s| !s.trim().is_empty()) {
        sanitize_id(&id)
    } else {
        sanitize_id(&input.name)
    };
    if store::automation_exists(&id)? && !input.overwrite {
        return Err(format!("automation `{id}` already exists"));
    }
    let mut a = Automation::new(id, input.name, input.prompt);
    if let Some(enabled) = input.enabled {
        a.enabled = enabled;
    }
    if let Some(t) = input.trigger {
        a.trigger = t;
    }
    if let Some(agent) = input.agent {
        a.agent = agent;
    }
    if let Some(r) = input.results_to {
        a.results_to = r;
    }
    if let Some(p) = input.precheck {
        a.precheck = Some(p);
    }
    if let Some(p) = input.missed_run_policy {
        a.missed_run_policy = p;
    }
    if let Some(g) = input.missed_run_grace_minutes {
        a.missed_run_grace_minutes = g;
    }
    if let Some(t) = input.timeout_secs {
        a.timeout_secs = t;
    }
    save_automation(a)
}

#[derive(Debug, Clone, Default)]
pub struct CreateAutomationInput {
    pub id: Option<String>,
    pub name: String,
    pub prompt: String,
    pub enabled: Option<bool>,
    pub trigger: Option<super::model::AutomationTrigger>,
    pub agent: Option<super::model::AutomationAgent>,
    pub results_to: Option<super::model::ResultsTo>,
    pub precheck: Option<String>,
    pub missed_run_policy: Option<super::model::MissedRunPolicy>,
    pub missed_run_grace_minutes: Option<u64>,
    pub timeout_secs: Option<u64>,
    pub overwrite: bool,
}

pub fn update_automation(id: &str, patch: Value) -> Result<Automation, String> {
    let mut a = load_automation(id)?;
    if let Some(name) = patch.get("name").and_then(|v| v.as_str()) {
        a.name = name.to_string();
    }
    if let Some(prompt) = patch.get("prompt").and_then(|v| v.as_str()) {
        a.prompt = prompt.to_string();
    }
    if let Some(enabled) = patch.get("enabled").and_then(|v| v.as_bool()) {
        a.enabled = enabled;
    }
    if let Some(t) = patch.get("trigger") {
        let merged = serde_json::to_value(&a.trigger).unwrap_or(Value::Null);
        let mut obj = merged.as_object().cloned().unwrap_or_default();
        if let Some(p) = t.as_object() {
            for (k, v) in p {
                obj.insert(k.clone(), v.clone());
            }
        }
        a.trigger = serde_json::from_value(Value::Object(obj))
            .map_err(|e| format!("invalid trigger patch: {e}"))?;
    }
    if let Some(agent) = patch.get("agent") {
        let merged = serde_json::to_value(&a.agent).unwrap_or(Value::Null);
        let mut obj = merged.as_object().cloned().unwrap_or_default();
        if let Some(p) = agent.as_object() {
            for (k, v) in p {
                obj.insert(k.clone(), v.clone());
            }
        }
        a.agent = serde_json::from_value(Value::Object(obj))
            .map_err(|e| format!("invalid agent patch: {e}"))?;
    }
    if let Some(r) = patch.get("resultsTo").or_else(|| patch.get("results_to")) {
        if let Some(s) = r.as_str() {
            a.results_to = super::model::ResultsTo::parse(s)
                .ok_or_else(|| format!("invalid resultsTo: {s}"))?;
        }
    }
    if patch.get("precheck").is_some() {
        a.precheck = patch
            .get("precheck")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
    }
    if let Some(p) = patch
        .get("missedRunPolicy")
        .or_else(|| patch.get("missed_run_policy"))
        .and_then(|v| v.as_str())
    {
        a.missed_run_policy = super::model::MissedRunPolicy::parse(p)
            .ok_or_else(|| format!("invalid missedRunPolicy: {p}"))?;
    }
    if let Some(g) = patch
        .get("missedRunGraceMinutes")
        .or_else(|| patch.get("missed_run_grace_minutes"))
        .and_then(|v| v.as_u64())
    {
        a.missed_run_grace_minutes = g;
    }
    if let Some(t) = patch
        .get("timeoutSecs")
        .or_else(|| patch.get("timeout_secs"))
        .and_then(|v| v.as_u64())
    {
        a.timeout_secs = t;
    }
    save_automation(a)
}

pub fn set_enabled(id: &str, enabled: bool) -> Result<Automation, String> {
    let mut a = load_automation(id)?;
    a.enabled = enabled;
    save_automation(a)
}

pub fn save_run(run: &AutomationRun) -> Result<(), String> {
    ensure_store()?;
    let payload = serialize_run(run)?;
    store::upsert_run_payload(&run.run_id, &run.automation_id, &payload)
}

/// Persist a completed run and the updated automation atomically.
pub fn save_run_and_automation(
    run: &AutomationRun,
    mut automation: Automation,
) -> Result<Automation, String> {
    ensure_store()?;
    prepare_automation_for_save(&mut automation)?;
    let run_payload = serialize_run(run)?;
    let auto_payload = serialize_automation(&automation)?;
    store::record_run_and_automation(&run.run_id, &run.automation_id, &run_payload, &auto_payload)?;
    Ok(automation)
}

pub fn load_run(automation_id: &str, run_id: &str) -> Result<AutomationRun, String> {
    let run = load_run_by_id(run_id)?;
    if run.automation_id != sanitize_id(automation_id) && run.automation_id != automation_id {
        return Err(format!(
            "run `{run_id}` belongs to `{}`, not `{automation_id}`",
            run.automation_id
        ));
    }
    Ok(run)
}

pub fn load_run_by_id(run_id: &str) -> Result<AutomationRun, String> {
    ensure_store()?;
    expire_stale_pending_confirmations(now_ms())?;
    let payload =
        store::get_run_payload(run_id)?.ok_or_else(|| format!("run `{run_id}` not found"))?;
    serde_json::from_str(&payload).map_err(|e| format!("parse run `{run_id}`: {e}"))
}

pub fn list_runs(automation_id: Option<&str>, limit: usize) -> Result<Vec<AutomationRun>, String> {
    ensure_store()?;
    expire_stale_pending_confirmations(now_ms())?;
    let sanitized = automation_id.map(sanitize_id);
    let payloads = store::list_run_payloads(sanitized.as_deref())?;
    let mut runs = Vec::new();
    for payload in payloads {
        match serde_json::from_str::<AutomationRun>(&payload) {
            Ok(run) => runs.push(run),
            Err(e) => eprintln!("quickbar: skip run payload: {e}"),
        }
    }
    runs.sort_by(|a, b| b.triggered_at.cmp(&a.triggered_at));
    if runs.len() > limit {
        runs.truncate(limit);
    }
    Ok(runs)
}

pub fn latest_run(automation_id: &str) -> Option<AutomationRun> {
    list_runs(Some(automation_id), 1).ok()?.into_iter().next()
}

pub fn new_run_id() -> String {
    format!("run-{}", now_ms())
}

pub fn mark_run_status(run: &mut AutomationRun, status: RunStatus) {
    run.status = status;
    if matches!(
        run.status,
        RunStatus::Succeeded
            | RunStatus::Failed
            | RunStatus::Cancelled
            | RunStatus::SkippedPrecheck
    ) {
        run.ended_at = Some(now_ms());
    }
}

/// Drop pending items whose `expiresAt < now`. Valid tokens stay.
///
/// After removal: remaining valid pending → keep `needs_confirmation`;
/// none left → `failed` with [`CONFIRMATION_EXPIRED_ERROR`]. `remaining_calls`
/// is the unexecuted plan tail, not the pending list; a paused run cannot
/// resume after its last confirmation expires, so it fails either way.
pub fn expire_stale_pending_confirmations(now: u64) -> Result<usize, String> {
    ensure_store()?;
    let payloads = store::list_run_payloads(None)?;
    let mut changed = 0usize;
    for payload in payloads {
        let Ok(mut run) = serde_json::from_str::<AutomationRun>(&payload) else {
            continue;
        };
        if expire_run_pending(&mut run, now) {
            save_run(&run)?;
            changed += 1;
        }
    }
    Ok(changed)
}

fn expire_run_pending(run: &mut AutomationRun, now: u64) -> bool {
    if run.pending_confirmations.is_empty() {
        return false;
    }
    let mut expired: Vec<PendingConfirmation> = Vec::new();
    run.pending_confirmations.retain(|pending| {
        if pending.expires_at < now {
            expired.push(pending.clone());
            false
        } else {
            true
        }
    });
    if expired.is_empty() {
        return false;
    }
    for pending in &expired {
        audit_expired_confirmation(run, pending);
    }
    if run.pending_confirmations.is_empty() && run.status == RunStatus::NeedsConfirmation {
        mark_run_status(run, RunStatus::Failed);
        run.error = Some(CONFIRMATION_EXPIRED_ERROR.into());
        run.remaining_calls.clear();
        run.pending_confirmations.clear();
    }
    true
}

/// Mark leftover `running` runs as failed after a daemon restart.
pub fn recover_interrupted_runs() -> Result<usize, String> {
    ensure_store()?;
    let payloads = store::list_run_payloads(None)?;
    let mut changed = 0usize;
    for payload in payloads {
        let Ok(mut run) = serde_json::from_str::<AutomationRun>(&payload) else {
            continue;
        };
        if run.status != RunStatus::Running {
            continue;
        }
        mark_run_status(&mut run, RunStatus::Failed);
        run.error = Some(INTERRUPTED_BY_RESTART_ERROR.into());
        run.pending_confirmations.clear();
        run.remaining_calls.clear();
        save_run(&run)?;
        audit_interrupted_run(&run);
        changed += 1;
    }
    Ok(changed)
}

fn audit_interrupted_run(run: &AutomationRun) {
    crate::core::audit::append(&crate::core::audit::AuditRecord {
        ts_start: crate::core::audit::now_secs(),
        ts_end: crate::core::audit::now_secs(),
        duration_ms: 0,
        source: crate::core::audit::ActionSource::Internal,
        tool_id: run.automation_id.clone(),
        action_id: "automation.interrupt".into(),
        args_summary: vec![format!("runId={}", run.run_id)],
        requires_confirm: false,
        confirmed: false,
        outcome: "error".into(),
        error: Some(INTERRUPTED_BY_RESTART_ERROR.into()),
        message: Some(INTERRUPTED_BY_RESTART_ERROR.into()),
        ai_initiated: Some(true),
        run_id: Some(run.run_id.clone()),
        ..Default::default()
    });
}

fn audit_expired_confirmation(run: &AutomationRun, pending: &PendingConfirmation) {
    crate::core::audit::append(&crate::core::audit::AuditRecord {
        ts_start: crate::core::audit::now_secs(),
        ts_end: crate::core::audit::now_secs(),
        duration_ms: 0,
        source: crate::core::audit::ActionSource::Internal,
        tool_id: pending.capability_id.clone(),
        action_id: "capability_invoke".into(),
        requires_confirm: true,
        confirmed: false,
        outcome: "expired".into(),
        error: Some(CONFIRMATION_EXPIRED_ERROR.into()),
        decision: Some("expired".into()),
        token_id: if pending.token_id.is_empty() {
            None
        } else {
            Some(pending.token_id.clone())
        },
        ai_initiated: Some(true),
        run_id: Some(run.run_id.clone()),
        ..Default::default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::store::sqlite;
    use std::env;
    use std::fs;

    fn with_temp_data<T>(label: &str, f: impl FnOnce(&std::path::Path) -> T) -> T {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        sqlite::reset_for_tests();
        let tmp = env::temp_dir().join(format!(
            "qb-auto-{label}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        let out = f(&tmp);
        sqlite::reset_for_tests();
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
        out
    }

    fn sample_run(automation_id: &str, run_id: &str, triggered_at: u64) -> AutomationRun {
        AutomationRun {
            run_id: run_id.to_string(),
            automation_id: automation_id.to_string(),
            status: RunStatus::Succeeded,
            prompt: "p".into(),
            model: None,
            triggered_at,
            started_at: Some(triggered_at),
            ended_at: Some(triggered_at),
            capability_calls: vec![],
            output_summary: Some("ok".into()),
            error: None,
            manual: true,
            previous_run_summary: None,
            pending_confirmations: vec![],
            remaining_calls: vec![],
            retry_count: 0,
            retried: false,
            last_retry_at: None,
        }
    }

    #[test]
    fn crud_roundtrip() {
        with_temp_data("crud", |_tmp| {
            let created = create_automation(CreateAutomationInput {
                id: Some("morning-check".into()),
                name: "早间检查".into(),
                prompt: "检查本地环境".into(),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(created.id, "morning-check");
            let listed = list_automations().unwrap();
            assert_eq!(listed.len(), 1);
            let loaded = load_automation("morning-check").unwrap();
            assert_eq!(loaded.name, "早间检查");
            let mut run = AutomationRun {
                run_id: new_run_id(),
                automation_id: created.id.clone(),
                status: RunStatus::Succeeded,
                prompt: created.prompt.clone(),
                model: None,
                triggered_at: now_ms(),
                started_at: Some(now_ms()),
                ended_at: Some(now_ms()),
                capability_calls: vec![],
                output_summary: Some("ok".into()),
                error: None,
                manual: true,
                previous_run_summary: None,
                pending_confirmations: vec![],
                remaining_calls: vec![],
                retry_count: 0,
                retried: false,
                last_retry_at: None,
            };
            save_run(&run).unwrap();
            mark_run_status(&mut run, RunStatus::Succeeded);
            let runs = list_runs(Some("morning-check"), 10).unwrap();
            assert_eq!(runs.len(), 1);
            let updated =
                update_automation("morning-check", serde_json::json!({"prompt": "新提示"}))
                    .unwrap();
            assert_eq!(updated.prompt, "新提示");
            let disabled = set_enabled("morning-check", false).unwrap();
            assert!(!disabled.enabled);
            let enabled = set_enabled("morning-check", true).unwrap();
            assert!(enabled.enabled);
            assert!(delete_automation("morning-check").unwrap());
            assert!(list_automations().unwrap().is_empty());
        });
    }

    #[test]
    fn json_migration_imports_and_archives_once() {
        with_temp_data("migrate", |tmp| {
            let auto_dir = tmp.join("automations");
            let runs_dir = tmp.join("automation-runs").join("alpha");
            fs::create_dir_all(&auto_dir).unwrap();
            fs::create_dir_all(&runs_dir).unwrap();
            fs::create_dir_all(tmp.join("automation-runs").join("beta")).unwrap();

            let a = Automation::new("alpha", "A", "prompt-a");
            let b = Automation::new("beta", "B", "prompt-b");
            fs::write(
                auto_dir.join("alpha.json"),
                serde_json::to_string_pretty(&a).unwrap(),
            )
            .unwrap();
            fs::write(
                auto_dir.join("beta.json"),
                serde_json::to_string_pretty(&b).unwrap(),
            )
            .unwrap();
            let run = sample_run("alpha", "run-1", now_ms());
            fs::write(
                runs_dir.join("run-1.json"),
                serde_json::to_string_pretty(&run).unwrap(),
            )
            .unwrap();

            sqlite::reset_for_tests();
            store::init().unwrap();
            let listed = list_automations().unwrap();
            assert_eq!(listed.len(), 2);
            assert_eq!(list_runs(Some("alpha"), 10).unwrap().len(), 1);
            assert!(!tmp.join("automations").exists());
            assert!(!tmp.join("automation-runs").exists());
            let archived_auto = fs::read_dir(tmp).unwrap().filter_map(|e| e.ok()).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("automations.migrated-")
            });
            let archived_runs = fs::read_dir(tmp).unwrap().filter_map(|e| e.ok()).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("automation-runs.migrated-")
            });
            assert!(archived_auto && archived_runs);

            sqlite::reset_for_tests();
            store::init().unwrap();
            assert_eq!(list_automations().unwrap().len(), 2);
            assert_eq!(list_runs(Some("alpha"), 10).unwrap().len(), 1);
        });
    }

    #[test]
    fn json_migration_skips_bad_files_and_keeps_legacy_dirs() {
        with_temp_data("migrate-bad", |tmp| {
            let auto_dir = tmp.join("automations");
            fs::create_dir_all(&auto_dir).unwrap();
            let a = Automation::new("good", "Good", "p");
            fs::write(
                auto_dir.join("good.json"),
                serde_json::to_string_pretty(&a).unwrap(),
            )
            .unwrap();
            fs::write(auto_dir.join("bad.json"), "{not json").unwrap();
            sqlite::reset_for_tests();
            store::init().unwrap();
            assert_eq!(list_automations().unwrap().len(), 1);
            assert!(tmp.join("automations").is_dir());
            assert!(tmp.join("automations").join("bad.json").exists());
        });
    }

    #[test]
    fn record_run_rolls_back_if_automation_update_fails() {
        with_temp_data("atomic", |_tmp| {
            let mut auto = create_automation(CreateAutomationInput {
                id: Some("once".into()),
                name: "Once".into(),
                prompt: "p".into(),
                ..Default::default()
            })
            .unwrap();
            auto.trigger.next_run_at = Some(111);
            auto.enabled = true;
            let auto = save_automation(auto).unwrap();
            let next_before = store::get_automation_payload("once").unwrap().unwrap();
            let run = sample_run("once", "run-fail", now_ms());
            sqlite::fail_next_record_after_run_write();
            let err = save_run_and_automation(&run, auto).unwrap_err();
            assert!(err.contains("forced failure"), "{err}");
            store::init().unwrap();
            assert!(crate::core::store::get_run_payload("run-fail")
                .unwrap()
                .is_none());
            let next_after = store::get_automation_payload("once").unwrap().unwrap();
            assert_eq!(next_before, next_after);
            let listed = list_runs(Some("once"), 10).unwrap();
            assert!(listed.is_empty());
        });
    }

    #[test]
    fn concurrent_run_inserts_do_not_lock() {
        with_temp_data("concurrent", |_tmp| {
            create_automation(CreateAutomationInput {
                id: Some("left".into()),
                name: "Left".into(),
                prompt: "p".into(),
                ..Default::default()
            })
            .unwrap();
            create_automation(CreateAutomationInput {
                id: Some("right".into()),
                name: "Right".into(),
                prompt: "p".into(),
                ..Default::default()
            })
            .unwrap();

            // Hold an exclusive SQLite write lock, then prove busy_timeout lets
            // the store wait instead of failing with `database is locked`.
            let aux = sqlite::open_aux_connection().unwrap();
            aux.execute_batch("BEGIN IMMEDIATE").unwrap();
            let waiter = std::thread::spawn(move || {
                let run = AutomationRun {
                    run_id: "run-wait".into(),
                    automation_id: "left".into(),
                    status: RunStatus::Succeeded,
                    prompt: "p".into(),
                    model: None,
                    triggered_at: 1,
                    started_at: Some(1),
                    ended_at: Some(1),
                    capability_calls: vec![],
                    output_summary: Some("ok".into()),
                    error: None,
                    manual: true,
                    previous_run_summary: None,
                    pending_confirmations: vec![],
                    remaining_calls: vec![],
                    retry_count: 0,
                    retried: false,
                    last_retry_at: None,
                };
                store::upsert_run_payload(
                    &run.run_id,
                    &run.automation_id,
                    &serde_json::to_string(&run).unwrap(),
                )
            });
            std::thread::sleep(std::time::Duration::from_millis(200));
            aux.execute_batch("COMMIT").unwrap();
            waiter.join().unwrap().unwrap();

            let mut handles = Vec::new();
            for (auto, prefix) in [("left", "l"), ("right", "r")] {
                handles.push(std::thread::spawn(move || {
                    for i in 0..100 {
                        let run_id = format!("{prefix}-{i}");
                        let payload = serde_json::json!({
                            "runId": run_id,
                            "automationId": auto,
                            "status": "succeeded",
                            "prompt": "p",
                            "triggeredAt": i as u64,
                            "manual": true
                        })
                        .to_string();
                        store::upsert_run_payload(&run_id, auto, &payload)
                            .map_err(|e| format!("{e}"))?;
                    }
                    Ok::<(), String>(())
                }));
            }
            for h in handles {
                h.join().unwrap().unwrap();
            }
            assert_eq!(sqlite::run_count_for("left").unwrap(), 101);
            assert_eq!(sqlite::run_count_for("right").unwrap(), 100);
        });
    }

    #[test]
    fn retention_keeps_newest_500() {
        with_temp_data("retain", |_tmp| {
            create_automation(CreateAutomationInput {
                id: Some("keep".into()),
                name: "Keep".into(),
                prompt: "p".into(),
                ..Default::default()
            })
            .unwrap();
            for i in 0..505 {
                let run = sample_run("keep", &format!("run-{i}"), i as u64);
                save_run(&run).unwrap();
            }
            assert_eq!(sqlite::run_count_for("keep").unwrap(), 500);
            let ordinals = sqlite::run_ordinals_for("keep").unwrap();
            assert_eq!(ordinals.len(), 500);
            assert_eq!(*ordinals.first().unwrap(), 6);
            assert_eq!(*ordinals.last().unwrap(), 505);
            let listed = list_runs(Some("keep"), 600).unwrap();
            assert_eq!(listed.len(), 500);
            assert!(listed.iter().all(|r| r.triggered_at >= 5));
        });
    }
}
