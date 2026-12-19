//! In-memory embedding index over audit history rows.

use super::{
    HistoryHit, HistorySearchQuery, HistorySearchResult, HISTORY_MAX_ROWS, HISTORY_MIN_SCORE,
    HISTORY_QUERY_TTL_SECS, HISTORY_TOP_K,
};
use crate::core::audit::AuditRecord;
use crate::core::prefs::Prefs;
use crate::core::registry::Tool;
use crate::core::embed::{
    cosine, overlap_boost, select_provider_with_keep_alive, EmbeddingProvider,
    LexicalEmbeddingProvider, OllamaEmbeddingProvider,
};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct HistoryDoc {
    key: String,
    text: String,
    tool_id: String,
    tool_name: Option<String>,
    action_id: String,
    action_label: Option<String>,
    model: Option<String>,
    source: String,
    outcome: String,
    ts_start: u64,
    ts_end: u64,
    duration_ms: u64,
    error: Option<String>,
    message: Option<String>,
    vector: Vec<f32>,
}

pub struct HistoryIndex {
    provider_id: String,
    ollama_model: String,
    docs: Vec<HistoryDoc>,
    /// record_key + text_hash → vector
    vector_cache: HashMap<String, Vec<f32>>,
    data_sig: String,
    /// cache_key → (expires, [(doc_key, score, match_kind)])
    query_cache: HashMap<String, (Instant, Vec<(String, f64, String)>)>,
    #[cfg(test)]
    pub embedding_calls: usize,
}

impl Default for HistoryIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryIndex {
    pub fn new() -> Self {
        Self {
            provider_id: String::new(),
            ollama_model: String::new(),
            docs: Vec::new(),
            vector_cache: HashMap::new(),
            data_sig: String::new(),
            query_cache: HashMap::new(),
            #[cfg(test)]
            embedding_calls: 0,
        }
    }

    pub fn invalidate(&mut self) {
        self.provider_id.clear();
        self.ollama_model.clear();
        self.docs.clear();
        self.vector_cache.clear();
        self.data_sig.clear();
        self.query_cache.clear();
        #[cfg(test)]
        {
            self.embedding_calls = 0;
        }
    }

    pub fn ensure(&mut self, records: &[AuditRecord], tools: &[Tool], prefs: &Prefs) {
        if !prefs.semantic_rerank.unwrap_or(true) {
            // Keyword-only path still needs docs for text matching, but no Ollama.
            let lex = LexicalEmbeddingProvider::new();
            self.ensure_with_provider(records, tools, &lex, "lexical");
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
        self.ensure_with_provider(records, tools, provider.as_ref(), &model_key);
    }

    pub fn ensure_with_provider(
        &mut self,
        records: &[AuditRecord],
        tools: &[Tool],
        provider: &dyn EmbeddingProvider,
        model_key: &str,
    ) {
        let provider_id = provider.id().to_string();
        if self.provider_id != provider_id || self.ollama_model != model_key {
            self.vector_cache.clear();
            self.query_cache.clear();
            self.provider_id = provider_id;
            self.ollama_model = model_key.to_string();
        }

        let tool_map = tool_lookup(tools);
        let mut pending: Vec<(usize, String, String)> = Vec::new(); // (doc_idx, cache_key, text)
        let mut docs: Vec<HistoryDoc> = Vec::with_capacity(records.len().min(HISTORY_MAX_ROWS));

        let window: Vec<&AuditRecord> = if records.len() > HISTORY_MAX_ROWS {
            records[records.len() - HISTORY_MAX_ROWS..].iter().collect()
        } else {
            records.iter().collect()
        };
        for rec in window {
            let (tool_name, action_label) = resolve_names(&tool_map, &rec.tool_id, &rec.action_id);
            let text = build_history_text(rec, tool_name.as_deref(), action_label.as_deref());
            let key = record_key(rec);
            let cache_key = format!("{}|{}", key, text_hash(&text));
            let vector = if let Some(v) = self.vector_cache.get(&cache_key) {
                v.clone()
            } else {
                pending.push((docs.len(), cache_key.clone(), text.clone()));
                Vec::new()
            };
            docs.push(HistoryDoc {
                key,
                text,
                tool_id: rec.tool_id.clone(),
                tool_name,
                action_id: rec.action_id.clone(),
                action_label,
                model: rec.model.clone(),
                source: rec.source.as_str().to_string(),
                outcome: rec.outcome.clone(),
                ts_start: rec.ts_start,
                ts_end: rec.ts_end,
                duration_ms: rec.duration_ms,
                error: rec.error.clone(),
                message: rec.message.clone(),
                vector,
            });
        }

        if !pending.is_empty() {
            const BATCH: usize = 32;
            for chunk in pending.chunks(BATCH) {
                let texts: Vec<String> = chunk.iter().map(|c| c.2.clone()).collect();
                #[cfg(test)]
                {
                    self.embedding_calls += 1;
                }
                let vectors = provider.embed(&texts).unwrap_or_else(|_| {
                    texts
                        .iter()
                        .map(|t| LexicalEmbeddingProvider::embed_one(t))
                        .collect()
                });
                for ((doc_idx, cache_key, _), vec) in chunk.iter().zip(vectors) {
                    self.vector_cache.insert(cache_key.clone(), vec.clone());
                    if let Some(doc) = docs.get_mut(*doc_idx) {
                        doc.vector = vec;
                    }
                }
            }
        }

        // Fill any still-empty vectors with lexical (should be rare).
        for doc in &mut docs {
            if doc.vector.is_empty() {
                doc.vector = LexicalEmbeddingProvider::embed_one(&doc.text);
            }
        }

        let new_sig = data_signature(&docs, &self.provider_id, &self.ollama_model);
        if new_sig != self.data_sig {
            self.query_cache.clear();
            self.data_sig = new_sig;
        }
        self.docs = docs;
    }

    pub fn search(
        &mut self,
        records: &[AuditRecord],
        tools: &[Tool],
        prefs: &Prefs,
        query: &HistorySearchQuery,
    ) -> HistorySearchResult {
        let q = query.query.trim();
        let limit = query.limit.clamp(1, 100);
        let filtered: Vec<AuditRecord> = records
            .iter()
            .filter(|r| {
                if let Some(since) = query.since_ts {
                    if r.ts_end < since {
                        return false;
                    }
                }
                if let Some(until) = query.until_ts {
                    if r.ts_end > until {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        if q.is_empty() {
            return recent_hits(&filtered, tools, limit);
        }

        let semantic_on = prefs.semantic_rerank.unwrap_or(true);
        if !semantic_on {
            return keyword_only_search(&filtered, tools, q, limit, query);
        }

        self.ensure(&filtered, tools, prefs);
        self.search_indexed(q, limit, query)
    }

    /// Deterministic search path used by tests (explicit provider already ensured).
    pub fn search_with_provider(
        &mut self,
        records: &[AuditRecord],
        tools: &[Tool],
        provider: &dyn EmbeddingProvider,
        model_key: &str,
        query: &HistorySearchQuery,
    ) -> HistorySearchResult {
        let q = query.query.trim();
        let limit = query.limit.clamp(1, 100);
        let filtered: Vec<AuditRecord> = records
            .iter()
            .filter(|r| {
                if let Some(since) = query.since_ts {
                    if r.ts_end < since {
                        return false;
                    }
                }
                if let Some(until) = query.until_ts {
                    if r.ts_end > until {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        if q.is_empty() {
            return recent_hits(&filtered, tools, limit);
        }
        self.ensure_with_provider(&filtered, tools, provider, model_key);
        self.search_indexed(q, limit, query)
    }

    fn search_indexed(
        &mut self,
        q: &str,
        limit: usize,
        query: &HistorySearchQuery,
    ) -> HistorySearchResult {
        let cache_key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.provider_id,
            self.ollama_model,
            q.to_lowercase(),
            limit,
            query.since_ts.unwrap_or(0),
            query.until_ts.unwrap_or(0),
            self.data_sig
        );
        if let Some((exp, cached)) = self.query_cache.get(&cache_key) {
            if *exp > Instant::now() {
                return self.hits_from_cache(cached, limit);
            }
        }

        let mut degraded = false;
        let (qv, query_provider) = self.embed_query(q, &mut degraded);
        let q_lower = q.to_lowercase();
        let pre_limit = (limit * 2).max(24).max(HISTORY_TOP_K);

        let mut scored: Vec<(usize, f64, String)> = Vec::new();
        for (i, doc) in self.docs.iter().enumerate() {
            let label = format!(
                "{}/{} {}/{}",
                doc.tool_name.as_deref().unwrap_or(""),
                doc.tool_id,
                doc.action_label.as_deref().unwrap_or(""),
                doc.action_id
            );
            let mut score = if doc.vector.len() == qv.len() && !qv.is_empty() {
                cosine(&qv, &doc.vector) as f64
            } else {
                degraded = true;
                let q_lex = LexicalEmbeddingProvider::embed_one(q);
                let d_lex = LexicalEmbeddingProvider::embed_one(&doc.text);
                cosine(&q_lex, &d_lex) as f64
            };
            score = score.max(overlap_boost(q, &q_lower, &label, &doc.text));

            let keyword_hit = doc.text.to_lowercase().contains(&q_lower)
                || label.to_lowercase().contains(&q_lower)
                || doc.tool_id.to_lowercase().contains(&q_lower)
                || doc.action_id.to_lowercase().contains(&q_lower);

            let mut match_kind = if score >= 0.9 {
                "exact"
            } else if keyword_hit {
                "keyword"
            } else {
                "semantic"
            }
            .to_string();

            if keyword_hit {
                score = score.max(0.62);
            }

            if !keyword_hit && score < HISTORY_MIN_SCORE {
                continue;
            }
            if keyword_hit && match_kind == "semantic" {
                match_kind = "keyword".into();
            }

            scored.push((i, score, match_kind));
        }

        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    self.docs[b.0]
                        .ts_end
                        .cmp(&self.docs[a.0].ts_end)
                })
        });
        scored.truncate(pre_limit);

        let aggregated = aggregate_hits(&self.docs, &scored);
        let cache_rows: Vec<(String, f64, String)> = aggregated
            .iter()
            .map(|(idx, score, kind, _occ)| {
                (
                    self.docs[*idx].key.clone(),
                    *score,
                    kind.clone(),
                )
            })
            .collect();
        self.query_cache.insert(
            cache_key,
            (
                Instant::now() + Duration::from_secs(HISTORY_QUERY_TTL_SECS),
                cache_rows,
            ),
        );
        if self.query_cache.len() > 64 {
            self.query_cache
                .retain(|_, (exp, _)| *exp > Instant::now());
        }

        let items: Vec<HistoryHit> = aggregated
            .into_iter()
            .take(limit)
            .map(|(idx, score, kind, occ)| doc_to_hit(&self.docs[idx], score, &kind, occ))
            .collect();

        let provider = if degraded && query_provider == "ollama" {
            "lexical"
        } else {
            query_provider
        };

        HistorySearchResult {
            items,
            provider: provider.into(),
            degraded,
            total_indexed: self.docs.len(),
        }
    }

    fn embed_query(&self, q: &str, degraded: &mut bool) -> (Vec<f32>, &'static str) {
        if self.provider_id == "ollama" && !self.ollama_model.is_empty() {
            let p = OllamaEmbeddingProvider::new(self.ollama_model.clone());
            if let Ok(mut rows) = p.embed(&[q.to_string()]) {
                if let Some(v) = rows.pop() {
                    return (v, "ollama");
                }
            }
            *degraded = true;
        }
        (LexicalEmbeddingProvider::embed_one(q), "lexical")
    }

    fn hits_from_cache(
        &self,
        cached: &[(String, f64, String)],
        limit: usize,
    ) -> HistorySearchResult {
        let by_key: HashMap<&str, &HistoryDoc> =
            self.docs.iter().map(|d| (d.key.as_str(), d)).collect();
        let mut items = Vec::new();
        // Re-aggregate occurrences from current docs for groups in cache.
        let mut group_counts: HashMap<String, usize> = HashMap::new();
        for doc in &self.docs {
            *group_counts
                .entry(group_key(doc))
                .or_default() += 1;
        }
        for (key, score, kind) in cached.iter().take(limit) {
            if let Some(doc) = by_key.get(key.as_str()) {
                let occ = group_counts.get(&group_key(doc)).copied().unwrap_or(1);
                items.push(doc_to_hit(doc, *score, kind, occ));
            }
        }
        HistorySearchResult {
            items,
            provider: if self.provider_id.is_empty() {
                "none".into()
            } else {
                self.provider_id.clone()
            },
            degraded: false,
            total_indexed: self.docs.len(),
        }
    }
}

fn recent_hits(records: &[AuditRecord], tools: &[Tool], limit: usize) -> HistorySearchResult {
    let tool_map = tool_lookup(tools);
    let items: Vec<HistoryHit> = records
        .iter()
        .rev()
        .take(limit)
        .map(|rec| {
            let (tool_name, action_label) =
                resolve_names(&tool_map, &rec.tool_id, &rec.action_id);
            HistoryHit {
                tool_id: rec.tool_id.clone(),
                tool_name,
                action_id: rec.action_id.clone(),
                action_label,
                model: rec.model.clone(),
                source: rec.source.as_str().to_string(),
                outcome: rec.outcome.clone(),
                ok: rec.outcome == "ok",
                ts_start: rec.ts_start,
                ts_end: rec.ts_end,
                duration_ms: rec.duration_ms,
                error: rec.error.clone(),
                message: rec.message.clone(),
                score: 0.0,
                match_kind: "recent".into(),
                occurrences: 1,
            }
        })
        .collect();
    HistorySearchResult {
        items,
        provider: "none".into(),
        degraded: false,
        total_indexed: 0,
    }
}

fn keyword_only_search(
    records: &[AuditRecord],
    tools: &[Tool],
    q: &str,
    limit: usize,
    _query: &HistorySearchQuery,
) -> HistorySearchResult {
    let tool_map = tool_lookup(tools);
    let q_lower = q.to_lowercase();
    let mut scored: Vec<(AuditRecord, Option<String>, Option<String>, f64)> = Vec::new();
    for rec in records {
        let (tool_name, action_label) = resolve_names(&tool_map, &rec.tool_id, &rec.action_id);
        let text = build_history_text(rec, tool_name.as_deref(), action_label.as_deref());
        let label = format!(
            "{}/{} {}/{}",
            tool_name.as_deref().unwrap_or(""),
            rec.tool_id,
            action_label.as_deref().unwrap_or(""),
            rec.action_id
        );
        let score = overlap_boost(q, &q_lower, &label, &text);
        let keyword = text.to_lowercase().contains(&q_lower)
            || label.to_lowercase().contains(&q_lower)
            || rec.tool_id.to_lowercase().contains(&q_lower)
            || rec.action_id.to_lowercase().contains(&q_lower);
        if !keyword && score < 0.55 {
            continue;
        }
        let score = if keyword { score.max(0.62) } else { score };
        scored.push((rec.clone(), tool_name, action_label, score));
    }
    scored.sort_by(|a, b| {
        b.3.partial_cmp(&a.3)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.0.ts_end.cmp(&a.0.ts_end))
    });

    // Aggregate by (tool, action, model)
    let mut groups: HashMap<String, (usize, f64, AuditRecord, Option<String>, Option<String>)> =
        HashMap::new();
    for (rec, tool_name, action_label, score) in scored {
        let gk = format!(
            "{}|{}|{}",
            rec.tool_id,
            rec.action_id,
            rec.model.as_deref().unwrap_or("")
        );
        match groups.get_mut(&gk) {
            Some(entry) => {
                entry.0 += 1;
                if score > entry.1
                    || (score == entry.1 && rec.ts_end > entry.2.ts_end)
                {
                    entry.1 = score;
                    entry.2 = rec;
                    entry.3 = tool_name;
                    entry.4 = action_label;
                }
            }
            None => {
                groups.insert(gk, (1, score, rec, tool_name, action_label));
            }
        }
    }
    let mut items: Vec<HistoryHit> = groups
        .into_values()
        .map(|(occ, score, rec, tool_name, action_label)| HistoryHit {
            tool_id: rec.tool_id,
            tool_name,
            action_id: rec.action_id,
            action_label,
            model: rec.model,
            source: rec.source.as_str().to_string(),
            outcome: rec.outcome.clone(),
            ok: rec.outcome == "ok",
            ts_start: rec.ts_start,
            ts_end: rec.ts_end,
            duration_ms: rec.duration_ms,
            error: rec.error,
            message: rec.message,
            score,
            match_kind: "keyword".into(),
            occurrences: occ,
        })
        .collect();
    items.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.ts_end.cmp(&a.ts_end))
    });
    items.truncate(limit);
    HistorySearchResult {
        items,
        provider: "none".into(),
        degraded: false,
        total_indexed: records.len(),
    }
}

fn aggregate_hits(
    docs: &[HistoryDoc],
    scored: &[(usize, f64, String)],
) -> Vec<(usize, f64, String, usize)> {
    let mut group_best: HashMap<String, (usize, f64, String, usize)> = HashMap::new();
    for &(idx, score, ref kind) in scored {
        let gk = group_key(&docs[idx]);
        match group_best.get_mut(&gk) {
            Some(entry) => {
                entry.3 += 1;
                if score > entry.1
                    || (score == entry.1 && docs[idx].ts_end > docs[entry.0].ts_end)
                {
                    entry.0 = idx;
                    entry.1 = score;
                    entry.2 = kind.clone();
                }
            }
            None => {
                group_best.insert(gk, (idx, score, kind.clone(), 1));
            }
        }
    }
    // Also count unscored siblings in the same group from full docs.
    let mut total_in_group: HashMap<String, usize> = HashMap::new();
    for doc in docs {
        *total_in_group.entry(group_key(doc)).or_default() += 1;
    }
    let mut out: Vec<(usize, f64, String, usize)> = group_best
        .into_iter()
        .map(|(gk, (idx, score, kind, _hit_occ))| {
            let occ = total_in_group.get(&gk).copied().unwrap_or(1);
            (idx, score, kind, occ)
        })
        .collect();
    out.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| docs[b.0].ts_end.cmp(&docs[a.0].ts_end))
    });
    out
}

fn group_key(doc: &HistoryDoc) -> String {
    format!(
        "{}|{}|{}",
        doc.tool_id,
        doc.action_id,
        doc.model.as_deref().unwrap_or("")
    )
}

fn doc_to_hit(doc: &HistoryDoc, score: f64, kind: &str, occurrences: usize) -> HistoryHit {
    HistoryHit {
        tool_id: doc.tool_id.clone(),
        tool_name: doc.tool_name.clone(),
        action_id: doc.action_id.clone(),
        action_label: doc.action_label.clone(),
        model: doc.model.clone(),
        source: doc.source.clone(),
        outcome: doc.outcome.clone(),
        ok: doc.outcome == "ok",
        ts_start: doc.ts_start,
        ts_end: doc.ts_end,
        duration_ms: doc.duration_ms,
        error: doc.error.clone(),
        message: doc.message.clone(),
        score,
        match_kind: kind.to_string(),
        occurrences,
    }
}

fn record_key(rec: &AuditRecord) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        rec.ts_start,
        rec.ts_end,
        rec.tool_id,
        rec.action_id,
        rec.model.as_deref().unwrap_or(""),
        rec.outcome
    )
}

fn data_signature(docs: &[HistoryDoc], provider: &str, model: &str) -> String {
    let first = docs.first().map(|d| d.key.as_str()).unwrap_or("");
    let last = docs.last().map(|d| d.key.as_str()).unwrap_or("");
    format!("{}|{}|{}|{}|{}", docs.len(), first, last, provider, model)
}

fn text_hash(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn outcome_label(outcome: &str) -> String {
    match outcome {
        "ok" => "成功".into(),
        "error" => "失败".into(),
        "denied" => "需确认".into(),
        _ => outcome.to_string(),
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i >= max {
            break;
        }
        out.push(c);
    }
    out
}

fn build_history_text(
    rec: &AuditRecord,
    tool_name: Option<&str>,
    action_label: Option<&str>,
) -> String {
    let mut bits: Vec<String> = Vec::new();
    if let Some(n) = tool_name {
        bits.push(n.to_string());
    }
    bits.push(rec.tool_id.clone());
    if let Some(l) = action_label {
        bits.push(l.to_string());
    }
    bits.push(rec.action_id.clone());
    if let Some(m) = &rec.model {
        bits.push(m.clone());
    }
    bits.push(outcome_label(&rec.outcome));
    if let Some(msg) = &rec.message {
        bits.push(truncate_chars(msg, 120));
    }
    if let Some(err) = &rec.error {
        bits.push(truncate_chars(err, 120));
    }
    let joined = bits.join(" ");
    if joined.chars().count() > 240 {
        truncate_chars(&joined, 240)
    } else {
        joined
    }
}

fn tool_lookup(tools: &[Tool]) -> HashMap<String, &Tool> {
    tools.iter().map(|t| (t.id.clone(), t)).collect()
}

fn resolve_names(
    tools: &HashMap<String, &Tool>,
    tool_id: &str,
    action_id: &str,
) -> (Option<String>, Option<String>) {
    let Some(tool) = tools.get(tool_id) else {
        return (None, None);
    };
    let label = tool
        .actions
        .iter()
        .find(|a| a.id == action_id)
        .map(|a| a.label.clone())
        .or_else(|| {
            if action_id == "start" {
                tool.models.first().map(|m| m.label.clone())
            } else {
                None
            }
        });
    (Some(tool.name.clone()), label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::audit::ActionSource;
    use crate::core::registry::{ToolAction, ToolSource, ToolType};
    use std::sync::Mutex;

    fn sample_tool() -> Tool {
        Tool {
            id: "system".into(),
            name: "系统工具".into(),
            group: Some("系统".into()),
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
            description: Some("系统维护".into()),
            keywords: vec!["清理".into(), "缓存".into()],
            aliases: vec![],
            models: vec![],
            actions: vec![
                ToolAction {
                    id: "clean".into(),
                    label: "清理缓存".into(),
                    command: None,
                    path: None,
                    url: None,
                    app: None,
                    model: None,
                    args: vec![],
                    confirm: false,
            readonly: false,
                    timeout: None,
                    description: Some("清理系统缓存".into()),
                    keywords: vec!["清理".into(), "缓存".into()],
                    aliases: vec![],
                },
                ToolAction {
                    id: "mute".into(),
                    label: "静音".into(),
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
                    keywords: vec!["静音".into()],
                    aliases: vec![],
                },
            ],
            source: ToolSource::Home,
            source_path: None,
            permissions: None,
            status: None,
        }
    }

    fn rec(
        tool: &str,
        action: &str,
        ts: u64,
        outcome: &str,
        message: Option<&str>,
    ) -> AuditRecord {
        AuditRecord {
            ts_start: ts,
            ts_end: ts + 1,
            duration_ms: 100,
            source: ActionSource::Panel,
            tool_id: tool.into(),
            action_id: action.into(),
            model: None,
            args_summary: vec![],
            runtime: None,
            declared_permissions: vec![],
            requires_confirm: false,
            confirmed: true,
            outcome: outcome.into(),
            exit_code: None,
            error: None,
            message: message.map(|s| s.into()),
            ..Default::default()
        }
    }

    struct CountingProvider {
        inner: LexicalEmbeddingProvider,
        calls: Mutex<usize>,
    }

    impl CountingProvider {
        fn new() -> Self {
            Self {
                inner: LexicalEmbeddingProvider::new(),
                calls: Mutex::new(0),
            }
        }
    }

    impl EmbeddingProvider for CountingProvider {
        fn id(&self) -> &str {
            "lexical"
        }
        fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
            *self.calls.lock().unwrap() += 1;
            self.inner.embed(texts)
        }
    }

    #[test]
    fn chinese_query_hits_clean_action() {
        let tools = vec![sample_tool()];
        let records = vec![
            rec("system", "mute", 100, "ok", None),
            rec("system", "clean", 200, "ok", Some("已清理")),
            rec("links", "github", 300, "ok", None),
        ];
        let mut index = HistoryIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let result = index.search_with_provider(
            &records,
            &tools,
            &provider,
            "lexical",
            &HistorySearchQuery {
                query: "上次清理缓存".into(),
                limit: 10,
                since_ts: None,
                until_ts: None,
            },
        );
        assert!(
            result.items.iter().any(|h| h.action_id == "clean"),
            "expected clean hit, got {:?}",
            result.items
        );
    }

    #[test]
    fn keyword_hit_survives_threshold() {
        let tools = vec![sample_tool()];
        let records = vec![rec("system", "mute", 100, "ok", None)];
        let mut index = HistoryIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let result = index.search_with_provider(
            &records,
            &tools,
            &provider,
            "lexical",
            &HistorySearchQuery {
                query: "mute".into(),
                limit: 10,
                ..Default::default()
            },
        );
        assert_eq!(result.items.len(), 1);
        assert!(result.items[0].score >= 0.62);
        assert!(matches!(
            result.items[0].match_kind.as_str(),
            "keyword" | "exact"
        ));
    }

    #[test]
    fn time_window_filters() {
        let tools = vec![sample_tool()];
        let records = vec![
            rec("system", "clean", 100, "ok", None),
            rec("system", "mute", 200, "ok", None),
        ];
        let mut index = HistoryIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let result = index.search_with_provider(
            &records,
            &tools,
            &provider,
            "lexical",
            &HistorySearchQuery {
                query: "system".into(),
                limit: 10,
                since_ts: Some(150),
                until_ts: None,
            },
        );
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].action_id, "mute");
    }

    #[test]
    fn aggregates_duplicate_actions() {
        let tools = vec![sample_tool()];
        let records = vec![
            rec("system", "clean", 100, "ok", None),
            rec("system", "clean", 200, "ok", None),
            rec("system", "clean", 300, "ok", None),
        ];
        let mut index = HistoryIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        let result = index.search_with_provider(
            &records,
            &tools,
            &provider,
            "lexical",
            &HistorySearchQuery {
                query: "清理".into(),
                limit: 10,
                ..Default::default()
            },
        );
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].occurrences, 3);
        assert_eq!(result.items[0].ts_end, 301);
    }

    #[test]
    fn incremental_embed_reuses_vectors() {
        let tools = vec![sample_tool()];
        let mut records = vec![rec("system", "clean", 100, "ok", None)];
        let mut index = HistoryIndex::new();
        let provider = CountingProvider::new();
        index.ensure_with_provider(&records, &tools, &provider, "lexical");
        let calls1 = *provider.calls.lock().unwrap();
        assert!(calls1 >= 1);
        records.push(rec("system", "mute", 200, "ok", None));
        index.ensure_with_provider(&records, &tools, &provider, "lexical");
        let calls2 = *provider.calls.lock().unwrap();
        // Second ensure should only embed the new row (one more batch call).
        assert_eq!(calls2, calls1 + 1);
        assert_eq!(index.docs.len(), 2);
    }

    #[test]
    fn invalidate_clears_cache() {
        let tools = vec![sample_tool()];
        let records = vec![rec("system", "clean", 100, "ok", None)];
        let mut index = HistoryIndex::new();
        let provider = LexicalEmbeddingProvider::new();
        index.ensure_with_provider(&records, &tools, &provider, "lexical");
        assert!(!index.docs.is_empty());
        index.invalidate();
        assert!(index.docs.is_empty());
        assert!(index.vector_cache.is_empty());
    }

    #[test]
    fn empty_query_returns_recent() {
        let tools = vec![sample_tool()];
        let records = vec![
            rec("system", "clean", 100, "ok", None),
            rec("system", "mute", 200, "ok", None),
        ];
        let mut index = HistoryIndex::new();
        let prefs = Prefs::default();
        let result = index.search(
            &records,
            &tools,
            &prefs,
            &HistorySearchQuery {
                query: String::new(),
                limit: 10,
                ..Default::default()
            },
        );
        assert_eq!(result.provider, "none");
        assert_eq!(result.items.len(), 2);
        assert_eq!(result.items[0].match_kind, "recent");
        assert_eq!(result.items[0].action_id, "mute");
    }
}
