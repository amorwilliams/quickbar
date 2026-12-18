//! Automation config + run history persistence (separated).
//!
//! Config: `<data>/automations/<id>.json`
//! Runs:   `<data>/automation-runs/<automation-id>/<run-id>.json`

use super::model::{now_ms, sanitize_id, Automation, AutomationRun, RunStatus};
use super::schedule::refresh_trigger;
use crate::core::paths::resolve_data_dir;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn automations_dir() -> PathBuf {
    resolve_data_dir().join("automations")
}

pub fn runs_root_dir() -> PathBuf {
    resolve_data_dir().join("automation-runs")
}

fn ensure_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("create {}: {e}", path.display()))
}

pub fn automation_path(id: &str) -> PathBuf {
    automations_dir().join(format!("{}.json", sanitize_id(id)))
}

pub fn runs_dir_for(automation_id: &str) -> PathBuf {
    runs_root_dir().join(sanitize_id(automation_id))
}

pub fn list_automations() -> Result<Vec<Automation>, String> {
    let dir = automations_dir();
    if !dir.is_dir() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let path = ent.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        match load_automation_file(&path) {
            Ok(a) => out.push(a),
            Err(e) => eprintln!("quickbar: skip automation {}: {e}", path.display()),
        }
    }
    Ok(out)
}

pub fn load_automation(id: &str) -> Result<Automation, String> {
    load_automation_file(&automation_path(id))
}

fn load_automation_file(path: &Path) -> Result<Automation, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut a: Automation =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    if a.enabled {
        refresh_trigger(&mut a.trigger, None);
    } else if matches!(a.trigger.kind, Some(super::model::ScheduleKind::Once)) {
        a.trigger.next_run_at = None;
    } else {
        refresh_trigger(&mut a.trigger, None);
    }
    Ok(a)
}

pub fn save_automation(mut automation: Automation) -> Result<Automation, String> {
    ensure_dir(&automations_dir())?;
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
    let path = automation_path(&automation.id);
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(&automation)
        .map_err(|e| format!("serialize automation: {e}"))?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.write_all(body.as_bytes())
            .map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(automation)
}

pub fn delete_automation(id: &str) -> Result<bool, String> {
    let path = automation_path(id);
    if !path.exists() {
        return Ok(false);
    }
    fs::remove_file(&path).map_err(|e| format!("delete {}: {e}", path.display()))?;
    Ok(true)
}

pub fn create_automation(input: CreateAutomationInput) -> Result<Automation, String> {
    let id = if let Some(id) = input.id.filter(|s| !s.trim().is_empty()) {
        sanitize_id(&id)
    } else {
        sanitize_id(&input.name)
    };
    if automation_path(&id).exists() && !input.overwrite {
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
    let dir = runs_dir_for(&run.automation_id);
    ensure_dir(&dir)?;
    let path = dir.join(format!("{}.json", run.run_id));
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(run).map_err(|e| format!("serialize run: {e}"))?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.write_all(body.as_bytes())
            .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

pub fn load_run(automation_id: &str, run_id: &str) -> Result<AutomationRun, String> {
    let path = runs_dir_for(automation_id).join(format!("{run_id}.json"));
    let raw = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

pub fn list_runs(automation_id: Option<&str>, limit: usize) -> Result<Vec<AutomationRun>, String> {
    let mut runs = Vec::new();
    let root = runs_root_dir();
    if !root.is_dir() {
        return Ok(runs);
    }
    let dirs: Vec<PathBuf> = if let Some(id) = automation_id {
        vec![runs_dir_for(id)]
    } else {
        fs::read_dir(&root)
            .map_err(|e| format!("read {}: {e}", root.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect()
    };
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        for ent in fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
            let ent = ent.map_err(|e| e.to_string())?;
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(run) = serde_json::from_str::<AutomationRun>(&raw) {
                    runs.push(run);
                }
            }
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
            | RunStatus::NeedsConfirmation
    ) {
        run.ended_at = Some(now_ms());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use std::env;

    #[test]
    fn crud_roundtrip() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-auto-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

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
        };
        save_run(&run).unwrap();
        mark_run_status(&mut run, RunStatus::Succeeded);
        let runs = list_runs(Some("morning-check"), 10).unwrap();
        assert_eq!(runs.len(), 1);
        assert!(delete_automation("morning-check").unwrap());

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
