//! In-process event bus for daemon → IPC subscribe clients.
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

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
        let mut subs = self.subs.lock();
        subs.retain(|tx| tx.send(frame.clone()).is_ok());
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}
