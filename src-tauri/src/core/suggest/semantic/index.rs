//! Cached action-level semantic candidates.

use super::embed::{
    cosine, select_provider_with_keep_alive, EmbeddingProvider, LexicalEmbeddingProvider,
    OllamaEmbeddingProvider,
};
use super::{MIN_CONFIDENCE, TOP_K};
use crate::core::prefs::Prefs;
use crate::core::registry::Tool;
use crate::core::suggest::SuggestionCandidate;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Candidate {
    tool_id: String,
    action_id: String,
    model_id: Option<String>,
    label: String,
    text: String,
    vector: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct SemanticHit {
    pub tool_id: String,
    pub action_id: String,
    pub model_id: Option<String>,
    pub label: String,
    pub score: f64,
}

impl SemanticHit {
    pub fn into_candidate(self) -> SuggestionCandidate {
        SuggestionCandidate {
            kind: "run_action".into(),
            tool_id: Some(self.tool_id),
            action_id: Some(self.action_id),
            model_id: self.model_id,
            args: None,
            label: self.label,
            reason: Some("本地语义".into()),
            confidence: Some(self.score),
            source: Some("semantic".into()),
        }
    }
}

#[derive(Default)]
pub struct SemanticIndex {
    fingerprint: String,
    provider_id: String,
    /// Model name when provider is Ollama; empty for lexical.
    ollama_model: String,
    candidates: Vec<Candidate>,
    /// query → (expires, hits)
    query_cache: HashMap<String, (Instant, Vec<SemanticHit>)>,
}

impl SemanticIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn ensure(&mut self, tools: &[Tool], prefs: &Prefs) {
        let fp = tools_fingerprint(tools, prefs.embedding_model.as_deref());
        if fp == self.fingerprint && !self.candidates.is_empty() {
            return;
        }
        self.rebuild(tools, prefs);
    }

    pub fn rebuild(&mut self, tools: &[Tool], prefs: &Prefs) {
        let provider = select_provider_with_keep_alive(
            prefs.embedding_model.as_deref(),
            prefs.embedding_keep_alive.as_deref(),
        );
        self.provider_id = provider.id().to_string();
        self.ollama_model = if self.provider_id == "ollama" {
            prefs
                .embedding_model
                .clone()
                .or_else(|| OllamaEmbeddingProvider::auto_model(None))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let mut rows: Vec<(String, String, Option<String>, String, String)> = Vec::new();
        for tool in tools {
            for action in &tool.actions {
                if action.id == "start" {
                    continue;
                }
                let text = candidate_text(tool, Some(action), None);
                let label = format!("{}/{}", tool.name, action.label);
                rows.push((
                    tool.id.clone(),
                    action.id.clone(),
                    None,
                    label,
                    text,
                ));
            }
            for m in &tool.models {
                let text = candidate_text(tool, None, Some((&m.id, &m.label)));
                let label = format!("{}/{}", tool.name, m.label);
                rows.push((
                    tool.id.clone(),
                    "start".into(),
                    Some(m.id.clone()),
                    label,
                    text,
                ));
            }
        }
        let texts: Vec<String> = rows.iter().map(|r| r.4.clone()).collect();
        let vectors = provider
            .embed(&texts)
            .unwrap_or_else(|_| {
                // Absolute last resort if selected provider fails mid-rebuild.
                texts
                    .iter()
                    .map(|t| LexicalEmbeddingProvider::embed_one(t))
                    .collect()
            });
        self.candidates = rows
            .into_iter()
            .zip(vectors)
            .map(|((tool_id, action_id, model_id, label, text), vector)| Candidate {
                tool_id,
                action_id,
                model_id,
                label,
                text,
                vector,
            })
            .collect();
        self.fingerprint = tools_fingerprint(tools, prefs.embedding_model.as_deref());
        self.query_cache.clear();
    }

    pub fn search(&mut self, query: &str, top_k: usize, min_score: f64) -> Vec<SemanticHit> {
        let q = query.trim();
        if q.is_empty() || self.candidates.is_empty() {
            return vec![];
        }
        let cache_key = format!("{}|{}", self.provider_id, q.to_lowercase());
        if let Some((exp, hits)) = self.query_cache.get(&cache_key) {
            if *exp > Instant::now() {
                return hits.clone();
            }
        }
        let qv = self.embed_query(q);
        let q_lower = q.to_lowercase();
        let mut scored: Vec<SemanticHit> = Vec::new();
        for c in &self.candidates {
            let mut score = if c.vector.len() == qv.len() {
                cosine(&qv, &c.vector) as f64
            } else {
                let q_lex = LexicalEmbeddingProvider::embed_one(q);
                let cv = LexicalEmbeddingProvider::embed_one(&c.text);
                cosine(&q_lex, &cv) as f64
            };
            // Label-only cosine + substring / token overlap (lexical dims dilute long docs).
            let label_v = LexicalEmbeddingProvider::embed_one(&c.label);
            let q_lex = LexicalEmbeddingProvider::embed_one(q);
            if label_v.len() == q_lex.len() {
                score = score.max(cosine(&q_lex, &label_v) as f64);
            }
            score = score.max(overlap_boost(q, &q_lower, &c.label, &c.text));
            if score < min_score {
                continue;
            }
            scored.push(SemanticHit {
                tool_id: c.tool_id.clone(),
                action_id: c.action_id.clone(),
                model_id: c.model_id.clone(),
                label: c.label.clone(),
                score,
            });
        }
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(top_k.max(1).min(TOP_K.max(top_k)));
        self.query_cache.insert(
            cache_key,
            (Instant::now() + Duration::from_secs(45), scored.clone()),
        );
        if self.query_cache.len() > 64 {
            self.query_cache
                .retain(|_, (exp, _)| *exp > Instant::now());
        }
        let _ = MIN_CONFIDENCE;
        scored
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

    pub fn invalidate(&mut self) {
        self.fingerprint.clear();
        self.candidates.clear();
        self.query_cache.clear();
        self.provider_id.clear();
        self.ollama_model.clear();
    }
}

/// Boost when the query (or its CJK/ASCII core) appears in label/text.
fn overlap_boost(q: &str, q_lower: &str, label: &str, text: &str) -> f64 {
    let label_l = label.to_lowercase();
    let text_l = text.to_lowercase();
    if label_l == q_lower || label_l.ends_with(&format!("/{q_lower}")) {
        return 0.92;
    }
    if label_l.contains(q_lower) {
        return 0.78;
    }
    if text_l.contains(q_lower) {
        return 0.62;
    }
    // Token / CJK-window overlap (NL queries like「静音一下」share「静音」).
    let mut best: f64 = 0.0;
    let chars: Vec<char> = q.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if ('\u{4e00}'..='\u{9fff}').contains(&chars[i]) || chars[i].is_ascii_alphanumeric() {
            let start = i;
            while i < chars.len()
                && (('\u{4e00}'..='\u{9fff}').contains(&chars[i]) || chars[i].is_ascii_alphanumeric())
            {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            let tchars: Vec<char> = token.chars().collect();
            // Prefer longer windows first (full token, then 2..len slices).
            for len in (2..=tchars.len()).rev() {
                for off in 0..=(tchars.len() - len) {
                    let piece: String = tchars[off..off + len].iter().collect::<String>().to_lowercase();
                    if label_l.contains(&piece) {
                        let boost = if len >= 2 { 0.72 } else { 0.5 };
                        best = best.max(boost);
                    } else if text_l.contains(&piece) {
                        best = best.max(0.55);
                    }
                }
                if best >= 0.72 {
                    break;
                }
            }
        } else {
            i += 1;
        }
    }
    // Prefer shorter / more exact labels when both share the same token.
    if best >= 0.55 {
        let label_core = label_l.rsplit('/').next().unwrap_or(label_l.as_str());
        if label_core == q_lower {
            best = best.max(0.92);
        } else if q_lower.contains(label_core) || label_core.contains(q_lower) {
            best = best.max(0.82);
        } else if label_core.len() <= q_lower.len() + 2 {
            // Slight preference for concise action labels (静音 over 取消静音).
            best = best.max(0.74);
        }
    }
    best
}

fn tools_fingerprint(tools: &[Tool], model: Option<&str>) -> String {
    let mut parts: Vec<String> = tools
        .iter()
        .map(|t| {
            format!(
                "{}:{}:{}:{}",
                t.id,
                t.name,
                t.actions
                    .iter()
                    .map(|a| a.id.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
                t.models
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect();
    parts.sort();
    format!("{}|{}", model.unwrap_or(""), parts.join(";"))
}

fn candidate_text(
    tool: &Tool,
    action: Option<&crate::core::registry::ToolAction>,
    model: Option<(&str, &str)>,
) -> String {
    let mut bits: Vec<&str> = vec![tool.name.as_str(), tool.id.as_str()];
    if let Some(d) = tool.description.as_deref() {
        bits.push(d);
    }
    for k in &tool.keywords {
        bits.push(k);
    }
    for a in &tool.aliases {
        bits.push(a);
    }
    if let Some(action) = action {
        bits.push(action.label.as_str());
        bits.push(action.id.as_str());
        if let Some(d) = action.description.as_deref() {
            bits.push(d);
        }
        for k in &action.keywords {
            bits.push(k);
        }
        for a in &action.aliases {
            bits.push(a);
        }
    }
    if let Some((id, label)) = model {
        bits.push("start");
        bits.push(id);
        bits.push(label);
    }
    bits.join(" ")
}
