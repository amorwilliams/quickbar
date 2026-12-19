//! Classify automation run failures as retryable (transient) or not.
//!
//! Retry policy lives on the error text / run status, not on a live probe:
//! the same strings are what the executor already stores on `AutomationRun.error`
//! and capability-call records.
//!
//! Non-retryable (deterministic / user-gated) wins over any retryable token:
//! permission `denied`, `needs_confirmation`, parameter/validation errors,
//! missing capability, and cancellation must never be retried.

use super::model::{CapabilityCallRecord, RunStatus};

/// Outcome of [`classify_automation_failure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureClass {
    /// Transient: model/agent unavailable, timeout, non-zero pi exit, network.
    Retryable,
    /// Deterministic or user-gated; keep the original terminal behavior.
    NonRetryable,
}

/// Classify a finished (or just-failed) automation attempt.
///
/// `status` is checked first so cancellation and confirmation pauses never
/// retry even if the error string is empty. Call records contribute `denied`
/// / `needs_confirmation` outcomes and per-call error text.
pub fn classify_automation_failure(
    status: &RunStatus,
    error: Option<&str>,
    calls: &[CapabilityCallRecord],
) -> FailureClass {
    if matches!(
        status,
        RunStatus::Cancelled | RunStatus::NeedsConfirmation | RunStatus::Succeeded
    ) {
        return FailureClass::NonRetryable;
    }

    let mut blobs: Vec<String> = Vec::new();
    if let Some(e) = error {
        blobs.push(e.to_string());
    }
    for call in calls {
        blobs.push(call.outcome.clone());
        if let Some(e) = &call.error {
            blobs.push(e.clone());
        }
        if let Some(s) = &call.summary {
            blobs.push(s.clone());
        }
    }
    let joined = blobs.join("\n");
    classify_failure_text(&joined)
}

/// Classify a single error / status blob. Empty text is non-retryable:
/// without a transient signal we treat the failure as deterministic.
pub fn classify_failure_text(text: &str) -> FailureClass {
    let lower = text.to_ascii_lowercase();
    if is_non_retryable(&lower, text) {
        return FailureClass::NonRetryable;
    }
    if is_retryable(&lower, text) {
        return FailureClass::Retryable;
    }
    FailureClass::NonRetryable
}

fn is_non_retryable(lower: &str, raw: &str) -> bool {
    // Permission deny: capability outcome and error both use `denied`.
    if lower.contains("denied") || raw.contains("权限拒绝") {
        return true;
    }
    // Pause for a one-time token is not a failure to retry.
    if lower.contains("needs_confirmation")
        || lower.contains("needs confirmation")
        || raw.contains("需要确认")
    {
        return true;
    }
    // User / scheduler cancel.
    if lower.contains("cancelled")
        || lower.contains("canceled")
        || raw.contains("自动化已取消")
        || raw.contains("已取消")
        || lower.trim() == "cancelled"
    {
        return true;
    }
    // Hard run timeout is terminal; retrying would stack more wait.
    if raw.contains("运行超时") {
        return true;
    }
    // Daemon restart leftover running is not a transient agent failure.
    if raw.contains("运行被中断") {
        return true;
    }
    // Capability id is not in the catalog.
    if lower.contains("unknown capability") || raw.contains("能力不存在") {
        return true;
    }
    // Parameter / schema / validation failures are deterministic.
    if lower.contains("invalid arg")
        || lower.contains("invalid argument")
        || lower.contains("validation")
        || lower.contains("missing required")
        || lower.contains("schema")
        || raw.contains("参数")
        || raw.contains("校验")
    {
        return true;
    }
    false
}

fn is_retryable(lower: &str, raw: &str) -> bool {
    // Plan parse after a timeout / truncated model output.
    if lower.contains("parse plan") || lower.contains("no json end") {
        return true;
    }
    // Agent fallback path currently used when the model cannot produce a plan.
    if raw.contains("agent 降级") || lower.contains("agent fallback") {
        return true;
    }
    // Pi process: missing binary, spawn failure, timeout, non-zero exit.
    if raw.contains("未找到 pi")
        || lower.contains("pi spawn")
        || lower.contains("pi exit")
        || lower.contains("pi 模型")
        || raw.contains("Pi 模型")
        || raw.contains("不可用")
        || lower.contains("尚未接入自动化")
        || lower.contains("no agent")
        || lower.contains("unavailable")
    {
        return true;
    }
    if lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("time out")
        || raw.contains("超时")
    {
        return true;
    }
    // Network-class errors from the agent or a capability invoke.
    if lower.contains("network")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("connect error")
        || lower.contains("dns")
        || lower.contains("econn")
        || lower.contains("unreachable")
        || lower.contains("temporary failure")
        || lower.contains("503")
        || lower.contains("502")
        || lower.contains("504")
        || raw.contains("网络")
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(outcome: &str, error: Option<&str>) -> CapabilityCallRecord {
        CapabilityCallRecord {
            capability_id: "notify".into(),
            started_at: 1,
            ended_at: 2,
            duration_ms: 1,
            outcome: outcome.into(),
            summary: None,
            error: error.map(|s| s.to_string()),
            result: None,
        }
    }

    #[test]
    fn retryable_timeout_exit_and_network() {
        assert_eq!(
            classify_failure_text("plan 解析失败因超时"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("parse plan: eof"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("pi exit 1: model overloaded"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("pi spawn: timed out"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("connection refused (network)"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("Pi 模型 bailian/qwen 不可用：timeout"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_failure_text("agent 降级执行：pi exit 2"),
            FailureClass::Retryable
        );
        assert_eq!(
            classify_automation_failure(&RunStatus::Failed, Some("request timed out"), &[],),
            FailureClass::Retryable
        );
    }

    #[test]
    fn non_retryable_denied_confirm_params_cancel() {
        assert_eq!(
            classify_failure_text("capability not in allowedCapabilities: denied"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("capability `notify` needs confirmation"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("needs_confirmation"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("invalid argument: missing required field title"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("参数错误：title 不能为空"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("unknown capability `nope`"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("cancelled"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("已取消"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("运行超时：已超过 600 秒上限（不重试）"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_failure_text("运行被中断（daemon 重启）"),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_automation_failure(&RunStatus::Cancelled, Some("cancelled"), &[]),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_automation_failure(
                &RunStatus::NeedsConfirmation,
                Some("capability `notify` needs confirmation"),
                &[],
            ),
            FailureClass::NonRetryable
        );
        // Denied wins even if a later token looks transient.
        assert_eq!(
            classify_automation_failure(
                &RunStatus::Failed,
                Some("timeout"),
                &[call("denied", Some("not in allowedCapabilities"))],
            ),
            FailureClass::NonRetryable
        );
        assert_eq!(
            classify_automation_failure(
                &RunStatus::Failed,
                Some("connection reset"),
                &[call("error", Some("connection reset"))],
            ),
            FailureClass::Retryable
        );
    }
}
