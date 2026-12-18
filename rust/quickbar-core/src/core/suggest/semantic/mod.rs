//! Local semantic retrieval / rerank (stage 2 of the suggest pipeline).
//!
//! Embedding backends live in [`crate::core::embed`]; this module owns
//! SemanticIndex + the suggest pipeline that consumes them.

mod index;
mod intent;

pub use crate::core::embed::{
    cosine, ensure_running, l2_normalize, pull_model, recommended_models, select_provider,
    select_provider_with_keep_alive, validate_model_name, warmup_embedding, EmbeddingProvider,
    LexicalEmbeddingProvider, OllamaEmbeddingProvider, OllamaEnsureResult, OllamaPullResult,
    RecommendedEmbeddingModel, DEFAULT_KEEP_ALIVE, RECOMMENDED_BGE, RECOMMENDED_QWEN,
};
/// Compatibility re-export of the shared Ollama helpers module.
pub use crate::core::embed::ollama;
pub use index::{SemanticHit, SemanticIndex};
pub use intent::looks_like_create_intent;

use super::related::{RelatedToolIndex, RELATED_MIN_SCORE, RELATED_TOP_K};
use super::{SuggestionCandidate, SuggestionProvider, SuggestRequest};
use crate::core::prefs::Prefs;
use crate::core::registry::Tool;
use crate::core::search::{MatchKind, SearchHit};
use serde::Serialize;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Settings snapshot for local semantic rerank (prefs + Ollama probe).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticSettingsView {
    pub enabled: bool,
    /// Empty → auto-select Ollama embedding model or lexical fallback.
    pub embedding_model: String,
    /// Resolved model actually used when provider is ollama (may differ from prefs when auto).
    pub resolved_model: String,
    /// Active backend id: `ollama` | `lexical`.
    pub provider: String,
    pub available_models: Vec<String>,
    pub recommended_models: Vec<RecommendedEmbeddingModel>,
    pub keep_alive: String,
    pub ollama_running: bool,
    pub ollama_binary_found: bool,
    pub ollama_auto_started: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ollama_detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Probe Ollama (optionally ensure serve) and build settings view.
pub fn semantic_settings_view(prefs: &Prefs) -> SemanticSettingsView {
    semantic_settings_view_ensuring(prefs, true)
}

pub fn semantic_settings_view_ensuring(prefs: &Prefs, do_ensure: bool) -> SemanticSettingsView {
    let enabled = semantic_rerank_enabled(prefs);
    let ensure = if do_ensure {
        ensure_running()
    } else {
        let base = ollama::ollama_base();
        let running = ollama::probe_reachable(&base);
        OllamaEnsureResult {
            running,
            binary_found: ollama::find_ollama_bin().is_some(),
            auto_started: false,
            detail: None,
            base,
        }
    };
    let available = if ensure.running {
        ollama::list_embedding_models_http(&ensure.base)
    } else {
        vec![]
    };
    let preferred = prefs
        .embedding_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let keep_alive = ollama::keep_alive_value(prefs.embedding_keep_alive.as_deref());
    let (provider, resolved) = select_provider_status(preferred.as_deref(), &available, &ensure);
    let detail = if !enabled {
        Some("本地语义重排已关闭；弱匹配时仍可走 AI 建议。".into())
    } else if provider == "ollama" {
        Some(format!("使用 Ollama embedding（{resolved}，keep_alive={keep_alive}）。"))
    } else if !ensure.binary_found {
        Some("未找到 ollama；当前 lexical fallback。可安装 Ollama 后点「重新检测」。".into())
    } else if !ensure.running {
        Some(
            ensure
                .detail
                .clone()
                .unwrap_or_else(|| "Ollama 未就绪；当前 lexical fallback。".into()),
        )
    } else if available.is_empty() {
        Some(
            "Ollama 已运行但无 embedding 模型；可一键下载 qwen3-embedding:0.6b（约 639MB）。"
                .into(),
        )
    } else {
        Some("已检测到 embedding 模型但探测失败；已回退 lexical。".into())
    };
    SemanticSettingsView {
        enabled,
        embedding_model: preferred.unwrap_or_default(),
        resolved_model: resolved,
        provider: provider.into(),
        available_models: available,
        recommended_models: recommended_models(),
        keep_alive,
        ollama_running: ensure.running,
        ollama_binary_found: ensure.binary_found,
        ollama_auto_started: ensure.auto_started,
        ollama_detail: ensure.detail,
        detail,
    }
}

fn select_provider_status(
    prefs_model: Option<&str>,
    available: &[String],
    ensure: &OllamaEnsureResult,
) -> (&'static str, String) {
    if !ensure.running {
        return ("lexical", String::new());
    }
    let model = prefs_model
        .map(|s| s.to_string())
        .or_else(|| available.first().cloned());
    let Some(model) = model else {
        return ("lexical", String::new());
    };
    let p = OllamaEmbeddingProvider::new(model.clone())
        .with_keep_alive(ollama::keep_alive_value(None));
    if EmbeddingProvider::embed(&p, &[String::from("ping")]).is_ok() {
        ("ollama", model)
    } else {
        ("lexical", String::new())
    }
}

/// Minimum cosine score to treat a semantic hit as high-confidence (skip LLM).
pub const HIGH_CONFIDENCE: f64 = 0.48;
/// Soft floor: below this, discard the candidate.
pub const MIN_CONFIDENCE: f64 = 0.22;
pub const TOP_K: usize = 5;

/// Strong SearchIndex hit → stage 1 wins; no model / semantic call needed.
pub fn has_strong_index_hit(hits: &[SearchHit]) -> bool {
    hits.iter().any(|h| {
        matches!(h.match_kind, MatchKind::Exact | MatchKind::Prefix)
            || h.score >= 80.0
    })
}

pub fn semantic_rerank_enabled(prefs: &Prefs) -> bool {
    prefs.semantic_rerank.unwrap_or(true)
}

/// Build candidates from the local semantic index (never calls an LLM).
pub fn semantic_candidates(
    index: &mut SemanticIndex,
    tools: &[Tool],
    query: &str,
    prefs: &Prefs,
) -> Vec<SuggestionCandidate> {
    if !semantic_rerank_enabled(prefs) || query.trim().is_empty() {
        return vec![];
    }
    index.ensure(tools, prefs);
    index
        .search(query, TOP_K, MIN_CONFIDENCE)
        .into_iter()
        .map(|h| h.into_candidate())
        .collect()
}

/// Two-stage suggest: semantic first, LLM only when needed.
///
/// `llm_calls` increments when the SuggestionProvider is invoked (for tests).
/// `related` is only queried when stage 3 actually calls the LLM.
pub fn run_suggest_pipeline(
    query: &str,
    tools: &[Tool],
    prefs: &Prefs,
    index_hits: &[SearchHit],
    index: &mut SemanticIndex,
    llm: Option<&dyn SuggestionProvider>,
    request: &SuggestRequest,
    cancel: &Arc<AtomicBool>,
    llm_calls: &mut u32,
    related: Option<&mut RelatedToolIndex>,
) -> Result<Vec<SuggestionCandidate>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }

    // Stage 1: strong lexical SearchIndex hit → nothing more to suggest.
    if has_strong_index_hit(index_hits) && !looks_like_create_intent(q) {
        return Ok(vec![]);
    }

    // Stage 2: local semantic / lexical rerank.
    let semantic = semantic_candidates(index, tools, q, prefs);
    let high = semantic
        .iter()
        .any(|c| c.confidence.unwrap_or(0.0) >= HIGH_CONFIDENCE);
    let create = looks_like_create_intent(q);

    if high && !create {
        let mut out = super::validate_candidates(tools, semantic);
        // Optional local create fallback (no LLM) so users can still open Creator.
        out.push(SuggestionCandidate {
            kind: "create_tool".into(),
            tool_id: None,
            action_id: None,
            model_id: None,
            args: None,
            label: format!("用 AI 创建「{q}」"),
            reason: Some("AI 新建".into()),
            confidence: Some(0.35),
            source: Some("ai".into()),
        });
        return Ok(out);
    }

    // Stage 3: LLM SuggestionProvider (optional / may be off).
    let Some(provider) = llm else {
        return Ok(super::validate_candidates(tools, semantic));
    };
    if !provider.status().available {
        return Ok(super::validate_candidates(tools, semantic));
    }

    let related_summary = related
        .map(|idx| idx.context_summary(tools, prefs, q, RELATED_TOP_K, RELATED_MIN_SCORE))
        .unwrap_or_default();
    let effective = SuggestRequest {
        related_tools_summary: related_summary,
        ..request.clone()
    };

    *llm_calls += 1;
    let raw = match provider.suggest(&effective, cancel) {
        Ok(v) => v,
        Err(_) => return Ok(super::validate_candidates(tools, semantic)),
    };
    let mut llm_hits = super::validate_candidates(tools, raw);
    for c in &mut llm_hits {
        if c.source.is_none() {
            c.source = Some("ai".into());
        }
    }

    Ok(merge_semantic_and_llm(semantic, llm_hits))
}

fn merge_semantic_and_llm(
    semantic: Vec<SuggestionCandidate>,
    llm: Vec<SuggestionCandidate>,
) -> Vec<SuggestionCandidate> {
    let mut out = Vec::new();
    let mut keys = std::collections::HashSet::new();
    for c in semantic {
        let key = candidate_key(&c);
        if keys.insert(key) {
            out.push(c);
        }
    }
    for c in llm {
        let key = candidate_key(&c);
        if keys.insert(key) {
            out.push(c);
        }
    }
    out
}

fn candidate_key(c: &SuggestionCandidate) -> String {
    format!(
        "{}:{}:{}:{}",
        c.kind,
        c.tool_id.as_deref().unwrap_or(""),
        c.action_id.as_deref().unwrap_or(""),
        c.model_id.as_deref().unwrap_or("")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{Tool, ToolAction, ToolSource, ToolType};
    use crate::core::search::SearchIndex;
    use crate::core::suggest::{cancel_flag, SuggestionProviderStatus};
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn tool(id: &str, name: &str, actions: &[(&str, &str)]) -> Tool {
        Tool {
            id: id.into(),
            name: name.into(),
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
            description: Some(format!("{name} helper")),
            keywords: vec![name.into()],
            aliases: vec![],
            models: vec![],
            actions: actions
                .iter()
                .map(|(id, label)| ToolAction {
                    id: (*id).into(),
                    label: (*label).into(),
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
                    keywords: vec![(*label).into()],
                    aliases: vec![],
                })
                .collect(),
            source: ToolSource::Home,
            source_path: None,
            permissions: None,
            status: None,
        }
    }

    struct CountingLlm {
        calls: Mutex<u32>,
        out: Vec<SuggestionCandidate>,
        last_related: Mutex<String>,
    }

    impl SuggestionProvider for CountingLlm {
        fn id(&self) -> &str {
            "mock"
        }
        fn display_name(&self) -> &str {
            "mock"
        }
        fn status(&self) -> SuggestionProviderStatus {
            SuggestionProviderStatus {
                id: "mock".into(),
                display_name: "mock".into(),
                available: true,
                detail: None,
            }
        }
        fn suggest(
            &self,
            request: &SuggestRequest,
            _cancel: &Arc<AtomicBool>,
        ) -> Result<Vec<SuggestionCandidate>, String> {
            *self.calls.lock().unwrap() += 1;
            *self.last_related.lock().unwrap() = request.related_tools_summary.clone();
            Ok(self.out.clone())
        }
    }

    #[test]
    fn high_confidence_semantic_skips_llm() {
        let tools = vec![tool(
            "system",
            "系统工具",
            &[("mute", "静音"), ("unmute", "取消静音")],
        )];
        let prefs = Prefs {
            semantic_rerank: Some(true),
            ..Prefs::default()
        };
        let mut index = SemanticIndex::new();
        let llm = CountingLlm {
            calls: Mutex::new(0),
            out: vec![SuggestionCandidate {
                kind: "create_tool".into(),
                tool_id: None,
                action_id: None,
                model_id: None,
                args: None,
                label: "should not appear".into(),
                reason: None,
                confidence: Some(0.9),
                source: Some("ai".into()),
            }],
            last_related: Mutex::new(String::new()),
        };
        let req = SuggestRequest {
            query: "静音".into(),
            catalog_summary: String::new(),
            pinned_top: vec![],
            recent_actions: vec![],
            related_tools_summary: String::new(),
        };
        let cancel = cancel_flag();
        let mut calls = 0u32;
        let mut related = crate::core::suggest::RelatedToolIndex::new();
        let out = run_suggest_pipeline(
            "静音",
            &tools,
            &prefs,
            &[],
            &mut index,
            Some(&llm),
            &req,
            &cancel,
            &mut calls,
            Some(&mut related),
        )
        .unwrap();
        assert_eq!(calls, 0, "LLM must not run on high-confidence semantic");
        assert_eq!(*llm.calls.lock().unwrap(), 0);
        assert!(llm.last_related.lock().unwrap().is_empty());
        assert!(!out.is_empty());
        assert!(out
            .iter()
            .filter(|c| c.kind == "run_action")
            .all(|c| c.source.as_deref() == Some("semantic")));
        assert!(out.iter().any(|c| c.action_id.as_deref() == Some("mute")));
        assert!(out.iter().any(|c| c.kind == "create_tool"));
    }

    #[test]
    fn create_intent_calls_llm_even_with_semantic() {
        let tools = vec![tool(
            "system",
            "系统工具",
            &[("mute", "静音"), ("clean", "清理缓存")],
        )];
        let prefs = Prefs {
            semantic_rerank: Some(true),
            ..Prefs::default()
        };
        let mut index = SemanticIndex::new();
        let llm = CountingLlm {
            calls: Mutex::new(0),
            out: vec![SuggestionCandidate {
                kind: "create_tool".into(),
                tool_id: None,
                action_id: None,
                model_id: None,
                args: None,
                label: "用 AI 创建清理工具".into(),
                reason: Some("新建".into()),
                confidence: Some(0.7),
                source: None,
            }],
            last_related: Mutex::new(String::new()),
        };
        let q = "帮我做一个清理缓存的工具";
        let req = SuggestRequest {
            query: q.into(),
            catalog_summary: String::new(),
            pinned_top: vec![],
            recent_actions: vec![],
            related_tools_summary: String::new(),
        };
        let cancel = cancel_flag();
        let mut calls = 0u32;
        let mut related = crate::core::suggest::RelatedToolIndex::new();
        let out = run_suggest_pipeline(
            q,
            &tools,
            &prefs,
            &[],
            &mut index,
            Some(&llm),
            &req,
            &cancel,
            &mut calls,
            Some(&mut related),
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert!(out.iter().any(|c| c.kind == "create_tool"));
        let related_summary = llm.last_related.lock().unwrap().clone();
        assert!(
            related_summary.contains("system"),
            "stage-3 should inject related tools, got {related_summary:?}"
        );
    }

    #[test]
    fn strong_index_hit_skips_pipeline() {
        let tools = vec![tool("system", "系统工具", &[("mute", "静音")])];
        let mut si = SearchIndex::new();
        si.rebuild(&tools, &HashMap::new());
        let prefs = Prefs::default();
        let hits = si.search("静音", 5, &prefs, &HashMap::new());
        assert!(has_strong_index_hit(&hits));
        let mut index = SemanticIndex::new();
        let llm = CountingLlm {
            calls: Mutex::new(0),
            out: vec![],
            last_related: Mutex::new(String::new()),
        };
        let req = SuggestRequest {
            query: "静音".into(),
            catalog_summary: String::new(),
            pinned_top: vec![],
            recent_actions: vec![],
            related_tools_summary: String::new(),
        };
        let cancel = cancel_flag();
        let mut calls = 0u32;
        let mut related = crate::core::suggest::RelatedToolIndex::new();
        let out = run_suggest_pipeline(
            "静音",
            &tools,
            &prefs,
            &hits,
            &mut index,
            Some(&llm),
            &req,
            &cancel,
            &mut calls,
            Some(&mut related),
        )
        .unwrap();
        assert!(out.is_empty());
        assert_eq!(calls, 0);
        assert!(llm.last_related.lock().unwrap().is_empty());
    }

    #[test]
    fn lexical_fallback_ranks_related_action() {
        let tools = vec![
            tool("system", "系统工具", &[("mute", "静音"), ("unmute", "取消静音")]),
            tool("links", "常用网址", &[("github", "打开 GitHub")]),
        ];
        let prefs = Prefs {
            semantic_rerank: Some(true),
            ..Prefs::default()
        };
        let mut index = SemanticIndex::new();
        let hits = semantic_candidates(&mut index, &tools, "静音一下", &prefs);
        assert!(
            hits.iter().any(|c| c.action_id.as_deref() == Some("mute")),
            "expected mute near top, got {hits:?}"
        );
        assert!(hits[0].confidence.unwrap_or(0.0) >= MIN_CONFIDENCE);
    }

    #[test]
    fn cache_invalidates_on_tool_change() {
        let mut index = SemanticIndex::new();
        let prefs = Prefs::default();
        let t1 = vec![tool("a", "Alpha", &[("run", "运行")])];
        index.ensure(&t1, &prefs);
        let fp1 = index.fingerprint().to_string();
        let t2 = vec![tool("a", "Alpha", &[("run", "运行"), ("stop", "停止")])];
        index.ensure(&t2, &prefs);
        assert_ne!(fp1, index.fingerprint());
    }
}
