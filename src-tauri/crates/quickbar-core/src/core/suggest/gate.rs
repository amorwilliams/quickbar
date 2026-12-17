//! In-flight cancel + short TTL cache for suggestion requests.

use super::{cancel_flag, is_cancelled, SuggestionCandidate};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Clone)]
struct CacheEntry {
    key: String,
    at: Instant,
    hits: Vec<SuggestionCandidate>,
}

/// Shared gate held by Daemon: one active cancel flag + success-only cache.
#[derive(Default)]
pub struct SuggestGate {
    cancel: Mutex<Arc<AtomicBool>>,
    cache: Mutex<Option<CacheEntry>>,
}

impl SuggestGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancel any in-flight suggest and rotate to a fresh flag.
    pub fn begin(&self) -> Arc<AtomicBool> {
        let next = cancel_flag();
        let mut slot = self.cancel.lock();
        slot.store(true, Ordering::SeqCst);
        *slot = next.clone();
        next
    }

    /// Cancel without starting a new request (query cleared / explicit cancel).
    pub fn cancel_current(&self) {
        self.cancel.lock().store(true, Ordering::SeqCst);
    }

    pub fn cache_key(
        query: &str,
        catalog: &str,
        pinned: &[String],
        recent: &[String],
    ) -> String {
        format!(
            "{}\n--\n{}\n--\n{}\n--\n{}",
            query.trim(),
            catalog,
            pinned.join(","),
            recent.join(",")
        )
    }

    pub fn get_cached(&self, key: &str) -> Option<Vec<SuggestionCandidate>> {
        let guard = self.cache.lock();
        let entry = guard.as_ref()?;
        if entry.key != key {
            return None;
        }
        if entry.at.elapsed() > CACHE_TTL {
            return None;
        }
        Some(entry.hits.clone())
    }

    /// Store successful hits only (never cache errors / cancelled empties from failures).
    pub fn put_cached(&self, key: String, hits: Vec<SuggestionCandidate>) {
        *self.cache.lock() = Some(CacheEntry {
            key,
            at: Instant::now(),
            hits,
        });
    }

    pub fn clear_cache(&self) {
        *self.cache.lock() = None;
    }

    /// Helper for tests: was this flag cancelled?
    pub fn dropped(flag: &Arc<AtomicBool>) -> bool {
        is_cancelled(flag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    fn hit(label: &str) -> SuggestionCandidate {
        SuggestionCandidate {
            kind: "run_action".into(),
            tool_id: Some("system".into()),
            action_id: Some("mute".into()),
            model_id: None,
            args: None,
            label: label.into(),
            reason: None,
            confidence: Some(0.9),
            source: None,
        }
    }

    #[test]
    fn cache_hit_within_ttl() {
        let gate = SuggestGate::new();
        let key = SuggestGate::cache_key("静音", "cat", &[], &[]);
        gate.put_cached(key.clone(), vec![hit("静音")]);
        let got = gate.get_cached(&key).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].label, "静音");
    }

    #[test]
    fn cache_miss_on_different_key() {
        let gate = SuggestGate::new();
        gate.put_cached(
            SuggestGate::cache_key("a", "cat", &[], &[]),
            vec![hit("a")],
        );
        assert!(gate
            .get_cached(&SuggestGate::cache_key("b", "cat", &[], &[]))
            .is_none());
    }

    #[test]
    fn begin_cancels_previous_flag() {
        let gate = SuggestGate::new();
        let first = gate.begin();
        assert!(!first.load(Ordering::SeqCst));
        let second = gate.begin();
        assert!(first.load(Ordering::SeqCst), "old request must be cancelled");
        assert!(!second.load(Ordering::SeqCst));
    }

    #[test]
    fn cancel_current_marks_active_flag() {
        let gate = SuggestGate::new();
        let flag = gate.begin();
        gate.cancel_current();
        assert!(flag.load(Ordering::SeqCst));
    }

    #[test]
    fn cancelled_request_should_discard_result() {
        let gate = SuggestGate::new();
        let flag = gate.begin();
        // Simulate slow work then cancel.
        let flag2 = flag.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            flag2.load(Ordering::SeqCst)
        });
        gate.cancel_current();
        assert!(handle.join().unwrap());
        // Caller must not cache when cancelled.
        assert!(SuggestGate::dropped(&flag));
    }
}
