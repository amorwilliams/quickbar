//! Persistent JSONL action audit log under the data directory.

use crate::core::paths::resolve_data_dir;
use crate::core::registry::{ScriptPermissions, Tool, ToolAction};
use crate::core::rotate::{self, DEFAULT_KEEP, DEFAULT_MAX_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionSource {
    Panel,
    Cli,
    /// AI / agent tooling via CLI (`quickbar test` / install flows).
    Ai,
    Ipc,
    Internal,
}

impl ActionSource {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "panel" => Self::Panel,
            "cli" => Self::Cli,
            "ai" | "agent" => Self::Ai,
            "internal" => Self::Internal,
            _ => Self::Ipc,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Panel => "panel",
            Self::Cli => "cli",
            Self::Ai => "ai",
            Self::Ipc => "ipc",
            Self::Internal => "internal",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRecord {
    pub ts_start: u64,
    pub ts_end: u64,
    pub duration_ms: u64,
    pub source: ActionSource,
    pub tool_id: String,
    pub action_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args_summary: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_permissions: Vec<String>,
    pub requires_confirm: bool,
    pub confirmed: bool,
    /// ok | error | denied
    pub outcome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

pub fn audit_path() -> PathBuf {
    resolve_data_dir().join("audit.jsonl")
}

pub fn permissions_summary(perms: Option<&ScriptPermissions>) -> Vec<String> {
    let Some(p) = perms else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if p.allow_all {
        out.push("allow_all".into());
    }
    if !p.read.is_empty() {
        out.push(format!("read={}", p.read.join(",")));
    }
    if !p.write.is_empty() {
        out.push(format!("write={}", p.write.join(",")));
    }
    if !p.net.is_empty() {
        out.push(format!("net={}", p.net.join(",")));
    }
    if !p.env.is_empty() {
        out.push(format!("env={}", p.env.join(",")));
    }
    if !p.run.is_empty() {
        out.push(format!("run={}", p.run.join(",")));
    }
    out
}

/// Dangerous Deno grants that require a one-time (or per-run) confirm.
pub fn has_dangerous_permissions(perms: Option<&ScriptPermissions>) -> bool {
    let Some(p) = perms else {
        return false;
    };
    p.allow_all || !p.write.is_empty() || !p.run.is_empty()
}

pub fn action_flag_confirm(action: &ToolAction) -> bool {
    action.confirm
}

/// Whether daemon must see `confirmed=true` before running.
pub fn requires_confirm(tool: &Tool, action: &ToolAction, acked_dangerous: &[String]) -> bool {
    if action.confirm {
        return true;
    }
    if has_dangerous_permissions(tool.permissions.as_ref())
        && !acked_dangerous.iter().any(|id| id == &tool.id)
    {
        return true;
    }
    false
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn append(record: &AuditRecord) {
    append_to(&audit_path(), record);
}

pub fn append_to(path: &std::path::Path, record: &AuditRecord) {
    match serde_json::to_string(record) {
        Ok(line) => {
            if let Err(e) = rotate::append_line(path, &line, DEFAULT_MAX_BYTES, DEFAULT_KEEP) {
                eprintln!("quickbar: audit write failed: {e}");
            }
        }
        Err(e) => eprintln!("quickbar: audit serialize failed: {e}"),
    }
}

pub fn tail(limit: usize) -> Result<Vec<Value>, String> {
    tail_from(&audit_path(), limit)
}

pub fn tail_from(path: &std::path::Path, limit: usize) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let lines: Vec<String> = BufReader::new(f)
        .lines()
        .filter_map(|l| l.ok())
        .filter(|l| !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(limit.max(1));
    let mut out = Vec::new();
    for line in &lines[start..] {
        match serde_json::from_str::<Value>(line) {
            Ok(v) => out.push(v),
            Err(_) => out.push(serde_json::json!({ "raw": line })),
        }
    }
    Ok(out)
}

/// Tail audit records as typed [`AuditRecord`]s (bad lines skipped).
pub fn tail_records(limit: usize) -> Result<Vec<AuditRecord>, String> {
    tail_records_from(&audit_path(), limit)
}

pub fn tail_records_from(path: &std::path::Path, limit: usize) -> Result<Vec<AuditRecord>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let lines: Vec<String> = BufReader::new(f)
        .lines()
        .filter_map(|l| l.ok())
        .filter(|l| !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(limit.max(1));
    let mut out = Vec::new();
    for line in &lines[start..] {
        if let Ok(rec) = serde_json::from_str::<AuditRecord>(line) {
            out.push(rec);
        }
    }
    Ok(out)
}

pub fn clear() -> Result<(), String> {
    clear_at(&audit_path())
}

pub fn clear_at(path: &std::path::Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("remove {}: {e}", path.display()))?;
    }
    for i in 1..DEFAULT_KEEP {
        let mut p = path.as_os_str().to_os_string();
        p.push(format!(".{i}"));
        let p = PathBuf::from(p);
        let _ = fs::remove_file(p);
    }
    Ok(())
}

pub fn args_summary(action: &ToolAction, model: Option<&str>) -> Vec<String> {
    let mut out = action.args.clone();
    if let Some(m) = model {
        if !m.is_empty() {
            out.insert(0, format!("model={m}"));
        }
    }
    // Cap length for audit privacy/size.
    out.truncate(16);
    for s in &mut out {
        if s.len() > 120 {
            s.truncate(117);
            s.push_str("...");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{ScriptRuntime, ToolType};
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn sample_tool(confirm: bool, dangerous: bool) -> (Tool, ToolAction) {
        let action = ToolAction {
            id: "run".into(),
            label: "Run".into(),
            command: None,
            path: None,
            url: None,
            app: None,
            model: None,
            args: vec![],
            confirm,
            readonly: false,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
        };
        let tool = Tool {
            id: "t1".into(),
            name: "T1".into(),
            group: None,
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![action.clone()],
            status: None,
            runtime: Some(ScriptRuntime::Bash),
            entry: Some("./run.sh".into()),
            permissions: if dangerous {
                Some(ScriptPermissions {
                    allow_all: true,
                    ..Default::default()
                })
            } else {
                None
            },
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: None,
            source: Default::default(),
        };
        (tool, action)
    }

    #[test]
    fn confirm_flag_and_dangerous() {
        let (t, a) = sample_tool(true, false);
        assert!(requires_confirm(&t, &a, &[]));
        let (t2, a2) = sample_tool(false, true);
        assert!(requires_confirm(&t2, &a2, &[]));
        assert!(!requires_confirm(&t2, &a2, &["t1".into()]));
    }

    #[test]
    fn append_and_tail() {
        let _g = LOCK.lock().unwrap();
        let data = std::env::temp_dir().join(format!(
            "qb-audit-direct-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        let path = data.join("audit.jsonl");
        append_to(
            &path,
            &AuditRecord {
                ts_start: 1,
                ts_end: 2,
                duration_ms: 1000,
                source: ActionSource::Cli,
                tool_id: "t".into(),
                action_id: "a".into(),
                model: None,
                args_summary: vec![],
                runtime: Some("bash".into()),
                declared_permissions: vec![],
                requires_confirm: false,
                confirmed: true,
                outcome: "ok".into(),
                exit_code: None,
                error: None,
                message: Some("hi".into()),
            },
        );
        let rows = tail_from(&path, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["tool_id"], "t");
        clear_at(&path).unwrap();
        assert!(tail_from(&path, 10).unwrap().is_empty());
        let _ = fs::remove_dir_all(data);
    }

    #[test]
    fn tail_records_skips_bad_lines() {
        let _g = LOCK.lock().unwrap();
        let data = std::env::temp_dir().join(format!(
            "qb-audit-records-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        let path = data.join("audit.jsonl");
        let good = AuditRecord {
            ts_start: 1,
            ts_end: 2,
            duration_ms: 1000,
            source: ActionSource::Cli,
            tool_id: "t".into(),
            action_id: "a".into(),
            model: None,
            args_summary: vec![],
            runtime: None,
            declared_permissions: vec![],
            requires_confirm: false,
            confirmed: true,
            outcome: "ok".into(),
            exit_code: None,
            error: None,
            message: Some("hi".into()),
        };
        fs::write(
            &path,
            format!(
                "{}\nnot-json\n{}\n",
                serde_json::to_string(&good).unwrap(),
                serde_json::to_string(&good).unwrap()
            ),
        )
        .unwrap();
        let rows = tail_records_from(&path, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tool_id, "t");
        assert!(tail_records_from(&path, 1).unwrap().len() == 1);
        let empty = data.join("empty.jsonl");
        fs::write(&empty, "").unwrap();
        assert!(tail_records_from(&empty, 10).unwrap().is_empty());
        let _ = fs::remove_dir_all(data);
    }
}
