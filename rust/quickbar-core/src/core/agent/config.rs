//! Nested `agents` prefs: global default, module overrides, per-provider config.
//!
//! Flat PR #8 fields (`default_agent`, `default_llm_model`, `agent_pi_enabled`,
//! `agent_*`) remain the runtime source of truth and are kept in sync with the
//! nested `agents` object for forward-compatible JSON.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::core::prefs::Prefs;

/// Global default agent + model + effort.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentsDefault {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// Module override: inherit global, or pick provider+model+effort.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModuleAgentOverride {
    /// `inherit` / `follow` → use global. Absent mode with providerId → override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl ModuleAgentOverride {
    pub fn inherit() -> Self {
        Self {
            mode: Some("inherit".into()),
            provider_id: None,
            model: None,
            effort: None,
        }
    }

    pub fn is_inherit(&self) -> bool {
        match self.mode.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => self.provider_id.is_none() && self.model.is_none(),
            Some(m) => {
                let l = m.to_ascii_lowercase();
                l == "inherit" || l == "follow" || l == "default" || l == "auto" || l == "global"
            }
        }
    }

    /// Flat prefs string (`follow` | `pi` | `pi:…`).
    pub fn to_flat(&self) -> Option<String> {
        if self.is_inherit() {
            return None;
        }
        if let Some(model) = self.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return Some(model.to_string());
        }
        self.provider_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
    }

    pub fn from_flat(raw: Option<&str>) -> Self {
        let Some(t) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::inherit();
        };
        let lower = t.to_ascii_lowercase();
        if lower == "follow"
            || lower == "inherit"
            || lower == "default"
            || lower == "auto"
            || lower == "global"
        {
            return Self::inherit();
        }
        if lower == "pi" || lower == "claude" || lower == "codex" || lower == "gemini" || lower == "gpt"
        {
            return Self {
                mode: Some("override".into()),
                provider_id: Some(lower),
                model: None,
                effort: None,
            };
        }
        // Full model label — extract provider prefix when `pi:…`.
        let provider_id = if let Some((p, _)) = t.split_once(':') {
            Some(p.to_ascii_lowercase())
        } else {
            None
        };
        Self {
            mode: Some("override".into()),
            provider_id,
            model: Some(t.to_string()),
            effort: None,
        }
    }
}

/// Per-provider runtime configuration (command, env refs, defaults).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    /// KEY → VALUE or `$ENV_REF` (never store secrets inline).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
}

impl ProviderConfig {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    pub fn timeout_or_default(&self) -> u64 {
        self.timeout_secs.unwrap_or(120)
    }

    pub fn command_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    }

    /// Parse env lines (`KEY=VALUE` / `$ENV_REF`) into a map. Rejects bare secrets heuristics.
    pub fn parse_env_lines(raw: &str) -> Result<BTreeMap<String, String>, String> {
        let mut out = BTreeMap::new();
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some(rest) = t.strip_prefix('$') {
                let key = rest.trim();
                if key.is_empty() || key.contains('=') {
                    return Err(format!("无效环境引用: {t}"));
                }
                out.insert(key.to_string(), format!("${key}"));
                continue;
            }
            let Some((k, v)) = t.split_once('=') else {
                return Err(format!("环境变量需为 KEY=VALUE 或 $ENV_REF: {t}"));
            };
            let k = k.trim();
            let v = v.trim();
            if k.is_empty() {
                return Err("环境变量 KEY 不能为空".into());
            }
            // Soft guard: refuse obvious API keys written inline.
            let vl = v.to_ascii_lowercase();
            if (vl.starts_with("sk-") || vl.starts_with("sk_")) && v.len() > 12 {
                return Err(format!(
                    "请勿将密钥写入配置；请使用 ${k} 引用环境变量"
                ));
            }
            out.insert(k.to_string(), v.to_string());
        }
        Ok(out)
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

/// Nested agents block persisted under prefs `agents`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentsConfig {
    #[serde(default)]
    pub default: AgentsDefault,
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleAgentOverride>,
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderConfig>,
}

impl AgentsConfig {
    pub fn provider(&self, id: &str) -> ProviderConfig {
        self.providers.get(id).cloned().unwrap_or_default()
    }

    pub fn module(&self, id: &str) -> ModuleAgentOverride {
        self.modules
            .get(id)
            .cloned()
            .unwrap_or_else(ModuleAgentOverride::inherit)
    }
}

/// Sync nested `agents` ↔ flat PR #8 fields. Idempotent; returns true if changed.
pub fn migrate_agents_prefs(prefs: &mut Prefs) -> bool {
    let mut changed = false;
    let mut agents = prefs.agents.clone().unwrap_or_default();

    // Flat → nested: default provider / model / effort.
    if agents.default.provider_id.is_none() {
        if let Some(a) = prefs.default_agent.clone() {
            agents.default.provider_id = Some(a);
            changed = true;
        }
    }
    if agents.default.model.is_none() {
        if let Some(m) = prefs.default_llm_model.clone() {
            agents.default.model = Some(m);
            changed = true;
        }
    }
    if agents.default.effort.is_none() {
        if let Some(e) = prefs.default_effort.clone() {
            agents.default.effort = Some(e);
            changed = true;
        }
    }

    // Nested → flat when flat empty.
    if prefs.default_agent.is_none() {
        if let Some(p) = agents.default.provider_id.clone() {
            prefs.default_agent = Some(p);
            changed = true;
        }
    }
    if prefs.default_llm_model.is_none() {
        if let Some(m) = agents.default.model.clone() {
            prefs.default_llm_model = Some(m);
            changed = true;
        }
    }
    if prefs.default_effort.is_none() {
        if let Some(e) = agents.default.effort.clone() {
            prefs.default_effort = Some(e);
            changed = true;
        }
    }

    // Keep nested default mirrored from flat (flat is authoritative after UI writes).
    let flat_provider = prefs
        .default_agent
        .clone()
        .unwrap_or_else(|| "pi".into());
    if agents.default.provider_id.as_deref() != Some(flat_provider.as_str()) {
        agents.default.provider_id = Some(flat_provider);
        changed = true;
    }
    if agents.default.model != prefs.default_llm_model {
        agents.default.model = prefs.default_llm_model.clone();
        changed = true;
    }
    if agents.default.effort != prefs.default_effort {
        agents.default.effort = prefs.default_effort.clone();
        changed = true;
    }

    // Modules: flat is authoritative; keep nested aligned.
    for (key, flat) in [
        ("suggestions", &prefs.agent_suggest),
        ("chat", &prefs.agent_chat),
        ("automation", &prefs.agent_automation),
        ("creator", &prefs.agent_creator),
    ] {
        let ov = ModuleAgentOverride::from_flat(flat.as_deref());
        if agents.modules.get(key) != Some(&ov) {
            agents.modules.insert(key.to_string(), ov);
            changed = true;
        }
    }

    // Provider pi.enabled ↔ agent_pi_enabled (flat authoritative when set).
    {
        let pi_cfg = agents.providers.entry("pi".into()).or_default();
        if let Some(en) = prefs.agent_pi_enabled {
            if pi_cfg.enabled != Some(en) {
                pi_cfg.enabled = Some(en);
                changed = true;
            }
        } else if let Some(en) = pi_cfg.enabled {
            prefs.agent_pi_enabled = Some(en);
            changed = true;
        }
    }

    if prefs.agents.as_ref() != Some(&agents) {
        prefs.agents = Some(agents);
        changed = true;
    }

    changed
}

/// Read provider config with flat-field fallback for Pi enabled.
pub fn provider_config_from_prefs(prefs: &Prefs, provider_id: &str) -> ProviderConfig {
    let mut cfg = prefs
        .agents
        .as_ref()
        .map(|a| a.provider(provider_id))
        .unwrap_or_default();
    if provider_id == "pi" && cfg.enabled.is_none() {
        cfg.enabled = prefs.agent_pi_enabled;
    }
    cfg
}

/// Apply a partial provider config update and sync flat Pi enabled flag.
pub fn apply_provider_config(
    prefs: &mut Prefs,
    provider_id: &str,
    patch: ProviderConfigPatch,
) -> Result<(), String> {
    let mut agents = prefs.agents.clone().unwrap_or_default();
    let entry = agents.providers.entry(provider_id.to_string()).or_default();
    if let Some(en) = patch.enabled {
        entry.enabled = Some(en);
        if provider_id == "pi" {
            prefs.agent_pi_enabled = Some(en);
        }
    }
    if let Some(cmd) = patch.command {
        let t = cmd.trim().to_string();
        entry.command = if t.is_empty() { None } else { Some(t) };
    }
    if let Some(args) = patch.extra_args {
        entry.extra_args = args;
    }
    if let Some(env) = patch.env {
        entry.env = env;
    }
    if let Some(env_text) = patch.env_text {
        entry.env = ProviderConfig::parse_env_lines(&env_text)?;
    }
    if let Some(m) = patch.default_model {
        let t = m.trim().to_string();
        entry.default_model = if t.is_empty() { None } else { Some(t) };
    }
    if let Some(e) = patch.default_effort {
        let t = e.trim().to_string();
        entry.default_effort = if t.is_empty() || t.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(t)
        };
    }
    if let Some(t) = patch.timeout_secs {
        entry.timeout_secs = Some(t);
    }
    if let Some(p) = patch.permissions {
        let t = p.trim().to_string();
        if t.is_empty() {
            entry.permissions = None;
            if let Some(map) = prefs.agent_permission_overrides.as_mut() {
                map.remove(provider_id);
            }
        } else {
            let mode = crate::core::agent::AgentPermissionMode::parse(&t)?;
            entry.permissions = Some(mode.as_str().into());
            let mut map = prefs
                .agent_permission_overrides
                .clone()
                .unwrap_or_default();
            map.insert(provider_id.to_string(), mode.as_str().to_string());
            prefs.agent_permission_overrides = Some(map);
        }
    }
    prefs.agents = Some(agents);
    let _ = migrate_agents_prefs(prefs);
    let _ = crate::core::agent::migrate_permission_prefs(prefs);
    Ok(())
}

/// Partial update payload from IPC / Settings.
#[derive(Debug, Clone, Default)]
pub struct ProviderConfigPatch {
    pub enabled: Option<bool>,
    pub command: Option<String>,
    pub extra_args: Option<Vec<String>>,
    pub env: Option<BTreeMap<String, String>>,
    pub env_text: Option<String>,
    pub default_model: Option<String>,
    pub default_effort: Option<String>,
    pub timeout_secs: Option<u64>,
    pub permissions: Option<String>,
}

/// Common effort ladders (providers may subset).
pub fn default_effort_options() -> Vec<&'static str> {
    vec!["default", "low", "medium", "high", "xhigh"]
}

pub fn effort_options_for_model(_provider_id: &str, _model: &str) -> Vec<String> {
    default_effort_options()
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_flat_to_nested_idempotent() {
        let mut prefs = Prefs::default();
        prefs.default_agent = Some("pi".into());
        prefs.default_llm_model = Some("pi:bailian/qwen3.8-max".into());
        prefs.agent_pi_enabled = Some(true);
        prefs.agent_chat = Some("pi:deepseek/deepseek-flash".into());
        assert!(migrate_agents_prefs(&mut prefs));
        let agents = prefs.agents.as_ref().unwrap();
        assert_eq!(agents.default.provider_id.as_deref(), Some("pi"));
        assert_eq!(
            agents.default.model.as_deref(),
            Some("pi:bailian/qwen3.8-max")
        );
        assert!(!agents.module("chat").is_inherit());
        assert!(agents.module("suggestions").is_inherit());
        assert_eq!(agents.provider("pi").enabled, Some(true));
        // Idempotent.
        assert!(!migrate_agents_prefs(&mut prefs));
    }

    #[test]
    fn env_parse_rejects_inline_secrets() {
        let err = ProviderConfig::parse_env_lines("API_KEY=sk-abcdefghijklmnopqrst").unwrap_err();
        assert!(err.contains("密钥") || err.contains("$"));
        let ok = ProviderConfig::parse_env_lines("API_KEY=$DASHSCOPE_API_KEY\nFOO=bar\n").unwrap();
        assert_eq!(ok.get("API_KEY").map(String::as_str), Some("$DASHSCOPE_API_KEY"));
        assert_eq!(ok.get("FOO").map(String::as_str), Some("bar"));
    }

    #[test]
    fn module_override_roundtrip() {
        let ov = ModuleAgentOverride::from_flat(Some("pi:bailian/qwen"));
        assert!(!ov.is_inherit());
        assert_eq!(ov.to_flat().as_deref(), Some("pi:bailian/qwen"));
        assert!(ModuleAgentOverride::from_flat(Some("follow")).is_inherit());
        assert!(ModuleAgentOverride::from_flat(None).to_flat().is_none());
    }

    #[test]
    fn apply_provider_patch_syncs_pi_enabled() {
        let mut prefs = Prefs::default();
        apply_provider_config(
            &mut prefs,
            "pi",
            ProviderConfigPatch {
                enabled: Some(false),
                command: Some("/usr/local/bin/pi".into()),
                timeout_secs: Some(60),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(prefs.agent_pi_enabled, Some(false));
        let cfg = provider_config_from_prefs(&prefs, "pi");
        assert!(!cfg.is_enabled());
        assert_eq!(cfg.command.as_deref(), Some("/usr/local/bin/pi"));
        assert_eq!(cfg.timeout_or_default(), 60);
    }
}
