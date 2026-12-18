//! Nested `engines` prefs + migration from flat splash_* / embedding fields.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::core::prefs::Prefs;

use super::descriptor::EngineCatalog;

/// Per-engine runtime configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_start: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_root: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_model: Option<String>,
}

impl EngineConfig {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    pub fn auto_start(&self) -> bool {
        self.auto_start.unwrap_or(false)
    }

    pub fn command_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    }

    pub fn port_or(&self, fallback: u16) -> u16 {
        self.port.unwrap_or(fallback)
    }

    pub fn parse_env_lines(raw: &str) -> Result<BTreeMap<String, String>, String> {
        // Reuse agent env parsing rules (reject inline secrets).
        crate::core::agent::ProviderConfig::parse_env_lines(raw)
    }

    pub fn env_as_lines(&self) -> String {
        self.env
            .iter()
            .map(|(k, v)| {
                if v == &format!("${k}") || v.starts_with('$') {
                    if v.starts_with('$') {
                        v.clone()
                    } else {
                        format!("${k}")
                    }
                } else {
                    format!("{k}={v}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Nested engines block persisted under prefs `engines`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EnginesConfig {
    #[serde(default)]
    pub providers: BTreeMap<String, EngineConfig>,
}

impl EnginesConfig {
    pub fn provider(&self, id: &str) -> EngineConfig {
        self.providers.get(id).cloned().unwrap_or_default()
    }
}

/// Sync nested `engines` ↔ flat splash_* fields. Idempotent; returns true if changed.
pub fn migrate_engines_prefs(prefs: &mut Prefs) -> bool {
    let mut changed = false;
    let mut engines = prefs.engines.clone().unwrap_or_default();

    // Ensure splash / ollama entries exist for wired engines.
    for id in ["splash", "ollama"] {
        engines.providers.entry(id.into()).or_default();
    }

    // Flat splash paths → nested splash config (flat authoritative when set).
    {
        let splash = engines.providers.entry("splash".into()).or_default();
        if let Some(root) = prefs.splash_models_root.clone() {
            if splash.models_root.as_deref() != Some(root.as_str()) {
                splash.models_root = Some(root);
                changed = true;
            }
        } else if let Some(nested) = splash.models_root.clone() {
            // Nested → flat when flat empty.
            prefs.splash_models_root = Some(nested);
            changed = true;
        }
        if let Some(root) = prefs.splash_draft_root.clone() {
            if splash.draft_root.as_deref() != Some(root.as_str()) {
                splash.draft_root = Some(root);
                changed = true;
            }
        } else if let Some(nested) = splash.draft_root.clone() {
            prefs.splash_draft_root = Some(nested);
            changed = true;
        }
        // Keep flat mirrored from nested after UI writes to nested (flat authoritative
        // when both set — re-sync from flat above already handled). When flat is set,
        // nested already matched; when only nested, flat was filled.
        if splash.models_root != prefs.splash_models_root {
            splash.models_root = prefs.splash_models_root.clone();
            changed = true;
        }
        if splash.draft_root != prefs.splash_draft_root {
            splash.draft_root = prefs.splash_draft_root.clone();
            changed = true;
        }
        if splash.port.is_none() {
            if let Some(d) = EngineCatalog::get("splash") {
                splash.port = Some(d.default_port);
                changed = true;
            }
        }
    }

    {
        let ollama = engines.providers.entry("ollama".into()).or_default();
        if ollama.port.is_none() {
            if let Some(d) = EngineCatalog::get("ollama") {
                ollama.port = Some(d.default_port);
                changed = true;
            }
        }
        // Prefer embedding_model as ollama preferred when unset.
        if ollama.preferred_model.is_none() {
            if let Some(m) = prefs
                .embedding_model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                ollama.preferred_model = Some(m.to_string());
                changed = true;
            }
        }
    }

    if prefs.engines.as_ref() != Some(&engines) {
        prefs.engines = Some(engines);
        changed = true;
    }

    changed
}

/// Read engine config with flat splash_* fallback.
pub fn engine_config_from_prefs(prefs: &Prefs, engine_id: &str) -> EngineConfig {
    let mut cfg = prefs
        .engines
        .as_ref()
        .map(|e| e.provider(engine_id))
        .unwrap_or_default();
    if engine_id == "splash" {
        if cfg.models_root.is_none() {
            cfg.models_root = prefs.splash_models_root.clone();
        }
        if cfg.draft_root.is_none() {
            cfg.draft_root = prefs.splash_draft_root.clone();
        }
        if cfg.port.is_none() {
            cfg.port = EngineCatalog::get("splash").map(|d| d.default_port);
        }
    }
    if engine_id == "ollama" {
        if cfg.port.is_none() {
            cfg.port = EngineCatalog::get("ollama").map(|d| d.default_port);
        }
        if cfg.base_url.is_none() {
            // Fall through to runtime env / default in OllamaEngine.
        }
    }
    cfg
}

/// Partial update payload from IPC / Settings.
#[derive(Debug, Clone, Default)]
pub struct EngineConfigPatch {
    pub enabled: Option<bool>,
    pub auto_start: Option<bool>,
    pub command: Option<String>,
    pub port: Option<u16>,
    pub base_url: Option<String>,
    pub models_root: Option<Option<String>>,
    pub draft_root: Option<Option<String>>,
    pub extra_args: Option<Vec<String>>,
    pub env: Option<BTreeMap<String, String>>,
    pub env_text: Option<String>,
    pub preferred_model: Option<String>,
}

/// Apply a partial engine config update and sync flat splash_* fields.
pub fn apply_engine_config(
    prefs: &mut Prefs,
    engine_id: &str,
    patch: EngineConfigPatch,
) -> Result<(), String> {
    let mut engines = prefs.engines.clone().unwrap_or_default();
    let entry = engines.providers.entry(engine_id.to_string()).or_default();
    if let Some(en) = patch.enabled {
        entry.enabled = Some(en);
    }
    if let Some(auto) = patch.auto_start {
        entry.auto_start = Some(auto);
    }
    if let Some(cmd) = patch.command {
        let t = cmd.trim().to_string();
        entry.command = if t.is_empty() { None } else { Some(t) };
    }
    if let Some(port) = patch.port {
        entry.port = Some(port);
    }
    if let Some(url) = patch.base_url {
        let t = url.trim().trim_end_matches('/').to_string();
        entry.base_url = if t.is_empty() { None } else { Some(t) };
    }
    if let Some(models) = patch.models_root {
        entry.models_root = models;
        if engine_id == "splash" {
            prefs.splash_models_root = entry.models_root.clone();
        }
    }
    if let Some(draft) = patch.draft_root {
        entry.draft_root = draft;
        if engine_id == "splash" {
            prefs.splash_draft_root = entry.draft_root.clone();
        }
    }
    if let Some(args) = patch.extra_args {
        entry.extra_args = args;
    }
    if let Some(env) = patch.env {
        entry.env = env;
    }
    if let Some(env_text) = patch.env_text {
        entry.env = EngineConfig::parse_env_lines(&env_text)?;
    }
    if let Some(m) = patch.preferred_model {
        let t = m.trim().to_string();
        entry.preferred_model = if t.is_empty() { None } else { Some(t) };
    }
    prefs.engines = Some(engines);
    let _ = migrate_engines_prefs(prefs);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_copies_flat_splash_paths() {
        let mut prefs = Prefs {
            splash_models_root: Some("/tmp/models".into()),
            splash_draft_root: Some("/tmp/draft".into()),
            ..Default::default()
        };
        assert!(migrate_engines_prefs(&mut prefs));
        let splash = engine_config_from_prefs(&prefs, "splash");
        assert_eq!(splash.models_root.as_deref(), Some("/tmp/models"));
        assert_eq!(splash.draft_root.as_deref(), Some("/tmp/draft"));
        // Idempotent
        assert!(!migrate_engines_prefs(&mut prefs));
    }

    #[test]
    fn apply_patch_syncs_flat_splash() {
        let mut prefs = Prefs::default();
        apply_engine_config(
            &mut prefs,
            "splash",
            EngineConfigPatch {
                models_root: Some(Some("/Volumes/x/splash".into())),
                enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            prefs.splash_models_root.as_deref(),
            Some("/Volumes/x/splash")
        );
        apply_engine_config(
            &mut prefs,
            "splash",
            EngineConfigPatch {
                models_root: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(prefs.splash_models_root.is_none());
    }

    #[test]
    fn env_parse_rejects_secrets() {
        let err = EngineConfig::parse_env_lines("KEY=sk-abcdefghijklmnopqrst").unwrap_err();
        assert!(err.contains("密钥") || err.contains("$"));
    }
}
