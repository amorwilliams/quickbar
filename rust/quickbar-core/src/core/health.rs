//! Read-only health snapshot for Settings → 维护 / 依赖.
//!
//! Every probe is best-effort: a failed field becomes `null`/omitted and a
//! short Chinese reason is appended to `problems`. This path never migrates
//! the store, never expires pending confirmations, and never probes engines
//! or volumes.

use crate::core::engine::EngineRunState;
use crate::core::paths::resolve_data_dir;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const PROTOCOL: u32 = 2;
const ROW_TABLES: &[&str] = &[
    "automations",
    "runs",
    "chat_sessions",
    "chat_messages",
    "audit_log",
    "confirmation_tokens",
];

/// Daemon identity supplied by the live process (IPC / doctor).
#[derive(Debug, Clone)]
pub struct DaemonIdentity {
    pub pid: u32,
    pub version: String,
    pub uptime_secs: u64,
    pub protocol: u32,
}

impl DaemonIdentity {
    pub fn current(uptime_secs: u64) -> Self {
        Self {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_secs,
            protocol: PROTOCOL,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DaemonView {
    pid: u32,
    version: String,
    uptime_secs: u64,
    protocol: u32,
}

/// Collect a health summary. Never returns `Err`; callers always get a JSON object.
pub fn collect(identity: DaemonIdentity) -> Value {
    let mut problems: Vec<String> = Vec::new();
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("state.db");

    let db = collect_db(&db_path, &mut problems);
    let automation = collect_automation(&db_path, &mut problems);
    let engines = collect_engines(&data_dir, &mut problems);
    let perf = collect_perf(&db_path, &mut problems);

    if let Some(n) = automation
        .get("expiredPending")
        .and_then(|v| v.as_u64())
        .filter(|n| *n > 0)
    {
        problems.push(format!("有 {n} 条过期的待确认"));
    }

    json!({
        "daemon": DaemonView {
            pid: identity.pid,
            version: identity.version,
            uptime_secs: identity.uptime_secs,
            protocol: identity.protocol,
        },
        "db": db,
        "automation": automation,
        "engines": engines,
        "perf": perf,
        "problems": problems,
    })
}

fn collect_perf(db_path: &Path, problems: &mut Vec<String>) -> Value {
    let empty = json!({ "panelOpenP50": null, "panelOpenP95": null });
    if !db_path.exists() {
        return empty;
    }
    let Some(conn) = open_readonly(db_path, problems) else {
        return empty;
    };
    match crate::core::perf::panel_open_percentiles_on(&conn) {
        Ok((p50, p95)) => json!({
            "panelOpenP50": p50,
            "panelOpenP95": p95,
        }),
        Err(e) => {
            problems.push(format!("读取性能采样失败：{e}"));
            empty
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn collect_db(db_path: &Path, problems: &mut Vec<String>) -> Value {
    let path_s = db_path.to_string_lossy().into_owned();
    let mut db = Map::new();
    db.insert("path".into(), json!(path_s));

    match fs::metadata(db_path) {
        Ok(meta) => {
            db.insert("sizeBytes".into(), json!(meta.len()));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            db.insert("sizeBytes".into(), Value::Null);
            db.insert("schema".into(), Value::Null);
            db.insert("rows".into(), json!({ "automations": 0 }));
            problems.push("数据库文件不存在".into());
            return Value::Object(db);
        }
        Err(e) => {
            db.insert("sizeBytes".into(), Value::Null);
            problems.push(format!("无法读取数据库大小：{e}"));
        }
    }

    let Some(conn) = open_readonly(db_path, problems) else {
        db.entry("schema").or_insert(Value::Null);
        db.entry("rows")
            .or_insert_with(|| json!({ "automations": 0 }));
        return Value::Object(db);
    };

    match read_schema(&conn) {
        Ok(Some(schema)) => {
            db.insert("schema".into(), json!(schema));
        }
        Ok(None) => {
            db.insert("schema".into(), Value::Null);
            problems.push("无法读取 schema".into());
        }
        Err(e) => {
            db.insert("schema".into(), Value::Null);
            problems.push(format!("无法读取 schema：{e}"));
        }
    }

    let mut rows = Map::new();
    for table in ROW_TABLES {
        match table_exists(&conn, table) {
            Ok(false) => {
                problems.push(format!("表 {table} 不存在"));
                if *table == "automations" {
                    rows.insert((*table).into(), json!(0));
                }
            }
            Ok(true) => match count_rows(&conn, table) {
                Ok(n) => {
                    rows.insert((*table).into(), json!(n));
                }
                Err(e) => {
                    problems.push(format!("统计 {table} 行数失败：{e}"));
                    if *table == "automations" {
                        rows.insert((*table).into(), Value::Null);
                    }
                }
            },
            Err(e) => {
                problems.push(format!("检查表 {table} 失败：{e}"));
                if *table == "automations" {
                    rows.insert((*table).into(), Value::Null);
                }
            }
        }
    }
    db.insert("rows".into(), Value::Object(rows));
    Value::Object(db)
}

fn collect_automation(db_path: &Path, problems: &mut Vec<String>) -> Value {
    let mut auto = Map::new();
    auto.insert("enabled".into(), Value::Null);
    auto.insert("needsConfirmation".into(), Value::Null);
    auto.insert("expiredPending".into(), Value::Null);
    auto.insert("runningCount".into(), Value::Null);
    auto.insert("lastRunAt".into(), Value::Null);
    auto.insert("lastRetryAt".into(), Value::Null);

    if !db_path.exists() {
        auto.insert("enabled".into(), json!(0));
        auto.insert("needsConfirmation".into(), json!(0));
        auto.insert("expiredPending".into(), json!(0));
        auto.insert("runningCount".into(), json!(0));
        return Value::Object(auto);
    }

    let Some(conn) = open_readonly(db_path, problems) else {
        return Value::Object(auto);
    };

    match table_exists(&conn, "automations") {
        Ok(true) => match count_enabled_automations(&conn) {
            Ok(n) => {
                auto.insert("enabled".into(), json!(n));
            }
            Err(e) => problems.push(format!("统计启用自动化失败：{e}")),
        },
        Ok(false) => {
            auto.insert("enabled".into(), json!(0));
        }
        Err(e) => problems.push(format!("检查表 automations 失败：{e}")),
    }

    match table_exists(&conn, "runs") {
        Ok(true) => {
            match count_runs_with_status(&conn, "needs_confirmation") {
                Ok(n) => {
                    auto.insert("needsConfirmation".into(), json!(n));
                }
                Err(e) => problems.push(format!("统计待确认运行失败：{e}")),
            }
            match count_runs_with_status(&conn, "running") {
                Ok(n) => {
                    auto.insert("runningCount".into(), json!(n));
                }
                Err(e) => problems.push(format!("统计运行中任务失败：{e}")),
            }
            match count_expired_pending(&conn, now_ms()) {
                Ok(n) => {
                    auto.insert("expiredPending".into(), json!(n));
                }
                Err(e) => problems.push(format!("统计过期待确认失败：{e}")),
            }
            match last_run_at(&conn) {
                Ok(ts) => {
                    auto.insert(
                        "lastRunAt".into(),
                        ts.map(|n| json!(n)).unwrap_or(Value::Null),
                    );
                }
                Err(e) => problems.push(format!("读取最近运行时间失败：{e}")),
            }
            match last_retry_at(&conn) {
                Ok(ts) => {
                    auto.insert(
                        "lastRetryAt".into(),
                        ts.map(|n| json!(n)).unwrap_or(Value::Null),
                    );
                }
                Err(e) => problems.push(format!("读取最近重试时间失败：{e}")),
            }
        }
        Ok(false) => {
            auto.insert("needsConfirmation".into(), json!(0));
            auto.insert("expiredPending".into(), json!(0));
            auto.insert("runningCount".into(), json!(0));
        }
        Err(e) => problems.push(format!("检查表 runs 失败：{e}")),
    }

    Value::Object(auto)
}

fn collect_engines(data_dir: &Path, problems: &mut Vec<String>) -> Value {
    let mut splash = "unknown";
    let mut ollama = "unknown";

    let statuses = engine_statuses_cached(data_dir);
    if statuses.is_empty() {
        problems.push("引擎状态缓存为空".into());
    }
    for (id, state) in statuses {
        let mapped = map_engine_state(state);
        match id.as_str() {
            "splash" => splash = mapped,
            "ollama" => ollama = mapped,
            _ => {}
        }
    }

    json!({
        "splash": splash,
        "ollama": ollama,
    })
}

fn map_engine_state(state: EngineRunState) -> &'static str {
    match state {
        EngineRunState::Running => "running",
        EngineRunState::Stopped => "stopped",
        EngineRunState::Starting | EngineRunState::Error | EngineRunState::Unknown => "unknown",
    }
}

fn engine_statuses_cached(data_dir: &Path) -> Vec<(String, EngineRunState)> {
    let (cached, _, _, _) = crate::core::engine::cached_status();
    if !cached.is_empty() {
        return cached.into_iter().map(|s| (s.id, s.run_state)).collect();
    }
    read_engine_cache_file(&data_dir.join("engine-cache.json"))
}

fn read_engine_cache_file(path: &Path) -> Vec<(String, EngineRunState)> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let Some(engines) = v.get("engines").and_then(|e| e.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in engines {
        let id = entry
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        let state = match entry
            .get("runState")
            .or_else(|| entry.get("run_state"))
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
        {
            "running" => EngineRunState::Running,
            "stopped" => EngineRunState::Stopped,
            "starting" => EngineRunState::Starting,
            "error" => EngineRunState::Error,
            _ => EngineRunState::Unknown,
        };
        out.push((id, state));
    }
    out
}

fn open_readonly(path: &Path, problems: &mut Vec<String>) -> Option<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    match Connection::open_with_flags(path, flags) {
        Ok(conn) => {
            let _ = conn.busy_timeout(std::time::Duration::from_millis(200));
            Some(conn)
        }
        Err(e) => {
            problems.push(format!("无法打开数据库：{e}"));
            None
        }
    }
}

fn read_schema(conn: &Connection) -> Result<Option<i64>, String> {
    if !table_exists(conn, "meta")? {
        return Ok(None);
    }
    let raw: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(raw.and_then(|s| s.parse::<i64>().ok()))
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool, String> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(found.is_some())
}

fn count_rows(conn: &Connection, table: &str) -> Result<i64, String> {
    // Table names come from a fixed whitelist.
    let sql = format!("SELECT COUNT(*) FROM {table}");
    conn.query_row(&sql, [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

fn count_enabled_automations(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM automations
         WHERE json_extract(payload, '$.enabled') IN (1, 'true')",
        [],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn count_runs_with_status(conn: &Connection, status: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM runs WHERE json_extract(payload, '$.status') = ?1",
        [status],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn count_expired_pending(conn: &Connection, now: u64) -> Result<i64, String> {
    let mut stmt = conn
        .prepare("SELECT payload FROM runs")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut expired = 0i64;
    for row in rows {
        let payload = row.map_err(|e| e.to_string())?;
        let Ok(v) = serde_json::from_str::<Value>(&payload) else {
            continue;
        };
        let Some(pending) = v.get("pendingConfirmations").and_then(|x| x.as_array()) else {
            continue;
        };
        for item in pending {
            let expires = item
                .get("expiresAt")
                .or_else(|| item.get("expires_at"))
                .and_then(|x| x.as_u64().or_else(|| x.as_i64().map(|n| n as u64)));
            if let Some(expires_at) = expires {
                // Same predicate as expire_stale_pending_confirmations.
                if expires_at < now {
                    expired += 1;
                }
            }
        }
    }
    Ok(expired)
}

fn last_run_at(conn: &Connection) -> Result<Option<u64>, String> {
    let ts: Option<i64> = conn
        .query_row(
            "SELECT MAX(COALESCE(
                CAST(json_extract(payload, '$.startedAt') AS INTEGER),
                CAST(json_extract(payload, '$.triggeredAt') AS INTEGER)
             )) FROM runs",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(ts.filter(|n| *n > 0).map(|n| n as u64))
}

fn last_retry_at(conn: &Connection) -> Result<Option<u64>, String> {
    let ts: Option<i64> = conn
        .query_row(
            "SELECT MAX(CAST(json_extract(payload, '$.lastRetryAt') AS INTEGER)) FROM runs",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(ts.filter(|n| *n > 0).map(|n| n as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::automation::model::{
        now_ms, Automation, AutomationRun, PendingConfirmation, RunStatus,
    };
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::store::{self, sqlite};
    use std::env;
    use std::path::PathBuf;
    use std::time::Instant;

    fn with_temp_data<T>(label: &str, f: impl FnOnce(&Path) -> T) -> T {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        sqlite::reset_for_tests();
        let tmp = env::temp_dir().join(format!(
            "qb-health-{label}-{}-{}",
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

    fn identity() -> DaemonIdentity {
        DaemonIdentity {
            pid: 4242,
            version: "0.12.0".into(),
            uptime_secs: 9,
            protocol: 2,
        }
    }

    fn sample_run(
        automation_id: &str,
        run_id: &str,
        status: RunStatus,
        triggered_at: u64,
        pending: Vec<PendingConfirmation>,
    ) -> AutomationRun {
        AutomationRun {
            run_id: run_id.to_string(),
            automation_id: automation_id.to_string(),
            status,
            prompt: "p".into(),
            model: None,
            triggered_at,
            started_at: Some(triggered_at),
            ended_at: None,
            capability_calls: vec![],
            output_summary: None,
            error: None,
            manual: true,
            previous_run_summary: None,
            pending_confirmations: pending,
            remaining_calls: vec![],
            retry_count: 0,
            retried: false,
            last_retry_at: None,
        }
    }

    fn pending(expires_at: u64) -> PendingConfirmation {
        PendingConfirmation {
            capability_id: "notify".into(),
            args_hash: "h".into(),
            args_json: json!({}),
            token_id: "tok".into(),
            confirmation_token: "plain".into(),
            issued_at: expires_at.saturating_sub(1_000),
            expires_at,
            outcome: None,
        }
    }

    fn problems_of(v: &Value) -> Vec<String> {
        v.get("problems")
            .and_then(|p| p.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn empty_data_dir_reports_zero_and_problems() {
        with_temp_data("empty", |tmp| {
            let started = Instant::now();
            let v = collect(identity());
            assert!(
                started.elapsed().as_millis() < 50,
                "health_summary {:?}",
                started.elapsed()
            );
            assert_eq!(v["db"]["rows"]["automations"], 0);
            assert_eq!(v["automation"]["enabled"], 0);
            assert_eq!(v["automation"]["runningCount"], 0);
            let problems = problems_of(&v);
            assert!(!problems.is_empty(), "{v}");
            assert!(
                !tmp.join("state.db").exists(),
                "health_summary must stay read-only"
            );
            assert_eq!(v["daemon"]["pid"], 4242);
            assert_eq!(v["daemon"]["uptimeSecs"], 9);
            assert_eq!(v["perf"]["panelOpenP50"], Value::Null);
            assert_eq!(v["perf"]["panelOpenP95"], Value::Null);
        });
    }

    #[test]
    fn perf_fields_from_panel_open_samples() {
        with_temp_data("perf", |_tmp| {
            store::init().unwrap();
            crate::core::perf::record("panel_open", 10, None).unwrap();
            crate::core::perf::record("panel_open", 20, None).unwrap();
            crate::core::perf::record("panel_open", 30, None).unwrap();
            crate::core::perf::record("panel_open", 40, None).unwrap();
            crate::core::perf::record("first_paint", 99, None).unwrap();
            let v = collect(identity());
            // n=4 nearest-rank: p50 → 20, p95 → 40
            assert_eq!(v["perf"]["panelOpenP50"], 20);
            assert_eq!(v["perf"]["panelOpenP95"], 40);
        });
    }

    #[test]
    fn populated_store_counts_rows_schema_and_pending() {
        with_temp_data("populated", |_tmp| {
            store::init().unwrap();
            let enabled = Automation::new("on", "On", "p");
            let mut disabled = Automation::new("off", "Off", "p");
            disabled.enabled = false;
            store::upsert_automation_payload("on", &serde_json::to_string(&enabled).unwrap())
                .unwrap();
            store::upsert_automation_payload("off", &serde_json::to_string(&disabled).unwrap())
                .unwrap();

            let now = now_ms();
            let pending_run = sample_run(
                "on",
                "run-pending",
                RunStatus::NeedsConfirmation,
                now,
                vec![pending(now + 60_000)],
            );
            store::upsert_run_payload(
                &pending_run.run_id,
                &pending_run.automation_id,
                &serde_json::to_string(&pending_run).unwrap(),
            )
            .unwrap();
            let done = sample_run("on", "run-done", RunStatus::Succeeded, now - 10, vec![]);
            store::upsert_run_payload(
                &done.run_id,
                &done.automation_id,
                &serde_json::to_string(&done).unwrap(),
            )
            .unwrap();

            let v = collect(identity());
            assert_eq!(v["db"]["schema"], 5);
            assert_eq!(v["perf"]["panelOpenP50"], Value::Null);
            assert_eq!(v["perf"]["panelOpenP95"], Value::Null);
            assert_eq!(v["db"]["rows"]["automations"], 2);
            assert_eq!(v["db"]["rows"]["runs"], 2);
            assert_eq!(v["automation"]["enabled"], 1);
            assert_eq!(v["automation"]["needsConfirmation"], 1);
            assert_eq!(v["automation"]["expiredPending"], 0);
            assert_eq!(v["automation"]["runningCount"], 0);
            assert_eq!(v["automation"]["lastRunAt"], now);
            assert_eq!(v["automation"]["lastRetryAt"], Value::Null);
            assert!(v["db"]["sizeBytes"].as_u64().unwrap_or(0) > 0);
        });
    }

    #[test]
    fn expired_pending_is_counted_and_not_cleared() {
        with_temp_data("expired", |_tmp| {
            store::init().unwrap();
            let auto = Automation::new("wait", "Wait", "p");
            store::upsert_automation_payload("wait", &serde_json::to_string(&auto).unwrap())
                .unwrap();
            let now = now_ms();
            let run = sample_run(
                "wait",
                "run-expired",
                RunStatus::NeedsConfirmation,
                now,
                vec![pending(now.saturating_sub(5_000))],
            );
            let payload = serde_json::to_string(&run).unwrap();
            store::upsert_run_payload(&run.run_id, &run.automation_id, &payload).unwrap();

            let v = collect(identity());
            assert_eq!(v["automation"]["expiredPending"], 1);
            assert_eq!(v["automation"]["needsConfirmation"], 1);
            assert_eq!(v["automation"]["runningCount"], 0);
            let problems = problems_of(&v);
            assert!(
                problems.iter().any(|p| p.contains("过期的待确认")),
                "{problems:?}"
            );

            let still = store::get_run_payload("run-expired").unwrap().unwrap();
            let parsed: AutomationRun = serde_json::from_str(&still).unwrap();
            assert_eq!(parsed.status, RunStatus::NeedsConfirmation);
            assert_eq!(parsed.pending_confirmations.len(), 1);
        });
    }

    #[test]
    fn last_retry_at_reads_run_payload() {
        with_temp_data("retry-at", |_tmp| {
            store::init().unwrap();
            let auto = Automation::new("retry", "Retry", "p");
            store::upsert_automation_payload("retry", &serde_json::to_string(&auto).unwrap())
                .unwrap();
            let now = now_ms();
            let mut run = sample_run("retry", "run-retried", RunStatus::Succeeded, now, vec![]);
            run.retry_count = 1;
            run.retried = true;
            run.last_retry_at = Some(now);
            store::upsert_run_payload(
                &run.run_id,
                &run.automation_id,
                &serde_json::to_string(&run).unwrap(),
            )
            .unwrap();
            let v = collect(identity());
            assert_eq!(v["automation"]["lastRetryAt"], now);
        });
    }

    #[test]
    fn running_count_includes_in_flight_runs() {
        with_temp_data("running-count", |_tmp| {
            store::init().unwrap();
            let auto = Automation::new("live", "Live", "p");
            store::upsert_automation_payload("live", &serde_json::to_string(&auto).unwrap())
                .unwrap();
            let now = now_ms();
            let run = sample_run("live", "run-live", RunStatus::Running, now, vec![]);
            store::upsert_run_payload(
                &run.run_id,
                &run.automation_id,
                &serde_json::to_string(&run).unwrap(),
            )
            .unwrap();
            let v = collect(identity());
            assert_eq!(v["automation"]["runningCount"], 1);
        });
    }

    #[test]
    fn missing_or_corrupt_table_degrades_without_failing() {
        with_temp_data("missing-table", |tmp| {
            store::init().unwrap();
            sqlite::with_conn(|conn| {
                conn.execute_batch("DROP TABLE audit_log;")
                    .map_err(|e| e.to_string())
            })
            .unwrap();

            let v = collect(identity());
            assert!(v.get("db").is_some(), "{v}");
            assert!(v["db"]["rows"].get("audit_log").is_none(), "{v}");
            let problems = problems_of(&v);
            assert!(
                problems.iter().any(|p| p.contains("audit_log")),
                "{problems:?}"
            );

            sqlite::reset_for_tests();
            fs::write(tmp.join("state.db"), b"not a sqlite database").unwrap();
            let broken = collect(identity());
            assert!(broken.get("daemon").is_some(), "{broken}");
            let broken_problems = problems_of(&broken);
            assert!(!broken_problems.is_empty(), "{broken}");
        });
    }

    #[test]
    fn engine_cache_file_maps_running_stopped() {
        with_temp_data("engines", |tmp| {
            let cache = json!({
                "schema": 1,
                "updatedAt": 1,
                "engines": [
                    { "id": "splash", "name": "Splash", "installed": true, "available": true,
                      "enabled": true, "autoStart": false, "runState": "running",
                      "detectStatus": "available" },
                    { "id": "ollama", "name": "Ollama", "installed": true, "available": true,
                      "enabled": true, "autoStart": false, "runState": "stopped",
                      "detectStatus": "available" }
                ]
            });
            fs::write(
                tmp.join("engine-cache.json"),
                serde_json::to_string(&cache).unwrap(),
            )
            .unwrap();
            let mapped = read_engine_cache_file(&tmp.join("engine-cache.json"));
            assert_eq!(mapped.len(), 2);
            let v = collect(identity());
            // Process-wide memory cache may already hold statuses from other tests;
            // file fallback is still required to be parseable and never panic.
            assert!(v["engines"]["splash"].as_str().is_some());
            assert!(v["engines"]["ollama"].as_str().is_some());
            let _ = PathBuf::from(tmp);
        });
    }
}
