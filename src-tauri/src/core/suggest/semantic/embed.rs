//! Embedding backends: Ollama (optional) + lexical TF–IDF fallback.

use crate::core::search::pinyin;
use std::collections::HashMap;

pub trait EmbeddingProvider: Send + Sync {
    fn id(&self) -> &str;
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
}

/// Zero-download char-bigram + pinyin-initial bag-of-features (unit L2).
#[derive(Debug, Default, Clone)]
pub struct LexicalEmbeddingProvider;

impl LexicalEmbeddingProvider {
    pub fn new() -> Self {
        Self
    }

    pub fn embed_one(text: &str) -> Vec<f32> {
        let mut counts: HashMap<String, f32> = HashMap::new();
        let norm = text.to_lowercase();
        let chars: Vec<char> = norm.chars().filter(|c| !c.is_whitespace()).collect();
        for w in norm.split(|c: char| !c.is_alphanumeric() && !('\u{4e00}'..='\u{9fff}').contains(&c))
        {
            let w = w.trim();
            if w.is_empty() {
                continue;
            }
            *counts.entry(format!("w:{w}")).or_default() += 1.2;
        }
        for c in &chars {
            if ('\u{4e00}'..='\u{9fff}').contains(c) || c.is_ascii_alphanumeric() {
                *counts.entry(format!("u:{c}")).or_default() += 1.0;
            }
        }
        for win in chars.windows(2) {
            let big = format!("b:{}{}", win[0], win[1]);
            *counts.entry(big).or_default() += 1.4;
        }
        if let Some(init) = pinyin::initials(&norm) {
            *counts.entry(format!("p:{init}")).or_default() += 1.6;
        }
        // Hash-bag into fixed dims for cheap cosine (FNV-ish).
        const DIM: usize = 256;
        let mut v = vec![0f32; DIM];
        for (k, w) in counts {
            let mut h: u64 = 2166136261;
            for b in k.bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(16777619);
            }
            let i = (h as usize) % DIM;
            v[i] += w;
        }
        l2_normalize(&mut v);
        v
    }
}

impl EmbeddingProvider for LexicalEmbeddingProvider {
    fn id(&self) -> &str {
        "lexical"
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        Ok(texts.iter().map(|t| Self::embed_one(t)).collect())
    }
}

/// Ollama `/api/embed` or OpenAI-compatible `/v1/embeddings`. Never downloads models.
#[derive(Debug, Clone)]
pub struct OllamaEmbeddingProvider {
    pub base: String,
    pub model: String,
}

impl OllamaEmbeddingProvider {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            base: std::env::var("OLLAMA_HOST")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".into())
                .trim_end_matches('/')
                .to_string(),
            model: model.into(),
        }
    }

    /// List local tags that look like embedding models (name heuristics only).
    pub fn list_embedding_models() -> Vec<String> {
        let base = std::env::var("OLLAMA_HOST")
            .unwrap_or_else(|_| "http://127.0.0.1:11434".into())
            .trim_end_matches('/')
            .to_string();
        let url = format!("{base}/api/tags");
        let Ok(resp) = ureq::get(&url).set("Accept", "application/json").call() else {
            return vec![];
        };
        let Ok(text) = resp.into_string() else {
            return vec![];
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return vec![];
        };
        let mut out = Vec::new();
        if let Some(arr) = v.get("models").and_then(|m| m.as_array()) {
            for m in arr {
                let name = m
                    .get("name")
                    .or_else(|| m.get("model"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                let l = name.to_ascii_lowercase();
                if l.contains("embed")
                    || l.contains("bge")
                    || l.contains("nomic")
                    || l.contains("e5-")
                    || l.contains("minilm")
                {
                    out.push(name.to_string());
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn auto_model(preferred: Option<&str>) -> Option<String> {
        if let Some(p) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(p.to_string());
        }
        Self::list_embedding_models().into_iter().next()
    }

    fn embed_api_embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let url = format!("{}/api/embed", self.base);
        let body = serde_json::json!({ "model": self.model, "input": texts });
        let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
        let resp = ureq::post(&url)
            .set("Content-Type", "application/json")
            .send_string(&payload)
            .map_err(|e| format!("ollama embed: {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("ollama embed body: {e}"))?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("ollama embed decode: {e}"))?;
        if let Some(arr) = v.get("embeddings").and_then(|e| e.as_array()) {
            return parse_embedding_matrix(arr);
        }
        Err("ollama embed: missing embeddings".into())
    }

    fn embed_v1(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let url = format!("{}/v1/embeddings", self.base);
        let body = serde_json::json!({ "model": self.model, "input": texts });
        let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
        let resp = ureq::post(&url)
            .set("Content-Type", "application/json")
            .send_string(&payload)
            .map_err(|e| format!("ollama v1 embeddings: {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("ollama v1 body: {e}"))?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("ollama v1 decode: {e}"))?;
        let data = v
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| "ollama v1: missing data".to_string())?;
        let mut out = Vec::with_capacity(data.len());
        for row in data {
            let emb = row
                .get("embedding")
                .and_then(|e| e.as_array())
                .ok_or_else(|| "ollama v1: missing embedding".to_string())?;
            out.push(parse_f32_row(emb)?);
        }
        Ok(out)
    }
}

impl EmbeddingProvider for OllamaEmbeddingProvider {
    fn id(&self) -> &str {
        "ollama"
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        match self.embed_api_embed(texts) {
            Ok(v) => Ok(v),
            Err(_) => self.embed_v1(texts),
        }
    }
}

fn parse_embedding_matrix(arr: &[serde_json::Value]) -> Result<Vec<Vec<f32>>, String> {
    let mut out = Vec::with_capacity(arr.len());
    for row in arr {
        let Some(a) = row.as_array() else {
            return Err("ollama embed: row not array".into());
        };
        out.push(parse_f32_row(a)?);
    }
    Ok(out)
}

fn parse_f32_row(arr: &[serde_json::Value]) -> Result<Vec<f32>, String> {
    arr.iter()
        .map(|x| {
            x.as_f64()
                .map(|f| f as f32)
                .ok_or_else(|| "embed dim not number".to_string())
        })
        .collect()
}

pub fn l2_normalize(v: &mut [f32]) {
    let mut s = 0f32;
    for x in v.iter() {
        s += *x * *x;
    }
    let n = s.sqrt();
    if n > 1e-8 {
        for x in v.iter_mut() {
            *x /= n;
        }
    }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut dot = 0f32;
    for i in 0..n {
        dot += a[i] * b[i];
    }
    dot.clamp(-1.0, 1.0)
}

/// Prefer Ollama when a model is available; otherwise lexical.
pub fn select_provider(prefs_model: Option<&str>) -> Box<dyn EmbeddingProvider> {
    if let Some(model) = OllamaEmbeddingProvider::auto_model(prefs_model) {
        // Probe with a tiny embed; on failure fall back.
        let p = OllamaEmbeddingProvider::new(model);
        if p.embed(&[String::from("ping")]).is_ok() {
            return Box::new(p);
        }
    }
    Box::new(LexicalEmbeddingProvider::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_similar_for_related_zh() {
        let a = LexicalEmbeddingProvider::embed_one("系统工具 静音");
        let b = LexicalEmbeddingProvider::embed_one("静音");
        let c = LexicalEmbeddingProvider::embed_one("打开 GitHub");
        assert!(cosine(&a, &b) > cosine(&a, &c));
        assert!(cosine(&a, &b) > 0.2);
    }
}
