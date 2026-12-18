//! In-memory cache for agent model discovery so Settings IPC stays responsive.
//!
//! `get_agents` / status snapshots return the last successful catalog quickly and
//! kick a background refresh when stale. Forced refresh (UI「刷新」) waits for a
//! bounded discovery pass.

use super::types::AgentModel;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const STALE_AFTER: Duration = Duration::from_secs(45);

#[derive(Debug, Default, Clone)]
struct ModelsCache {
    models: Vec<AgentModel>,
    fetched_at: Option<Instant>,
    last_error: Option<String>,
}

struct State {
    models: ModelsCache,
    refreshing: AtomicBool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            models: ModelsCache::default(),
            refreshing: AtomicBool::new(false),
        })
    })
}

/// Snapshot of cached models (may be empty / stale).
pub fn cached_models() -> (Vec<AgentModel>, Option<String>, bool) {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    let age_ok = guard
        .models
        .fetched_at
        .map(|t| t.elapsed() < STALE_AFTER)
        .unwrap_or(false);
    (
        guard.models.models.clone(),
        guard.models.last_error.clone(),
        age_ok,
    )
}

pub fn store_models(models: Vec<AgentModel>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.models.models = models;
    guard.models.fetched_at = Some(Instant::now());
    guard.models.last_error = None;
}

pub fn store_models_error(err: String) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    // Keep previous models if any; only record error for UI.
    if guard.models.fetched_at.is_none() {
        guard.models.models.clear();
    }
    guard.models.last_error = Some(err);
    guard.models.fetched_at = Some(Instant::now());
}

pub fn invalidate_models() {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.models = ModelsCache::default();
}

pub fn begin_refresh() -> bool {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    !guard
        .refreshing
        .swap(true, Ordering::SeqCst)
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
        invalidate_models();
        store_models(vec![]);
        let (models, err, fresh) = cached_models();
        assert!(models.is_empty());
        assert!(err.is_none());
        assert!(fresh);
        invalidate_models();
    }
}
