//! Persistent action audit log in `<data>/state.db`.
//!
//! Legacy `audit.jsonl` is imported on first open and archived.

use crate::core::paths::resolve_data_dir;
use crate::core::registry::{ScriptPermissions, Tool, ToolAction};
use crate::core::store::history;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Confirmation token id (never the token plaintext).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_initiated: Option<bool>,
    /// Automation run that owns this confirmation / invoke, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

impl Default for AuditRecord {
    fn default() -> Self {
        Self {
            ts_start: 0,
            ts_end: 0,
            duration_ms: 0,
            source: ActionSource::Internal,
            tool_id: String::new(),
            action_id: String::new(),
            model: None,
            args_summary: Vec::new(),
            runtime: None,
            declared_permissions: Vec::new(),
            requires_confirm: false,
            confirmed: false,
            outcome: String::new(),
            exit_code: None,
            error: None,
            message: None,
            permission_mode: None,
            decision: None,
            token_id: None,
            ai_initiated: None,
            run_id: None,
        }
    }
}

/// Legacy JSONL path (archived after migration). Live audit rows live in `state.db`.
pub fn audit_path() -> PathBuf {
    resolve_data_dir().join("audit.jsonl")
}

pub fn audit_store_path() -> PathBuf {
    crate::core::store::sqlite::store_path()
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
    if let Err(e) = history::audit_append(record) {
        eprintln!("quickbar: audit write failed: {e}");
    }
}

pub fn tail(limit: usize) -> Result<Vec<Value>, String> {
    history::audit_tail(limit)
}

/// Tail audit records as typed [`AuditRecord`]s (undecodable rows skipped).
pub fn tail_records(limit: usize) -> Result<Vec<AuditRecord>, String> {
    history::audit_tail_records(limit)
}

pub fn clear() -> Result<(), String> {
    history::audit_clear()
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

    fn sample_record() -> AuditRecord {
        AuditRecord {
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
            ..Default::default()
        }
    }

    #[test]
    fn append_and_tail() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!(
            "qb-audit-direct-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let prev = std::env::var_os("QUICKBAR_DATA");
        std::env::set_var("QUICKBAR_DATA", &data);
        crate::core::store::sqlite::reset_for_tests();
        append(&sample_record());
        let rows = tail(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["tool_id"], "t");
        clear().unwrap();
        assert!(tail(10).unwrap().is_empty());
        crate::core::store::sqlite::reset_for_tests();
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn migrates_audit_jsonl_skips_bad_lines_and_archives() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!(
            "qb-audit-records-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let prev = std::env::var_os("QUICKBAR_DATA");
        std::env::set_var("QUICKBAR_DATA", &data);
        crate::core::store::sqlite::reset_for_tests();
        let good = sample_record();
        std::fs::write(
            data.join("audit.jsonl"),
            format!(
                "{}\nnot-json\n{}\n",
                serde_json::to_string(&good).unwrap(),
                serde_json::to_string(&good).unwrap()
            ),
        )
        .unwrap();
        let rows = tail_records(10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tool_id, "t");
        assert_eq!(tail_records(1).unwrap().len(), 1);
        assert!(!data.join("audit.jsonl").exists());
        let archived = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("audit.jsonl.migrated-")
            });
        assert!(archived);
        crate::core::store::sqlite::reset_for_tests();
        assert_eq!(tail_records(10).unwrap().len(), 2);
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(data);
    }
}
