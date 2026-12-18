//! Best-effort LLM helpers for intent / automation draft / unified model pickers.
//!
//! App AI resolves through the **Agent Provider** layer (`crate::core::agent`).
//! Splash / Ollama OpenAI HTTP endpoints are **not** App AI providers (they remain
//! tool plugins for local model service management). When Pi lists splash/ollama
//! models, they are used via the Pi agent.
//!
//! Never blocks the caller on missing models — callers must fall back to rules.
//! Hardcoded placeholders like `local/default` / `llama3.2` are never sent as
//! request model ids. Quickbar does not store API keys; Pi uses its own config.

use crate::core::agent::{
    default_registry, match_label_in_catalog, resolve_agent_model, resolve_agent_model_soft,
    ResolvedAgentModel,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const CONNECT_SECS: u64 = 1;
const READ_SECS: u64 = 45;
const SPLASH_BASE: &str = "http://127.0.0.1:11435/v1";
const OLLAMA_BASE: &str = "http://127.0.0.1:11434/v1";

pub use crate::core::agent::{is_placeholder_model, parse_pi_model_ref};

/// Legacy HTTP endpoint descriptor (tests / soft-fail diagnostics only — not App AI path).
#[derive(Debug, Clone)]
pub struct LlmEndpoint {
    pub base_url: String,
    pub model: String,
    pub label: String,
}

/// Embedding / non-chat models that should not be used for draft or chat.
pub fn is_embedding_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("embed")
        || lower.contains("bge-")
        || lower.contains("bge_")
        || lower.starts_with("bge")
        || lower.contains("nomic-embed")
        || lower.contains("minilm")
}

/// Parse OpenAI-compatible `GET /v1/models` JSON into model ids.
pub fn parse_openai_model_ids(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(arr) = v.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(id) = item.get("id").and_then(|x| x.as_str()) {
            let id = id.trim();
            if !id.is_empty() {
                out.push(id.to_string());
            }
        }
    }
    out
}

fn score_chat_model(id: &str) -> i32 {
    let lower = id.to_ascii_lowercase();
    if is_embedding_model(&lower) {
        return -1000;
    }
    let mut score = 10;
    if lower.contains("qwen4") {
        score += 50;
    } else if lower.contains("qwen3") || lower.contains("qwen") {
        score += 30;
    } else if lower.contains("llama") {
        score += 5;
    }
    if lower.contains("instruct") || lower.contains("chat") {
        score += 5;
    }
    score += (lower.len().min(40) as i32) / 10;
    score
}

fn normalize_preferred(preferred: &str) -> String {
    let p = preferred.trim();
    if let Some(rest) = p.strip_prefix("splash/") {
        return rest.to_string();
    }
    if let Some(rest) = p.strip_prefix("ollama/") {
        return rest.to_string();
    }
    if let Some(rest) = p.strip_prefix("ollama:") {
        return rest.to_string();
    }
    p.to_string()
}

/// Match a preferred id against discovered ids (exact, case-insensitive, or prefix/alias).
pub fn match_discovered_model(ids: &[String], preferred: &str) -> Option<String> {
    let pref = normalize_preferred(preferred);
    if pref.is_empty() || is_placeholder_model(&pref) {
        return None;
    }
    if let Some(hit) = ids.iter().find(|id| id.as_str() == pref) {
        return Some(hit.clone());
    }
    let pref_l = pref.to_ascii_lowercase();
    if let Some(hit) = ids.iter().find(|id| id.eq_ignore_ascii_case(&pref_l)) {
        return Some(hit.clone());
    }
    let mut best: Option<(i32, String)> = None;
    for id in ids.iter().filter(|id| !is_embedding_model(id)) {
        let id_l = id.to_ascii_lowercase();
        let ok = id_l == pref_l
            || id_l.starts_with(&pref_l)
            || (pref_l.len() >= 4 && id_l.contains(&pref_l));
        if !ok {
            continue;
        }
        let s = score_chat_model(id);
        if best.as_ref().map(|(bs, _)| s > *bs).unwrap_or(true) {
            best = Some((s, id.clone()));
        }
    }
    best.map(|(_, id)| id)
}

/// Pick a chat model from discovered OpenAI-compat ids (legacy helper / tests).
pub fn pick_chat_model(ids: &[String], preferred: Option<&str>) -> Option<String> {
    let chat_ids: Vec<String> = ids
        .iter()
        .filter(|id| !is_embedding_model(id))
        .cloned()
        .collect();
    if chat_ids.is_empty() {
        return None;
    }
    if let Some(preferred) = preferred {
        if let Some(matched) = match_discovered_model(&chat_ids, preferred) {
            return Some(matched);
        }
        if !is_placeholder_model(preferred) {
            return None;
        }
    }
    chat_ids
        .into_iter()
        .max_by(|a, b| score_chat_model(a).cmp(&score_chat_model(b)))
}

/// GET `/v1/models` against an OpenAI-compatible base (plugin/tests only).
pub fn list_models_at(base_url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(CONNECT_SECS))
        .call()
        .map_err(|e| format!("models GET {url}: {e}"))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("models body: {e}"))?;
    Ok(parse_openai_model_ids(&text))
}

pub fn resolve_model_for_base(base_url: &str, preferred: Option<&str>) -> Option<String> {
    let ids = list_models_at(base_url).ok()?;
    pick_chat_model(&ids, preferred)
}

/// Where a resolved model came from (highest priority wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    Override,
    Prefs,
    Discovered,
}

impl From<crate::core::agent::ModelSource> for ModelSource {
    fn from(s: crate::core::agent::ModelSource) -> Self {
        match s {
            crate::core::agent::ModelSource::Override => Self::Override,
            crate::core::agent::ModelSource::Module | crate::core::agent::ModelSource::Prefs => {
                Self::Prefs
            }
            crate::core::agent::ModelSource::Discovered
            | crate::core::agent::ModelSource::ProviderDefault => Self::Discovered,
        }
    }
}

/// Agent-backed model selected by the unified resolver (HTTP is not an App AI backend).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelBackend {
    /// Pi agent (nested provider + model). Future agents share this shape via `agent_id`.
    Agent {
        agent_id: String,
        provider: String,
        model: String,
    },
}

impl ModelBackend {
    pub fn from_resolved(r: &ResolvedAgentModel) -> Self {
        Self::Agent {
            agent_id: r.agent_id.clone(),
            provider: r.nested_provider.clone(),
            model: r.model.clone(),
        }
    }

    pub fn display_label(&self) -> String {
        match self {
            Self::Agent {
                agent_id,
                provider,
                model,
            } => {
                if agent_id == "pi" {
                    format!("pi:{provider}/{model}")
                } else {
                    format!("{agent_id}:{provider}/{model}")
                }
            }
        }
    }

    pub fn provider_kind(&self) -> &str {
        match self {
            Self::Agent { agent_id, .. } => agent_id.as_str(),
        }
    }

    pub fn as_http(&self) -> Option<&LlmEndpoint> {
        None
    }

    pub fn pi_model_ref(&self) -> Option<(&str, &str)> {
        match self {
            Self::Agent {
                agent_id,
                provider,
                model,
            } if agent_id == "pi" => Some((provider.as_str(), model.as_str())),
            _ => None,
        }
    }
}

/// Concrete backend + display label + source for any AI feature.
#[derive(Debug, Clone)]
pub struct ResolvedModel {
    pub backend: ModelBackend,
    pub label: String,
    pub source: ModelSource,
}

impl ResolvedModel {
    pub fn from_agent(r: ResolvedAgentModel) -> Self {
        let backend = ModelBackend::from_resolved(&r);
        Self {
            label: r.label.clone(),
            source: r.source.into(),
            backend,
        }
    }

    pub fn endpoint(&self) -> Option<&LlmEndpoint> {
        None
    }
}

/// Resolve a user-facing model label to an agent backend when available.
pub fn backend_for_configured_label(label: &str) -> Option<ModelBackend> {
    let catalog = default_registry().list_all_models();
    match_label_in_catalog(&catalog, label).map(|r| ModelBackend::from_resolved(&r))
}

/// Legacy name — HTTP endpoints are no longer App AI backends; always None.
pub fn endpoint_for_configured_label(_label: &str) -> Option<LlmEndpoint> {
    None
}

/// Unified feature resolver (priority high → low):
/// 1. Explicit override when available (hard: unavailable → None)
/// 2. Prefs `default_llm_model` when available
/// 3. First available agent catalog model
///
/// Soft draft/intent should use [`resolve_feature_endpoint_soft`].
pub fn resolve_feature_endpoint(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedModel> {
    // Hard: unavailable explicit override → None (do not fall through).
    if let Some(raw) = explicit_override {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            return resolve_agent_model(Some(t), prefs_default).map(ResolvedModel::from_agent);
        }
    }
    resolve_agent_model(None, prefs_default).map(ResolvedModel::from_agent)
}

/// Soft resolver: unavailable override falls through to prefs / discovery.
pub fn resolve_feature_endpoint_soft(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedModel> {
    resolve_agent_model_soft(explicit_override, prefs_default).map(ResolvedModel::from_agent)
}

pub fn resolve_model_label(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<(String, ModelSource)> {
    resolve_feature_endpoint_soft(explicit_override, prefs_default)
        .map(|r| (r.label, r.source))
}

pub fn effective_model_label(configured: Option<&str>) -> Option<String> {
    resolve_model_label(None, configured).map(|(label, _)| label)
}

pub fn effective_model_source(configured: Option<&str>) -> Option<&'static str> {
    resolve_model_label(None, configured).map(|(_, src)| match src {
        ModelSource::Override => "override",
        ModelSource::Prefs => "prefs",
        ModelSource::Discovered => "discovered",
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmModelOption {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Settings / chat picker options from agent providers (grouped via detail/label).
fn llm_options_from_models(models: &[crate::core::agent::AgentModel]) -> Vec<LlmModelOption> {
    let mut out = Vec::new();
    out.push(LlmModelOption {
        id: String::new(),
        label: "自动（发现可用模型）".into(),
        kind: "auto".into(),
        available: true,
        detail: Some("未指定时使用已启用智能体的第一个可用模型（当前为 Pi）".into()),
    });
    for m in models {
        if out.iter().any(|o| o.id == m.id) {
            continue;
        }
        let locality_zh = m.locality.label_zh();
        let group = m.group.as_deref().unwrap_or("Pi");
        out.push(LlmModelOption {
            id: m.id.clone(),
            label: format!("Pi · {}", m.label),
            kind: m.agent_id.clone(),
            available: m.available,
            detail: Some(format!("Pi · {group} · {locality_zh}")),
        });
    }
    out
}

pub fn list_llm_model_options() -> Vec<LlmModelOption> {
    llm_options_from_models(&default_registry().list_all_models())
}

/// Settings / `get_default_llm_model` path: never block on `pi --list-models`.
pub fn list_llm_model_options_cached() -> Vec<LlmModelOption> {
    llm_options_from_models(&default_registry().list_all_models_cached())
}

/// Candidate agent backends for soft-fail over.
pub fn candidate_backends(preferred_model: Option<&str>) -> Vec<ModelBackend> {
    let mut out = Vec::new();
    if let Some(resolved) = resolve_feature_endpoint_soft(None, preferred_model) {
        out.push(resolved.backend);
    }
    for m in default_registry().list_all_models() {
        if !m.available {
            continue;
        }
        out.push(ModelBackend::Agent {
            agent_id: m.agent_id.clone(),
            provider: m.nested_provider.clone(),
            model: m.model.clone(),
        });
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|b| seen.insert(b.display_label()));
    out
}

/// HTTP candidates — always empty under Agent Provider architecture (kept for API compat).
pub fn candidate_endpoints(_preferred_model: Option<&str>) -> Vec<LlmEndpoint> {
    Vec::new()
}

pub fn default_chat_model_label() -> Option<String> {
    resolve_feature_endpoint_soft(None, None).map(|r| r.label)
}

pub fn list_chat_model_labels() -> Vec<String> {
    list_llm_model_options()
        .into_iter()
        .filter(|o| !o.id.is_empty() && o.available)
        .map(|o| o.id)
        .collect()
}

/// Legacy HTTP chat completion (not used by App AI features).
pub fn chat_completion(endpoint: &LlmEndpoint, system: &str, user: &str) -> Result<String, String> {
    if is_placeholder_model(&endpoint.model) {
        return Err(format!(
            "refusing placeholder model `{}` ({})",
            endpoint.model, endpoint.label
        ));
    }
    let url = format!(
        "{}/chat/completions",
        endpoint.base_url.trim_end_matches('/')
    );
    let body = serde_json::json!({
        "model": endpoint.model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    });
    let resp = ureq::post(&url)
        .timeout(Duration::from_secs(READ_SECS))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| format!("{}: {e}", endpoint.label))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("{} body: {e}", endpoint.label))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} json: {e}", endpoint.label))?;
    value
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("{} empty content", endpoint.label))
}

/// Non-streaming Pi CLI completion via Agent Provider.
pub fn pi_chat_completion(
    provider: &str,
    model: &str,
    system: &str,
    user: &str,
) -> Result<String, String> {
    let reg = default_registry();
    let agent = reg
        .get("pi")
        .ok_or_else(|| "Pi 智能体未注册".to_string())?;
    agent.complete(provider, model, system, user, None)
}

pub fn chat_completion_backend(
    backend: &ModelBackend,
    system: &str,
    user: &str,
) -> Result<String, String> {
    match backend {
        ModelBackend::Agent {
            agent_id,
            provider,
            model,
        } => {
            let reg = default_registry();
            let agent = reg.get(agent_id).ok_or_else(|| {
                format!("智能体 `{agent_id}` 未注册（当前仅支持 Pi）")
            })?;
            agent.complete(provider, model, system, user, None)
        }
    }
}

/// Try agent backends in order until one returns content.
pub fn chat_completion_first(
    preferred_model: Option<&str>,
    system: &str,
    user: &str,
) -> Result<(String, String), String> {
    let mut last = crate::core::agent::no_agent_model_error();
    let backends = candidate_backends(preferred_model);
    if backends.is_empty() {
        return Err(last);
    }
    for backend in backends {
        match chat_completion_backend(&backend, system, user) {
            Ok(content) => return Ok((content, backend.display_label())),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Extract a JSON object from model output (raw or fenced).
pub fn extract_json_object(content: &str) -> Result<Value, String> {
    let trimmed = content.trim();
    let slice = if let Some(start) = trimmed.find('{') {
        let end = trimmed
            .rfind('}')
            .ok_or_else(|| "no closing }".to_string())?;
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str(slice).map_err(|e| format!("parse json object: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn extract_fenced_and_plain() {
        let v = extract_json_object("```json\n{\"a\":1}\n```").unwrap();
        assert_eq!(v["a"], 1);
        let v2 = extract_json_object("here {\"b\":2} ok").unwrap();
        assert_eq!(v2["b"], 2);
    }

    #[test]
    fn parse_models_picks_qwen4_over_embed() {
        let body = r#"{"object":"list","data":[
            {"id":"bge-m3:latest"},
            {"id":"local/qwen3.8-27b-q8"},
            {"id":"local/qwen4-35b-a3b"}
        ]}"#;
        let ids = parse_openai_model_ids(body);
        assert_eq!(ids.len(), 3);
        let picked = pick_chat_model(&ids, None).unwrap();
        assert_eq!(picked, "local/qwen4-35b-a3b");
        assert!(is_embedding_model("bge-m3:latest"));
        assert!(!is_embedding_model("local/qwen4-35b-a3b"));
    }

    #[test]
    fn alias_local_qwen4_resolves() {
        let ids = vec![
            "local/qwen3.8-27b-q8".into(),
            "local/qwen4-35b-a3b".into(),
        ];
        assert_eq!(
            match_discovered_model(&ids, "local/qwen4").as_deref(),
            Some("local/qwen4-35b-a3b")
        );
        assert_eq!(
            pick_chat_model(&ids, Some("local/default")).as_deref(),
            Some("local/qwen4-35b-a3b")
        );
    }

    #[test]
    fn explicit_missing_model_returns_none() {
        let ids = vec!["local/qwen4-35b-a3b".into()];
        assert!(pick_chat_model(&ids, Some("local/does-not-exist")).is_none());
    }

    #[test]
    fn candidates_http_empty_under_agent_arch() {
        assert!(candidate_endpoints(None).is_empty());
    }

    #[test]
    fn placeholder_detection() {
        assert!(is_placeholder_model("local/default"));
        assert!(is_placeholder_model("llama3.2"));
        assert!(!is_placeholder_model("local/qwen4-35b-a3b"));
        assert!(!is_placeholder_model("qwen4:35b-a3b"));
    }

    #[test]
    fn resolve_rejects_placeholder_as_override() {
        assert!(endpoint_for_configured_label("local/default").is_none());
        assert!(endpoint_for_configured_label("").is_none());
        assert!(endpoint_for_configured_label("llama3.2").is_none());
    }

    #[test]
    fn parse_pi_model_ref_forms() {
        assert_eq!(
            parse_pi_model_ref("pi:bailian/qwen3.8-max"),
            Some(("bailian".into(), "qwen3.8-max".into()))
        );
        assert_eq!(
            parse_pi_model_ref("pi/deepseek/deepseek-flash"),
            Some(("deepseek".into(), "deepseek-flash".into()))
        );
        assert_eq!(
            parse_pi_model_ref("pi:splash/local/qwen3.8"),
            Some(("splash".into(), "local/qwen3.8".into()))
        );
        assert!(parse_pi_model_ref("pi:bad").is_none());
        assert!(parse_pi_model_ref("ollama/qwen4").is_none());
    }

    #[test]
    fn list_options_merges_pi_fixture() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-llm-pi-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        std::fs::write(
            &path,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let opts = list_llm_model_options();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(opts.iter().any(|o| o.id == "pi:bailian/qwen3.8-max"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
        let bailian = opts
            .iter()
            .find(|o| o.id == "pi:bailian/qwen3.8-max")
            .unwrap();
        assert!(bailian.label.contains("Pi"));
        assert_eq!(bailian.kind, "pi");
        assert!(bailian
            .detail
            .as_deref()
            .unwrap_or("")
            .contains("云端"));
    }

    #[test]
    fn resolver_prefers_pi_override_with_fixture() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-llm-pi-ov-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        std::fs::write(
            &path,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let resolved =
            resolve_feature_endpoint(Some("pi:bailian/qwen3.8-max"), Some("local/default"));
        let bare = backend_for_configured_label("bailian/qwen3.8-max");
        let slash = backend_for_configured_label("pi/bailian/qwen3.8-max");
        let legacy = backend_for_configured_label("local/missing-should-none");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
        let r = resolved.expect("pi override");
        assert_eq!(r.source, ModelSource::Override);
        assert_eq!(r.label, "pi:bailian/qwen3.8-max");
        assert!(matches!(
            r.backend,
            ModelBackend::Agent {
                ref agent_id,
                ref provider,
                ref model
            } if agent_id == "pi" && provider == "bailian" && model == "qwen3.8-max"
        ));
        assert!(matches!(bare, Some(ModelBackend::Agent { .. })));
        assert!(matches!(slash, Some(ModelBackend::Agent { .. })));
        assert!(backend_for_configured_label("pi:missing/nope").is_none());
        assert!(legacy.is_none());
    }

    #[test]
    fn pi_chat_fixture_completion() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-llm-pi-chat-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.txt");
        std::fs::write(&path, "{\"ok\":true}").unwrap();
        std::env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &path);
        let text = pi_chat_completion("bailian", "qwen3.8-max", "sys", "user").unwrap();
        std::env::remove_var("QUICKBAR_PI_CHAT_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("ok"));
    }

    #[test]
    fn mock_v1_models_selects_qwen4() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let json = r#"{"data":[{"id":"bge-m3"},{"id":"local/qwen4-35b-a3b"}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            json.len(),
            json
        );
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let base = format!("http://{addr}/v1");
        let ids = list_models_at(&base).unwrap();
        assert!(ids.iter().any(|id| id.contains("qwen4")));
        let model = pick_chat_model(&ids, Some("local/default")).unwrap();
        assert_eq!(model, "local/qwen4-35b-a3b");
        assert!(!is_placeholder_model(&model));
    }

    #[test]
    fn chat_completion_rejects_placeholder() {
        let ep = LlmEndpoint {
            base_url: SPLASH_BASE.into(),
            model: "local/default".into(),
            label: "test".into(),
        };
        let err = chat_completion(&ep, "sys", "user").unwrap_err();
        assert!(err.contains("placeholder"));
    }

    #[test]
    fn hard_override_unavailable_returns_none() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-llm-hard-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        std::fs::write(
            &path,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let hard = resolve_feature_endpoint(Some("pi:missing/nope"), Some("pi:bailian/qwen3.8-max"));
        let soft =
            resolve_feature_endpoint_soft(Some("pi:missing/nope"), Some("pi:bailian/qwen3.8-max"));
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(hard.is_none());
        assert_eq!(soft.unwrap().label, "pi:bailian/qwen3.8-max");
    }
}

#[allow(dead_code)]
fn _keep_ollama_const() -> &'static str {
    OLLAMA_BASE
}
