//! SQLite-backed automation + run storage.
//!
//! Concurrency: a process-wide `Mutex<Connection>` is used because this daemon
//! is a single process (scheduler + IPC). rusqlite `Connection` is `Send` but
//! not `Sync`; serializing access keeps multi-statement transactions simple.
//! WAL + `busy_timeout` still cover residual lock waits (checkpoint / a second
//! process opening the same file).

use crate::core::paths::resolve_data_dir;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: &str = "5";
pub const BUSY_TIMEOUT_MS: i64 = 5_000;
pub const RUN_RETENTION_PER_AUTOMATION: usize = 500;

const META_SCHEMA: &str = "schema";
const META_REVISION: &str = "revision";
const META_JSON_MIGRATION: &str = "json_migration";

#[derive(Debug, Clone, Serialize)]
pub struct StoreDoctor {
    pub path: String,
    pub schema: String,
    pub automations: i64,
    pub runs: i64,
    pub meta: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct StoreHandle {
    data_dir: PathBuf,
    conn: Connection,
}

static STORE: Mutex<Option<StoreHandle>> = Mutex::new(None);

/// Test-only hook: after inserting a run, abort the combined run+automation
/// transaction so crash consistency can be asserted.
#[cfg(test)]
static FAIL_AFTER_RUN_WRITE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn unix_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn map_sql(err: rusqlite::Error) -> String {
    err.to_string()
}

fn store_path_for(data_dir: &Path) -> PathBuf {
    data_dir.join("state.db")
}

pub fn store_path() -> PathBuf {
    store_path_for(&resolve_data_dir())
}

fn configure(conn: &Connection) -> Result<(), String> {
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| format!("set WAL: {e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(BUSY_TIMEOUT_MS as u64))
        .map_err(|e| format!("busy_timeout: {e}"))?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| format!("foreign_keys: {e}"))?;
    Ok(())
}

fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS meta (
          key TEXT PRIMARY KEY,
          value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS automations (
          id TEXT PRIMARY KEY,
          payload TEXT NOT NULL,
          revision INTEGER NOT NULL,
          updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS runs (
          run_id TEXT PRIMARY KEY,
          automation_id TEXT NOT NULL,
          ordinal INTEGER NOT NULL,
          payload TEXT NOT NULL,
          updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_runs_automation ON runs (automation_id, ordinal DESC);
        "#,
    )
    .map_err(|e| format!("schema: {e}"))?;
    crate::core::store::history::ensure_history_schema(conn)?;
    crate::core::perf::ensure_schema(conn)?;
    upsert_meta(conn, META_SCHEMA, SCHEMA_VERSION)?;
    let revision: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![META_REVISION],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    if revision.is_none() {
        upsert_meta(conn, META_REVISION, "0")?;
    }
    Ok(())
}

fn upsert_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(map_sql)?;
    Ok(())
}

fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(map_sql)
}

fn bump_revision(conn: &Connection) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO UPDATE SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT)",
        params![META_REVISION],
    )
    .map_err(map_sql)?;
    let raw: String = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![META_REVISION],
            |r| r.get(0),
        )
        .map_err(map_sql)?;
    raw.parse::<i64>()
        .map_err(|e| format!("revision parse: {e}"))
}

fn next_ordinal(conn: &Connection) -> Result<i64, String> {
    let max: Option<i64> = conn
        .query_row("SELECT MAX(ordinal) FROM runs", [], |r| r.get(0))
        .map_err(map_sql)?;
    Ok(max.unwrap_or(0) + 1)
}

fn next_automation_revision(conn: &Connection, id: &str) -> Result<i64, String> {
    let current: Option<i64> = conn
        .query_row(
            "SELECT revision FROM automations WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    Ok(current.unwrap_or(0) + 1)
}

fn apply_retention(conn: &Connection, automation_id: &str) -> Result<(), String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM runs WHERE automation_id = ?1",
            params![automation_id],
            |r| r.get(0),
        )
        .map_err(map_sql)?;
    let keep = RUN_RETENTION_PER_AUTOMATION as i64;
    if count > keep {
        let drop_n = count - keep;
        conn.execute(
            "DELETE FROM runs WHERE run_id IN (
                SELECT run_id FROM runs
                WHERE automation_id = ?1
                ORDER BY ordinal ASC
                LIMIT ?2
             )",
            params![automation_id, drop_n],
        )
        .map_err(map_sql)?;
    }
    Ok(())
}

fn persist_automation(
    conn: &Connection,
    id: &str,
    payload: &str,
    updated_at: i64,
) -> Result<(), String> {
    let revision = next_automation_revision(conn, id)?;
    conn.execute(
        "INSERT INTO automations (id, payload, revision, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET
           payload = excluded.payload,
           revision = excluded.revision,
           updated_at = excluded.updated_at",
        params![id, payload, revision, updated_at],
    )
    .map_err(map_sql)?;
    bump_revision(conn)?;
    Ok(())
}

fn persist_run(
    conn: &Connection,
    run_id: &str,
    automation_id: &str,
    payload: &str,
    updated_at: i64,
) -> Result<(), String> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT ordinal FROM runs WHERE run_id = ?1",
            params![run_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    let ordinal = match existing {
        Some(o) => o,
        None => next_ordinal(conn)?,
    };
    conn.execute(
        "INSERT INTO runs (run_id, automation_id, ordinal, payload, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(run_id) DO UPDATE SET
           automation_id = excluded.automation_id,
           payload = excluded.payload,
           updated_at = excluded.updated_at",
        params![run_id, automation_id, ordinal, payload, updated_at],
    )
    .map_err(map_sql)?;
    apply_retention(conn, automation_id)?;
    bump_revision(conn)?;
    Ok(())
}

fn json_dirs(data_dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        data_dir.join("automations"),
        data_dir.join("automation-runs"),
        data_dir.join("runs"),
    )
}

fn collect_json_files(dir: &Path, recursive: bool) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for ent in fs::read_dir(&cur).map_err(|e| format!("read {}: {e}", cur.display()))? {
            let ent = ent.map_err(|e| e.to_string())?;
            let path = ent.path();
            if path.is_dir() {
                if recursive {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn import_json_if_needed(conn: &mut Connection, data_dir: &Path) -> Result<(), String> {
    let migration = get_meta(conn, META_JSON_MIGRATION)?;
    let (auto_dir, runs_dir, legacy_runs) = json_dirs(data_dir);
    let has_json = auto_dir.is_dir() || runs_dir.is_dir() || legacy_runs.is_dir();

    if migration.as_deref() == Some("done") {
        return Ok(());
    }

    if migration.as_deref() == Some("imported") {
        rename_legacy_dirs(data_dir)?;
        upsert_meta(conn, META_JSON_MIGRATION, "done")?;
        return Ok(());
    }

    if !has_json {
        upsert_meta(conn, META_JSON_MIGRATION, "done")?;
        return Ok(());
    }

    // Import whenever leftover JSON exists and migration has not completed.
    // Existing ids are skipped so a crash after a partial start cannot clobber
    // newer SQLite writes.
    let mut errors: Vec<String> = Vec::new();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sql)?;

    if auto_dir.is_dir() {
        for path in collect_json_files(&auto_dir, false)? {
            match import_automation_file(&tx, &path) {
                Ok(()) => {}
                Err(e) => {
                    let msg = format!("skip automation {}: {e}", path.display());
                    eprintln!("quickbar: {msg}");
                    errors.push(msg);
                }
            }
        }
    }

    for root in [&runs_dir, &legacy_runs] {
        if !root.is_dir() {
            continue;
        }
        for path in collect_json_files(root, true)? {
            match import_run_file(&tx, &path) {
                Ok(()) => {}
                Err(e) => {
                    let msg = format!("skip run {}: {e}", path.display());
                    eprintln!("quickbar: {msg}");
                    errors.push(msg);
                }
            }
        }
    }

    if errors.is_empty() {
        upsert_meta(&tx, META_JSON_MIGRATION, "imported")?;
        tx.commit().map_err(map_sql)?;
        rename_legacy_dirs(data_dir)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        upsert_meta(&tx, META_JSON_MIGRATION, "done")?;
        tx.commit().map_err(map_sql)?;
    } else {
        // Persist successful inserts so a later start can retry only the
        // failed files; do not archive leftover JSON until every file imports.
        tx.commit().map_err(map_sql)?;
        eprintln!(
            "quickbar: JSON import finished with {} error(s); leftover directories were not archived",
            errors.len()
        );
    }
    Ok(())
}

fn import_automation_file(tx: &rusqlite::Transaction<'_>, path: &Path) -> Result<(), String> {
    let payload = fs::read_to_string(path).map_err(|e| format!("read: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&payload).map_err(|e| format!("parse: {e}"))?;
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
        })
        .ok_or_else(|| "missing automation id".to_string())?;
    let exists: Option<String> = tx
        .query_row(
            "SELECT id FROM automations WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    if exists.is_some() {
        return Ok(());
    }
    persist_automation(&*tx, &id, &payload, now_ms())?;
    Ok(())
}

fn import_run_file(tx: &rusqlite::Transaction<'_>, path: &Path) -> Result<(), String> {
    let payload = fs::read_to_string(path).map_err(|e| format!("read: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&payload).map_err(|e| format!("parse: {e}"))?;
    let run_id = value
        .get("runId")
        .or_else(|| value.get("run_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
        })
        .ok_or_else(|| "missing run id".to_string())?;
    let automation_id = value
        .get("automationId")
        .or_else(|| value.get("automation_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing automationId".to_string())?
        .to_string();
    let exists: Option<String> = tx
        .query_row(
            "SELECT run_id FROM runs WHERE run_id = ?1",
            params![run_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    if exists.is_some() {
        return Ok(());
    }
    persist_run(&*tx, &run_id, &automation_id, &payload, now_ms())?;
    Ok(())
}

fn rename_legacy_dirs(data_dir: &Path) -> Result<(), String> {
    let ts = unix_ts();
    let (auto_dir, runs_dir, legacy_runs) = json_dirs(data_dir);
    for dir in [auto_dir, runs_dir, legacy_runs] {
        if !dir.exists() {
            continue;
        }
        let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("legacy");
        let dest = data_dir.join(format!("{name}.migrated-{ts}"));
        fs::rename(&dir, &dest)
            .map_err(|e| format!("archive {} -> {}: {e}", dir.display(), dest.display()))?;
    }
    Ok(())
}

fn open_store(data_dir: &Path) -> Result<StoreHandle, String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create {}: {e}", data_dir.display()))?;
    let path = store_path_for(data_dir);
    let mut conn = Connection::open(&path).map_err(|e| format!("open {}: {e}", path.display()))?;
    configure(&conn)?;
    ensure_schema(&conn)?;
    import_json_if_needed(&mut conn, data_dir)?;
    crate::core::store::history::import_legacy_if_needed(&mut conn, data_dir)?;
    Ok(StoreHandle {
        data_dir: data_dir.to_path_buf(),
        conn,
    })
}

/// Serialize access to the process SQLite connection (WAL + busy_timeout still
/// cover a second process opening the same file).
pub(crate) fn with_conn<T>(
    f: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, String> {
    with_store(|store| f(&mut store.conn))
}

fn with_store<T>(f: impl FnOnce(&mut StoreHandle) -> Result<T, String>) -> Result<T, String> {
    let data_dir = resolve_data_dir();
    let mut guard = STORE.lock();
    let reopen = match guard.as_ref() {
        Some(s) => s.data_dir != data_dir,
        None => true,
    };
    if reopen {
        *guard = Some(open_store(&data_dir)?);
    }
    let store = guard
        .as_mut()
        .ok_or_else(|| "store not initialized".to_string())?;
    f(store)
}

pub fn init() -> Result<(), String> {
    with_store(|_| Ok(()))
}

/// Drop the process store so tests can switch `QUICKBAR_DATA`.
#[cfg(test)]
pub fn reset_for_tests() {
    let mut guard = STORE.lock();
    *guard = None;
}

pub fn stats() -> Result<StoreDoctor, String> {
    match with_store(|store| {
        let schema =
            get_meta(&store.conn, META_SCHEMA)?.unwrap_or_else(|| SCHEMA_VERSION.to_string());
        let automations: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM automations", [], |r| r.get(0))
            .map_err(map_sql)?;
        let runs: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))
            .map_err(map_sql)?;
        let meta: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM meta", [], |r| r.get(0))
            .map_err(map_sql)?;
        Ok(StoreDoctor {
            path: store_path_for(&store.data_dir)
                .to_string_lossy()
                .into_owned(),
            schema,
            automations,
            runs,
            meta,
            error: None,
        })
    }) {
        Ok(s) => Ok(s),
        Err(e) => Ok(StoreDoctor {
            path: store_path().to_string_lossy().into_owned(),
            schema: SCHEMA_VERSION.to_string(),
            automations: 0,
            runs: 0,
            meta: 0,
            error: Some(e),
        }),
    }
}

pub fn automation_exists(id: &str) -> Result<bool, String> {
    with_store(|store| {
        let found: Option<String> = store
            .conn
            .query_row(
                "SELECT id FROM automations WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql)?;
        Ok(found.is_some())
    })
}

pub fn list_automation_ids() -> Result<Vec<String>, String> {
    with_store(|store| {
        let mut stmt = store
            .conn
            .prepare("SELECT id FROM automations ORDER BY id ASC")
            .map_err(map_sql)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(map_sql)?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row.map_err(map_sql)?);
        }
        Ok(ids)
    })
}

pub fn get_automation_payload(id: &str) -> Result<Option<String>, String> {
    with_store(|store| {
        store
            .conn
            .query_row(
                "SELECT payload FROM automations WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql)
    })
}

pub fn upsert_automation_payload(id: &str, payload: &str) -> Result<(), String> {
    with_store(|store| {
        let tx = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        persist_automation(&tx, id, payload, now_ms())?;
        tx.commit().map_err(map_sql)?;
        Ok(())
    })
}

pub fn delete_automation(id: &str) -> Result<bool, String> {
    with_store(|store| {
        let tx = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let n = tx
            .execute("DELETE FROM automations WHERE id = ?1", params![id])
            .map_err(map_sql)?;
        if n > 0 {
            bump_revision(&tx)?;
        }
        tx.commit().map_err(map_sql)?;
        Ok(n > 0)
    })
}

pub fn upsert_run_payload(run_id: &str, automation_id: &str, payload: &str) -> Result<(), String> {
    with_store(|store| {
        let tx = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        persist_run(&tx, run_id, automation_id, payload, now_ms())?;
        tx.commit().map_err(map_sql)?;
        Ok(())
    })
}

/// Persist a run and the matching automation in one transaction.
///
/// Any failure rolls both writes back, so a recorded run cannot exist without
/// the schedule / enabled update that belongs to it.
pub fn record_run_and_automation(
    run_id: &str,
    automation_id: &str,
    run_payload: &str,
    automation_payload: &str,
) -> Result<(), String> {
    with_store(|store| {
        let tx = store
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        persist_run(&tx, run_id, automation_id, run_payload, now_ms())?;
        #[cfg(test)]
        if FAIL_AFTER_RUN_WRITE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err("forced failure after run write".into());
        }
        persist_automation(&tx, automation_id, automation_payload, now_ms())?;
        tx.commit().map_err(map_sql)?;
        Ok(())
    })
}

#[cfg(test)]
pub fn fail_next_record_after_run_write() {
    FAIL_AFTER_RUN_WRITE.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn get_run_payload(run_id: &str) -> Result<Option<String>, String> {
    with_store(|store| {
        store
            .conn
            .query_row(
                "SELECT payload FROM runs WHERE run_id = ?1",
                params![run_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql)
    })
}

pub fn list_run_payloads(automation_id: Option<&str>) -> Result<Vec<String>, String> {
    with_store(|store| {
        let mut out = Vec::new();
        if let Some(id) = automation_id {
            let mut stmt = store
                .conn
                .prepare("SELECT payload FROM runs WHERE automation_id = ?1 ORDER BY ordinal DESC")
                .map_err(map_sql)?;
            let rows = stmt
                .query_map(params![id], |r| r.get::<_, String>(0))
                .map_err(map_sql)?;
            for row in rows {
                out.push(row.map_err(map_sql)?);
            }
        } else {
            let mut stmt = store
                .conn
                .prepare("SELECT payload FROM runs ORDER BY ordinal DESC")
                .map_err(map_sql)?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(map_sql)?;
            for row in rows {
                out.push(row.map_err(map_sql)?);
            }
        }
        Ok(out)
    })
}

pub fn run_count_for(automation_id: &str) -> Result<i64, String> {
    with_store(|store| {
        store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM runs WHERE automation_id = ?1",
                params![automation_id],
                |r| r.get(0),
            )
            .map_err(map_sql)
    })
}

pub fn run_ordinals_for(automation_id: &str) -> Result<Vec<i64>, String> {
    with_store(|store| {
        let mut stmt = store
            .conn
            .prepare("SELECT ordinal FROM runs WHERE automation_id = ?1 ORDER BY ordinal ASC")
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![automation_id], |r| r.get::<_, i64>(0))
            .map_err(map_sql)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(map_sql)?);
        }
        Ok(out)
    })
}

/// Open a second SQLite connection to the same file (tests for busy_timeout).
#[cfg(test)]
pub fn open_aux_connection() -> Result<Connection, String> {
    crate::core::store::sqlite::init()?;
    let path = store_path();
    let conn = Connection::open(&path).map_err(map_sql)?;
    configure(&conn)?;
    Ok(conn)
}
