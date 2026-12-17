//! Shared local embedding backends (Ollama + lexical) and scoring helpers.
//!
//! Used by suggest semantic rerank, history search, and related-tool RAG.
//! Never downloads models unless the user explicitly pulls.

mod embed;
pub mod ollama;
mod score;

pub use embed::{
    cosine, l2_normalize, select_provider, select_provider_with_keep_alive, EmbeddingProvider,
    LexicalEmbeddingProvider, OllamaEmbeddingProvider,
};
pub use ollama::{
    ensure_running, pull_model, recommended_models, validate_model_name, warmup_embedding,
    OllamaEnsureResult, OllamaPullResult, RecommendedEmbeddingModel, DEFAULT_KEEP_ALIVE,
    RECOMMENDED_BGE, RECOMMENDED_QWEN,
};
pub use score::overlap_boost;
