//! Chat sessions, audit log, and confirmation tokens in `<data>/state.db`.
//!
//! Legacy `chats/*.jsonl` and `audit.jsonl` are imported on first open and
//! archived. Confirmation tokens are stored as hashes; consume is an
//! `IMMEDIATE` transaction so two processes cannot spend the same token.

use crate::core::audit::AuditRecord;
use crate::core::chat::{
    ChatItem, ChatLogEventResult, ChatMessage, ChatRole, ChatSession, ChatSessionSummary,
    MAX_RETAINED_SESSIONS,
};
use crate::core::store::sqlite;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const META_HISTORY_MIGRATION: &str = "chat_audit_migration";
pub const TOKEN_TTL_MS: i64 = 5 * 60 * 1000;
/// Max serialized `payload` bytes accepted by `chat_log_event` before truncation.
pub const MAX_CHAT_PAYLOAD_BYTES: usize = 16 * 1024;
const CHAT_LOG_EVENT_KINDS: &[&str] = &["tool_call", "tool_result", "error", "meta"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSearchHit {
    pub session_id: String,
    pub role: String,
    pub snippet: String,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct IssuedToken {
    pub token_id: String,
    pub token: String,
    pub issued_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenConsumeError {
    Missing,
    NotFound,
    AlreadyUsed,
    Expired,
    Mismatch,
}

impl TokenConsumeError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Missing => "confirmation token required",
            Self::NotFound => "confirmation token not found",
            Self::AlreadyUsed => "confirmation token already used",
            Self::Expired => "confirmation token expired",
            Self::Mismatch => "confirmation token does not match capability, arguments, or context",
        }
    }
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

fn unix_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

pub fn hash_token(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

pub fn random_hex(nbytes: usize) -> String {
    let mut buf = vec![0u8; nbytes];
    if let Ok(mut f) = File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    } else {
        let t = now_ms().to_le_bytes();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = t[i % t.len()] ^ (i as u8).wrapping_mul(31);
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn canonical_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap_or_default(),
                        canonical_json(&map[k])
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        serde_json::Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", inner.join(","))
        }
        other => other.to_string(),
    }
}

pub fn args_hash(args: &serde_json::Value) -> String {
    sha256_hex(canonical_json(args).as_bytes())
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(map_sql)?;
    let names = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(map_sql)?;
    for name in names {
        if name.map_err(map_sql)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Additive, idempotent migration: old rows become `kind='message'`.
fn migrate_chat_event_columns(conn: &Connection) -> Result<(), String> {
    if !table_has_column(conn, "chat_messages", "kind")? {
        conn.execute(
            "ALTER TABLE chat_messages ADD COLUMN kind TEXT NOT NULL DEFAULT 'message'",
            [],
        )
        .map_err(|e| format!("add chat_messages.kind: {e}"))?;
    }
    if !table_has_column(conn, "chat_messages", "payload_json")? {
        conn.execute("ALTER TABLE chat_messages ADD COLUMN payload_json TEXT", [])
            .map_err(|e| format!("add chat_messages.payload_json: {e}"))?;
    }
    conn.execute(
        "UPDATE chat_messages SET kind = 'message' WHERE kind IS NULL OR kind = ''",
        [],
    )
    .map_err(map_sql)?;
    Ok(())
}

/// Additive, idempotent migration: old rows stay visible (`superseded_by_ordinal` NULL).
fn migrate_chat_supersede_column(conn: &Connection) -> Result<(), String> {
    if !table_has_column(conn, "chat_messages", "superseded_by_ordinal")? {
        conn.execute(
            "ALTER TABLE chat_messages ADD COLUMN superseded_by_ordinal INTEGER NULL",
            [],
        )
        .map_err(|e| format!("add chat_messages.superseded_by_ordinal: {e}"))?;
    }
    Ok(())
}

fn fts_enabled(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM meta WHERE key = 'chat_search_backend'",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .as_deref()
        == Some("fts5")
}

pub fn ensure_history_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS chat_sessions (
          id TEXT PRIMARY KEY,
          created_at INTEGER NOT NULL,
          updated_at INTEGER NOT NULL,
          model TEXT,
          effort TEXT,
          title TEXT NOT NULL,
          message_count INTEGER NOT NULL DEFAULT 0,
          payload_json TEXT
        );
        CREATE TABLE IF NOT EXISTS chat_messages (
          id TEXT PRIMARY KEY,
          session_id TEXT NOT NULL,
          role TEXT NOT NULL,
          content TEXT NOT NULL,
          created_at INTEGER NOT NULL,
          ordinal INTEGER NOT NULL,
          kind TEXT NOT NULL DEFAULT 'message',
          payload_json TEXT,
          superseded_by_ordinal INTEGER NULL,
          FOREIGN KEY(session_id) REFERENCES chat_sessions(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_chat_messages_session_ordinal
          ON chat_messages (session_id, ordinal);
        CREATE TABLE IF NOT EXISTS audit_log (
          id TEXT PRIMARY KEY,
          ts INTEGER NOT NULL,
          tool_id TEXT NOT NULL,
          action_id TEXT NOT NULL,
          ok INTEGER NOT NULL,
          payload TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_audit_log_ts ON audit_log (ts);
        CREATE TABLE IF NOT EXISTS confirmation_tokens (
          id TEXT PRIMARY KEY,
          token_hash TEXT NOT NULL UNIQUE,
          capability_id TEXT NOT NULL,
          args_hash TEXT NOT NULL,
          context TEXT NOT NULL,
          created_at INTEGER NOT NULL,
          expires_at INTEGER NOT NULL,
          used_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_confirmation_tokens_hash
          ON confirmation_tokens (token_hash);
        "#,
    )
    .map_err(|e| format!("history schema: {e}"))?;

    migrate_chat_event_columns(conn)?;
    migrate_chat_supersede_column(conn)?;

    let backend: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'chat_search_backend'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    if backend.is_none() {
        let fts = conn.execute_batch(
            r#"
            CREATE VIRTUAL TABLE IF NOT EXISTS chat_messages_fts USING fts5(
              session_id UNINDEXED,
              role UNINDEXED,
              content,
              created_at UNINDEXED,
              message_id UNINDEXED
            );
            "#,
        );
        let value = if fts.is_ok() { "fts5" } else { "like" };
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('chat_search_backend', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![value],
        )
        .map_err(map_sql)?;
    }
    Ok(())
}

fn upsert_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(map_sql)?;
    Ok(())
}

fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(map_sql)
}

fn role_str(role: &ChatRole) -> &'static str {
    match role {
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
        ChatRole::System => "system",
    }
}

fn parse_role(s: &str) -> ChatRole {
    match s {
        "assistant" => ChatRole::Assistant,
        "system" => ChatRole::System,
        _ => ChatRole::User,
    }
}

fn auto_title(content: &str) -> String {
    crate::core::chat::auto_title_from_user_message(content)
}

fn preview_of(content: &str) -> Option<String> {
    let t = content.trim();
    if t.is_empty() {
        None
    } else if t.chars().count() > 80 {
        Some(format!("{}…", t.chars().take(80).collect::<String>()))
    } else {
        Some(t.to_string())
    }
}

fn fts_insert(
    conn: &Connection,
    session_id: &str,
    role: &str,
    content: &str,
    created_at: i64,
    message_id: &str,
) -> Result<(), String> {
    if !fts_enabled(conn) {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO chat_messages_fts (session_id, role, content, created_at, message_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session_id, role, content, created_at, message_id],
    )
    .map_err(map_sql)?;
    Ok(())
}

fn fts_delete_session(conn: &Connection, session_id: &str) -> Result<(), String> {
    if !fts_enabled(conn) {
        return Ok(());
    }
    conn.execute(
        "DELETE FROM chat_messages_fts WHERE session_id = ?1",
        params![session_id],
    )
    .map_err(map_sql)?;
    Ok(())
}

fn session_exists(conn: &Connection, id: &str) -> Result<bool, String> {
    let found: Option<String> = conn
        .query_row(
            "SELECT id FROM chat_sessions WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(map_sql)?;
    Ok(found.is_some())
}

fn visible_message_count(conn: &Connection, session_id: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM chat_messages
         WHERE session_id = ?1
           AND COALESCE(kind, 'message') = 'message'
           AND superseded_by_ordinal IS NULL",
        params![session_id],
        |r| r.get(0),
    )
    .map_err(map_sql)
}

fn load_messages(
    conn: &Connection,
    session_id: &str,
    include_superseded: bool,
) -> Result<Vec<ChatMessage>, String> {
    let sql = if include_superseded {
        "SELECT id, role, content, created_at FROM chat_messages
         WHERE session_id = ?1 AND COALESCE(kind, 'message') = 'message'
         ORDER BY ordinal ASC"
    } else {
        "SELECT id, role, content, created_at FROM chat_messages
         WHERE session_id = ?1 AND COALESCE(kind, 'message') = 'message'
           AND superseded_by_ordinal IS NULL
         ORDER BY ordinal ASC"
    };
    let mut stmt = conn.prepare(sql).map_err(map_sql)?;
    let rows = stmt
        .query_map(params![session_id], |r| {
            Ok(ChatMessage {
                id: r.get(0)?,
                role: parse_role(&r.get::<_, String>(1)?),
                content: r.get(2)?,
                created_at: r.get::<_, i64>(3)? as u64,
            })
        })
        .map_err(map_sql)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(map_sql)?);
    }
    Ok(out)
}

fn optional_text(raw: String) -> Option<String> {
    if raw.is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn parse_payload(raw: Option<String>) -> Option<serde_json::Value> {
    let raw = raw.filter(|s| !s.is_empty())?;
    serde_json::from_str(&raw).ok()
}

fn load_items(
    conn: &Connection,
    session_id: &str,
    include_superseded: bool,
) -> Result<Vec<ChatItem>, String> {
    let sql = if include_superseded {
        "SELECT ordinal, COALESCE(kind, 'message'), role, content, payload_json, created_at,
                superseded_by_ordinal
         FROM chat_messages
         WHERE session_id = ?1 ORDER BY ordinal ASC"
    } else {
        "SELECT ordinal, COALESCE(kind, 'message'), role, content, payload_json, created_at,
                superseded_by_ordinal
         FROM chat_messages
         WHERE session_id = ?1 AND superseded_by_ordinal IS NULL
         ORDER BY ordinal ASC"
    };
    let mut stmt = conn.prepare(sql).map_err(map_sql)?;
    let rows = stmt
        .query_map(params![session_id], |r| {
            let kind: String = r.get(1)?;
            let role: String = r.get(2)?;
            let content: String = r.get(3)?;
            let payload_json: Option<String> = r.get(4)?;
            let superseded_by: Option<i64> = r.get(6)?;
            let is_message = kind == "message";
            Ok(ChatItem {
                ordinal: r.get(0)?,
                kind,
                role: if is_message {
                    Some(role)
                } else {
                    optional_text(role)
                },
                content: if is_message {
                    Some(content)
                } else {
                    optional_text(content)
                },
                payload: parse_payload(payload_json),
                created_at: r.get::<_, i64>(5)? as u64,
                superseded_by: if include_superseded {
                    superseded_by
                } else {
                    None
                },
            })
        })
        .map_err(map_sql)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(map_sql)?);
    }
    Ok(out)
}

fn row_to_session(
    conn: &Connection,
    id: &str,
    include_superseded: bool,
) -> Result<ChatSession, String> {
    let row = conn
        .query_row(
            "SELECT id, title, created_at, updated_at, model, effort FROM chat_sessions WHERE id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()
        .map_err(map_sql)?
        .ok_or_else(|| format!("session not found: {id}"))?;
    let messages = load_messages(conn, id, include_superseded)?;
    let items = load_items(conn, id, include_superseded)?;
    let title = crate::core::chat::display_session_title(&row.1, &messages);
    Ok(ChatSession {
        id: row.0,
        title,
        created_at: row.2 as u64,
        updated_at: row.3 as u64,
        model: row.4,
        effort: row.5,
        messages,
        items,
        path: None,
    })
}

pub fn prune_sessions_keeping(keep: usize) -> Result<usize, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let mut stmt = tx
            .prepare(
                "SELECT id FROM chat_sessions
                 ORDER BY CASE WHEN updated_at > created_at THEN updated_at ELSE created_at END DESC,
                          id DESC",
            )
            .map_err(map_sql)?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .map_err(map_sql)?
            .filter_map(|r| r.ok())
            .collect();
        drop(stmt);
        let mut removed = 0usize;
        for id in ids.into_iter().skip(keep) {
            fts_delete_session(&tx, &id)?;
            tx.execute("DELETE FROM chat_sessions WHERE id = ?1", params![id])
                .map_err(map_sql)?;
            removed += 1;
        }
        tx.commit().map_err(map_sql)?;
        Ok(removed)
    })
}

pub fn prune_sessions() -> Result<usize, String> {
    prune_sessions_keeping(MAX_RETAINED_SESSIONS)
}

pub fn create_session(
    model: Option<String>,
    effort: Option<String>,
) -> Result<ChatSession, String> {
    sqlite::init()?;
    let created = now_ms();
    sqlite::with_conn(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let mut id = format!("chat-{created}");
        let mut n = 1u32;
        while session_exists(&tx, &id)? {
            id = format!("chat-{created}-{n}");
            n += 1;
        }
        tx.execute(
            "INSERT INTO chat_sessions
             (id, created_at, updated_at, model, effort, title, message_count, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, NULL)",
            params![id, created, created, model, effort, "新聊天"],
        )
        .map_err(map_sql)?;
        tx.commit().map_err(map_sql)?;
        row_to_session(conn, &id, false)
    })
    .and_then(|session| {
        let _ = prune_sessions();
        Ok(session)
    })
}

pub fn load_session(id: &str, include_superseded: bool) -> Result<ChatSession, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| row_to_session(conn, id, include_superseded))
}

pub fn list_sessions(query: Option<&str>) -> Result<Vec<ChatSessionSummary>, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, title, created_at, updated_at, model, effort, message_count
                 FROM chat_sessions ORDER BY updated_at DESC, id DESC",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(map_sql)?;
        let mut out = Vec::new();
        let q = query
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        for row in rows {
            let (id, title, created_at, updated_at, model, effort, _stored_count) =
                row.map_err(map_sql)?;
            let messages = load_messages(conn, &id, false)?;
            let message_count = visible_message_count(conn, &id)?;
            let title = crate::core::chat::display_session_title(&title, &messages);
            if let Some(ref q) = q {
                let hay = format!(
                    "{} {}",
                    title,
                    messages
                        .iter()
                        .map(|m| m.content.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
                .to_ascii_lowercase();
                if !hay.contains(q) {
                    continue;
                }
            }
            let preview = messages.last().and_then(|m| preview_of(&m.content));
            out.push(ChatSessionSummary {
                id,
                title,
                created_at: created_at as u64,
                updated_at: updated_at as u64,
                model,
                effort,
                message_count: message_count as usize,
                preview,
            });
        }
        Ok(out)
    })
}

pub fn append_message(
    id: &str,
    role: ChatRole,
    content: String,
    message_id: Option<String>,
) -> Result<ChatMessage, String> {
    sqlite::init()?;
    let created = now_ms();
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let next_ordinal: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM chat_messages WHERE session_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(map_sql)?;
        let mid = message_id.unwrap_or_else(|| format!("{id}-{next_ordinal}"));
        let role_s = role_str(&role);
        tx.execute(
            "INSERT INTO chat_messages (id, session_id, role, content, created_at, ordinal, kind, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'message', NULL)",
            params![mid, id, role_s, content, created, next_ordinal],
        )
        .map_err(map_sql)?;
        fts_insert(&tx, id, role_s, &content, created, &mid)?;
        tx.execute(
            "UPDATE chat_sessions SET updated_at = ?1, message_count = message_count + 1 WHERE id = ?2",
            params![created, id],
        )
        .map_err(map_sql)?;
        let title: String = tx
            .query_row(
                "SELECT title FROM chat_sessions WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(map_sql)?;
        if matches!(role, ChatRole::User) && (title == "新聊天" || title.is_empty()) {
            let new_title = auto_title(&content);
            tx.execute(
                "UPDATE chat_sessions SET title = ?1 WHERE id = ?2",
                params![new_title, id],
            )
            .map_err(map_sql)?;
        }
        tx.commit().map_err(map_sql)?;
        Ok(ChatMessage {
            role,
            content,
            created_at: created as u64,
            id: Some(mid),
        })
    })
    .and_then(|msg| {
        let _ = prune_sessions();
        Ok(msg)
    })
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

fn prepare_payload(
    payload: Option<&serde_json::Value>,
) -> Result<(Option<String>, Option<String>), String> {
    let Some(payload) = payload else {
        return Ok((None, None));
    };
    if payload.is_null() {
        return Ok((None, None));
    }
    let raw = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    if raw.len() <= MAX_CHAT_PAYLOAD_BYTES {
        return Ok((Some(raw), None));
    }
    let preview = truncate_utf8(&raw, MAX_CHAT_PAYLOAD_BYTES.saturating_sub(64));
    let wrapped = serde_json::json!({
        "truncated": true,
        "preview": preview,
    });
    let stored = serde_json::to_string(&wrapped).map_err(|e| e.to_string())?;
    let stored = if stored.len() > MAX_CHAT_PAYLOAD_BYTES {
        truncate_utf8(&stored, MAX_CHAT_PAYLOAD_BYTES)
    } else {
        stored
    };
    Ok((
        Some(stored),
        Some(format!(
            "payload truncated to {MAX_CHAT_PAYLOAD_BYTES} bytes"
        )),
    ))
}

fn insert_event_row(
    conn: &Connection,
    session_id: &str,
    kind: &str,
    role: Option<&str>,
    content: Option<&str>,
    payload_json: Option<&str>,
) -> Result<(String, i64, i64), String> {
    let created = now_ms();
    let next_ordinal: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM chat_messages WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .map_err(map_sql)?;
    let mid = format!("{session_id}-{next_ordinal}");
    let role_s = role.unwrap_or("");
    let content_s = content.unwrap_or("");
    conn.execute(
        "INSERT INTO chat_messages
         (id, session_id, role, content, created_at, ordinal, kind, payload_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            mid,
            session_id,
            role_s,
            content_s,
            created,
            next_ordinal,
            kind,
            payload_json
        ],
    )
    .map_err(map_sql)?;
    if kind == "message" {
        fts_insert(conn, session_id, role_s, content_s, created, &mid)?;
        conn.execute(
            "UPDATE chat_sessions SET updated_at = ?1, message_count = message_count + 1 WHERE id = ?2",
            params![created, session_id],
        )
        .map_err(map_sql)?;
    } else {
        conn.execute(
            "UPDATE chat_sessions SET updated_at = ?1 WHERE id = ?2",
            params![created, session_id],
        )
        .map_err(map_sql)?;
    }
    Ok((mid, next_ordinal, created))
}

/// Append a chat event. Does not create a missing session.
pub fn log_event(
    id: &str,
    kind: &str,
    role: Option<&str>,
    content: Option<&str>,
    payload: Option<&serde_json::Value>,
) -> Result<ChatLogEventResult, String> {
    let kind = kind.trim();
    if !CHAT_LOG_EVENT_KINDS.contains(&kind) {
        return Err(format!("invalid chat event kind: {kind}"));
    }
    sqlite::init()?;
    let (payload_json, warning) = prepare_payload(payload)?;
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let (_mid, ordinal, _created) =
            insert_event_row(&tx, id, kind, role, content, payload_json.as_deref())?;
        tx.commit().map_err(map_sql)?;
        Ok(ChatLogEventResult {
            id: id.to_string(),
            ordinal,
            warning,
        })
    })
    .and_then(|result| {
        let _ = prune_sessions();
        Ok(result)
    })
}

fn append_meta_event(
    conn: &Connection,
    session_id: &str,
    payload: serde_json::Value,
) -> Result<(), String> {
    let raw = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    insert_event_row(conn, session_id, "meta", None, None, Some(&raw))?;
    Ok(())
}

pub fn rename_session(id: &str, title: &str) -> Result<ChatSession, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        let n = conn
            .execute(
                "UPDATE chat_sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![title.trim(), now_ms(), id],
            )
            .map_err(map_sql)?;
        if n == 0 {
            return Err(format!("session not found: {id}"));
        }
        row_to_session(conn, id, false)
    })
}

pub fn set_session_model(id: &str, model: &str) -> Result<ChatSession, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let n = tx
            .execute(
                "UPDATE chat_sessions SET model = ?1, updated_at = ?2 WHERE id = ?3",
                params![model, now_ms(), id],
            )
            .map_err(map_sql)?;
        if n == 0 {
            return Err(format!("session not found: {id}"));
        }
        append_meta_event(&tx, id, serde_json::json!({ "model": model }))?;
        tx.commit().map_err(map_sql)?;
        row_to_session(conn, id, false)
    })
}

pub fn set_session_effort(id: &str, effort: &str) -> Result<ChatSession, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let n = tx
            .execute(
                "UPDATE chat_sessions SET effort = ?1, updated_at = ?2 WHERE id = ?3",
                params![effort, now_ms(), id],
            )
            .map_err(map_sql)?;
        if n == 0 {
            return Err(format!("session not found: {id}"));
        }
        append_meta_event(&tx, id, serde_json::json!({ "effort": effort }))?;
        tx.commit().map_err(map_sql)?;
        row_to_session(conn, id, false)
    })
}

pub fn delete_session(id: &str) -> Result<bool, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        fts_delete_session(&tx, id)?;
        let n = tx
            .execute("DELETE FROM chat_sessions WHERE id = ?1", params![id])
            .map_err(map_sql)?;
        tx.commit().map_err(map_sql)?;
        Ok(n > 0)
    })
}

pub fn clear_session(id: &str) -> Result<ChatSession, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        fts_delete_session(&tx, id)?;
        tx.execute(
            "DELETE FROM chat_messages WHERE session_id = ?1",
            params![id],
        )
        .map_err(map_sql)?;
        tx.execute(
            "UPDATE chat_sessions SET message_count = 0, updated_at = ?1 WHERE id = ?2",
            params![now_ms(), id],
        )
        .map_err(map_sql)?;
        tx.commit().map_err(map_sql)?;
        row_to_session(conn, id, false)
    })
}

fn message_ordinal_row(
    conn: &Connection,
    session_id: &str,
    ordinal: i64,
) -> Result<Option<(String, Option<i64>)>, String> {
    conn.query_row(
        "SELECT COALESCE(kind, 'message'), superseded_by_ordinal
         FROM chat_messages
         WHERE session_id = ?1 AND ordinal = ?2",
        params![session_id, ordinal],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(map_sql)
}

/// Mark `ordinal` as replaced by `superseded_by`. Same pair is idempotent.
pub fn supersede_message(id: &str, ordinal: i64, superseded_by: i64) -> Result<(), String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        if !session_exists(conn, id)? {
            return Err(format!("session not found: {id}"));
        }
        if superseded_by <= ordinal {
            return Err(format!(
                "supersededBy must be greater than ordinal (ordinal={ordinal}, supersededBy={superseded_by})"
            ));
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let Some((kind, current)) = message_ordinal_row(&tx, id, ordinal)? else {
            return Err(format!("message not found: ordinal {ordinal}"));
        };
        if message_ordinal_row(&tx, id, superseded_by)?.is_none() {
            return Err(format!("message not found: ordinal {superseded_by}"));
        }
        if current == Some(superseded_by) {
            tx.commit().map_err(map_sql)?;
            return Ok(());
        }
        if let Some(existing) = current {
            return Err(format!(
                "message ordinal {ordinal} already superseded by {existing}"
            ));
        }
        tx.execute(
            "UPDATE chat_messages
             SET superseded_by_ordinal = ?1
             WHERE session_id = ?2 AND ordinal = ?3 AND superseded_by_ordinal IS NULL",
            params![superseded_by, id, ordinal],
        )
        .map_err(map_sql)?;
        if kind == "message" {
            tx.execute(
                "UPDATE chat_sessions
                 SET message_count = CASE WHEN message_count > 0 THEN message_count - 1 ELSE 0 END,
                     updated_at = ?1
                 WHERE id = ?2",
                params![now_ms(), id],
            )
            .map_err(map_sql)?;
        } else {
            tx.execute(
                "UPDATE chat_sessions SET updated_at = ?1 WHERE id = ?2",
                params![now_ms(), id],
            )
            .map_err(map_sql)?;
        }
        tx.commit().map_err(map_sql)?;
        Ok(())
    })
}

pub fn session_count() -> Result<i64, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        conn.query_row("SELECT COUNT(*) FROM chat_sessions", [], |r| r.get(0))
            .map_err(map_sql)
    })
}

pub fn message_count() -> Result<i64, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        conn.query_row("SELECT COUNT(*) FROM chat_messages", [], |r| r.get(0))
            .map_err(map_sql)
    })
}

fn like_escape(q: &str) -> String {
    q.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn snippet_for(content: &str, query: &str) -> String {
    let lower = content.to_ascii_lowercase();
    let q = query.to_ascii_lowercase();
    let idx = lower.find(&q).unwrap_or(0);
    let start = content
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|i| *i < idx.saturating_sub(24))
        .last()
        .unwrap_or(0);
    let slice: String = content[start..].chars().take(80).collect();
    if start > 0 {
        format!("…{slice}")
    } else {
        slice
    }
}

pub fn search_messages(query: &str, limit: usize) -> Result<Vec<ChatSearchHit>, String> {
    sqlite::init()?;
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 100) as i64;
    sqlite::with_conn(|conn| {
        let mut out = Vec::new();
        if fts_enabled(conn) {
            let match_q = q.replace('"', "\"\"");
            let mut stmt = conn
                .prepare(
                    "SELECT chat_messages_fts.session_id, chat_messages_fts.role,
                            snippet(chat_messages_fts, 2, '', '', '…', 12),
                            chat_messages_fts.created_at
                     FROM chat_messages_fts
                     INNER JOIN chat_messages
                       ON chat_messages.id = chat_messages_fts.message_id
                     WHERE chat_messages_fts MATCH ?1
                       AND chat_messages.superseded_by_ordinal IS NULL
                     LIMIT ?2",
                )
                .map_err(map_sql)?;
            let rows = stmt
                .query_map(params![format!("\"{match_q}\""), limit], |r| {
                    Ok(ChatSearchHit {
                        session_id: r.get(0)?,
                        role: r.get(1)?,
                        snippet: r.get(2)?,
                        created_at: r.get::<_, i64>(3)? as u64,
                    })
                })
                .map_err(map_sql)?;
            for row in rows {
                out.push(row.map_err(map_sql)?);
            }
            if !out.is_empty() {
                return Ok(out);
            }
            // FTS tokenizers can miss CJK substrings; fall through to LIKE.
        }
        let pattern = format!("%{}%", like_escape(q));
        let mut stmt = conn
            .prepare(
                "SELECT session_id, role, content, created_at FROM chat_messages
                 WHERE COALESCE(kind, 'message') = 'message'
                   AND superseded_by_ordinal IS NULL
                   AND content LIKE ?1 ESCAPE '\\'
                 ORDER BY created_at DESC
                 LIMIT ?2",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![pattern, limit], |r| {
                let content: String = r.get(2)?;
                Ok(ChatSearchHit {
                    session_id: r.get(0)?,
                    role: r.get(1)?,
                    snippet: snippet_for(&content, q),
                    created_at: r.get::<_, i64>(3)? as u64,
                })
            })
            .map_err(map_sql)?;
        for row in rows {
            out.push(row.map_err(map_sql)?);
        }
        Ok(out)
    })
}

pub fn audit_append(record: &AuditRecord) -> Result<(), String> {
    sqlite::init()?;
    let payload = serde_json::to_string(record).map_err(|e| e.to_string())?;
    let id = random_hex(16);
    let ok = if record.outcome == "ok" { 1 } else { 0 };
    sqlite::with_conn(|conn| {
        conn.execute(
            "INSERT INTO audit_log (id, ts, tool_id, action_id, ok, payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                record.ts_start as i64,
                record.tool_id,
                record.action_id,
                ok,
                payload
            ],
        )
        .map_err(map_sql)?;
        Ok(())
    })
}

fn decode_audit_payload(payload: &str) -> serde_json::Value {
    serde_json::from_str(payload).unwrap_or_else(|_| serde_json::json!({ "raw": payload }))
}

pub fn audit_tail(limit: usize) -> Result<Vec<serde_json::Value>, String> {
    sqlite::init()?;
    let limit = limit.max(1) as i64;
    sqlite::with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT payload FROM (
                    SELECT id, ts, payload FROM audit_log ORDER BY ts DESC, id DESC LIMIT ?1
                 ) ORDER BY ts ASC, id ASC",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))
            .map_err(map_sql)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(decode_audit_payload(&row.map_err(map_sql)?));
        }
        Ok(out)
    })
}

pub fn audit_tail_records(limit: usize) -> Result<Vec<AuditRecord>, String> {
    sqlite::init()?;
    let limit = limit.max(1) as i64;
    sqlite::with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT payload FROM (
                    SELECT id, ts, payload FROM audit_log ORDER BY ts DESC, id DESC LIMIT ?1
                 ) ORDER BY ts ASC, id ASC",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))
            .map_err(map_sql)?;
        let mut out = Vec::new();
        for row in rows {
            if let Ok(rec) = serde_json::from_str::<AuditRecord>(&row.map_err(map_sql)?) {
                out.push(rec);
            }
        }
        Ok(out)
    })
}

pub fn audit_clear() -> Result<(), String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        conn.execute("DELETE FROM audit_log", []).map_err(map_sql)?;
        Ok(())
    })
}

pub fn audit_count() -> Result<i64, String> {
    sqlite::init()?;
    sqlite::with_conn(|conn| {
        conn.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0))
            .map_err(map_sql)
    })
}

pub fn issue_token(
    capability_id: &str,
    args: &serde_json::Value,
    context: &str,
    ttl_ms: i64,
) -> Result<IssuedToken, String> {
    sqlite::init()?;
    let token = random_hex(32);
    let token_id = random_hex(8);
    let token_hash = hash_token(&token);
    let created = now_ms();
    let expires = created + ttl_ms.max(1);
    sqlite::with_conn(|conn| {
        conn.execute(
            "INSERT INTO confirmation_tokens
             (id, token_hash, capability_id, args_hash, context, created_at, expires_at, used_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
            params![
                token_id,
                token_hash,
                capability_id,
                args_hash(args),
                context,
                created,
                expires
            ],
        )
        .map_err(map_sql)?;
        Ok(())
    })?;
    Ok(IssuedToken {
        token_id,
        token,
        issued_at: created.max(0) as u64,
        expires_at: expires.max(0) as u64,
    })
}

/// Consume a one-time token. Uses `BEGIN IMMEDIATE` so concurrent IPC
/// processes cannot both observe `used_at IS NULL`.
pub fn consume_token(
    token: &str,
    capability_id: &str,
    args: &serde_json::Value,
    context: &str,
) -> Result<String, TokenConsumeError> {
    if token.trim().is_empty() {
        return Err(TokenConsumeError::Missing);
    }
    if sqlite::init().is_err() {
        return Err(TokenConsumeError::NotFound);
    }
    let token_hash = hash_token(token.trim());
    let expected_args = args_hash(args);
    match sqlite::with_conn(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sql)?;
        let row: Option<(String, String, String, String, i64, Option<i64>)> = tx
            .query_row(
                "SELECT id, capability_id, args_hash, context, expires_at, used_at
                 FROM confirmation_tokens WHERE token_hash = ?1",
                params![token_hash],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()
            .map_err(map_sql)?;
        let Some((id, cap, stored_args, stored_ctx, expires_at, used_at)) = row else {
            return Ok(Err(TokenConsumeError::NotFound));
        };
        if used_at.is_some() {
            return Ok(Err(TokenConsumeError::AlreadyUsed));
        }
        if now_ms() > expires_at {
            return Ok(Err(TokenConsumeError::Expired));
        }
        if cap != capability_id || stored_args != expected_args || stored_ctx != context {
            return Ok(Err(TokenConsumeError::Mismatch));
        }
        let n = tx
            .execute(
                "UPDATE confirmation_tokens SET used_at = ?1
                 WHERE id = ?2 AND used_at IS NULL AND expires_at >= ?3",
                params![now_ms(), id, now_ms()],
            )
            .map_err(map_sql)?;
        if n != 1 {
            return Ok(Err(TokenConsumeError::AlreadyUsed));
        }
        tx.commit().map_err(map_sql)?;
        Ok(Ok(id))
    }) {
        Ok(inner) => inner,
        Err(_) => Err(TokenConsumeError::NotFound),
    }
}

/// Mark a token used and expired so a later consume cannot succeed.
pub fn revoke_token(token: &str) -> Result<(), String> {
    if token.trim().is_empty() {
        return Ok(());
    }
    sqlite::init()?;
    let token_hash = hash_token(token.trim());
    sqlite::with_conn(|conn| {
        conn.execute(
            "UPDATE confirmation_tokens
             SET used_at = COALESCE(used_at, ?1), expires_at = 0
             WHERE token_hash = ?2",
            params![now_ms(), token_hash],
        )
        .map_err(map_sql)?;
        Ok(())
    })
}

#[cfg(test)]
pub fn force_expire_token(token: &str) -> Result<(), String> {
    sqlite::init()?;
    let token_hash = hash_token(token);
    sqlite::with_conn(|conn| {
        conn.execute(
            "UPDATE confirmation_tokens SET expires_at = 0 WHERE token_hash = ?1",
            params![token_hash],
        )
        .map_err(map_sql)?;
        Ok(())
    })
}

#[cfg(test)]
pub fn token_used(token: &str) -> Result<bool, String> {
    sqlite::init()?;
    let token_hash = hash_token(token);
    sqlite::with_conn(|conn| {
        let used: Option<i64> = conn
            .query_row(
                "SELECT used_at FROM confirmation_tokens WHERE token_hash = ?1",
                params![token_hash],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql)?;
        Ok(used.is_some())
    })
}

fn insert_session_row(conn: &Connection, session: &ChatSession) -> Result<(), String> {
    if session_exists(conn, &session.id)? {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO chat_sessions
         (id, created_at, updated_at, model, effort, title, message_count, payload_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
        params![
            session.id,
            session.created_at as i64,
            session.updated_at as i64,
            session.model,
            session.effort,
            session.title,
            session.messages.len() as i64
        ],
    )
    .map_err(map_sql)?;
    for (ordinal, msg) in session.messages.iter().enumerate() {
        let mid = msg
            .id
            .clone()
            .unwrap_or_else(|| format!("{}-{}", session.id, ordinal));
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM chat_messages WHERE id = ?1",
                params![mid],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql)?;
        if exists.is_some() {
            continue;
        }
        let role_s = role_str(&msg.role);
        conn.execute(
            "INSERT INTO chat_messages
             (id, session_id, role, content, created_at, ordinal, kind, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'message', NULL)",
            params![
                mid,
                session.id,
                role_s,
                msg.content,
                msg.created_at as i64,
                ordinal as i64
            ],
        )
        .map_err(map_sql)?;
        fts_insert(
            conn,
            &session.id,
            role_s,
            &msg.content,
            msg.created_at as i64,
            &mid,
        )?;
    }
    Ok(())
}

fn parse_chat_jsonl(path: &Path) -> Result<(ChatSession, Vec<String>), String> {
    let f = File::open(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut errors = Vec::new();
    let mut lines = Vec::new();
    for (i, raw) in BufReader::new(f).lines().enumerate() {
        let Ok(raw) = raw else { continue };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<crate::core::chat::ChatLine>(trimmed) {
            Ok(line) => lines.push(line),
            Err(e) => {
                let msg = format!("{}:{} skip bad line: {e}", path.display(), i + 1);
                eprintln!("quickbar: {msg}");
                errors.push(msg);
            }
        }
    }
    let session = crate::core::chat::session_from_imported_lines(&lines, path)
        .ok_or_else(|| format!("invalid session file {}", path.display()))?;
    Ok((session, errors))
}

fn import_chats(conn: &Connection, data_dir: &Path) -> Result<Vec<String>, String> {
    let dir = data_dir.join("chats");
    let mut errors = Vec::new();
    if !dir.is_dir() {
        return Ok(errors);
    }
    let mut files: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("jsonl"))
        .collect();
    files.sort();
    for path in files {
        match parse_chat_jsonl(&path) {
            Ok((session, mut line_errs)) => {
                errors.append(&mut line_errs);
                if let Err(e) = insert_session_row(conn, &session) {
                    let msg = format!("skip chat {}: {e}", path.display());
                    eprintln!("quickbar: {msg}");
                    errors.push(msg);
                }
            }
            Err(e) => {
                let msg = format!("skip chat {}: {e}", path.display());
                eprintln!("quickbar: {msg}");
                errors.push(msg);
            }
        }
    }
    Ok(errors)
}

fn import_audit_file(conn: &Connection, path: &Path) -> Result<Vec<String>, String> {
    let mut errors = Vec::new();
    if !path.exists() {
        return Ok(errors);
    }
    let f = File::open(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    for (i, raw) in BufReader::new(f).lines().enumerate() {
        let Ok(raw) = raw else { continue };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<AuditRecord>(trimmed) {
            Ok(rec) => {
                let payload = serde_json::to_string(&rec).unwrap_or_else(|_| trimmed.to_string());
                let id = sha256_hex(format!("{}:{}:{}", path.display(), i, payload).as_bytes());
                let ok = if rec.outcome == "ok" { 1 } else { 0 };
                let exists: Option<String> = conn
                    .query_row("SELECT id FROM audit_log WHERE id = ?1", params![id], |r| {
                        r.get(0)
                    })
                    .optional()
                    .map_err(map_sql)?;
                if exists.is_some() {
                    continue;
                }
                conn.execute(
                    "INSERT INTO audit_log (id, ts, tool_id, action_id, ok, payload)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        id,
                        rec.ts_start as i64,
                        rec.tool_id,
                        rec.action_id,
                        ok,
                        payload
                    ],
                )
                .map_err(map_sql)?;
            }
            Err(e) => {
                let msg = format!("{}:{} skip bad audit line: {e}", path.display(), i + 1);
                eprintln!("quickbar: {msg}");
                errors.push(msg);
            }
        }
    }
    Ok(errors)
}

fn archive_legacy(data_dir: &Path) -> Result<(), String> {
    let ts = unix_ts();
    let chats = data_dir.join("chats");
    if chats.is_dir() {
        let dest = data_dir.join(format!("chats.migrated-{ts}"));
        fs::rename(&chats, &dest)
            .map_err(|e| format!("archive {} -> {}: {e}", chats.display(), dest.display()))?;
    }
    for name in [
        "audit.jsonl",
        "audit.jsonl.1",
        "audit.jsonl.2",
        "audit.jsonl.3",
    ] {
        let path = data_dir.join(name);
        if path.exists() {
            let dest = data_dir.join(format!("{name}.migrated-{ts}"));
            fs::rename(&path, &dest)
                .map_err(|e| format!("archive {} -> {}: {e}", path.display(), dest.display()))?;
        }
    }
    Ok(())
}

pub fn import_legacy_if_needed(conn: &mut Connection, data_dir: &Path) -> Result<(), String> {
    let migration = get_meta(conn, META_HISTORY_MIGRATION)?;
    let chats = data_dir.join("chats");
    let audit = data_dir.join("audit.jsonl");
    let has_legacy = chats.is_dir()
        || audit.exists()
        || data_dir.join("audit.jsonl.1").exists()
        || data_dir.join("audit.jsonl.2").exists();

    if migration.as_deref() == Some("done") {
        return Ok(());
    }
    if migration.as_deref() == Some("imported") {
        archive_legacy(data_dir)?;
        upsert_meta(conn, META_HISTORY_MIGRATION, "done")?;
        return Ok(());
    }
    if !has_legacy {
        upsert_meta(conn, META_HISTORY_MIGRATION, "done")?;
        return Ok(());
    }

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sql)?;
    let mut errors = import_chats(&tx, data_dir)?;
    for name in [
        "audit.jsonl",
        "audit.jsonl.1",
        "audit.jsonl.2",
        "audit.jsonl.3",
    ] {
        errors.extend(import_audit_file(&tx, &data_dir.join(name))?);
    }
    // Bad lines are skipped and logged; still archive so the next start is
    // idempotent. The archived copies keep the original bytes for recovery.
    if !errors.is_empty() {
        eprintln!(
            "quickbar: chat/audit import skipped {} bad line(s)",
            errors.len()
        );
    }
    upsert_meta(&tx, META_HISTORY_MIGRATION, "imported")?;
    tx.commit().map_err(map_sql)?;
    archive_legacy(data_dir)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sql)?;
    upsert_meta(&tx, META_HISTORY_MIGRATION, "done")?;
    tx.commit().map_err(map_sql)?;
    Ok(())
}
