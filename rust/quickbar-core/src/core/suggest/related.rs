//! Tool-level related-context retrieval for suggest / creator prompts (tool RAG).

use crate::core::embed::{
    cosine, overlap_boost, select_provider_with_keep_alive, EmbeddingProvider,
    LexicalEmbeddingProvider, OllamaEmbeddingProvider,
};
use crate::core::prefs::Prefs;
use crate::core::registry::Tool;
use serde::Serialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const RELATED_TOP_K: usize = 4;
pub const RELATED_MIN_SCORE: f64 = 0.25;
pub const RELATED_TOP_K_CREATOR: usize = 4;
pub const RELATED_MAX_CHARS: usize = 600;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RelatedToolContext {
    pub tool_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// ["id(label)", ...] up to 8
    pub actions: Vec<String>,
    pub score: f64,
}

#[derive(Debug, Clone)]
struct RelatedDoc {
    tool_id: String,
    name: String,
    description: Option<String>,
    actions: Vec<String>,
    text: String,
    label: String,
    vector: Vec<f32>,
    order: usize,
}

pub struct RelatedToolIndex {
    fingerprint: String,
    provider_id: String,
    ollama_model: String,
    docs: Vec<RelatedDoc>,
    query_cache: HashMap<String, (Instant, Vec<RelatedToolContext>)>,
}

impl Default for RelatedToolIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl RelatedToolIndex {
    pub fn new() -> Self {
        Self {
            fingerprint: String::new(),
            provider_id: String::new(),
            ollama_model: String::new(),
            docs: Vec::new(),
            query_cache: HashMap::new(),
        }
    }

    pub fn invalidate(&mut self) {
        self.fingerprint.clear();
        self.provider_id.clear();
        self.ollama_model.clear();
        self.docs.clear();
        self.query_cache.clear();
    }

    pub fn ensure(&mut self, tools: &[Tool], prefs: &Prefs) {
        let force_lexical = !prefs.semantic_rerank.unwrap_or(true);
        if force_lexical {
            let lex = LexicalEmbeddingProvider::new();
            self.ensure_with_provider(tools, &lex, "lexical");
            return;
        }
        let provider = select_provider_with_keep_alive(
            prefs.embedding_model.as_deref(),
            prefs.embedding_keep_alive.as_deref(),
        );
        let model_key = if provider.id() == "ollama" {
            prefs
                .embedding_model
                .clone()
                .or_else(|| OllamaEmbeddingProvider::auto_model(None))
                .unwrap_or_else(|| "ollama".into())
        } else {
            "lexical".into()
        };
        self.ensure_with_provider(tools, provider.as_ref(), &model_key);
    }

    pub fn ensure_with_provider(
        &mut self,
        tools: &[Tool],
        provider: &dyn EmbeddingProvider,
        model_key: &str,
    ) {
        let fp = related_fingerprint(tools, model_key);
        if fp == self.fingerprint && !self.docs.is_empty() {
            return;
        }
        self.provider_id = provider.id().to_string();
        self.ollama_model = model_key.to_string();

        let mut docs: Vec<(RelatedDoc, String)> = Vec::new();
        for (order, tool) in tools.iter().enumerate() {
            let text = tool_doc_text(tool);
            let actions: Vec<String> = tool
                .actions
                .iter()
                .filter(|a| a.id != "start")
                .take(8)
                .map(|a| format!("{}({})", a.id, a.label))
                .collect();
            let label = format!("{} {}", tool.name, tool.id);
            docs.push((
                RelatedDoc {
                    tool_id: tool.id.clone(),
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    actions,
                    text: text.clone(),
                    label,
                    vector: Vec::new(),
                    order,
                },
                text,
            ));
        }

        let texts: Vec<String> = docs.iter().map(|d| d.1.clone()).collect();
        let vectors = if texts.is_empty() {
            Vec::new()
        } else {
            const BATCH: usize = 32;
            let mut out = Vec::with_capacity(texts.len());
            for chunk in texts.chunks(BATCH) {
                let batch = provider.embed(chunk).unwrap_or_else(|_| {
                    chunk
                        .iter()
                        .map(|t| LexicalEmbeddingProvider::embed_one(t))
                        .collect()
                });
                out.extend(batch);
            }
            out
        };

        self.docs = docs
            .into_iter()
            .zip(vectors.into_iter().chain(std::iter::repeat_with(Vec::new)))
            .map(|((mut doc, _), vector)| {
                doc.vector = if vector.is_empty() {
                    LexicalEmbeddingProvider::embed_one(&doc.text)
                } else {
                    vector
                };
                doc
            })
            .collect();
        self.fingerprint = fp;
        self.query_cache.clear();
    }

    pub fn related(
        &mut self,
        tools: &[Tool],
        prefs: &Prefs,
        query: &str,
        top_k: usize,
        min_score: f64,
    ) -> Vec<RelatedToolContext> {
        let q = query.trim();
        if q.is_empty() || tools.is_empty() {
            return vec![];
        }
        self.ensure(tools, prefs);
        self.search(q, top_k, min_score)
    }

    pub fn related_with_provider(
        &mut self,
        tools: &[Tool],
        provider: &dyn EmbeddingProvider,
        model_key: &str,
        query: &str,
        top_k: usize,
        min_score: f64,
    ) -> Vec<RelatedToolContext> {
        let q = query.trim();
        if q.is_empty() || tools.is_empty() {
            return vec![];
        }
        self.ensure_with_provider(tools, provider, model_key);
        self.search(q, top_k, min_score)
    }

    pub fn context_summary(
        &mut self,
        tools: &[Tool],
        prefs: &Prefs,
        query: &str,
        top_k: usize,
        min_score: f64,
    ) -> String {
        let hits = self.related(tools, prefs, query, top_k, min_score);
        render_related_tools(&hits, RELATED_MAX_CHARS)
    }

    fn search(&mut self, q: &str, top_k: usize, min_score: f64) -> Vec<RelatedToolContext> {
        let cache_key = format!(
            "{}|{}|{}|{}|{}",
            self.provider_id,
            self.ollama_model,
            q.to_lowercase(),
            top_k,
            self.fingerprint
        );
        if let Some((exp, hits)) = self.query_cache.get(&cache_key) {
            if *exp > Instant::now() {
                return hits.clone();
            }
        }

        let qv = self.embed_query(q);
        let q_lower = q.to_lowercase();
        let mut scored: Vec<(usize, f64)> = Vec::new();
        for (i, doc) in self.docs.iter().enumerate() {
            let mut score = if doc.vector.len() == qv.len() {
                cosine(&qv, &doc.vector) as f64
            } else {
                let q_lex = LexicalEmbeddingProvider::embed_one(q);
                let d_lex = LexicalEmbeddingProvider::embed_one(&doc.text);
                cosine(&q_lex, &d_lex) as f64
            };
            score = score.max(overlap_boost(q, &q_lower, &doc.label, &doc.text));
            if score < min_score {
                continue;
            }
            scored.push((i, score));
        }
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| self.docs[a.0].order.cmp(&self.docs[b.0].order))
        });
        scored.truncate(top_k.max(1));

        let hits: Vec<RelatedToolContext> = scored
            .into_iter()
            .map(|(i, score)| {
                let d = &self.docs[i];
                RelatedToolContext {
                    tool_id: d.tool_id.clone(),
                    name: d.name.clone(),
                    description: d.description.clone(),
                    actions: d.actions.clone(),
                    score,
                }
            })
            .collect();

        self.query_cache.insert(
            cache_key,
            (Instant::now() + Duration::from_secs(45), hits.clone()),
        );
        if self.query_cache.len() > 64 {
            self.query_cache
                .retain(|_, (exp, _)| *exp > Instant::now());
        }
        hits
    }

    fn embed_query(&self, q: &str) -> Vec<f32> {
        if self.provider_id == "ollama" && !self.ollama_model.is_empty() {
            let p = OllamaEmbeddingProvider::new(self.ollama_model.clone());
            if let Ok(mut rows) = p.embed(&[q.to_string()]) {
                if let Some(v) = rows.pop() {
                    return v;
                }
            }
        }
        LexicalEmbeddingProvider::embed_one(q)
    }
}

/// Render related tools for prompt injection (≤ max_chars).
pub fn render_related_tools(tools: &[RelatedToolContext], max_chars: usize) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> = Vec::new();
    for t in tools.iter().take(RELATED_TOP_K) {
        let desc = t
            .description
            .as_deref()
            .map(|d| {
                let truncated: String = d.chars().take(100).collect();
                format!(" — {truncated}")
            })
            .unwrap_or_default();
        let actions = if t.actions.is_empty() {
            String::new()
        } else {
            format!(" [actions: {}]", t.actions.join(", "))
        };
        lines.push(format!("- {} {}{}{}", t.tool_id, t.name, actions, desc));
    }
    let mut out = String::new();
    for line in lines {
        let next = if out.is_empty() {
            line
        } else {
            format!("{out}\n{line}")
        };
        if next.chars().count() > max_chars {
            if out.is_empty() {
                out = next.chars().take(max_chars.saturating_sub(1)).collect();
                out.push('…');
            } else {
                out.push('…');
            }
            break;
        }
        out = next;
    }
    out
}

fn tool_doc_text(tool: &Tool) -> String {
    let mut bits: Vec<&str> = vec![tool.name.as_str(), tool.id.as_str()];
    if let Some(g) = tool.group.as_deref() {
        bits.push(g);
    }
    if let Some(d) = tool.description.as_deref() {
        bits.push(d);
    }
    for k in &tool.keywords {
        bits.push(k);
    }
    for a in &tool.aliases {
        bits.push(a);
    }
    let mut action_bits: Vec<String> = Vec::new();
    for action in tool.actions.iter().filter(|a| a.id != "start").take(8) {
        action_bits.push(action.label.clone());
        action_bits.push(action.id.clone());
        if let Some(d) = action.description.as_deref() {
            action_bits.push(d.to_string());
        }
        for k in &action.keywords {
            action_bits.push(k.clone());
        }
        for a in &action.aliases {
            action_bits.push(a.clone());
        }
    }
    let mut joined = bits.join(" ");
    if !action_bits.is_empty() {
        joined.push(' ');
        joined.push_str(&action_bits.join(" "));
    }
    if joined.chars().count() > RELATED_MAX_CHARS {
        joined.chars().take(RELATED_MAX_CHARS).collect()
    } else {
        joined
    }
}

fn related_fingerprint(tools: &[Tool], model: &str) -> String {
    let mut parts: Vec<String> = tools
        .iter()
        .map(|t| {
            let actions: String = t
                .actions
                .iter()
                .filter(|a| a.id != "start")
                .map(|a| {
                    format!(
                        "{}:{}:{}:{}:{}",
                        a.id,
                        a.label,
                        a.description.as_deref().unwrap_or(""),
                        a.keywords.join(","),
                        a.aliases.join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join("|");
            format!(
                "{}:{}:{}:{}:{}:{}:[{}]",
                t.id,
                t.name,
                t.description.as_deref().unwrap_or(""),
                t.keywords.join(","),
                t.aliases.join(","),
                t.group.as_deref().unwrap_or(""),
                actions
            )
        })
        .collect();
    parts.sort();
    format!("{model}|{}", parts.join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{ToolAction, ToolSource, ToolType};

    fn tool(id: &str, name: &str, desc: &str, actions: &[(&str, &str, &str)]) -> Tool {
        Tool {
            id: id.into(),
            name: name.into(),
            group: Some("test".into()),
            icon: None,
            tool_type: ToolType::Command,
            plugin: None,
            entry: Some("./secret-entry.sh".into()),
            runtime: None,
            timeout: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            served_aliases: HashMap::new(),
            description: Some(desc.into()),
            keywords: vec![name.into()],
            aliases: vec![],
            models: vec![],
            actions: actions
                .iter()
                .map(|(id, label, d)| ToolAction {
                    id: (*id).into(),
                    label: (*label).into(),
                    command: Some("echo secret-command".into()),
                    path: Some("/tmp/secret".into()),
                    url: Some("https://secret.example".into()),
                    app: None,
                    model: None,
                    args: vec!["--secret".into()],
                    confirm: false,
            readonly: false,
                    timeout: None,
                    description: Some((*d).into()),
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

    #[test]
    fn ranks_related_tools_and_respects_top_k() {
        let tools = vec![
            tool(
                "system",
                "系统工具",
                "清理缓存与静音",
                &[("clean", "清理缓存", "清理系统缓存")],
            ),
            tool(
                "links",
                "常用网址",
                "打开常用网站",
                &[("github", "打开 GitHub", "浏览器打开")],
            ),
            tool(
                "notes",
                "笔记",
                "本地笔记",
                &[("new", "新建笔记", "创建笔记")],
            ),
        ];
        let mut index = RelatedToolIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let hits = index.related_with_provider(
            &tools,
            &provider,
            "lexical",
            "清理一下缓存",
            2,
            RELATED_MIN_SCORE,
        );
        assert!(!hits.is_empty());
        assert_eq!(hits[0].tool_id, "system");
        assert!(hits.len() <= 2);
    }

    #[test]
    fn doc_excludes_command_entry_url_args() {
        let tools = vec![tool(
            "system",
            "系统工具",
            "清理",
            &[("clean", "清理缓存", "清理")],
        )];
        let text = tool_doc_text(&tools[0]);
        assert!(!text.contains("secret-command"));
        assert!(!text.contains("secret-entry"));
        assert!(!text.contains("secret.example"));
        assert!(!text.contains("--secret"));
        assert!(!text.contains("/tmp/secret"));
    }

    #[test]
    fn render_respects_char_budget() {
        let tools: Vec<RelatedToolContext> = (0..4)
            .map(|i| RelatedToolContext {
                tool_id: format!("tool{i}"),
                name: format!("Name {i} {}", "x".repeat(80)),
                description: Some("d".repeat(100)),
                actions: vec!["run(运行)".into()],
                score: 0.5,
            })
            .collect();
        let rendered = render_related_tools(&tools, 200);
        assert!(rendered.chars().count() <= 200);
        assert!(!rendered.is_empty());
    }

    #[test]
    fn empty_query_or_tools_returns_empty() {
        let mut index = RelatedToolIndex::new();
        let prefs = Prefs::default();
        assert!(index
            .related(&[], &prefs, "hello", 4, RELATED_MIN_SCORE)
            .is_empty());
        let tools = vec![tool("a", "A", "desc", &[("run", "跑", "跑")])];
        assert!(index
            .related(&tools, &prefs, "  ", 4, RELATED_MIN_SCORE)
            .is_empty());
    }

    #[test]
    fn metadata_change_rebuilds() {
        let mut index = RelatedToolIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let t1 = vec![tool("a", "Alpha", "one", &[("run", "运行", "跑")])];
        index.ensure_with_provider(&t1, &provider, "lexical");
        let fp1 = index.fingerprint.clone();
        let t2 = vec![tool("a", "Alpha", "two", &[("run", "运行", "跑")])];
        index.ensure_with_provider(&t2, &provider, "lexical");
        assert_ne!(fp1, index.fingerprint);
    }
}
