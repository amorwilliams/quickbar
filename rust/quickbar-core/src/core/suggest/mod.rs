//! AI intent suggestions for Spotlight (async, non-executing).
//!
//! LLM generation goes through [`crate::core::agent`] (AgentProvider). This
//! module keeps the suggestion pipeline: prompts, JSON parse/validate,
//! SuggestGate, related RAG, and semantic rerank/embedding.

mod catalog;
mod gate;
mod parse;
mod related;
pub mod semantic;
mod target;

pub use catalog::{
    list_suggestion_models, provider_for_target, suggest_agent_status, AgentSuggestAdapter,
};
pub use gate::SuggestGate;
pub use parse::parse_candidates;
pub use related::{
    render_related_tools, RelatedToolContext, RelatedToolIndex, RELATED_MAX_CHARS,
    RELATED_MIN_SCORE, RELATED_TOP_K, RELATED_TOP_K_CREATOR,
};
pub use semantic::{
    ensure_running, has_strong_index_hit, looks_like_create_intent, pull_model,
    recommended_models, run_suggest_pipeline, semantic_rerank_enabled, semantic_settings_view,
    semantic_settings_view_ensuring, validate_model_name, warmup_embedding, OllamaEmbeddingProvider,
    OllamaEnsureResult, OllamaPullResult, RecommendedEmbeddingModel, SemanticIndex,
    SemanticSettingsView, DEFAULT_KEEP_ALIVE, HIGH_CONFIDENCE, RECOMMENDED_BGE, RECOMMENDED_QWEN,
};

pub fn ollama_keep_alive(prefs_override: Option<&str>) -> String {
    semantic::ollama::keep_alive_value(prefs_override)
}
pub use target::{SuggestionModelOption, SuggestionTarget};

use crate::core::prefs::Prefs;
use crate::core::registry::Tool;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Legacy enum kept for call sites that only need Off vs enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionProviderId {
    Off,
    Splash,
}

impl SuggestionProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Splash => "splash",
        }
    }

    pub fn parse(s: &str) -> Self {
        match SuggestionTarget::parse(s) {
            SuggestionTarget::Off => Self::Off,
            SuggestionTarget::FollowDefault
            | SuggestionTarget::Splash { .. }
            | SuggestionTarget::Pi { .. } => Self::Splash,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionCandidate {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<serde_json::Value>,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    /// Origin marker: `semantic` (local rerank) or `ai` (LLM via AgentProvider).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SuggestRequest {
    pub query: String,
    pub catalog_summary: String,
    pub pinned_top: Vec<String>,
    pub recent_actions: Vec<String>,
    /// Injected only for stage-3 LLM calls (tool RAG summary).
    pub related_tools_summary: String,
}

fn suggest_now_context() -> String {
    let now = crate::core::automation::now_ms();
    let tz = std::env::var("TZ").unwrap_or_else(|_| {
        #[cfg(unix)]
        {
            if let Ok(link) = std::fs::read_link("/etc/localtime") {
                let s = link.to_string_lossy();
                if let Some(idx) = s.find("zoneinfo/") {
                    return s[idx + "zoneinfo/".len()..].to_string();
                }
            }
        }
        "Asia/Shanghai".into()
    });
    format!("nowMs={now}, timezone={tz}")
}

/// Shared user message for AgentProvider-backed suggest.
pub fn build_suggest_user_message(request: &SuggestRequest) -> String {
    let mut parts = vec![
        format!("## Query\n{}", request.query),
        format!("## Current time\n{}", suggest_now_context()),
        format!("## Catalog\n{}", request.catalog_summary),
        format!("## Pinned / frequent\n{}", request.pinned_top.join(", ")),
        format!("## Recent\n{}", request.recent_actions.join(", ")),
        "## Automation rule\nIf the query is future/scheduled/repeating/reminder, append one automation_create candidate (keep tool matches). Do not invent automation_create without AI judgment; never hardcode without model.".into(),
    ];
    let related = request.related_tools_summary.trim();
    if !related.is_empty() {
        parts.push(format!(
            "## Related tools (semantic retrieval)\n{related}\nUse these existing tools first when they already cover the request; avoid proposing a duplicate new tool."
        ));
    }
    parts.push("Return a JSON array only.".into());
    parts.join("\n\n")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionProviderStatus {
    pub id: String,
    pub display_name: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Pipeline LLM stage interface (test doubles + [`AgentSuggestAdapter`]).
pub trait SuggestionProvider: Send + Sync {
    fn id(&self) -> &str;
    fn display_name(&self) -> &str;
    fn status(&self) -> SuggestionProviderStatus;
    fn list_models(&self) -> Vec<SuggestionModelOption> {
        Vec::new()
    }
    fn suggest(
        &self,
        request: &SuggestRequest,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Vec<SuggestionCandidate>, String>;
}

/// Build a short catalog summary for the model (no secrets).
pub fn catalog_summary(tools: &[Tool], limit_tools: usize) -> String {
    let mut lines = Vec::new();
    for tool in tools.iter().take(limit_tools) {
        let mut acts: Vec<String> = tool
            .actions
            .iter()
            .filter(|a| a.id != "start")
            .take(8)
            .map(|a| format!("{}({})", a.id, a.label))
            .collect();
        for m in tool.models.iter().take(4) {
            acts.push(format!("start:{}({})", m.id, m.label));
        }
        lines.push(format!(
            "- {} [{}]: {}",
            tool.id,
            tool.name,
            acts.join(", ")
        ));
    }
    lines.join("\n")
}

pub fn validate_candidates(
    tools: &[Tool],
    raw: Vec<SuggestionCandidate>,
) -> Vec<SuggestionCandidate> {
    let mut out = Vec::new();
    for mut c in raw {
        let kind = c.kind.trim().to_ascii_lowercase();
        c.kind = kind.clone();
        match kind.as_str() {
            "create_tool" => {
                if c.label.trim().is_empty() {
                    c.label = "用 AI 创建工具".into();
                }
                out.push(c);
            }
            "automation_create" => {
                // AI-only: keep when label present; normalize action_id / empty tool_id.
                if c.label.trim().is_empty() {
                    continue;
                }
                if !c.label.contains("创建自动化") && !c.label.to_ascii_lowercase().contains("automation")
                {
                    c.label = format!("创建自动化：{}", c.label.trim());
                }
                c.tool_id = Some(String::new());
                c.action_id = Some("automation_create".into());
                if c.source.is_none() {
                    c.source = Some("ai".into());
                }
                out.push(c);
            }
            "run_action" | "fill_args" => {
                let Some(tid) = c.tool_id.as_deref() else {
                    continue;
                };
                let Some(tool) = tools.iter().find(|t| t.id == tid) else {
                    continue;
                };
                let aid = c.action_id.as_deref().unwrap_or("");
                if aid.is_empty() {
                    continue;
                }
                let ok_action = tool.actions.iter().any(|a| a.id == aid)
                    || (aid == "start" && (c.model_id.is_some() || !tool.models.is_empty()));
                if !ok_action {
                    continue;
                }
                if c.label.trim().is_empty() {
                    c.label = format!("{}/{}", tool.name, aid);
                }
                out.push(c);
            }
            _ => continue,
        }
    }
    out
}

pub fn resolved_target(prefs: &Prefs) -> SuggestionTarget {
    match prefs.ai_suggestions.as_deref() {
        Some(s) => SuggestionTarget::parse(s),
        None => SuggestionTarget::Off,
    }
}

/// Coarse Off / enabled (any non-off target).
pub fn resolved_provider(prefs: &Prefs) -> SuggestionProviderId {
    match resolved_target(prefs) {
        SuggestionTarget::Off => SuggestionProviderId::Off,
        _ => SuggestionProviderId::Splash,
    }
}

pub fn cancel_flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

pub fn is_cancelled(flag: &Arc<AtomicBool>) -> bool {
    flag.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{Tool, ToolAction, ToolSource, ToolType};
    use std::collections::HashMap;

    fn tool(id: &str, actions: &[&str]) -> Tool {
        Tool {
            id: id.into(),
            name: id.into(),
            group: None,
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            entry: None,
            runtime: None,
            timeout: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            served_aliases: HashMap::new(),
            description: None,
            keywords: vec![],
            aliases: vec![],
            models: vec![],
            actions: actions
                .iter()
                .map(|a| ToolAction {
                    id: (*a).into(),
                    label: (*a).into(),
                    command: None,
                    path: None,
                    url: None,
                    app: None,
                    model: None,
                    args: vec![],
                    confirm: false,
            readonly: false,
                    timeout: None,
                    description: None,
                    keywords: vec![],
                    aliases: vec![],
                })
                .collect(),
            source: ToolSource::Builtin,
            source_path: None,
            permissions: None,
            status: None,
        }
    }

    #[test]
    fn validate_drops_unknown_tools() {
        let tools = vec![tool("hello", &["run"])];
        let raw = vec![
            SuggestionCandidate {
                kind: "run_action".into(),
                tool_id: Some("hello".into()),
                action_id: Some("run".into()),
                model_id: None,
                args: None,
                label: String::new(),
                reason: None,
                confidence: None,
                source: None,
            },
            SuggestionCandidate {
                kind: "run_action".into(),
                tool_id: Some("missing".into()),
                action_id: Some("run".into()),
                model_id: None,
                args: None,
                label: "x".into(),
                reason: None,
                confidence: None,
                source: None,
            },
        ];
        let out = validate_candidates(&tools, raw);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].tool_id.as_deref(), Some("hello"));
    }

    #[test]
    fn legacy_off_and_splash_roundtrip() {
        assert_eq!(SuggestionProviderId::parse("off").as_str(), "off");
        assert_eq!(SuggestionProviderId::parse("splash").as_str(), "splash");
        assert_eq!(SuggestionProviderId::parse("on").as_str(), "splash");
    }

    #[test]
    fn validate_keeps_automation_create() {
        let tools = vec![tool("hello", &["run"])];
        let raw = vec![
            SuggestionCandidate {
                kind: "run_action".into(),
                tool_id: Some("hello".into()),
                action_id: Some("run".into()),
                model_id: None,
                args: None,
                label: "hello/run".into(),
                reason: None,
                confidence: Some(0.8),
                source: Some("ai".into()),
            },
            SuggestionCandidate {
                kind: "automation_create".into(),
                tool_id: Some("".into()),
                action_id: Some("automation_create".into()),
                model_id: None,
                args: None,
                label: "创建自动化：一分钟后纽约时间".into(),
                reason: Some("定时提醒".into()),
                confidence: Some(0.9),
                source: Some("ai".into()),
            },
        ];
        let out = validate_candidates(&tools, raw);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].kind, "automation_create");
        assert_eq!(out[1].action_id.as_deref(), Some("automation_create"));
    }

    #[test]
    fn suggest_user_message_includes_time_and_automation_rule() {
        let msg = build_suggest_user_message(&SuggestRequest {
            query: "一分钟后告诉我纽约时间".into(),
            catalog_summary: "- us-time-notify".into(),
            pinned_top: vec![],
            recent_actions: vec![],
            related_tools_summary: String::new(),
        });
        assert!(msg.contains("Current time"));
        assert!(msg.contains("automation_create"));
        assert!(msg.contains("us-time-notify"));
    }
}
