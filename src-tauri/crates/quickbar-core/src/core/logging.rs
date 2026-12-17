//! Daemon structured log + panic crash capture under `<data_dir>/logs/`.

use crate::core::paths::resolve_data_dir;
use crate::core::rotate::{self, DEFAULT_KEEP, DEFAULT_MAX_BYTES};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

static INIT: Once = Once::new();

pub fn logs_dir() -> PathBuf {
    resolve_data_dir().join("logs")
}

pub fn daemon_log_path() -> PathBuf {
    logs_dir().join("daemon.log")
}

pub fn crash_log_path() -> PathBuf {
    logs_dir().join("crash.log")
}

fn now_rfc3339ish() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// Best-effort structured event to data-dir log + stderr.
pub fn log_event(level: &str, event: &str, fields: serde_json::Value) {
    let mut obj = json!({
        "ts": now_rfc3339ish(),
        "level": level,
        "event": event,
    });
    if let Some(map) = fields.as_object() {
        if let Some(o) = obj.as_object_mut() {
            for (k, v) in map {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    let line = obj.to_string();
    eprintln!("quickbar: {event} {fields}");
    let path = daemon_log_path();
    if let Err(e) = rotate::append_line(&path, &line, DEFAULT_MAX_BYTES, DEFAULT_KEEP) {
        eprintln!("quickbar: daemon log write failed: {e}");
    }
}

pub fn info(event: &str, fields: serde_json::Value) {
    log_event("info", event, fields);
}

pub fn warn(event: &str, fields: serde_json::Value) {
    log_event("warn", event, fields);
}

pub fn error(event: &str, fields: serde_json::Value) {
    log_event("error", event, fields);
}

pub fn install_panic_hook() {
    INIT.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let path = crash_log_path();
            let _ = fs::create_dir_all(logs_dir());
            let loc = info.location().map(|l| {
                format!("{}:{}:{}", l.file(), l.line(), l.column())
            });
            let msg = if let Some(s) = info.payload().downcast_ref::<&'static str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".into()
            };
            let line = format!(
                "{{\"ts\":{},\"event\":\"panic\",\"message\":{},\"location\":{}}}\n",
                now_rfc3339ish(),
                serde_json::to_string(&msg).unwrap_or_else(|_| "\"?\"".into()),
                serde_json::to_string(&loc).unwrap_or_else(|_| "null".into()),
            );
            if let Ok(mut f) = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = f.write_all(line.as_bytes());
            }
            eprintln!("quickbar: PANIC {msg} @ {loc:?}");
            prev(info);
        }));
    });
}

pub fn tail_daemon_log(limit: usize) -> Vec<String> {
    tail_file(&daemon_log_path(), limit)
}

pub fn tail_file(path: &std::path::Path, limit: usize) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(limit.max(1));
    lines[start..].iter().map(|s| (*s).to_string()).collect()
}
