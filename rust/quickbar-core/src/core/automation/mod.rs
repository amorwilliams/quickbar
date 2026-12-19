//! Quickbar AI-native Automation (trigger + prompt + agent + capabilities).

pub mod control;
pub mod executor;
pub mod model;
pub mod retry;
pub mod schedule;
pub mod store;

pub use executor::{
    build_run_context, cancel_run, confirm_run, invoke_capability, invoke_capability_full,
    invoke_capability_with_provider, request_cancel_run, run_automation, scheduler_tick,
    scheduler_tick_at, spawn_scheduler, InvokeExtras, InvokeResult, CANCELLED_ERROR,
    TIMEOUT_ERROR_PREFIX,
};
pub use model::{
    now_ms, sanitize_id, Automation, AutomationAgent, AutomationRun, AutomationTrigger,
    CapabilityCallRecord, MissedRunPolicy, PendingConfirmation, PlannedCapabilityCall, ResultsTo,
    RunStatus, ScheduleKind, TriggerType,
};
pub use retry::{classify_automation_failure, classify_failure_text, FailureClass};
pub use schedule::{
    describe_schedule, refresh_trigger, schedule_due_at, should_catch_up, CronExpr,
};
pub use store::{
    create_automation, delete_automation, expire_stale_pending_confirmations, latest_run,
    list_automations, list_runs, load_automation, load_run, load_run_by_id,
    recover_interrupted_runs, save_automation, set_enabled, update_automation,
    CreateAutomationInput, CONFIRMATION_EXPIRED_ERROR, INTERRUPTED_BY_RESTART_ERROR,
};
