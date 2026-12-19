//! User-visible latency samples (`perf_samples` in `state.db`).
//!
//! Writes are a single IMMEDIATE transaction: insert then trim the kind to
//! [`PERF_RETENTION_PER_KIND`]. Percentiles use nearest-rank on a sorted copy
//! (never SQL window functions).

use crate::core::store::sqlite;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

/// Keep the newest N rows per `kind`.
pub const PERF_RETENTION_PER_KIND: usize = 500;

const KIND_PANEL_OPEN: &str = "panel_open";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PerfSummaryItem {
    pub kind: String,
    pub count: i64,
    pub p50: i64,
    pub p95: i64,
    pub max: i64,
    pub last_at: i64,
}

fn map_sql(err: rusqlite::Error) -> String {
    err.to_string()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn kind_is_blank(kind: &str) -> bool {
    kind.is_empty() || kind.bytes().all(|b| b.is_ascii_whitespace())
}

/// Additive, idempotent schema for `perf_samples`.
pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS perf_samples (
          id INTEGER PRIMARY KEY,
          kind TEXT NOT NULL,
          duration_ms INTEGER NOT NULL,
          detail TEXT NULL,
          created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_perf_samples_kind_id
          ON perf_samples (kind, id DESC);
        "#,
    )
    .map_err(|e| format!("perf schema: {e}"))?;
    Ok(())
}

/// Nearest-rank percentile on a **sorted** (ascending) slice.
/// `p` is in 1..=100. Empty input yields `None`.
pub fn percentile_nearest_rank(sorted: &[i64], p: u32) -> Option<i64> {
    let n = sorted.len();
    if n == 0 {
        return None;
    }
    let p = p.clamp(1, 100) as usize;
    let rank = (p * n).div_ceil(100).max(1).min(n);
    Some(sorted[rank - 1])
}

fn validate_record(kind: &str, duration_ms: i64) -> Result<(), String> {
    if kind_is_blank(kind) {
        return Err("params.kind string required".into());
    }
    if duration_ms <= 0 {
        return Err("params.durationMs must be > 0".into());
    }
    Ok(())
}

/// Insert one sample and trim this `kind` to the newest 500 rows, in one transaction.
pub fn record(kind: &str, duration_ms: i64, detail: Option<&str>) -> Result<(), String> {
    validate_record(kind, duration_ms)?;
    sqlite::with_conn(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        {
            let mut insert = tx
                .prepare_cached(
                    "INSERT INTO perf_samples (kind, duration_ms, detail, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(map_sql)?;
            insert
                .execute(params![kind, duration_ms, detail, now_ms()])
                .map_err(map_sql)?;
        }
        prune_kind(&tx, kind)?;
        tx.commit().map_err(map_sql)?;
        Ok(())
    })
}

fn prune_kind(conn: &Connection, kind: &str) -> Result<(), String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM perf_samples WHERE kind = ?1",
            params![kind],
            |r| r.get(0),
        )
        .map_err(map_sql)?;
    let keep = PERF_RETENTION_PER_KIND as i64;
    if count > keep {
        let drop_n = count - keep;
        conn.execute(
            "DELETE FROM perf_samples WHERE id IN (
                SELECT id FROM perf_samples
                WHERE kind = ?1
                ORDER BY id ASC
                LIMIT ?2
             )",
            params![kind, drop_n],
        )
        .map_err(map_sql)?;
    }
    Ok(())
}

fn summary_items(
    conn: &Connection,
    kind: Option<&str>,
    since_ms: Option<i64>,
) -> Result<Vec<PerfSummaryItem>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT kind, duration_ms, created_at FROM perf_samples
             WHERE (?1 IS NULL OR kind = ?1)
               AND (?2 IS NULL OR created_at >= ?2)
             ORDER BY kind ASC, id ASC",
        )
        .map_err(map_sql)?;
    let rows = stmt
        .query_map(params![kind, since_ms], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(map_sql)?;

    let mut items: Vec<PerfSummaryItem> = Vec::new();
    let mut current_kind: Option<String> = None;
    let mut durations: Vec<i64> = Vec::new();
    let mut last_at: i64 = 0;

    let flush =
        |kind: String, durations: &mut Vec<i64>, last_at: i64, items: &mut Vec<PerfSummaryItem>| {
            if durations.is_empty() {
                return;
            }
            durations.sort_unstable();
            let count = durations.len() as i64;
            let p50 = percentile_nearest_rank(durations, 50).unwrap_or(0);
            let p95 = percentile_nearest_rank(durations, 95).unwrap_or(0);
            let max = *durations.last().unwrap_or(&0);
            items.push(PerfSummaryItem {
                kind,
                count,
                p50,
                p95,
                max,
                last_at,
            });
            durations.clear();
        };

    for row in rows {
        let (k, duration, created_at) = row.map_err(map_sql)?;
        match current_kind.as_deref() {
            Some(cur) if cur == k => {}
            Some(_) => {
                let finished = current_kind.take().unwrap();
                flush(finished, &mut durations, last_at, &mut items);
                current_kind = Some(k);
                last_at = created_at;
            }
            None => {
                current_kind = Some(k);
                last_at = created_at;
            }
        }
        if created_at > last_at {
            last_at = created_at;
        }
        durations.push(duration);
    }
    if let Some(finished) = current_kind {
        flush(finished, &mut durations, last_at, &mut items);
    }

    items.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.cmp(&b.kind)));
    Ok(items)
}

pub fn summary(kind: Option<&str>, since_ms: Option<i64>) -> Result<Vec<PerfSummaryItem>, String> {
    sqlite::with_conn(|conn| summary_items(conn, kind, since_ms))
}

/// p50 / p95 for `kind = panel_open`. `None` when there are no samples.
pub fn panel_open_percentiles_on(conn: &Connection) -> Result<(Option<i64>, Option<i64>), String> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'perf_samples'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    if exists.is_none() {
        return Ok((None, None));
    }
    let mut stmt = conn
        .prepare("SELECT duration_ms FROM perf_samples WHERE kind = ?1")
        .map_err(map_sql)?;
    let rows = stmt
        .query_map(params![KIND_PANEL_OPEN], |r| r.get::<_, i64>(0))
        .map_err(map_sql)?;
    let mut durations = Vec::new();
    for row in rows {
        durations.push(row.map_err(map_sql)?);
    }
    if durations.is_empty() {
        return Ok((None, None));
    }
    durations.sort_unstable();
    Ok((
        percentile_nearest_rank(&durations, 50),
        percentile_nearest_rank(&durations, 95),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::store::sqlite;
    use rusqlite::Connection;
    use std::env;
    use std::fs;

    fn with_temp_data<R>(name: &str, f: impl FnOnce(&std::path::Path) -> R) -> R {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!(
            "qb-perf-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        sqlite::reset_for_tests();
        let out = f(&tmp);
        sqlite::reset_for_tests();
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
        out
    }

    fn count_kind(tmp: &std::path::Path, kind: &str) -> i64 {
        let conn = Connection::open(tmp.join("state.db")).unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM perf_samples WHERE kind = ?1",
            params![kind],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn percentile_empty_is_none() {
        assert_eq!(percentile_nearest_rank(&[], 50), None);
        assert_eq!(percentile_nearest_rank(&[], 95), None);
    }

    #[test]
    fn percentile_single_sample() {
        let s = [42];
        assert_eq!(percentile_nearest_rank(&s, 50), Some(42));
        assert_eq!(percentile_nearest_rank(&s, 95), Some(42));
    }

    #[test]
    fn percentile_even_count_nearest_rank() {
        // n=4: p50 rank = ceil(2.0) = 2 → 20; p95 rank = ceil(3.8) = 4 → 40
        let s = [10, 20, 30, 40];
        assert_eq!(percentile_nearest_rank(&s, 50), Some(20));
        assert_eq!(percentile_nearest_rank(&s, 95), Some(40));
    }

    #[test]
    fn percentile_hundred_samples() {
        let s: Vec<i64> = (1..=100).collect();
        // n=100: p50 rank = 50 → 50; p95 rank = 95 → 95
        assert_eq!(percentile_nearest_rank(&s, 50), Some(50));
        assert_eq!(percentile_nearest_rank(&s, 95), Some(95));
    }

    #[test]
    fn migration_is_idempotent() {
        with_temp_data("migrate", |tmp| {
            sqlite::init().unwrap();
            sqlite::reset_for_tests();
            sqlite::init().unwrap();

            let conn = Connection::open(tmp.join("state.db")).unwrap();
            let schema: String = conn
                .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(schema, sqlite::SCHEMA_VERSION);
            let tables: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'perf_samples'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tables, 1);
            let indexes: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_perf_samples_kind_id'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(indexes, 1);

            // Simulate a schema-4 database that predates perf_samples.
            conn.execute_batch(
                "DROP TABLE IF EXISTS perf_samples;
                 UPDATE meta SET value = '4' WHERE key = 'schema';",
            )
            .unwrap();
            drop(conn);
            sqlite::reset_for_tests();
            sqlite::init().unwrap();
            let conn = Connection::open(tmp.join("state.db")).unwrap();
            let schema_after: String = conn
                .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(schema_after, sqlite::SCHEMA_VERSION);
            let tables_after: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'perf_samples'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tables_after, 1);

            // Re-apply additive DDL on an already-migrated connection.
            ensure_schema(&conn).unwrap();
            ensure_schema(&conn).unwrap();
            let tables2: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'perf_samples'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tables2, 1);
        });
    }

    #[test]
    fn retains_newest_500_per_kind() {
        with_temp_data("retain", |tmp| {
            sqlite::init().unwrap();
            for i in 1..=501 {
                record("panel_open", i, None).unwrap();
            }
            record("first_paint", 12, Some("tab")).unwrap();
            assert_eq!(count_kind(tmp, "panel_open"), 500);
            assert_eq!(count_kind(tmp, "first_paint"), 1);

            let conn = Connection::open(tmp.join("state.db")).unwrap();
            let min_kept: i64 = conn
                .query_row(
                    "SELECT MIN(duration_ms) FROM perf_samples WHERE kind = 'panel_open'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            let max_kept: i64 = conn
                .query_row(
                    "SELECT MAX(duration_ms) FROM perf_samples WHERE kind = 'panel_open'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            // Oldest sample (duration 1) was dropped; newest 500 remain (2..=501).
            assert_eq!(min_kept, 2);
            assert_eq!(max_kept, 501);
        });
    }

    #[test]
    fn rejects_invalid_record_params() {
        with_temp_data("invalid", |_| {
            sqlite::init().unwrap();
            let empty = record("", 10, None).unwrap_err();
            assert!(empty.contains("kind"), "{empty}");
            let blank = record("   ", 10, None).unwrap_err();
            assert!(blank.contains("kind"), "{blank}");
            let zero = record("panel_open", 0, None).unwrap_err();
            assert!(zero.contains("durationMs"), "{zero}");
            let neg = record("panel_open", -3, None).unwrap_err();
            assert!(neg.contains("durationMs"), "{neg}");
        });
    }

    #[test]
    fn summary_groups_and_filters() {
        with_temp_data("summary", |_| {
            sqlite::init().unwrap();
            record("panel_open", 10, None).unwrap();
            record("panel_open", 30, None).unwrap();
            record("panel_open", 20, None).unwrap();
            record("first_paint", 5, None).unwrap();
            let all = summary(None, None).unwrap();
            assert_eq!(all.len(), 2);
            assert_eq!(all[0].kind, "panel_open");
            assert_eq!(all[0].count, 3);
            assert_eq!(all[0].max, 30);
            assert_eq!(all[0].p50, 20);
            let one = summary(Some("first_paint"), None).unwrap();
            assert_eq!(one.len(), 1);
            assert_eq!(one[0].count, 1);
            assert_eq!(one[0].p50, 5);
        });
    }
}
