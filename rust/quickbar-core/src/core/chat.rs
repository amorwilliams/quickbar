//! Quick Chat session storage: one JSONL file per session under `<data>/chats/`.

use crate::core::paths::resolve_data_dir;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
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

/// Keep at most this many chat session files under `<data>/chats/`.
pub const MAX_RETAINED_SESSIONS: usize = 20;

fn session_recency(session: &ChatSession) -> u64 {
    session.created_at.max(session.updated_at)
}

/// Delete oldest session files so only the newest [`MAX_RETAINED_SESSIONS`] remain.
/// Recency is `max(createdAt, updatedAt)`. Returns how many files were removed.
pub fn prune_old_sessions() -> Result<usize, String> {
    prune_old_sessions_keeping(MAX_RETAINED_SESSIONS)
}

pub fn prune_old_sessions_keeping(keep: usize) -> Result<usize, String> {
    let dir = chats_dir();
    if !dir.exists() {
        return Ok(0);
    }
    let mut ranked: Vec<(u64, String, PathBuf)> = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for ent in entries.filter_map(|e| e.ok()) {
        let path = ent.path();
        if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        let recency = match read_lines(&path)
            .ok()
            .and_then(|lines| session_from_lines(&lines, Some(&path)))
        {
            Some(session) => session_recency(&session),
            None => fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        };
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        ranked.push((recency, name, path));
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut removed = 0usize;
    for (_, _, path) in ranked.into_iter().skip(keep) {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn prune_old_sessions_best_effort() {
    let _ = prune_old_sessions();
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

fn ensure_chats_dir() -> Result<PathBuf, String> {
    let dir = chats_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    Ok(dir)
}

fn append_line(path: &Path, line: &ChatLine) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let raw = serde_json::to_string(line).map_err(|e| format!("serialize: {e}"))?;
    writeln!(f, "{raw}").map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

fn read_lines(path: &Path) -> Result<Vec<ChatLine>, String> {
    if !path.exists() {
        return Err(format!("session not found: {}", path.display()));
    }
    let f = fs::File::open(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let reader = BufReader::new(f);
    let mut lines = Vec::new();
    for raw in reader.lines() {
        let Ok(raw) = raw else { continue };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Ignore trailing incomplete JSON (crash-safe append).
        match serde_json::from_str::<ChatLine>(trimmed) {
            Ok(line) => lines.push(line),
            Err(_) => {
                // Also accept loosely typed objects with "type"
                if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                    if let Ok(line) = serde_json::from_value::<ChatLine>(v) {
                        lines.push(line);
                    }
                }
            }
        }
    }
    Ok(lines)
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
    let auto_title = messages
        .iter()
        .find(|m| matches!(m.role, ChatRole::User))
        .map(|m| {
            let t = m.content.trim();
            if t.chars().count() > 36 {
                format!("{}…", t.chars().take(36).collect::<String>())
            } else {
                t.to_string()
            }
        })
        .filter(|s| !s.is_empty());
    Some(ChatSession {
        id,
        title: title.or(auto_title).unwrap_or_else(|| "新聊天".into()),
        created_at,
        updated_at: if updated_at == 0 {
            created_at
        } else {
            updated_at
        },
        model,
        effort,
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
    ensure_chats_dir()?;
    let created = now_ms();
    let mut id = format!("chat-{created}");
    let mut n = 1u32;
    while session_path(&id).exists() {
        id = format!("chat-{created}-{n}");
        n += 1;
    }
    let path = session_path(&id);
    let effort = effort
        .as_deref()
        .map(normalize_effort)
        .or_else(|| Some(default_chat_effort()));
    append_line(
        &path,
        &ChatLine::Session {
            id: id.clone(),
            created_at: created,
            model: model.clone(),
            effort: effort.clone(),
        },
    )?;
    prune_old_sessions_best_effort();
    Ok(ChatSession {
        id,
        title: "新聊天".into(),
        created_at: created,
        updated_at: created,
        model,
        effort,
        messages: vec![],
        path: Some(path.display().to_string()),
    })
}

pub fn load_session(id: &str) -> Result<ChatSession, String> {
    let path = session_path(id);
    let lines = read_lines(&path)?;
    session_from_lines(&lines, Some(&path)).ok_or_else(|| format!("invalid session `{id}`"))
}

pub fn list_sessions(query: Option<&str>) -> Result<Vec<ChatSessionSummary>, String> {
    let dir = ensure_chats_dir()?;
    let mut out = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let path = ent.path();
        if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(lines) = read_lines(&path) else {
            continue;
        };
        let Some(session) = session_from_lines(&lines, Some(&path)) else {
            continue;
        };
        if let Some(q) = query {
            let q = q.trim().to_ascii_lowercase();
            if !q.is_empty() {
                let hay = format!(
                    "{} {}",
                    session.title,
                    session
                        .messages
                        .iter()
                        .map(|m| m.content.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
                .to_ascii_lowercase();
                if !hay.contains(&q) {
                    continue;
                }
            }
        }
        let preview = session
            .messages
            .last()
            .map(|m| {
                let t = m.content.trim();
                if t.chars().count() > 80 {
                    format!("{}…", t.chars().take(80).collect::<String>())
                } else {
                    t.to_string()
                }
            })
            .filter(|s| !s.is_empty());
        out.push(ChatSessionSummary {
            id: session.id,
            title: session.title,
            created_at: session.created_at,
            updated_at: session.updated_at,
            model: session.model,
            effort: session.effort,
            message_count: session.messages.len(),
            preview,
        });
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

pub fn append_message(
    id: &str,
    role: ChatRole,
    content: String,
    message_id: Option<String>,
) -> Result<ChatMessage, String> {
    let path = session_path(id);
    if !path.exists() {
        return Err(format!("session not found: {id}"));
    }
    let created = now_ms();
    let msg = ChatMessage {
        role: role.clone(),
        content: content.clone(),
        created_at: created,
        id: message_id.clone(),
    };
    append_line(
        &path,
        &ChatLine::Message {
            role,
            content,
            created_at: created,
            id: message_id,
        },
    )?;
    // Auto-title from first user message if no title line yet.
    if matches!(msg.role, ChatRole::User) {
        if let Ok(session) = load_session(id) {
            if session.title == "新聊天" || session.title.is_empty() {
                let title = if msg.content.chars().count() > 36 {
                    format!("{}…", msg.content.chars().take(36).collect::<String>())
                } else {
                    msg.content.trim().to_string()
                };
                let _ = rename_session(id, &title);
            }
        }
    }
    prune_old_sessions_best_effort();
    Ok(msg)
}

pub fn rename_session(id: &str, title: &str) -> Result<ChatSession, String> {
    let path = session_path(id);
    if !path.exists() {
        return Err(format!("session not found: {id}"));
    }
    append_line(
        &path,
        &ChatLine::Title {
            title: title.trim().to_string(),
            updated_at: now_ms(),
        },
    )?;
    prune_old_sessions_best_effort();
    load_session(id)
}

pub fn set_session_model(id: &str, model: &str) -> Result<ChatSession, String> {
    let path = session_path(id);
    if !path.exists() {
        return Err(format!("session not found: {id}"));
    }
    append_line(
        &path,
        &ChatLine::Model {
            model: model.to_string(),
            updated_at: now_ms(),
        },
    )?;
    prune_old_sessions_best_effort();
    load_session(id)
}

pub fn set_session_effort(id: &str, effort: &str) -> Result<ChatSession, String> {
    let path = session_path(id);
    if !path.exists() {
        return Err(format!("session not found: {id}"));
    }
    append_line(
        &path,
        &ChatLine::Effort {
            effort: normalize_effort(effort),
            updated_at: now_ms(),
        },
    )?;
    prune_old_sessions_best_effort();
    load_session(id)
}

pub fn delete_session(id: &str) -> Result<bool, String> {
    let path = session_path(id);
    if !path.exists() {
        return Ok(false);
    }
    fs::remove_file(&path).map_err(|e| format!("delete {}: {e}", path.display()))?;
    Ok(true)
}

pub fn clear_session(id: &str) -> Result<ChatSession, String> {
    let session = load_session(id)?;
    let path = session_path(id);
    // Rewrite with session header (+ model/title), drop messages.
    let tmp = path.with_extension("jsonl.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        let header = ChatLine::Session {
            id: session.id.clone(),
            created_at: session.created_at,
            model: session.model.clone(),
            effort: session.effort.clone(),
        };
        writeln!(
            f,
            "{}",
            serde_json::to_string(&header).map_err(|e| e.to_string())?
        )
        .map_err(|e| e.to_string())?;
        if session.title != "新聊天" {
            let title = ChatLine::Title {
                title: session.title.clone(),
                updated_at: now_ms(),
            };
            writeln!(
                f,
                "{}",
                serde_json::to_string(&title).map_err(|e| e.to_string())?
            )
            .map_err(|e| e.to_string())?;
        }
    }
    fs::rename(&tmp, &path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    prune_old_sessions_best_effort();
    load_session(id)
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
    use std::env;

    #[test]
    fn jsonl_session_roundtrip() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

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

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ignores_truncated_trailing_line() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("chats")).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        let path = tmp.join("chats/chat-x.jsonl");
        fs::write(
            &path,
            "{\"type\":\"session\",\"id\":\"chat-x\",\"createdAt\":1,\"model\":\"m\"}\n{\"type\":\"message\",\"role\":\"user\",\"content\":\"hi\",\"createdAt\":2}\n{\"type\":\"message\",\"role\":\"assistant\",\"content\":\"",
        )
        .unwrap();
        let session = load_session("chat-x").unwrap();
        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.effort, None);

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn session_effort_roundtrip_and_legacy_fallback() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat-effort-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("chats")).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let created = create_session(Some("pi:splash/local".into()), Some("high".into())).unwrap();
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

        let raw = fs::read_to_string(session_path(&created.id)).unwrap();
        assert!(raw.contains("\"effort\":\"high\"") || raw.contains("\"effort\": \"high\""));
        assert!(raw.contains("\"type\":\"effort\"") || raw.contains("\"type\": \"effort\""));

        clear_session(&created.id).unwrap();
        let cleared = load_session(&created.id).unwrap();
        assert!(cleared.messages.is_empty());
        assert_eq!(cleared.effort.as_deref(), Some("low"));
        assert_eq!(cleared.model.as_deref(), Some("pi:ollama/qwen"));

        let legacy = tmp.join("chats/chat-legacy.jsonl");
        fs::write(
            &legacy,
            "{\"type\":\"session\",\"id\":\"chat-legacy\",\"createdAt\":1,\"model\":\"m\"}\n",
        )
        .unwrap();
        let old = load_session("chat-legacy").unwrap();
        assert_eq!(old.effort, None);
        let filled = set_session_effort("chat-legacy", "high").unwrap();
        assert_eq!(filled.effort.as_deref(), Some("high"));

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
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
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("chats")).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let chats = tmp.join("chats");
        for i in 1..=25u64 {
            // Mix createdAt/updatedAt so recency is max(created, updated).
            write_session_file(&chats, &format!("chat-{i:02}"), i * 1000, i * 1000 + 10);
        }
        assert_eq!(fs::read_dir(&chats).unwrap().count(), 25);

        let removed = prune_old_sessions().unwrap();
        assert_eq!(removed, 5);

        let mut remaining: Vec<String> = fs::read_dir(&chats)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        remaining.sort();
        assert_eq!(remaining.len(), MAX_RETAINED_SESSIONS);
        for i in 1..=5u64 {
            assert!(
                !chats.join(format!("chat-{i:02}.jsonl")).exists(),
                "oldest session chat-{i:02} should be deleted"
            );
        }
        for i in 6..=25u64 {
            assert!(
                chats.join(format!("chat-{i:02}.jsonl")).exists(),
                "recent session chat-{i:02} should remain"
            );
        }

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn create_session_prunes_to_retention_limit() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-chat-prune-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("chats")).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);

        let chats = tmp.join("chats");
        for i in 1..=20u64 {
            write_session_file(&chats, &format!("old-{i:02}"), i * 1000, i * 1000);
        }
        let created =
            create_session(Some("splash/local/qwen".into()), Some("default".into())).unwrap();
        let remaining: Vec<_> = fs::read_dir(&chats)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("jsonl"))
            .collect();
        assert_eq!(remaining.len(), MAX_RETAINED_SESSIONS);
        assert!(session_path(&created.id).exists());
        assert!(
            !chats.join("old-01.jsonl").exists(),
            "creating a 21st session should drop the oldest file"
        );

        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
