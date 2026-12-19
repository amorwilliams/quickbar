//! Durable application state (`<data>/state.db`): automations, runs, chats, audit, confirmation tokens, perf samples.

pub mod history;
pub mod sqlite;

pub use sqlite::{
    automation_exists, delete_automation, get_automation_payload, get_run_payload, init,
    list_automation_ids, list_run_payloads, record_run_and_automation, stats,
    upsert_automation_payload, upsert_run_payload, StoreDoctor, RUN_RETENTION_PER_AUTOMATION,
};

/// `quickbar doctor` snapshot for the SQLite store (path, schema, row counts).
pub fn doctor_store() -> StoreDoctor {
    sqlite::stats().unwrap_or_else(|e| StoreDoctor {
        path: sqlite::store_path().to_string_lossy().into_owned(),
        schema: sqlite::SCHEMA_VERSION.to_string(),
        automations: 0,
        runs: 0,
        meta: 0,
        error: Some(e),
    })
}

/// Open (and if needed migrate) the SQLite store for the current data directory.
pub fn init_store() -> Result<(), String> {
    sqlite::init()
}
