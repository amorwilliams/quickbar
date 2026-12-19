//! AI-native automation config + run record models (no fixed steps array).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriggerType {
    Schedule,
    Manual,
    Event,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Once,
    Every,
    Cron,
    Rrule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationTrigger {
    #[serde(rename = "type")]
    pub trigger_type: TriggerType,
    /// Schedule kind when `trigger_type == Schedule`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ScheduleKind>,
    /// Cron (5-field) or RRULE string, or once timestamp hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    /// Interval minutes for `every`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every_minutes: Option<u64>,
    /// Absolute once-run unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    /// Derived: schedule anchor unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dtstart: Option<u64>,
    /// Derived: next fire unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<u64>,
}

fn default_timezone() -> String {
    "Asia/Shanghai".into()
}

impl Default for AutomationTrigger {
    fn default() -> Self {
        Self {
            trigger_type: TriggerType::Manual,
            kind: None,
            rrule: None,
            every_minutes: None,
            at: None,
            timezone: default_timezone(),
            dtstart: None,
            next_run_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationAgent {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub allowed_capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

fn default_provider() -> String {
    "pi".into()
}

impl Default for AutomationAgent {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            model: None,
            allowed_capabilities: vec![
                "tool:*".into(),
                "notify".into(),
                "model-status".into(),
                "context".into(),
                "history".into(),
                "audit.search".into(),
            ],
            effort: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MissedRunPolicy {
    Skip,
    RunOnce,
    RunOnceWithinGrace,
    RunAll,
}

impl Default for MissedRunPolicy {
    fn default() -> Self {
        Self::RunOnceWithinGrace
    }
}

impl MissedRunPolicy {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "skip" => Some(Self::Skip),
            "run_once" | "run-once" => Some(Self::RunOnce),
            "run_once_within_grace" | "run-once-within-grace" => Some(Self::RunOnceWithinGrace),
            "run_all" | "run-all" => Some(Self::RunAll),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResultsTo {
    Notification,
    Panel,
    Reminder,
    History,
    None,
}

impl Default for ResultsTo {
    fn default() -> Self {
        Self::Notification
    }
}

impl ResultsTo {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "notification" | "notify" => Some(Self::Notification),
            "panel" => Some(Self::Panel),
            "reminder" => Some(Self::Reminder),
            "history" => Some(Self::History),
            "none" | "null" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Automation {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub prompt: String,
    #[serde(default)]
    pub agent: AutomationAgent,
    #[serde(default)]
    pub results_to: ResultsTo,
    /// Optional shell precheck; non-zero exit → skip as `skipped_precheck`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precheck: Option<String>,
    #[serde(default)]
    pub missed_run_policy: MissedRunPolicy,
    #[serde(default = "default_grace")]
    pub missed_run_grace_minutes: u64,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_true() -> bool {
    true
}
fn default_grace() -> u64 {
    720
}
fn default_timeout() -> u64 {
    300
}

impl Automation {
    pub fn new(id: impl Into<String>, name: impl Into<String>, prompt: impl Into<String>) -> Self {
        let now = now_ms();
        Self {
            id: id.into(),
            name: name.into(),
            enabled: true,
            trigger: AutomationTrigger::default(),
            prompt: prompt.into(),
            agent: AutomationAgent::default(),
            results_to: ResultsTo::Notification,
            precheck: None,
            missed_run_policy: MissedRunPolicy::default(),
            missed_run_grace_minutes: default_grace(),
            timeout_secs: default_timeout(),
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    SkippedPrecheck,
    NeedsConfirmation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityCallRecord {
    pub capability_id: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub duration_ms: u64,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
}

/// One capability call waiting for a one-time confirmation token.
///
/// `confirmation_token` plaintext lives only in the run payload (`state.db`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingConfirmation {
    pub capability_id: String,
    pub args_hash: String,
    pub args_json: Value,
    pub token_id: String,
    pub confirmation_token: String,
    pub issued_at: u64,
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

/// Remaining planned calls that were not executed because the run paused.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedCapabilityCall {
    pub capability: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRun {
    pub run_id: String,
    pub automation_id: String,
    pub status: RunStatus,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub triggered_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    #[serde(default)]
    pub capability_calls: Vec<CapabilityCallRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub manual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_run_summary: Option<String>,
    /// Present only while one or more calls need confirmation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_confirmations: Vec<PendingConfirmation>,
    /// Unexecuted plan tail; kept so confirm can resume after a daemon restart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remaining_calls: Vec<PlannedCapabilityCall>,
    /// How many automatic retries have been started for this run (0 or 1).
    #[serde(default)]
    pub retry_count: u32,
    /// True after at least one automatic retry of this same `runId`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retried: bool,
    /// Unix ms of the last automatic retry start; omitted when never retried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_retry_at: Option<u64>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_secs() -> u64 {
    now_ms() / 1000
}

/// Sanitize an automation id into a filesystem-safe slug.
/// CJK / other non-ASCII letters are dropped; if too little ASCII remains,
/// fall back to a stable `auto-<hash>` so ids are not `9-splash`-style junk.
pub fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            out.push(c.to_ascii_lowercase());
        } else if c.is_whitespace() || c == '/' || c == '.' {
            if !out.ends_with('-') {
                out.push('-');
            }
        }
    }
    let out = out.trim_matches('-').to_string();
    let alnum = out.chars().filter(|c| c.is_ascii_alphanumeric()).count();
    let starts_digit = out
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    // Digits-first scraps from CJK sentences (e.g. "9-splash") are unstable ids.
    if out.is_empty() || alnum < 3 || starts_digit {
        let mut hash: u64 = 5381;
        for b in raw.trim().bytes() {
            hash = hash.wrapping_mul(33).wrapping_add(u64::from(b));
        }
        format!("auto-{:x}", hash & 0xffff_ffff)
    } else {
        out.chars().take(64).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_basic() {
        assert_eq!(sanitize_id("Morning Check!"), "morning-check");
        assert!(!sanitize_id("  ").is_empty());
        // Mostly-CJK names must not collapse to digit scraps like "9-splash".
        let cjk = sanitize_id("帮我每天 9 点检查 Splash 并通知我");
        assert!(cjk.starts_with("auto-"));
        assert_ne!(cjk, "9-splash");
    }

    #[test]
    fn serde_roundtrip() {
        let a = Automation::new("morning-check", "早间检查", "检查本地环境");
        let json = serde_json::to_string(&a).unwrap();
        let back: Automation = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "morning-check");
        assert!(back.prompt.contains("检查"));
        assert!(back
            .agent
            .allowed_capabilities
            .iter()
            .any(|c| c == "notify"));
    }

    #[test]
    fn run_payload_without_pending_confirmations_deserializes() {
        let raw = r#"{
            "runId":"run-1",
            "automationId":"a",
            "status":"succeeded",
            "prompt":"p",
            "triggeredAt":1,
            "capabilityCalls":[],
            "manual":true
        }"#;
        let run: AutomationRun = serde_json::from_str(raw).unwrap();
        assert!(run.pending_confirmations.is_empty());
        assert!(run.remaining_calls.is_empty());
        assert_eq!(run.retry_count, 0);
        assert!(!run.retried);
        assert!(run.last_retry_at.is_none());
    }
}
