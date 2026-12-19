//! Local preferences: pinned order + usage events for self-organizing sort.
//!
//! File: `<data_dir>/preferences.json` (see [`crate::core::paths::resolve_data_dir`]).
//! Override data dir with `QUICKBAR_DATA`.
//!
//! ## Usage score (unpinned tools)
//! Each recorded click adds `0.5.powf(age_hours / HALF_LIFE_HOURS)` with
//! `HALF_LIFE_HOURS = 72`. Older clicks decay; recent ones dominate.
//! Events older than 90 days are dropped on save (cap 5000 retained).
//!
//! ## Sort order
//! 1. Pinned tools in stored order (manual up/down).
//! 2. Unpinned by usage score (desc).
//! 3. Tie-break among similar scores: **stopped/unknown** (status-probed)
//!    before **running**, then tools without status — so a stopped Splash
//!    surfaces as a reminder when scores are close; within the same status
//!    band, higher score still wins. Final tie-break: tool id.

use crate::core::paths::{prefs_path, resolve_data_dir};
use crate::core::registry::Tool;
use crate::core::status::{StatusKind, ToolRuntimeStatus};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const PREFS_VERSION: u32 = 1;
const HALF_LIFE_HOURS: f64 = 72.0;
const MAX_EVENTS: usize = 5000;
const MAX_AGE_SECS: u64 = 90 * 24 * 3600;
/// Status tie-break only applies when scores differ by less than this.
const SCORE_EPS: f64 = 0.05;

static IO_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Prefs {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Pinned tool ids, front-to-back display order.
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default)]
    pub usage: Vec<UsageEvent>,
    /// Override Splash `models_root` (empty / missing → fall through to env/YAML).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub splash_models_root: Option<String>,
    /// Override Splash `draft_root` (empty / missing → fall through to env/YAML).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub splash_draft_root: Option<String>,
    /// Global hotkey accelerator (e.g. `CommandOrControl+Shift+Space`). Empty = disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_shortcut: Option<String>,
    /// Tool ids whose dangerous script permissions were acknowledged (first-run confirm).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acked_dangerous: Vec<String>,
    /// Install wizard finished or skipped (`true` suppresses auto-open).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wizard_completed: Option<bool>,
    /// Appearance: `follow_system` (default) / `light` / `dark`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemePreference>,
    /// Creator (AI tool maker) global hotkey. Empty = disabled. Missing → default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_shortcut: Option<String>,
    /// Spotlight AI suggestions: `off` (default) | `on` (follow `default_llm_model`) |
    /// optional advanced `pi:<provider>/<model>`. Legacy `splash` / `splash:<model>`
    /// are migrated on load/save (see [`migrate_ai_model_prefs`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_suggestions: Option<String>,
    /// Default agent model for chat / AI draft / automation / suggestions / creator
    /// when unset on the item. Preferred storage: `pi:<provider>/<model>`
    /// (e.g. `pi:bailian/qwen3.8-max`, `pi:splash/local/qwen4-35b-a3b`).
    /// Legacy `local/…` / `ollama/…` labels are still read and mapped via Pi when listed.
    /// Empty / missing → auto (first discovered available agent model).
    /// `local/default` is treated as an alias for auto (never sent as a request id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_llm_model: Option<String>,
    /// Default agent provider id (`pi`). Missing → `pi`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_agent: Option<String>,
    /// Global default reasoning effort (`default` / `low` / `medium` / `high` / …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    /// Whether the Pi agent provider is enabled (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_pi_enabled: Option<bool>,
    /// Per-module AgentProvider+model overrides (`follow` / missing → global default).
    /// Values: `follow` | `pi` | `pi:<provider>/<model>` | legacy labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_suggest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_chat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_automation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_creator: Option<String>,
    /// Per-module reasoning effort (`default` / `off` / `low` / `medium` / `high` …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_suggest_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_chat_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_automation_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_creator_effort: Option<String>,
    /// Nested agents config (global default / modules / providers). Synced with flat
    /// fields above via [`crate::core::agent::migrate_agents_prefs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<crate::core::agent::AgentsConfig>,
    /// Nested engines config (Splash / Ollama / …). Synced with flat `splash_*`
    /// via [`crate::core::engine::migrate_engines_prefs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines: Option<crate::core::engine::EnginesConfig>,
    /// Local semantic rerank before LLM (default true when missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_rerank: Option<bool>,
    /// Optional Ollama embedding model name (empty / missing → auto or lexical fallback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    /// Ollama `/api/embed` keep_alive (e.g. `30m`). Missing → default 30m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_keep_alive: Option<String>,
    /// Spotlight surface opacity percent (55–100). Missing → [`DEFAULT_SPOTLIGHT_OPACITY`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spotlight_opacity: Option<u8>,
    /// Global AI agent permission default: `ask` | `auto` | `full-access` | `own` (default ask).
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "agentPermissionDefault")]
    pub agent_permission_default: Option<String>,
    /// Per-provider permission overrides (providerId → ask|auto|full-access|own).
    /// Synced with [`crate::core::agent::ProviderConfig::permissions`].
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "agentPermissionOverrides"
    )]
    pub agent_permission_overrides: Option<std::collections::BTreeMap<String, String>>,
    /// Retry a transient automation failure once (default true when missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_retry_enabled: Option<bool>,
    /// Hard cap for one automation run in seconds (default 600, clamped 30–3600).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_timeout_secs: Option<u64>,
}

/// Missing / unset → retry transient automation failures once.
pub fn automation_retry_enabled(prefs: &Prefs) -> bool {
    prefs.automation_retry_enabled.unwrap_or(true)
}

pub const DEFAULT_AUTOMATION_TIMEOUT_SECS: u64 = 600;
pub const MIN_AUTOMATION_TIMEOUT_SECS: u64 = 30;
pub const MAX_AUTOMATION_TIMEOUT_SECS: u64 = 3600;

/// Clamp a raw timeout into the allowed 30–3600 second window.
pub fn clamp_automation_timeout_secs(raw: u64) -> u64 {
    raw.clamp(MIN_AUTOMATION_TIMEOUT_SECS, MAX_AUTOMATION_TIMEOUT_SECS)
}

/// Resolved hard timeout for one automation run.
pub fn automation_timeout_secs(prefs: &Prefs) -> u64 {
    clamp_automation_timeout_secs(
        prefs
            .automation_timeout_secs
            .unwrap_or(DEFAULT_AUTOMATION_TIMEOUT_SECS),
    )
}

/// Default Spotlight fill opacity (near-opaque, slight translucency).
pub const DEFAULT_SPOTLIGHT_OPACITY: u8 = 93;
pub const MIN_SPOTLIGHT_OPACITY: u8 = 55;
pub const MAX_SPOTLIGHT_OPACITY: u8 = 100;

/// Clamp and resolve Spotlight opacity percent (legacy / missing → default 93).
pub fn resolved_spotlight_opacity(prefs: &Prefs) -> u8 {
    clamp_spotlight_opacity(prefs.spotlight_opacity.unwrap_or(DEFAULT_SPOTLIGHT_OPACITY))
}

pub fn clamp_spotlight_opacity(raw: u8) -> u8 {
    raw.clamp(MIN_SPOTLIGHT_OPACITY, MAX_SPOTLIGHT_OPACITY)
}

pub const DEFAULT_GLOBAL_SHORTCUT: &str = "CommandOrControl+Shift+Space";
pub const DEFAULT_CREATOR_SHORTCUT: &str = "CommandOrControl+Shift+K";

/// User-facing theme preference (persisted in preferences.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    FollowSystem,
    Light,
    Dark,
}

impl ThemePreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FollowSystem => "follow_system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "follow_system" | "follow" | "system" | "auto" => Some(Self::FollowSystem),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Resolve stored theme (missing → follow system).
pub fn resolved_theme_preference(prefs: &Prefs) -> ThemePreference {
    prefs.theme.unwrap_or(ThemePreference::FollowSystem)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeStatus {
    pub preference: ThemePreference,
    /// Same as preference string for CLI / older clients.
    pub preference_id: String,
}

/// Resolve the accelerator that should be registered.
/// - missing / unset → default
/// - empty string → disabled (`None`)
/// - any other value → custom accelerator
pub fn resolved_global_shortcut(prefs: &Prefs) -> Option<String> {
    match prefs.global_shortcut.as_deref() {
        None => Some(DEFAULT_GLOBAL_SHORTCUT.to_string()),
        Some(s) if s.trim().is_empty() => None,
        Some(s) => Some(s.trim().to_string()),
    }
}

/// Creator window hotkey: missing → default; empty → disabled.
pub fn resolved_creator_shortcut(prefs: &Prefs) -> Option<String> {
    match prefs.creator_shortcut.as_deref() {
        None => Some(DEFAULT_CREATOR_SHORTCUT.to_string()),
        Some(s) if s.trim().is_empty() => None,
        Some(s) => Some(s.trim().to_string()),
    }
}

fn default_version() -> u32 {
    PREFS_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageEvent {
    /// Unix seconds.
    pub ts: u64,
    pub tool: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolScore {
    pub tool_id: String,
    pub pinned: bool,
    pub pin_index: Option<usize>,
    pub score: f64,
    pub events: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum PrefsError {
    #[error("{0}")]
    Message(String),
}

impl Prefs {
    pub fn load() -> Self {
        let _guard = IO_LOCK.lock();
        load_unlocked()
    }

    pub fn save(&self) -> Result<(), PrefsError> {
        let _guard = IO_LOCK.lock();
        save_unlocked(self)
    }

    pub fn data_dir() -> PathBuf {
        resolve_data_dir()
    }

    pub fn theme_status(&self) -> ThemeStatus {
        let preference = resolved_theme_preference(self);
        ThemeStatus {
            preference,
            preference_id: preference.as_str().to_string(),
        }
    }

    pub fn spotlight_opacity_percent(&self) -> u8 {
        resolved_spotlight_opacity(self)
    }

    pub fn path() -> PathBuf {
        prefs_path()
    }

    pub fn pin(&mut self, tool_id: &str) -> bool {
        if self.pinned.iter().any(|id| id == tool_id) {
            return false;
        }
        self.pinned.push(tool_id.to_string());
        true
    }

    pub fn unpin(&mut self, tool_id: &str) -> bool {
        let before = self.pinned.len();
        self.pinned.retain(|id| id != tool_id);
        self.pinned.len() != before
    }

    /// Move a pinned tool up (`-1`) or down (`+1`) in the pinned list.
    pub fn move_pin(&mut self, tool_id: &str, delta: i32) -> Result<(), PrefsError> {
        let Some(idx) = self.pinned.iter().position(|id| id == tool_id) else {
            return Err(PrefsError::Message(format!(
                "tool `{tool_id}` is not pinned"
            )));
        };
        let target = idx as i32 + delta;
        if target < 0 || target as usize >= self.pinned.len() {
            return Ok(()); // already at edge
        }
        self.pinned.swap(idx, target as usize);
        Ok(())
    }

    pub fn record(&mut self, tool_id: &str, action_id: &str) {
        let ts = now_secs();
        self.usage.push(UsageEvent {
            ts,
            tool: tool_id.to_string(),
            action: action_id.to_string(),
        });
        self.trim_usage();
    }

    pub fn clear_usage(&mut self) {
        self.usage.clear();
    }

    pub fn has_acked_dangerous(&self, tool_id: &str) -> bool {
        self.acked_dangerous.iter().any(|id| id == tool_id)
    }

    pub fn ack_dangerous(&mut self, tool_id: &str) -> bool {
        if self.has_acked_dangerous(tool_id) {
            return false;
        }
        self.acked_dangerous.push(tool_id.to_string());
        true
    }

    pub fn trim_usage(&mut self) {
        let cutoff = now_secs().saturating_sub(MAX_AGE_SECS);
        self.usage.retain(|e| e.ts >= cutoff);
        if self.usage.len() > MAX_EVENTS {
            let skip = self.usage.len() - MAX_EVENTS;
            self.usage.drain(0..skip);
        }
    }

    pub fn score_for(&self, tool_id: &str) -> f64 {
        let now = now_secs();
        self.usage
            .iter()
            .filter(|e| e.tool == tool_id)
            .map(|e| {
                let age_h = now.saturating_sub(e.ts) as f64 / 3600.0;
                0.5_f64.powf(age_h / HALF_LIFE_HOURS)
            })
            .sum()
    }

    pub fn event_count(&self, tool_id: &str) -> usize {
        self.usage.iter().filter(|e| e.tool == tool_id).count()
    }

    pub fn is_pinned(&self, tool_id: &str) -> bool {
        self.pinned.iter().any(|id| id == tool_id)
    }

    pub fn pin_index(&self, tool_id: &str) -> Option<usize> {
        self.pinned.iter().position(|id| id == tool_id)
    }

    pub fn scores_summary(&self, tool_ids: &[String]) -> Vec<ToolScore> {
        let mut out: Vec<ToolScore> = tool_ids
            .iter()
            .map(|id| ToolScore {
                tool_id: id.clone(),
                pinned: self.is_pinned(id),
                pin_index: self.pin_index(id),
                score: self.score_for(id),
                events: self.event_count(id),
            })
            .collect();
        out.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| match (a.pin_index, b.pin_index) {
                    (Some(i), Some(j)) => i.cmp(&j),
                    _ => b
                        .score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.tool_id.cmp(&b.tool_id)),
                })
        });
        out
    }
}

/// Idempotent migration: unify legacy `ai_suggestions` model picks into the single
/// `default_llm_model` + on/off suggestions toggle.
///
/// - `off` → unchanged
/// - `splash` / `local` / `on` → `on` (follow default)
/// - `splash:<model>` → `on`, and if `default_llm_model` empty/placeholder set it to `<model>`
/// - `pi:…` → kept as advanced optional override (not a second Settings picker)
/// - `local/default` in `default_llm_model` → cleared (alias for auto)
///
/// Returns `true` when any field changed.
pub fn migrate_ai_model_prefs(prefs: &mut Prefs) -> bool {
    let mut changed = false;

    if let Some(raw) = prefs.default_llm_model.as_deref() {
        let t = raw.trim();
        if t.is_empty() || crate::core::intent::is_placeholder_model(t) {
            prefs.default_llm_model = None;
            changed = true;
        }
        // Legacy `local/…` / `ollama/…` values are kept as-is for compatibility;
        // runtime resolve maps them onto `pi:…` when listed. Rewrites happen on
        // explicit set_default_llm_model via normalize_storage_label.
    }

    let Some(raw) = prefs.ai_suggestions.clone() else {
        return changed;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        prefs.ai_suggestions = None;
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "off" || lower == "none" || lower == "disabled" {
        if prefs.ai_suggestions.as_deref() != Some("off") {
            prefs.ai_suggestions = Some("off".into());
            changed = true;
        }
        return changed;
    }
    if lower.starts_with("pi:") {
        // Advanced override — keep verbatim (normalized via SuggestionTarget when set).
        let normalized = crate::core::suggest::SuggestionTarget::parse(trimmed).as_storage_str();
        if prefs.ai_suggestions.as_deref() != Some(normalized.as_str()) {
            prefs.ai_suggestions = Some(normalized);
            changed = true;
        }
        return changed;
    }
    // Local Splash / on / splash:<model> → enable + optionally seed default_llm_model.
    if let Some(rest) = lower.strip_prefix("splash:") {
        let model = trimmed[trimmed.len() - rest.len()..].trim();
        if !model.is_empty() && !crate::core::intent::is_placeholder_model(model) {
            let need_default = prefs
                .default_llm_model
                .as_deref()
                .map(|s| s.trim().is_empty() || crate::core::intent::is_placeholder_model(s))
                .unwrap_or(true);
            if need_default {
                prefs.default_llm_model = Some(model.to_string());
                changed = true;
            }
        }
    }
    if prefs.ai_suggestions.as_deref() != Some("on") {
        prefs.ai_suggestions = Some("on".into());
        changed = true;
    }
    changed
}

fn load_unlocked() -> Prefs {
    let path = prefs_path();
    match fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<Prefs>(&raw) {
            Ok(mut prefs) => {
                prefs.version = PREFS_VERSION;
                prefs.trim_usage();
                // Drop pin entries that look empty.
                prefs.pinned.retain(|id| !id.trim().is_empty());
                let mut migrated = migrate_ai_model_prefs(&mut prefs);
                migrated |= crate::core::agent::migrate_agents_prefs(&mut prefs);
                migrated |= crate::core::engine::migrate_engines_prefs(&mut prefs);
                migrated |= crate::core::agent::migrate_permission_prefs(&mut prefs);
                if migrated {
                    // Persist migration idempotently so next load is a no-op.
                    if let Err(e) = save_unlocked(&prefs) {
                        eprintln!("quickbar: failed to persist prefs migration: {e}");
                    }
                }
                prefs
            }
            Err(e) => {
                eprintln!(
                    "quickbar: preferences corrupt ({}), using defaults: {}",
                    path.display(),
                    e
                );
                Prefs {
                    version: PREFS_VERSION,
                    ..Default::default()
                }
            }
        },
        Err(_) => Prefs {
            version: PREFS_VERSION,
            ..Default::default()
        },
    }
}

fn save_unlocked(prefs: &Prefs) -> Result<(), PrefsError> {
    let mut normalized = prefs.clone();
    let _ = migrate_ai_model_prefs(&mut normalized);
    let _ = crate::core::agent::migrate_agents_prefs(&mut normalized);
    let _ = crate::core::engine::migrate_engines_prefs(&mut normalized);
    let _ = crate::core::agent::migrate_permission_prefs(&mut normalized);
    let dir = resolve_data_dir();
    fs::create_dir_all(&dir).map_err(|e| {
        PrefsError::Message(format!("create data dir {}: {e}", dir.display()))
    })?;
    let path = prefs_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&normalized)
        .map_err(|e| PrefsError::Message(format!("serialize prefs: {e}")))?;
    {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| PrefsError::Message(format!("write {}: {e}", tmp.display())))?;
        f.write_all(json.as_bytes())
            .map_err(|e| PrefsError::Message(format!("write {}: {e}", tmp.display())))?;
        f.write_all(b"\n")
            .map_err(|e| PrefsError::Message(format!("write {}: {e}", tmp.display())))?;
    }
    fs::rename(&tmp, &path)
        .map_err(|e| PrefsError::Message(format!("rename prefs: {e}")))?;
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Status attention rank for tie-break (higher = earlier in list).
/// Stopped/unknown status-probed tools remind the user; running next; no-status last.
fn status_attention(status: &ToolRuntimeStatus, has_status_spec: bool) -> u8 {
    if !has_status_spec && matches!(status.kind, StatusKind::Unknown) {
        return 0;
    }
    match status.kind {
        StatusKind::Stopped => 3,
        StatusKind::Unknown => 2,
        StatusKind::Running => 1,
    }
}

/// Sort tools in place: pinned order, then usage + status tie-break.
pub fn sort_tools(tools: &mut [Tool], prefs: &Prefs, statuses: &[ToolRuntimeStatus]) {
    let status_map: std::collections::HashMap<&str, &ToolRuntimeStatus> = statuses
        .iter()
        .map(|s| (s.tool_id.as_str(), s))
        .collect();

    tools.sort_by(|a, b| {
        let a_pin = prefs.pin_index(&a.id);
        let b_pin = prefs.pin_index(&b.id);
        match (a_pin, b_pin) {
            (Some(i), Some(j)) => i.cmp(&j),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => {
                let sa = prefs.score_for(&a.id);
                let sb = prefs.score_for(&b.id);
                let score_ord = sb
                    .partial_cmp(&sa)
                    .unwrap_or(std::cmp::Ordering::Equal);
                if score_ord != std::cmp::Ordering::Equal && (sa - sb).abs() >= SCORE_EPS {
                    return score_ord;
                }
                // Close scores: status attention, then score, then id.
                let sta = status_map.get(a.id.as_str());
                let stb = status_map.get(b.id.as_str());
                let has_a = crate::core::plugin::tool_has_live_status(a);
                let has_b = crate::core::plugin::tool_has_live_status(b);
                let att_a = sta.map(|s| status_attention(s, has_a)).unwrap_or(0);
                let att_b = stb.map(|s| status_attention(s, has_b)).unwrap_or(0);
                att_b
                    .cmp(&att_a)
                    .then_with(|| score_ord)
                    .then_with(|| a.id.cmp(&b.id))
            }
        }
    });
}

/// Record usage and persist. Best-effort: logs on failure.
pub fn record_usage(tool_id: &str, action_id: &str) {
    let mut prefs = Prefs::load();
    prefs.record(tool_id, action_id);
    if let Err(e) = prefs.save() {
        eprintln!("quickbar: failed to save usage: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{Tool, ToolType};
    use crate::core::status::{StatusKind, ToolRuntimeStatus};

    #[test]
    fn migrate_ai_suggestions_off_and_on() {
        let mut prefs = Prefs::default();
        prefs.ai_suggestions = Some("off".into());
        assert!(!migrate_ai_model_prefs(&mut prefs));
        assert_eq!(prefs.ai_suggestions.as_deref(), Some("off"));

        prefs.ai_suggestions = Some("splash".into());
        assert!(migrate_ai_model_prefs(&mut prefs));
        assert_eq!(prefs.ai_suggestions.as_deref(), Some("on"));
        assert!(prefs.default_llm_model.is_none());

        // Idempotent.
        assert!(!migrate_ai_model_prefs(&mut prefs));
    }

    #[test]
    fn migrate_splash_model_seeds_default() {
        let mut prefs = Prefs::default();
        prefs.ai_suggestions = Some("splash:local/qwen4-35b-a3b".into());
        assert!(migrate_ai_model_prefs(&mut prefs));
        assert_eq!(prefs.ai_suggestions.as_deref(), Some("on"));
        assert_eq!(
            prefs.default_llm_model.as_deref(),
            Some("local/qwen4-35b-a3b")
        );
        // Existing default wins.
        prefs.ai_suggestions = Some("splash:local/other".into());
        assert!(migrate_ai_model_prefs(&mut prefs));
        assert_eq!(
            prefs.default_llm_model.as_deref(),
            Some("local/qwen4-35b-a3b")
        );
        assert_eq!(prefs.ai_suggestions.as_deref(), Some("on"));
    }

    #[test]
    fn migrate_keeps_pi_override_and_clears_placeholder_default() {
        let mut prefs = Prefs::default();
        prefs.ai_suggestions = Some("pi:deepseek/deepseek-flash".into());
        prefs.default_llm_model = Some("local/default".into());
        assert!(migrate_ai_model_prefs(&mut prefs));
        assert_eq!(
            prefs.ai_suggestions.as_deref(),
            Some("pi:deepseek/deepseek-flash")
        );
        assert!(prefs.default_llm_model.is_none());
    }

    #[test]
    fn theme_preference_parse_and_default() {
        assert_eq!(
            ThemePreference::parse("follow"),
            Some(ThemePreference::FollowSystem)
        );
        assert_eq!(ThemePreference::parse("light"), Some(ThemePreference::Light));
        assert_eq!(ThemePreference::parse("DARK"), Some(ThemePreference::Dark));
        assert_eq!(ThemePreference::parse("nope"), None);
        let prefs = Prefs::default();
        assert_eq!(
            resolved_theme_preference(&prefs),
            ThemePreference::FollowSystem
        );
        let mut prefs = Prefs::default();
        prefs.theme = Some(ThemePreference::Light);
        assert_eq!(prefs.theme_status().preference_id, "light");
    }

    #[test]
    fn automation_retry_defaults_on() {
        let prefs = Prefs::default();
        assert!(automation_retry_enabled(&prefs));
        let mut prefs = Prefs::default();
        prefs.automation_retry_enabled = Some(false);
        assert!(!automation_retry_enabled(&prefs));
    }

    #[test]
    fn automation_timeout_defaults_and_clamps() {
        let prefs = Prefs::default();
        assert_eq!(automation_timeout_secs(&prefs), DEFAULT_AUTOMATION_TIMEOUT_SECS);
        let mut prefs = Prefs::default();
        prefs.automation_timeout_secs = Some(10);
        assert_eq!(automation_timeout_secs(&prefs), MIN_AUTOMATION_TIMEOUT_SECS);
        prefs.automation_timeout_secs = Some(9999);
        assert_eq!(automation_timeout_secs(&prefs), MAX_AUTOMATION_TIMEOUT_SECS);
        prefs.automation_timeout_secs = Some(120);
        assert_eq!(automation_timeout_secs(&prefs), 120);
    }

    #[test]
    fn spotlight_opacity_default_and_clamp() {
        let prefs = Prefs::default();
        assert_eq!(resolved_spotlight_opacity(&prefs), DEFAULT_SPOTLIGHT_OPACITY);
        assert_eq!(clamp_spotlight_opacity(10), MIN_SPOTLIGHT_OPACITY);
        assert_eq!(clamp_spotlight_opacity(200), MAX_SPOTLIGHT_OPACITY);
        assert_eq!(clamp_spotlight_opacity(80), 80);
        let mut prefs = Prefs::default();
        prefs.spotlight_opacity = Some(40);
        assert_eq!(resolved_spotlight_opacity(&prefs), MIN_SPOTLIGHT_OPACITY);
        prefs.spotlight_opacity = Some(94);
        assert_eq!(resolved_spotlight_opacity(&prefs), 94);
    }

    fn tool(id: &str) -> Tool {
        Tool {
            id: id.into(),
            name: id.into(),
            group: None,
            icon: None,
            tool_type: ToolType::Command,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![],
            status: None,
            runtime: None,
            entry: None,
            permissions: None,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: None,
            source: Default::default(),
        }
    }

    fn st(id: &str, kind: StatusKind) -> ToolRuntimeStatus {
        ToolRuntimeStatus {
            tool_id: id.into(),
            kind,
            label: "x".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        }
    }

    #[test]
    fn pinned_before_unpinned_and_order() {
        let mut prefs = Prefs::default();
        prefs.pinned = vec!["b".into(), "a".into()];
        let mut tools = vec![tool("c"), tool("a"), tool("b")];
        let statuses = vec![st("a", StatusKind::Unknown), st("b", StatusKind::Unknown), st("c", StatusKind::Unknown)];
        sort_tools(&mut tools, &prefs, &statuses);
        assert_eq!(
            tools.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
    }

    #[test]
    fn usage_score_orders_unpinned() {
        let mut prefs = Prefs::default();
        let now = now_secs();
        prefs.usage = vec![
            UsageEvent {
                ts: now,
                tool: "hot".into(),
                action: "x".into(),
            },
            UsageEvent {
                ts: now,
                tool: "hot".into(),
                action: "x".into(),
            },
            UsageEvent {
                ts: now - 3600,
                tool: "cold".into(),
                action: "x".into(),
            },
        ];
        let mut tools = vec![tool("cold"), tool("hot")];
        let statuses = vec![st("cold", StatusKind::Unknown), st("hot", StatusKind::Unknown)];
        sort_tools(&mut tools, &prefs, &statuses);
        assert_eq!(tools[0].id, "hot");
    }
}
