//! In-memory cache for engine probe/models so Settings IPC stays responsive.

use super::types::{EngineModel, EngineStatus};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const STALE_AFTER: Duration = Duration::from_secs(30);

#[derive(Debug, Default, Clone)]
struct EnginesCache {
    statuses: Vec<EngineStatus>,
    models: HashMap<String, Vec<EngineModel>>,
    fetched_at: Option<Instant>,
    last_error: Option<String>,
}

struct State {
    cache: EnginesCache,
    refreshing: AtomicBool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            cache: EnginesCache::default(),
            refreshing: AtomicBool::new(false),
        })
    })
}

pub fn cached_status() -> (Vec<EngineStatus>, Option<String>, bool) {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    let age_ok = guard
        .cache
        .fetched_at
        .map(|t| t.elapsed() < STALE_AFTER)
        .unwrap_or(false);
    (
        guard.cache.statuses.clone(),
        guard.cache.last_error.clone(),
        age_ok,
    )
}

pub fn cached_models(engine_id: &str) -> Option<Vec<EngineModel>> {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.models.get(engine_id).cloned()
}

pub fn store_status(statuses: Vec<EngineStatus>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.statuses = statuses;
    guard.cache.fetched_at = Some(Instant::now());
    guard.cache.last_error = None;
}

pub fn store_models(engine_id: &str, models: Vec<EngineModel>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.models.insert(engine_id.to_string(), models);
}

pub fn store_error(err: String) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache.last_error = Some(err);
    guard.cache.fetched_at = Some(Instant::now());
}

pub fn invalidate() {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.cache = EnginesCache::default();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_read_roundtrip() {
        invalidate();
        store_status(vec![]);
        let (statuses, err, fresh) = cached_status();
        assert!(statuses.is_empty());
        assert!(err.is_none());
        assert!(fresh);
        invalidate();
    }
}
