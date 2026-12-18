//! Engine probe/models cache — memory + durable `<data>/engine-cache.json`.
//!
//! Settings / IPC stay cache-first: reads never block on Splash/Ollama probes.
//! Daemon boot loads disk into memory, then a background scan refreshes and
//! atomically rewrites the file (schema-versioned).

use super::types::{EngineModel, EngineStatus};
use crate::core::paths::resolve_data_dir;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Bump when on-disk shape changes incompatibly; older files are ignored.
pub const CACHE_SCHEMA: u32 = 1;

/// Soft freshness window for `stale` / background re-probe (not for boot).
pub const STALE_AFTER: Duration = Duration::from_secs(5 * 60);

const CACHE_FILE: &str = "engine-cache.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskEngineEntry {
    /// Full probe snapshot (id/name/available/runState/version/…).
    #[serde(flatten)]
    pub status: EngineStatus,
    /// Installed / listed models for this engine.
    #[serde(default)]
    pub models: Vec<EngineModel>,
    /// Last probe/list error for this engine (volume missing, timeout, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskEngineCache {
    pub schema: u32,
    /// Unix epoch milliseconds when this snapshot was written.
    pub updated_at: u64,
    #[serde(default)]
    pub engines: Vec<DiskEngineEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Default for DiskEngineCache {
    fn default() -> Self {
        Self {
            schema: CACHE_SCHEMA,
            updated_at: 0,
            engines: Vec::new(),
            last_error: None,
        }
    }
}

#[derive(Debug, Default, Clone)]
struct EnginesCache {
    statuses: Vec<EngineStatus>,
    models: HashMap<String, Vec<EngineModel>>,
    /// Per-engine error strings (volume unavailable, list failure, …).
    engine_errors: HashMap<String, String>,
    /// Wall-clock ms of last successful store (also written to disk).
    updated_at_ms: Option<u64>,
    /// Monotonic mark used for soft freshness within this process.
    fetched_at: Option<Instant>,
    last_error: Option<String>,
}

struct State {
    cache: EnginesCache,
    refreshing: AtomicBool,
    /// Optional override for tests (`set_cache_path_override`).
    path_override: Option<PathBuf>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        let mut cache = EnginesCache::default();
        // Best-effort load so restart paints last snapshot immediately.
        if let Some(disk) = load_disk_file(&default_cache_path()) {
            apply_disk_to_memory(&mut cache, &disk);
        }
        Mutex::new(State {
            cache,
            refreshing: AtomicBool::new(false),
            path_override: None,
        })
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn default_cache_path() -> PathBuf {
    resolve_data_dir().join(CACHE_FILE)
}

fn cache_path_locked(guard: &State) -> PathBuf {
    guard
        .path_override
        .clone()
        .unwrap_or_else(default_cache_path)
}

/// Serializes tests that mutate the process-wide engine cache.
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Test helper: redirect durable cache file (also clears memory).
#[cfg(test)]
pub fn set_cache_path_override(path: Option<PathBuf>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.path_override = path;
    guard.cache = EnginesCache::default();
    guard.refreshing.store(false, Ordering::SeqCst);
}

#[cfg(test)]
pub fn cache_file_path() -> PathBuf {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    cache_path_locked(&guard)
}

fn age_ok(cache: &EnginesCache) -> bool {
    if let Some(t) = cache.fetched_at {
        return t.elapsed() < STALE_AFTER;
    }
    if let Some(ms) = cache.updated_at_ms {
        let now = now_ms();
        if now >= ms {
            return Duration::from_millis(now - ms) < STALE_AFTER;
        }
    }
    false
}

fn apply_disk_to_memory(cache: &mut EnginesCache, disk: &DiskEngineCache) {
    let mut statuses = Vec::with_capacity(disk.engines.len());
    let mut models = HashMap::new();
    let mut engine_errors = HashMap::new();
    for entry in &disk.engines {
        statuses.push(entry.status.clone());
        if !entry.models.is_empty() {
            models.insert(entry.status.id.clone(), entry.models.clone());
        }
        if let Some(err) = &entry.error {
            engine_errors.insert(entry.status.id.clone(), err.clone());
        }
    }
    cache.statuses = statuses;
    cache.models = models;
    cache.engine_errors = engine_errors;
    cache.updated_at_ms = Some(disk.updated_at);
    cache.last_error = disk.last_error.clone();
    // Approximate monotonic freshness from wall clock so soft stale works after load.
    if disk.updated_at > 0 {
        let now = now_ms();
        if now >= disk.updated_at {
            let age = Duration::from_millis(now - disk.updated_at);
            if age < STALE_AFTER {
                cache.fetched_at = Instant::now().checked_sub(age);
            } else {
                cache.fetched_at = Some(Instant::now() - STALE_AFTER);
            }
        } else {
            cache.fetched_at = Some(Instant::now());
        }
    } else {
        cache.fetched_at = None;
    }
}

fn memory_to_disk(cache: &EnginesCache) -> DiskEngineCache {
    let engines = cache
        .statuses
        .iter()
        .map(|status| DiskEngineEntry {
            models: cache
                .models
                .get(&status.id)
                .cloned()
                .unwrap_or_default(),
            error: cache.engine_errors.get(&status.id).cloned(),
            status: status.clone(),
        })
        .collect();
    DiskEngineCache {
        schema: CACHE_SCHEMA,
        updated_at: cache.updated_at_ms.unwrap_or_else(now_ms),
        engines,
        last_error: cache.last_error.clone(),
    }
}

fn load_disk_file(path: &Path) -> Option<DiskEngineCache> {
    let raw = fs::read_to_string(path).ok()?;
    parse_disk_cache(&raw)
}

/// Parse durable cache; rejects wrong schema / corrupt JSON.
pub fn parse_disk_cache(raw: &str) -> Option<DiskEngineCache> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let schema = v.get("schema").and_then(|s| s.as_u64())? as u32;
    if schema != CACHE_SCHEMA {
        return None;
    }
    serde_json::from_value(v).ok()
}

/// Atomic write: temp file in same directory + rename.
pub fn write_disk_cache_atomic(path: &Path, disk: &DiskEngineCache) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(disk).map_err(|e| e.to_string())?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn persist_locked(guard: &State) {
    let disk = memory_to_disk(&guard.cache);
    let path = cache_path_locked(guard);
    let _ = write_disk_cache_atomic(&path, &disk);
}

/// Reload from disk into memory (used by tests / explicit recovery).
#[cfg(test)]
pub fn load_from_disk() -> bool {
    let path = {
        let guard = state().lock().unwrap_or_else(|e| e.into_inner());
        cache_path_locked(&guard)
    };
    let Some(disk) = load_disk_file(&path) else {
        return false;
    };
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    apply_disk_to_memory(&mut guard.cache, &disk);
    true
}

/// Snapshot: statuses, last_error, fresh (within STALE_AFTER), updated_at_ms.
pub fn cached_status() -> (Vec<EngineStatus>, Option<String>, bool, Option<u64>) {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    let fresh = age_ok(&guard.cache);
    (
        guard.cache.statuses.clone(),
        guard.cache.last_error.clone(),
        fresh,
        guard.cache.updated_at_ms,
    )
}

pub fn cached_models(engine_id: &str) -> Option<Vec<EngineModel>> {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.models.get(engine_id).cloned()
}

#[cfg(test)]
pub fn cached_engine_error(engine_id: &str) -> Option<String> {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.engine_errors.get(engine_id).cloned()
}

#[cfg(test)]
pub fn store_status(statuses: Vec<EngineStatus>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.statuses = statuses;
    guard.cache.updated_at_ms = Some(now_ms());
    guard.cache.fetched_at = Some(Instant::now());
    guard.cache.last_error = None;
    persist_locked(&guard);
}

pub fn store_models(engine_id: &str, models: Vec<EngineModel>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.models.insert(engine_id.to_string(), models);
    guard.cache.engine_errors.remove(engine_id);
    if guard.cache.updated_at_ms.is_none() {
        guard.cache.updated_at_ms = Some(now_ms());
    }
    if guard.cache.fetched_at.is_none() {
        guard.cache.fetched_at = Some(Instant::now());
    }
    persist_locked(&guard);
}

#[cfg(test)]
pub fn store_engine_error(engine_id: &str, err: String) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.engine_errors.insert(engine_id.to_string(), err);
    guard.cache.updated_at_ms = Some(now_ms());
    guard.cache.fetched_at = Some(Instant::now());
    persist_locked(&guard);
}

/// Replace the whole snapshot (statuses + models + errors) and persist once.
pub fn store_snapshot(
    statuses: Vec<EngineStatus>,
    models: HashMap<String, Vec<EngineModel>>,
    engine_errors: HashMap<String, String>,
    last_error: Option<String>,
) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.statuses = statuses;
    guard.cache.models = models;
    guard.cache.engine_errors = engine_errors;
    guard.cache.last_error = last_error;
    guard.cache.updated_at_ms = Some(now_ms());
    guard.cache.fetched_at = Some(Instant::now());
    persist_locked(&guard);
}

pub fn invalidate() {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache = EnginesCache::default();
    // Leave durable file in place until the next successful store so a crashed
    // refresh still leaves the previous restart-friendly snapshot.
}

/// Drop in-memory snapshot only (keeps durable file for reload tests).
#[cfg(test)]
pub fn clear_memory() {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache = EnginesCache::default();
    guard.refreshing.store(false, Ordering::SeqCst);
}

/// Drop memory + delete durable file (tests).
#[cfg(test)]
pub fn clear_all() {
    let path = {
        let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
        let path = cache_path_locked(&guard);
        guard.cache = EnginesCache::default();
        guard.refreshing.store(false, Ordering::SeqCst);
        path
    };
    let _ = fs::remove_file(path);
}

pub fn begin_refresh() -> bool {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    !guard.refreshing.swap(true, Ordering::SeqCst)
}

pub fn end_refresh() {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.refreshing.store(false, Ordering::SeqCst);
}

pub fn is_refreshing() -> bool {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.refreshing.load(Ordering::SeqCst)
}

pub fn is_stale() -> bool {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    !age_ok(&guard.cache) || guard.cache.statuses.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::types::{EngineDetectStatus, EngineRunState};

    fn sample_status(id: &str) -> EngineStatus {
        EngineStatus {
            id: id.into(),
            name: id.to_uppercase(),
            installed: true,
            available: true,
            enabled: true,
            auto_start: false,
            run_state: EngineRunState::Running,
            detect_status: EngineDetectStatus::Available,
            command_path: None,
            version: Some("1.0".into()),
            port: 11434,
            base_url: None,
            current_model: None,
            model_count: Some(1),
            detail: None,
            placeholder: false,
            logs_path: None,
            icon: None,
            docs_url: None,
            badges: vec![],
            capabilities: None,
            config_fields: None,
            diagnostics: String::new(),
        }
    }

    fn sample_model(engine: &str) -> EngineModel {
        EngineModel {
            id: "m1".into(),
            label: "Model One".into(),
            engine_id: engine.into(),
            kind: super::super::types::EngineModelKind::Chat,
            available: true,
            installed: true,
            downloadable: false,
            active: false,
            detail: None,
            size_hint: Some("1.2 GB".into()),
        }
    }

    fn with_temp_cache(f: impl FnOnce(PathBuf)) {
        let _g = test_lock();
        let dir = std::env::temp_dir().join(format!(
            "qb-engine-cache-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CACHE_FILE);
        set_cache_path_override(Some(path.clone()));
        clear_all();
        f(path);
        set_cache_path_override(None);
        clear_all();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_and_read_roundtrip() {
        with_temp_cache(|_| {
            store_status(vec![sample_status("ollama")]);
            let (statuses, err, fresh, updated) = cached_status();
            assert_eq!(statuses.len(), 1);
            assert!(err.is_none());
            assert!(fresh);
            assert!(updated.is_some());
        });
    }

    #[test]
    fn atomic_write_and_reload() {
        with_temp_cache(|path| {
            store_status(vec![sample_status("splash")]);
            store_models("splash", vec![sample_model("splash")]);
            assert!(path.is_file());
            let raw = fs::read_to_string(&path).unwrap();
            let disk = parse_disk_cache(&raw).expect("parse");
            assert_eq!(disk.schema, CACHE_SCHEMA);
            assert_eq!(disk.engines.len(), 1);
            assert_eq!(disk.engines[0].models.len(), 1);
            assert_eq!(disk.engines[0].models[0].label, "Model One");

            clear_memory();
            assert!(cached_status().0.is_empty());
            assert!(load_from_disk());
            let (statuses, _, _, _) = cached_status();
            assert_eq!(statuses[0].id, "splash");
            assert_eq!(cached_models("splash").unwrap().len(), 1);
        });
    }

    #[test]
    fn corrupt_file_is_ignored() {
        with_temp_cache(|path| {
            fs::write(&path, b"{not json").unwrap();
            assert!(parse_disk_cache("{not json").is_none());
            assert!(!load_from_disk());
            let (statuses, _, fresh, _) = cached_status();
            assert!(statuses.is_empty());
            assert!(!fresh);
        });
    }

    #[test]
    fn schema_mismatch_is_ignored() {
        with_temp_cache(|path| {
            let bad = r#"{"schema":999,"updatedAt":1,"engines":[]}"#;
            fs::write(&path, bad).unwrap();
            assert!(parse_disk_cache(bad).is_none());
            assert!(!load_from_disk());
        });
    }

    #[test]
    fn stale_when_empty_or_old() {
        with_temp_cache(|_| {
            assert!(is_stale());
            store_status(vec![sample_status("ollama")]);
            assert!(!is_stale());
            // Force old wall-clock stamp.
            {
                let mut guard = state().lock().unwrap();
                guard.cache.updated_at_ms = Some(1);
                guard.cache.fetched_at = Some(Instant::now() - STALE_AFTER - Duration::from_secs(1));
            }
            assert!(is_stale());
            let (_s, _e, fresh, updated) = cached_status();
            assert!(!fresh);
            assert_eq!(updated, Some(1));
        });
    }

    #[test]
    fn manual_refresh_overwrites_disk() {
        with_temp_cache(|path| {
            store_status(vec![sample_status("ollama")]);
            let first = fs::read_to_string(&path).unwrap();
            store_snapshot(
                vec![sample_status("splash"), sample_status("ollama")],
                HashMap::from([(
                    "splash".into(),
                    vec![sample_model("splash")],
                )]),
                HashMap::from([("splash".into(), "卷不可用".into())]),
                None,
            );
            let second = fs::read_to_string(&path).unwrap();
            assert_ne!(first, second);
            let disk = parse_disk_cache(&second).unwrap();
            assert_eq!(disk.engines.len(), 2);
            let splash = disk.engines.iter().find(|e| e.status.id == "splash").unwrap();
            assert_eq!(splash.error.as_deref(), Some("卷不可用"));
            assert_eq!(splash.models.len(), 1);
        });
    }

    #[test]
    fn store_engine_error_persists() {
        with_temp_cache(|_| {
            store_status(vec![sample_status("splash")]);
            store_engine_error("splash", "需要访问可移除卷".into());
            assert!(cached_engine_error("splash")
                .unwrap()
                .contains("可移除卷"));
            let path = cache_file_path();
            let disk = parse_disk_cache(&fs::read_to_string(path).unwrap()).unwrap();
            assert!(disk.engines[0].error.as_ref().unwrap().contains("可移除卷"));
        });
    }
}
