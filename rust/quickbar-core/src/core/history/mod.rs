//! Local semantic / keyword search over recent action audit history.

mod index;

pub use index::HistoryIndex;

use serde::Serialize;

pub const HISTORY_MAX_ROWS: usize = 400;
pub const HISTORY_TOP_K: usize = 12;
pub const HISTORY_MIN_SCORE: f64 = 0.24;
pub const HISTORY_QUERY_TTL_SECS: u64 = 45;

#[derive(Debug, Clone, Default)]
pub struct HistorySearchQuery {
    pub query: String,
    pub limit: usize,
    pub since_ts: Option<u64>,
    pub until_ts: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryHit {
    pub tool_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    pub action_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub source: String,
    pub outcome: String,
    pub ok: bool,
    pub ts_start: u64,
    pub ts_end: u64,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub score: f64,
    /// exact | keyword | semantic | recent
    pub match_kind: String,
    pub occurrences: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySearchResult {
    pub items: Vec<HistoryHit>,
    /// ollama | lexical | none
    pub provider: String,
    pub degraded: bool,
    pub total_indexed: usize,
}
