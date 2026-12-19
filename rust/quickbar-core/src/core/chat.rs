//! Quick Chat session storage in `<data>/state.db`.
//!
//! Legacy `chats/*.jsonl` files are imported on first open and archived.

use crate::core::paths::resolve_data_dir;
use crate::core::store::history;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatLine {
    Session {
        id: String,
        #[serde(rename = "createdAt")]
        created_at: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
    Message {
        role: ChatRole,
        content: String,
        #[serde(rename = "createdAt")]
        created_at: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    Title {
        title: String,
        #[serde(rename = "updatedAt")]
        updated_at: u64,
    },
    Model {
        model: String,
        #[serde(rename = "updatedAt")]
        updated_at: u64,
    },
    Effort {
        effort: String,
        #[serde(rename = "updatedAt")]
        updated_at: u64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
    pub created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// One stored chat event (`kind=message|tool_call|tool_result|error|meta`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatItem {
    pub ordinal: i64,
    pub kind: String,
    pub role: Option<String>,
    pub content: Option<String>,
    pub payload: Option<Value>,
    pub created_at: u64,
    /// Set when `chat_show` is called with `includeSuperseded: true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLogEventResult {
    pub id: String,
    pub ordinal: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Session reasoning effort. `None` means the file never stored one (legacy).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub messages: Vec<ChatMessage>,
    /// Full event sequence for this session, ordered by `ordinal`.
    #[serde(default)]
    pub items: Vec<ChatItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSessionSummary {
    pub id: String,
    pub title: String,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub message_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Keep at most this many chat sessions in `<data>/state.db`.
pub const MAX_RETAINED_SESSIONS: usize = 20;

/// Delete oldest sessions so only the newest [`MAX_RETAINED_SESSIONS`] remain.
/// Recency is `max(createdAt, updatedAt)`. Returns how many sessions were removed.
pub fn prune_old_sessions() -> Result<usize, String> {
    prune_old_sessions_keeping(MAX_RETAINED_SESSIONS)
}

pub fn prune_old_sessions_keeping(keep: usize) -> Result<usize, String> {
    history::prune_sessions_keeping(keep)
}

pub fn chats_dir() -> PathBuf {
    resolve_data_dir().join("chats")
}

pub fn session_path(id: &str) -> PathBuf {
    chats_dir().join(format!("{}.jsonl", sanitize_session_id(id)))
}

pub fn sanitize_session_id(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
        }
    }
    if out.is_empty() {
        format!("chat-{}", now_ms())
    } else {
        out.chars().take(80).collect()
    }
}

/// Reconstruct a session from legacy JSONL lines (migration / tests).
pub fn session_from_imported_lines(lines: &[ChatLine], path: &Path) -> Option<ChatSession> {
    session_from_lines(lines, Some(path))
}

fn session_from_lines(lines: &[ChatLine], path: Option<&Path>) -> Option<ChatSession> {
    let mut id = None;
    let mut created_at = 0u64;
    let mut model = None;
    let mut effort = None;
    let mut title = None;
    let mut updated_at = 0u64;
    let mut messages = Vec::new();

    for line in lines {
        match line {
            ChatLine::Session {
                id: sid,
                created_at: ts,
                model: m,
                effort: e,
            } => {
                id = Some(sid.clone());
                created_at = *ts;
                updated_at = updated_at.max(*ts);
                if m.is_some() {
                    model = m.clone();
                }
                if e.is_some() {
                    effort = e.clone();
                }
            }
            ChatLine::Message {
                role,
                content,
                created_at: ts,
                id: mid,
            } => {
                updated_at = updated_at.max(*ts);
                messages.push(ChatMessage {
                    role: role.clone(),
                    content: content.clone(),
                    created_at: *ts,
                    id: mid.clone(),
                });
            }
            ChatLine::Title {
                title: t,
                updated_at: ts,
            } => {
                title = Some(t.clone());
                updated_at = updated_at.max(*ts);
            }
            ChatLine::Model {
                model: m,
                updated_at: ts,
            } => {
                model = Some(m.clone());
                updated_at = updated_at.max(*ts);
            }
            ChatLine::Effort {
                effort: e,
                updated_at: ts,
            } => {
                effort = Some(e.clone());
                updated_at = updated_at.max(*ts);
            }
        }
    }

    let id = id?;
    let stored = title.unwrap_or_default();
    let resolved = display_session_title(&stored, &messages);
    Some(ChatSession {
        id,
        title: resolved,
        created_at,
        updated_at: if updated_at == 0 {
            created_at
        } else {
            updated_at
        },
        model,
        effort,
        items: messages
            .iter()
            .enumerate()
            .map(|(ordinal, m)| ChatItem {
                ordinal: ordinal as i64,
                kind: "message".into(),
                role: Some(match m.role {
                    ChatRole::User => "user".into(),
                    ChatRole::Assistant => "assistant".into(),
                    ChatRole::System => "system".into(),
                }),
                content: Some(m.content.clone()),
                payload: None,
                created_at: m.created_at,
                superseded_by: None,
            })
            .collect(),
        messages,
        path: path.map(|p| p.display().to_string()),
    })
}

pub fn normalize_effort(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    if t.is_empty() {
        "default".into()
    } else {
        t
    }
}

const TITLE_MAX_CHARS: usize = 24;
const DEFAULT_CHAT_TITLE: &str = "新聊天";

/// Build a session title from the first user message.
///
/// Strips markdown code fences and collapses whitespace, then truncates to
/// 24 characters (CJK counted as one char; English prefers a word boundary)
/// and appends `…` when truncated. Empty input becomes `新聊天`.
pub fn auto_title_from_user_message(content: &str) -> String {
    let normalized = normalize_title_source(content);
    if normalized.is_empty() {
        return DEFAULT_CHAT_TITLE.into();
    }
    truncate_title(&normalized, TITLE_MAX_CHARS)
}

/// Keep a user-set or already generated title; otherwise derive from messages.
pub fn display_session_title(stored: &str, messages: &[ChatMessage]) -> String {
    let trimmed = stored.trim();
    if !trimmed.is_empty() && trimmed != DEFAULT_CHAT_TITLE {
        return stored.to_string();
    }
    messages
        .iter()
        .find(|m| matches!(m.role, ChatRole::User))
        .map(|m| auto_title_from_user_message(&m.content))
        .unwrap_or_else(|| DEFAULT_CHAT_TITLE.into())
}

fn normalize_title_source(content: &str) -> String {
    strip_markdown_code_fences(content)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_markdown_code_fences(content: &str) -> String {
    let mut out = String::new();
    let mut in_fence = false;
    for line in content.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

fn truncate_title(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    let mut end = max_chars;
    let last = chars[end - 1];
    let next = chars[end];
    if is_word_char(last) && is_word_char(next) {
        if let Some(pos) = chars[..end].iter().rposition(|c| c.is_whitespace()) {
            if pos > 0 {
                end = pos;
            }
        }
    }
    let mut out: String = chars[..end].iter().collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// Chat-module model used when creating a session (settings default).
pub fn default_chat_model() -> Option<String> {
    let prefs = crate::core::prefs::Prefs::load();
    crate::core::agent::resolve_feature_agent_cached(
        crate::core::agent::AiFeature::Chat,
        None,
        &prefs,
    )
    .map(|r| r.label)
    .or_else(|| crate::core::intent::effective_model_label(prefs.default_llm_model.as_deref()))
}

/// Chat-module effort used as the new-session default and legacy fallback.
pub fn default_chat_effort() -> String {
    let prefs = crate::core::prefs::Prefs::load();
    crate::core::agent::module_effort(crate::core::agent::AiFeature::Chat, &prefs)
}

pub fn create_session(
    model: Option<String>,
    effort: Option<String>,
) -> Result<ChatSession, String> {
    let effort = effort
        .as_deref()
        .map(normalize_effort)
        .or_else(|| Some(default_chat_effort()));
    history::create_session(model, effort)
}

pub fn load_session(id: &str) -> Result<ChatSession, String> {
    load_session_opts(id, false)
}

pub fn load_session_opts(id: &str, include_superseded: bool) -> Result<ChatSession, String> {
    history::load_session(&sanitize_session_id(id), include_superseded)
}

pub fn supersede_message(id: &str, ordinal: i64, superseded_by: i64) -> Result<(), String> {
    history::supersede_message(&sanitize_session_id(id), ordinal, superseded_by)
}

pub fn list_sessions(query: Option<&str>) -> Result<Vec<ChatSessionSummary>, String> {
    history::list_sessions(query)
}

pub fn append_message(
    id: &str,
    role: ChatRole,
    content: String,
    message_id: Option<String>,
) -> Result<ChatMessage, String> {
    history::append_message(&sanitize_session_id(id), role, content, message_id)
}

pub fn log_event(
    id: &str,
    kind: &str,
    role: Option<&str>,
    content: Option<&str>,
    payload: Option<&Value>,
) -> Result<ChatLogEventResult, String> {
    history::log_event(&sanitize_session_id(id), kind, role, content, payload)
}

pub fn rename_session(id: &str, title: &str) -> Result<ChatSession, String> {
    history::rename_session(&sanitize_session_id(id), title)
}

pub fn set_session_model(id: &str, model: &str) -> Result<ChatSession, String> {
    history::set_session_model(&sanitize_session_id(id), model)
}

pub fn set_session_effort(id: &str, effort: &str) -> Result<ChatSession, String> {
    history::set_session_effort(&sanitize_session_id(id), &normalize_effort(effort))
}

pub fn delete_session(id: &str) -> Result<bool, String> {
    history::delete_session(&sanitize_session_id(id))
}

pub fn clear_session(id: &str) -> Result<ChatSession, String> {
    history::clear_session(&sanitize_session_id(id))
}

pub fn search_sessions(query: &str, limit: usize) -> Result<Vec<history::ChatSearchHit>, String> {
    history::search_messages(query, limit)
}

/// Non-streaming chat completion against Splash / Ollama OpenAI-compatible APIs.
pub fn complete_chat(
    base_url: &str,
    model: &str,
    messages: &[ChatMessage],
    timeout_secs: u64,
) -> Result<String, String> {
    let body = serde_json::json!({
        "model": model,
        "stream": false,
        "messages": messages.iter().map(|m| {
            serde_json::json!({
                "role": match m.role {
                    ChatRole::User => "user",
                    ChatRole::Assistant => "assistant",
                    ChatRole::System => "system",
                },
                "content": m.content,
            })
        }).collect::<Vec<_>>(),
    });
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let resp = ureq::post(&url)
        .timeout(std::time::Duration::from_secs(timeout_secs.max(5)))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| format!("chat http: {e}"))?;
    let text = resp.into_string().map_err(|e| format!("read: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("json: {e}"))?;
    v.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("no content in response: {text}"))
}

/// Resolved chat routing — App AI chat goes through Agent Providers (Pi today).
#[derive(Debug, Clone)]
pub enum ChatRoute {
    Agent {
        agent_id: String,
        provider: String,
        model: String,
        locality: &'static str,
    },
}

impl ChatRoute {
    pub fn locality(&self) -> &'static str {
        match self {
            Self::Agent { locality, .. } => locality,
        }
    }
}

/// Resolve a session/model label to an Agent Provider route (Pi).
pub fn resolve_chat_route(model: &str) -> ChatRoute {
    let m = model.trim();
    let prefs = crate::core::prefs::Prefs::load();
    let object = if crate::core::intent::is_placeholder_model(m) {
        None
    } else {
        Some(m)
    };
    if let Some(r) = crate::core::agent::resolve_feature_agent(
        crate::core::agent::AiFeature::Chat,
        object,
        &prefs,
    ) {
        return chat_route_from_backend(&crate::core::intent::ModelBackend::from_resolved(&r));
    }
    // Last resort: parse pi: even if not currently listed (caller surfaces install/key errors).
    if let Some((provider, model_id)) = crate::core::intent::parse_pi_model_ref(m) {
        let locality = if provider == "splash" || provider == "ollama" {
            "本地"
        } else {
            "云端"
        };
        return ChatRoute::Agent {
            agent_id: "pi".into(),
            provider,
            model: model_id,
            locality,
        };
    }
    ChatRoute::Agent {
        agent_id: "pi".into(),
        provider: "splash".into(),
        model: m.to_string(),
        locality: "本地",
    }
}

fn chat_route_from_backend(backend: &crate::core::intent::ModelBackend) -> ChatRoute {
    match backend {
        crate::core::intent::ModelBackend::Agent {
            agent_id,
            provider,
            model,
        } => {
            let locality = if provider == "splash" || provider == "ollama" {
                "本地"
            } else {
                "云端"
            };
            ChatRoute::Agent {
                agent_id: agent_id.clone(),
                provider: provider.clone(),
                model: model.clone(),
                locality,
            }
        }
    }
}

/// Compatibility shim — returns a synthetic base + storage label for older callers.
pub fn resolve_provider_base(model: &str) -> (&'static str, String, &'static str) {
    match resolve_chat_route(model) {
        ChatRoute::Agent {
            agent_id,
            provider,
            model,
            locality,
        } => {
            let label = if agent_id == "pi" {
                format!("pi:{provider}/{model}")
            } else {
                format!("{agent_id}:{provider}/{model}")
            };
            ("agent://pi", label, locality)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::store::sqlite;
    use std::env;
    use std::fs;

    fn with_temp_data<R>(name: &str, f: impl FnOnce(&std::path::Path) -> R) -> R {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        sqlite::reset_for_tests();
        let out = f(&tmp);
        sqlite::reset_for_tests();
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
        out
    }

    #[test]
    fn sqlite_session_roundtrip() {
        with_temp_data("roundtrip", |_| {
            let session =
                create_session(Some("splash/local/qwen".into()), Some("default".into())).unwrap();
            append_message(&session.id, ChatRole::User, "你好世界".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "你好！".into(), None).unwrap();
            let loaded = load_session(&session.id).unwrap();
            assert_eq!(loaded.messages.len(), 2);
            assert!(loaded.title.contains("你好") || loaded.title == "新聊天");
            let listed = list_sessions(Some("你好")).unwrap();
            assert_eq!(listed.len(), 1);
            rename_session(&session.id, "测试会话").unwrap();
            assert_eq!(load_session(&session.id).unwrap().title, "测试会话");
            clear_session(&session.id).unwrap();
            assert!(load_session(&session.id).unwrap().messages.is_empty());
            assert!(delete_session(&session.id).unwrap());
        });
    }

    #[test]
    fn migrates_legacy_jsonl_skips_bad_lines_and_archives() {
        with_temp_data("migrate", |tmp| {
            fs::create_dir_all(tmp.join("chats")).unwrap();
            fs::write(
                tmp.join("chats/chat-x.jsonl"),
                "{\"type\":\"session\",\"id\":\"chat-x\",\"createdAt\":1,\"model\":\"m\"}\nnot-json\n{\"type\":\"message\",\"role\":\"user\",\"content\":\"hi\",\"createdAt\":2}\n{\"type\":\"message\",\"role\":\"assistant\",\"content\":\"",
            )
            .unwrap();
            let session = load_session("chat-x").unwrap();
            assert_eq!(session.messages.len(), 1);
            assert_eq!(session.effort, None);
            assert!(!tmp.join("chats").exists());
            let archived = fs::read_dir(tmp).unwrap().filter_map(|e| e.ok()).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("chats.migrated-")
            });
            assert!(archived);

            sqlite::reset_for_tests();
            let again = load_session("chat-x").unwrap();
            assert_eq!(again.messages.len(), 1);
        });
    }

    #[test]
    fn session_effort_roundtrip_and_legacy_fallback() {
        with_temp_data("effort", |tmp| {
            fs::create_dir_all(tmp.join("chats")).unwrap();
            fs::write(
                tmp.join("chats/chat-legacy.jsonl"),
                "{\"type\":\"session\",\"id\":\"chat-legacy\",\"createdAt\":1,\"model\":\"m\"}\n",
            )
            .unwrap();

            let created =
                create_session(Some("pi:splash/local".into()), Some("high".into())).unwrap();
            assert_eq!(created.effort.as_deref(), Some("high"));
            let loaded = load_session(&created.id).unwrap();
            assert_eq!(loaded.model.as_deref(), Some("pi:splash/local"));
            assert_eq!(loaded.effort.as_deref(), Some("high"));

            let updated = set_session_effort(&created.id, "low").unwrap();
            assert_eq!(updated.effort.as_deref(), Some("low"));
            set_session_model(&created.id, "pi:ollama/qwen").unwrap();
            let again = load_session(&created.id).unwrap();
            assert_eq!(again.model.as_deref(), Some("pi:ollama/qwen"));
            assert_eq!(again.effort.as_deref(), Some("low"));

            clear_session(&created.id).unwrap();
            let cleared = load_session(&created.id).unwrap();
            assert!(cleared.messages.is_empty());
            assert_eq!(cleared.effort.as_deref(), Some("low"));
            assert_eq!(cleared.model.as_deref(), Some("pi:ollama/qwen"));

            let old = load_session("chat-legacy").unwrap();
            assert_eq!(old.effort, None);
            let filled = set_session_effort("chat-legacy", "high").unwrap();
            assert_eq!(filled.effort.as_deref(), Some("high"));
        });
    }

    fn write_session_file(dir: &std::path::Path, id: &str, created_at: u64, updated_at: u64) {
        let path = dir.join(format!("{id}.jsonl"));
        let mut body = format!(
            "{{\"type\":\"session\",\"id\":\"{id}\",\"createdAt\":{created_at},\"model\":\"m\"}}\n"
        );
        if updated_at > created_at {
            body.push_str(&format!(
                "{{\"type\":\"message\",\"role\":\"user\",\"content\":\"hi\",\"createdAt\":{updated_at}}}\n"
            ));
        }
        fs::write(&path, body).unwrap();
    }

    #[test]
    fn prune_keeps_newest_twenty_sessions() {
        with_temp_data("prune", |tmp| {
            fs::create_dir_all(tmp.join("chats")).unwrap();
            let chats = tmp.join("chats");
            for i in 1..=25u64 {
                write_session_file(&chats, &format!("chat-{i:02}"), i * 1000, i * 1000 + 10);
            }
            let removed = prune_old_sessions().unwrap();
            assert_eq!(removed, 5);
            assert_eq!(
                history::session_count().unwrap(),
                MAX_RETAINED_SESSIONS as i64
            );
            assert_eq!(history::message_count().unwrap(), 20);
            for i in 1..=5u64 {
                assert!(
                    load_session(&format!("chat-{i:02}")).is_err(),
                    "oldest session chat-{i:02} should be deleted"
                );
            }
            for i in 6..=25u64 {
                let s = load_session(&format!("chat-{i:02}")).unwrap();
                assert_eq!(s.messages.len(), 1);
            }
        });
    }

    #[test]
    fn create_session_prunes_to_retention_limit() {
        with_temp_data("prune-create", |tmp| {
            fs::create_dir_all(tmp.join("chats")).unwrap();
            let chats = tmp.join("chats");
            for i in 1..=20u64 {
                write_session_file(&chats, &format!("old-{i:02}"), i * 1000, i * 1000);
            }
            let created =
                create_session(Some("splash/local/qwen".into()), Some("default".into())).unwrap();
            assert_eq!(
                history::session_count().unwrap(),
                MAX_RETAINED_SESSIONS as i64
            );
            load_session(&created.id).unwrap();
            assert!(
                load_session("old-01").is_err(),
                "creating a 21st session should drop the oldest"
            );
        });
    }

    #[test]
    fn search_hits_and_limit() {
        with_temp_data("search", |_| {
            let a = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&a.id, ChatRole::User, "alpha unique-token-xyz".into(), None).unwrap();
            append_message(
                &a.id,
                ChatRole::Assistant,
                "reply about unique-token-xyz".into(),
                None,
            )
            .unwrap();
            let b = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&b.id, ChatRole::User, "unrelated chatter".into(), None).unwrap();
            let hits = search_sessions("unique-token-xyz", 10).unwrap();
            assert!(hits.len() >= 2, "{hits:?}");
            assert!(hits.iter().all(|h| h.session_id == a.id));
            let limited = search_sessions("unique-token-xyz", 1).unwrap();
            assert_eq!(limited.len(), 1);
        });
    }

    fn column_names(tmp: &std::path::Path, table: &str) -> Vec<String> {
        let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    fn write_legacy_v2_store(tmp: &std::path::Path) {
        let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO meta (key, value) VALUES ('schema', '2');
            CREATE TABLE chat_sessions (
              id TEXT PRIMARY KEY,
              created_at INTEGER NOT NULL,
              updated_at INTEGER NOT NULL,
              model TEXT,
              effort TEXT,
              title TEXT NOT NULL,
              message_count INTEGER NOT NULL DEFAULT 0,
              payload_json TEXT
            );
            CREATE TABLE chat_messages (
              id TEXT PRIMARY KEY,
              session_id TEXT NOT NULL,
              role TEXT NOT NULL,
              content TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              ordinal INTEGER NOT NULL
            );
            INSERT INTO chat_sessions
              (id, created_at, updated_at, model, effort, title, message_count, payload_json)
              VALUES ('chat-old', 1, 2, 'm', 'low', '旧会话', 1, NULL);
            INSERT INTO chat_messages
              (id, session_id, role, content, created_at, ordinal)
              VALUES ('chat-old-0', 'chat-old', 'user', 'legacy hello', 2, 0);
            "#,
        )
        .unwrap();
    }

    #[test]
    fn migrate_chat_event_columns_is_idempotent() {
        with_temp_data("migrate-events", |tmp| {
            write_legacy_v2_store(tmp);
            sqlite::init().unwrap();
            let cols = column_names(tmp, "chat_messages");
            assert_eq!(cols.iter().filter(|c| *c == "kind").count(), 1, "{cols:?}");
            assert_eq!(
                cols.iter().filter(|c| *c == "payload_json").count(),
                1,
                "{cols:?}"
            );
            let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
            let kind: String = conn
                .query_row(
                    "SELECT kind FROM chat_messages WHERE id = 'chat-old-0'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(kind, "message");
            let n1: i64 = conn
                .query_row("SELECT COUNT(*) FROM chat_messages", [], |r| r.get(0))
                .unwrap();
            drop(conn);
            assert_eq!(n1, 1);

            sqlite::reset_for_tests();
            sqlite::init().unwrap();
            let cols2 = column_names(tmp, "chat_messages");
            assert_eq!(
                cols2.iter().filter(|c| *c == "kind").count(),
                1,
                "{cols2:?}"
            );
            assert_eq!(
                cols2.iter().filter(|c| *c == "payload_json").count(),
                1,
                "{cols2:?}"
            );
            let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
            let n2: i64 = conn
                .query_row("SELECT COUNT(*) FROM chat_messages", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n2, n1);
            let schema: String = conn
                .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(schema, "5");
            let loaded = load_session("chat-old").unwrap();
            assert_eq!(loaded.messages.len(), 1);
            assert_eq!(loaded.messages[0].content, "legacy hello");
        });
    }

    #[test]
    fn chat_log_event_kinds_validation_and_payload_cap() {
        with_temp_data("log-event", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            for kind in ["tool_call", "tool_result", "error", "meta"] {
                let payload = serde_json::json!({ "k": kind });
                let logged = log_event(
                    &session.id,
                    kind,
                    Some("user"),
                    Some("body"),
                    Some(&payload),
                )
                .unwrap();
                assert_eq!(logged.id, session.id);
                assert!(logged.warning.is_none());
            }
            let message_kind =
                log_event(&session.id, "message", Some("user"), Some("nope"), None).unwrap_err();
            assert!(
                message_kind.contains("invalid chat event kind"),
                "{message_kind}"
            );
            let bad = log_event(&session.id, "nope", None, None, None).unwrap_err();
            assert!(bad.contains("invalid chat event kind"), "{bad}");
            let missing = log_event("chat-missing", "error", None, Some("x"), None).unwrap_err();
            assert!(missing.contains("session not found"), "{missing}");

            let huge = "x".repeat(history::MAX_CHAT_PAYLOAD_BYTES + 32);
            let payload = serde_json::json!({ "summary": huge });
            let truncated = log_event(
                &session.id,
                "tool_result",
                None,
                Some("cap"),
                Some(&payload),
            )
            .unwrap();
            assert!(truncated.warning.is_some(), "{truncated:?}");
            let shown = load_session(&session.id).unwrap();
            let last = shown.items.last().unwrap();
            assert_eq!(last.kind, "tool_result");
            let stored = serde_json::to_string(last.payload.as_ref().unwrap()).unwrap();
            assert!(
                stored.len() <= history::MAX_CHAT_PAYLOAD_BYTES,
                "stored payload {} bytes",
                stored.len()
            );
        });
    }

    #[test]
    fn chat_show_returns_items_and_message_subset() {
        with_temp_data("show-items", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&session.id, ChatRole::User, "hello".into(), None).unwrap();
            log_event(
                &session.id,
                "tool_call",
                None,
                None,
                Some(&serde_json::json!({
                    "toolId": "us-time-notify",
                    "actionId": "notify-ny",
                    "label": "美国时间通知 / 纽约时间"
                })),
            )
            .unwrap();
            log_event(
                &session.id,
                "tool_result",
                None,
                Some("纽约时间"),
                Some(&serde_json::json!({ "ok": true, "summary": "纽约时间" })),
            )
            .unwrap();
            let shown = load_session(&session.id).unwrap();
            assert_eq!(shown.messages.len(), 1);
            assert_eq!(shown.messages[0].content, "hello");
            assert_eq!(shown.items.len(), 3);
            assert_eq!(shown.items[0].kind, "message");
            assert_eq!(shown.items[1].kind, "tool_call");
            assert_eq!(shown.items[2].kind, "tool_result");
            assert!(shown.items.windows(2).all(|w| w[0].ordinal < w[1].ordinal));
        });
    }

    #[test]
    fn prune_cascades_chat_events() {
        with_temp_data("prune-events", |_| {
            let mut ids = Vec::new();
            for _ in 0..21 {
                let session = create_session(Some("m".into()), Some("default".into())).unwrap();
                log_event(
                    &session.id,
                    "tool_call",
                    None,
                    None,
                    Some(&serde_json::json!({"n": 1})),
                )
                .unwrap();
                log_event(
                    &session.id,
                    "tool_result",
                    None,
                    Some("ok"),
                    Some(&serde_json::json!({"ok": true})),
                )
                .unwrap();
                ids.push(session.id);
            }
            assert_eq!(
                history::session_count().unwrap(),
                MAX_RETAINED_SESSIONS as i64
            );
            assert!(load_session(&ids[0]).is_err());
            assert_eq!(history::message_count().unwrap(), 40);
            for id in ids.iter().skip(1) {
                let shown = load_session(id).unwrap();
                assert_eq!(shown.items.len(), 2, "{id}");
            }
        });
    }

    #[test]
    fn search_ignores_tool_result_summary() {
        with_temp_data("search-events", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(
                &session.id,
                ChatRole::User,
                "ordinary question".into(),
                None,
            )
            .unwrap();
            log_event(
                &session.id,
                "tool_result",
                None,
                Some("secret-tool-summary-token"),
                Some(&serde_json::json!({
                    "ok": true,
                    "summary": "secret-tool-summary-token"
                })),
            )
            .unwrap();
            let hits = search_sessions("secret-tool-summary-token", 10).unwrap();
            assert!(hits.is_empty(), "{hits:?}");
            let msg_hits = search_sessions("ordinary question", 10).unwrap();
            assert!(!msg_hits.is_empty());
        });
    }

    #[test]
    fn model_and_effort_changes_write_meta_events() {
        with_temp_data("meta-events", |_| {
            let session =
                create_session(Some("pi:splash/a".into()), Some("default".into())).unwrap();
            set_session_model(&session.id, "pi:ollama/qwen").unwrap();
            set_session_effort(&session.id, "low").unwrap();
            let shown = load_session(&session.id).unwrap();
            assert_eq!(shown.model.as_deref(), Some("pi:ollama/qwen"));
            assert_eq!(shown.effort.as_deref(), Some("low"));
            let metas: Vec<_> = shown.items.iter().filter(|i| i.kind == "meta").collect();
            assert_eq!(metas.len(), 2, "{:?}", shown.items);
            assert_eq!(
                metas[0].payload.as_ref().unwrap()["model"],
                "pi:ollama/qwen"
            );
            assert_eq!(metas[1].payload.as_ref().unwrap()["effort"], "low");
        });
    }

    #[test]
    fn auto_title_chinese_long_sentence() {
        let title = auto_title_from_user_message(
            "请帮我把今天所有会议纪要整理成一份可以发给团队的摘要并列出待办事项",
        );
        assert_eq!(title.chars().count(), 25, "{title}");
        assert!(title.ends_with('…'), "{title}");
        assert!(!title.contains('\n'), "{title}");
        assert_eq!(
            title,
            "请帮我把今天所有会议纪要整理成一份可以发给团队的…"
        );
    }

    #[test]
    fn auto_title_english_prefers_word_boundary() {
        let title = auto_title_from_user_message(
            "Please summarize the quarterly revenue report for the board",
        );
        assert!(title.ends_with('…'), "{title}");
        assert!(!title.contains("qua"), "{title}");
        let body = title.trim_end_matches('…');
        assert!(body.chars().count() <= 24, "{title}");
        assert_eq!(title, "Please summarize the…");
    }

    #[test]
    fn auto_title_strips_code_fences() {
        let title = auto_title_from_user_message(
            "检查这段代码\n```rust\nfn main() { println!(\"hi\"); }\n```\n然后告诉我结果",
        );
        assert!(!title.contains('`'), "{title}");
        assert!(!title.contains("fn main"), "{title}");
        assert!(title.contains("检查这段代码"), "{title}");
    }

    #[test]
    fn auto_title_collapses_newlines() {
        let title = auto_title_from_user_message("第一行\n\n  第二行   还有空白");
        assert_eq!(title, "第一行 第二行 还有空白");
    }

    #[test]
    fn auto_title_empty_becomes_default() {
        assert_eq!(auto_title_from_user_message(""), "新聊天");
        assert_eq!(auto_title_from_user_message("   \n\t  "), "新聊天");
        assert_eq!(auto_title_from_user_message("```\n```"), "新聊天");
    }

    #[test]
    fn existing_title_is_not_overwritten() {
        with_temp_data("keep-title", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(
                &session.id,
                ChatRole::User,
                "这是一条会被用来生成标题的很长很长的用户消息内容".into(),
                None,
            )
            .unwrap();
            let generated = load_session(&session.id).unwrap().title;
            assert_ne!(generated, "新聊天");
            rename_session(&session.id, "用户改过的标题").unwrap();
            append_message(
                &session.id,
                ChatRole::User,
                "第二条消息不应该覆盖标题".into(),
                None,
            )
            .unwrap();
            let shown = load_session(&session.id).unwrap();
            assert_eq!(shown.title, "用户改过的标题");
            let listed = list_sessions(None).unwrap();
            let row = listed.iter().find(|s| s.id == session.id).unwrap();
            assert_eq!(row.title, "用户改过的标题");
            assert_eq!(
                display_session_title("已经生成的标题", &shown.messages),
                "已经生成的标题"
            );
        });
    }

    fn write_schema3_store_without_supersede(tmp: &std::path::Path) {
        let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO meta (key, value) VALUES ('schema', '3');
            CREATE TABLE chat_sessions (
              id TEXT PRIMARY KEY,
              created_at INTEGER NOT NULL,
              updated_at INTEGER NOT NULL,
              model TEXT,
              effort TEXT,
              title TEXT NOT NULL,
              message_count INTEGER NOT NULL DEFAULT 0,
              payload_json TEXT
            );
            CREATE TABLE chat_messages (
              id TEXT PRIMARY KEY,
              session_id TEXT NOT NULL,
              role TEXT NOT NULL,
              content TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              ordinal INTEGER NOT NULL,
              kind TEXT NOT NULL DEFAULT 'message',
              payload_json TEXT
            );
            INSERT INTO chat_sessions
              (id, created_at, updated_at, model, effort, title, message_count, payload_json)
              VALUES ('chat-s3', 1, 2, 'm', 'low', '旧会话', 1, NULL);
            INSERT INTO chat_messages
              (id, session_id, role, content, created_at, ordinal, kind, payload_json)
              VALUES ('chat-s3-0', 'chat-s3', 'user', 'legacy visible', 2, 0, 'message', NULL);
            "#,
        )
        .unwrap();
    }

    #[test]
    fn migrate_chat_supersede_column_is_idempotent() {
        with_temp_data("migrate-supersede", |tmp| {
            write_schema3_store_without_supersede(tmp);
            sqlite::init().unwrap();
            let cols = column_names(tmp, "chat_messages");
            assert_eq!(
                cols.iter()
                    .filter(|c| *c == "superseded_by_ordinal")
                    .count(),
                1,
                "{cols:?}"
            );
            let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
            let hidden: Option<i64> = conn
                .query_row(
                    "SELECT superseded_by_ordinal FROM chat_messages WHERE id = 'chat-s3-0'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(hidden, None);
            drop(conn);

            sqlite::reset_for_tests();
            sqlite::init().unwrap();
            let cols2 = column_names(tmp, "chat_messages");
            assert_eq!(
                cols2
                    .iter()
                    .filter(|c| *c == "superseded_by_ordinal")
                    .count(),
                1,
                "{cols2:?}"
            );
            let conn = rusqlite::Connection::open(tmp.join("state.db")).unwrap();
            let schema: String = conn
                .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(schema, "5");
            let loaded = load_session("chat-s3").unwrap();
            assert_eq!(loaded.messages.len(), 1);
            assert_eq!(loaded.messages[0].content, "legacy visible");
        });
    }

    #[test]
    fn supersede_message_ok_and_rejects_invalid() {
        with_temp_data("supersede-validate", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&session.id, ChatRole::User, "q".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "old".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "new".into(), None).unwrap();

            supersede_message(&session.id, 1, 2).unwrap();
            supersede_message(&session.id, 1, 2).unwrap();

            let missing_ordinal = supersede_message(&session.id, 99, 100).unwrap_err();
            assert!(
                missing_ordinal.contains("message not found"),
                "{missing_ordinal}"
            );
            let missing_by = supersede_message(&session.id, 0, 99).unwrap_err();
            assert!(missing_by.contains("message not found"), "{missing_by}");
            let bad_order = supersede_message(&session.id, 2, 1).unwrap_err();
            assert!(
                bad_order.contains("supersededBy must be greater than ordinal"),
                "{bad_order}"
            );
            let equal = supersede_message(&session.id, 2, 2).unwrap_err();
            assert!(
                equal.contains("supersededBy must be greater than ordinal"),
                "{equal}"
            );
            let missing_session = supersede_message("chat-missing", 0, 1).unwrap_err();
            assert!(
                missing_session.contains("session not found"),
                "{missing_session}"
            );
        });
    }

    #[test]
    fn chat_show_filters_superseded_unless_requested() {
        with_temp_data("show-supersede", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&session.id, ChatRole::Assistant, "old-reply".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "new-reply".into(), None).unwrap();
            supersede_message(&session.id, 0, 1).unwrap();

            let shown = load_session(&session.id).unwrap();
            assert_eq!(shown.messages.len(), 1);
            assert_eq!(shown.messages[0].content, "new-reply");
            assert_eq!(shown.items.len(), 1);
            assert_eq!(shown.items[0].ordinal, 1);
            assert!(shown.items[0].superseded_by.is_none());

            let all = load_session_opts(&session.id, true).unwrap();
            assert_eq!(all.messages.len(), 2);
            assert_eq!(all.items.len(), 2);
            assert_eq!(all.items[0].ordinal, 0);
            assert_eq!(all.items[0].superseded_by, Some(1));
            assert_eq!(all.items[1].ordinal, 1);
            assert!(all.items[1].superseded_by.is_none());
        });
    }

    #[test]
    fn chat_search_skips_superseded_messages() {
        with_temp_data("search-supersede", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(
                &session.id,
                ChatRole::Assistant,
                "hidden-token-supersede-aaa".into(),
                None,
            )
            .unwrap();
            append_message(
                &session.id,
                ChatRole::Assistant,
                "visible-token-supersede-bbb".into(),
                None,
            )
            .unwrap();
            supersede_message(&session.id, 0, 1).unwrap();

            let hidden = search_sessions("hidden-token-supersede-aaa", 10).unwrap();
            assert!(
                hidden.is_empty(),
                "superseded message should not be searchable: {hidden:?}"
            );
            let visible = search_sessions("visible-token-supersede-bbb", 10).unwrap();
            assert_eq!(visible.len(), 1, "{visible:?}");
            assert_eq!(visible[0].session_id, session.id);
        });
    }

    #[test]
    fn chat_list_message_count_excludes_superseded() {
        with_temp_data("list-supersede", |_| {
            let session = create_session(Some("m".into()), Some("default".into())).unwrap();
            append_message(&session.id, ChatRole::User, "hello".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "old".into(), None).unwrap();
            append_message(&session.id, ChatRole::Assistant, "new".into(), None).unwrap();
            let before = list_sessions(None).unwrap();
            let row = before.iter().find(|s| s.id == session.id).unwrap();
            assert_eq!(row.message_count, 3);

            supersede_message(&session.id, 1, 2).unwrap();
            let after = list_sessions(None).unwrap();
            let row = after.iter().find(|s| s.id == session.id).unwrap();
            assert_eq!(row.message_count, 2);
        });
    }
}
