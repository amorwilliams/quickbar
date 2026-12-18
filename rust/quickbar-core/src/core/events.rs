//! In-process event bus for daemon → IPC subscribe clients.
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Default coalesce interval for high-frequency progress (~20Hz).
pub const PULL_PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Serialize)]
pub struct EventFrame {
    pub event: String,
    pub payload: Value,
    pub seq: u64,
}

type Sub = Sender<EventFrame>;

pub struct EventBus {
    seq: AtomicU64,
    subs: Mutex<Vec<Sub>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            subs: Mutex::new(Vec::new()),
        }
    }

    pub fn subscribe(&self) -> Receiver<EventFrame> {
        let (tx, rx) = mpsc::channel();
        self.subs.lock().push(tx);
        rx
    }

    pub fn subscriber_count(&self) -> usize {
        self.subs.lock().len()
    }

    pub fn broadcast(&self, event: &str, payload: Value) {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let frame = EventFrame {
            event: event.to_string(),
            payload,
            seq,
        };
        // Unbounded mpsc send is non-blocking; prune disconnected subscribers.
        let mut subs = self.subs.lock();
        subs.retain(|tx| tx.send(frame.clone()).is_ok());
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

/// Coalesce high-frequency `ollama-pull-progress` lines to ~10–20Hz.
pub struct PullProgressThrottle {
    events: Arc<EventBus>,
    model: String,
    min_interval: Duration,
    pending: Option<String>,
    last_flush: Instant,
    emitted: u64,
    primed: bool,
}

impl PullProgressThrottle {
    pub fn new(events: Arc<EventBus>, model: impl Into<String>) -> Self {
        Self::with_interval(events, model, PULL_PROGRESS_MIN_INTERVAL)
    }

    pub fn with_interval(
        events: Arc<EventBus>,
        model: impl Into<String>,
        min_interval: Duration,
    ) -> Self {
        Self {
            events,
            model: model.into(),
            min_interval,
            pending: None,
            last_flush: Instant::now(),
            emitted: 0,
            primed: false,
        }
    }

    pub fn push_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        self.pending = Some(line.to_string());
        // Emit the first line immediately so the UI shows activity, then coalesce.
        if !self.primed || self.last_flush.elapsed() >= self.min_interval {
            self.flush();
            self.primed = true;
        }
    }

    pub fn flush(&mut self) {
        if let Some(line) = self.pending.take() {
            let parsed = crate::core::embed::ollama::parse_pull_progress_line(&line);
            let mut payload = json!({
                "phase": "progress",
                "model": self.model,
                "line": line,
                "status": parsed.status,
            });
            if let Some(p) = parsed.percent {
                payload["percent"] = json!(p);
            }
            if let Some(t) = parsed.total {
                payload["total"] = json!(t);
            }
            if let Some(c) = parsed.completed {
                payload["completed"] = json!(c);
            }
            self.events.broadcast("ollama-pull-progress", payload);
            self.last_flush = Instant::now();
            self.emitted += 1;
        }
    }

    pub fn emitted(&self) -> u64 {
        self.emitted
    }
}

impl Drop for PullProgressThrottle {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::thread;

    #[test]
    fn subscribe_receives_broadcast() {
        let bus = EventBus::new();
        let rx = bus.subscribe();
        assert_eq!(bus.subscriber_count(), 1);
        bus.broadcast("tools-changed", json!({"reason": "test"}));
        let frame = rx.recv().expect("event");
        assert_eq!(frame.event, "tools-changed");
        assert_eq!(frame.seq, 1);
        assert_eq!(frame.payload["reason"], "test");
    }

    #[test]
    fn drops_disconnected_subscribers() {
        let bus = EventBus::new();
        let rx = bus.subscribe();
        drop(rx);
        bus.broadcast("prefs-changed", json!({}));
        assert_eq!(bus.subscriber_count(), 0);
    }

    #[test]
    fn pull_progress_throttle_coalesces() {
        let bus = Arc::new(EventBus::new());
        let rx = bus.subscribe();
        let mut throttle =
            PullProgressThrottle::with_interval(bus, "bge-m3", Duration::from_millis(30));
        throttle.push_line("a");
        throttle.push_line("b");
        throttle.push_line("c");
        let first = rx.try_recv().expect("first flush");
        assert_eq!(first.payload["line"], "a");
        assert!(rx.try_recv().is_err(), "should coalesce within interval");
        thread::sleep(Duration::from_millis(35));
        throttle.push_line("d");
        let second = rx.try_recv().expect("flushed after interval");
        assert_eq!(second.payload["line"], "d");
        // Pending from coalesced b/c was overwritten by d and already flushed.
        drop(throttle);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn pull_progress_throttle_flush_on_drop() {
        let bus = Arc::new(EventBus::new());
        let rx = bus.subscribe();
        {
            let mut throttle =
                PullProgressThrottle::with_interval(bus, "m", Duration::from_secs(10));
            throttle.push_line("first");
            let _ = rx.try_recv().expect("primed");
            // Second line stays pending until drop because interval is long.
            throttle.push_line("final");
            assert!(rx.try_recv().is_err());
        }
        let frame = rx.try_recv().expect("drop flushes pending");
        assert_eq!(frame.payload["line"], "final");
    }

}
