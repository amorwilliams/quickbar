//! Agent permission modes (ask / auto / full-access / own) and effective resolver.
//!
//! Applied to AI-initiated capability invokes (automation executor / unattended
//! capability_invoke). User-manual tool runs keep existing confirm / acked_dangerous.

use crate::core::capabilities::Capability;
use crate::core::prefs::Prefs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Permission mode for AI-initiated capability calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentPermissionMode {
    Ask,
    Auto,
    #[serde(rename = "full-access")]
    FullAccess,
    Own,
}

impl AgentPermissionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
            Self::FullAccess => "full-access",
            Self::Own => "own",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ask" | "请求批准" => Ok(Self::Ask),
            "auto" | "替我批准" => Ok(Self::Auto),
            "full-access" | "full_access" | "fullaccess" | "完全访问" => Ok(Self::FullAccess),
            "own" | "各智能体自己的设置" | "使用自己的设置" => Ok(Self::Own),
            other => Err(format!(
                "无效权限模式 `{other}`（允许: ask | auto | full-access | own）"
            )),
        }
    }
}

impl Default for AgentPermissionMode {
    fn default() -> Self {
        Self::Ask
    }
}

/// Gate outcome for an AI-initiated capability call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    Allow,
    NeedsConfirmation,
}

impl PermissionDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::NeedsConfirmation => "needs_confirmation",
        }
    }
}

/// Resolve effective mode: global != own → global; global == own → override (own→ask).
pub fn effective_permission_mode(
    global: AgentPermissionMode,
    provider_override: Option<AgentPermissionMode>,
) -> AgentPermissionMode {
    match global {
        AgentPermissionMode::Own => match provider_override.unwrap_or(AgentPermissionMode::Ask) {
            AgentPermissionMode::Own => AgentPermissionMode::Ask,
            other => other,
        },
        other => other,
    }
}

/// Decide whether an AI-initiated call may proceed without user confirmation.
pub fn decide_capability_permission(
    mode: AgentPermissionMode,
    cap: &Capability,
    confirmed: bool,
) -> PermissionDecision {
    if confirmed {
        return PermissionDecision::Allow;
    }
    let mode = match mode {
        AgentPermissionMode::Own => AgentPermissionMode::Ask,
        other => other,
    };
    match mode {
        AgentPermissionMode::Ask => {
            // Readonly and not requiring confirmation → allow; else confirm.
            if cap.readonly && !cap.requires_confirmation {
                PermissionDecision::Allow
            } else {
                PermissionDecision::NeedsConfirmation
            }
        }
        AgentPermissionMode::Auto => {
            // Auto-approve when requires_confirmation=false (readonly or safe write).
            if cap.requires_confirmation {
                PermissionDecision::NeedsConfirmation
            } else {
                PermissionDecision::Allow
            }
        }
        AgentPermissionMode::FullAccess => PermissionDecision::Allow,
        AgentPermissionMode::Own => PermissionDecision::NeedsConfirmation, // unreachable
    }
}

/// Read global default from prefs (default ask).
pub fn global_permission_mode(prefs: &Prefs) -> AgentPermissionMode {
    prefs
        .agent_permission_default
        .as_deref()
        .and_then(|s| AgentPermissionMode::parse(s).ok())
        .unwrap_or(AgentPermissionMode::Ask)
}

/// Read per-provider override from prefs + ProviderConfig.permissions.
pub fn provider_permission_override(
    prefs: &Prefs,
    provider_id: &str,
) -> Option<AgentPermissionMode> {
    if let Some(map) = prefs.agent_permission_overrides.as_ref() {
        if let Some(v) = map.get(provider_id) {
            if let Ok(m) = AgentPermissionMode::parse(v) {
                return Some(m);
            }
        }
    }
    let cfg = crate::core::agent::provider_config_from_prefs(prefs, provider_id);
    cfg.permissions
        .as_deref()
        .and_then(|s| AgentPermissionMode::parse(s).ok())
}

/// Effective mode for a provider under current prefs.
pub fn resolve_effective_for_provider(prefs: &Prefs, provider_id: &str) -> AgentPermissionMode {
    effective_permission_mode(
        global_permission_mode(prefs),
        provider_permission_override(prefs, provider_id),
    )
}

/// Snapshot returned by get/set_agent_permissions IPC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentPermissionsView {
    pub default_mode: String,
    pub overrides: BTreeMap<String, String>,
}

impl AgentPermissionsView {
    pub fn from_prefs(prefs: &Prefs) -> Self {
        let default_mode = global_permission_mode(prefs).as_str().to_string();
        let mut overrides = BTreeMap::new();
        if let Some(map) = prefs.agent_permission_overrides.as_ref() {
            for (k, v) in map {
                if let Ok(m) = AgentPermissionMode::parse(v) {
                    overrides.insert(k.clone(), m.as_str().to_string());
                }
            }
        }
        // Merge ProviderConfig.permissions when not already in overrides.
        if let Some(agents) = prefs.agents.as_ref() {
            for (pid, cfg) in &agents.providers {
                if overrides.contains_key(pid) {
                    continue;
                }
                if let Some(p) = cfg.permissions.as_deref() {
                    if let Ok(m) = AgentPermissionMode::parse(p) {
                        overrides.insert(pid.clone(), m.as_str().to_string());
                    }
                }
            }
        }
        Self {
            default_mode,
            overrides,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "defaultMode": self.default_mode,
            "overrides": self.overrides,
        })
    }
}

/// Sync flat permission prefs ↔ ProviderConfig.permissions. Returns true if changed.
pub fn migrate_permission_prefs(prefs: &mut Prefs) -> bool {
    let mut changed = false;
    if prefs.agent_permission_default.is_none() {
        prefs.agent_permission_default = Some(AgentPermissionMode::Ask.as_str().into());
        changed = true;
    } else if let Some(raw) = prefs.agent_permission_default.clone() {
        match AgentPermissionMode::parse(&raw) {
            Ok(m) => {
                let norm = m.as_str().to_string();
                if prefs.agent_permission_default.as_deref() != Some(norm.as_str()) {
                    prefs.agent_permission_default = Some(norm);
                    changed = true;
                }
            }
            Err(_) => {
                prefs.agent_permission_default = Some(AgentPermissionMode::Ask.as_str().into());
                changed = true;
            }
        }
    }

    let mut overrides = prefs
        .agent_permission_overrides
        .clone()
        .unwrap_or_default();

    // Pull from provider configs into overrides when missing.
    if let Some(agents) = prefs.agents.as_ref() {
        for (pid, cfg) in &agents.providers {
            if overrides.contains_key(pid) {
                continue;
            }
            if let Some(p) = cfg.permissions.as_deref() {
                if let Ok(m) = AgentPermissionMode::parse(p) {
                    overrides.insert(pid.clone(), m.as_str().to_string());
                    changed = true;
                }
            }
        }
    }

    // Normalize override values; push into ProviderConfig.permissions.
    let mut normalized = BTreeMap::new();
    for (k, v) in overrides.iter() {
        match AgentPermissionMode::parse(v) {
            Ok(m) => {
                normalized.insert(k.clone(), m.as_str().to_string());
            }
            Err(_) => {
                changed = true; // drop invalid
            }
        }
    }
    if normalized != overrides {
        changed = true;
    }

    let mut agents = prefs.agents.clone().unwrap_or_default();
    for (pid, mode) in &normalized {
        let entry = agents.providers.entry(pid.clone()).or_default();
        if entry.permissions.as_deref() != Some(mode.as_str()) {
            entry.permissions = Some(mode.clone());
            changed = true;
        }
    }
    // Clear provider permissions that were removed from overrides? Keep provider-only
    // values already merged above; don't wipe unrelated provider fields.

    if prefs.agents.as_ref() != Some(&agents) {
        prefs.agents = Some(agents);
        changed = true;
    }
    if prefs.agent_permission_overrides.as_ref() != Some(&normalized) {
        prefs.agent_permission_overrides = if normalized.is_empty() {
            None
        } else {
            Some(normalized)
        };
        changed = true;
    }
    changed
}

/// Apply partial update from IPC. Empty overrides object clears all overrides when
/// `clear_overrides` is true; otherwise merges keys (null value removes a key).
pub fn apply_agent_permissions(
    prefs: &mut Prefs,
    default_mode: Option<&str>,
    overrides_patch: Option<&Value>,
) -> Result<AgentPermissionsView, String> {
    if let Some(raw) = default_mode {
        let m = AgentPermissionMode::parse(raw)?;
        prefs.agent_permission_default = Some(m.as_str().into());
    }

    if let Some(patch) = overrides_patch {
        let mut map = prefs
            .agent_permission_overrides
            .clone()
            .unwrap_or_default();
        if patch.is_null() {
            map.clear();
        } else if let Some(obj) = patch.as_object() {
            for (k, v) in obj {
                if v.is_null() {
                    map.remove(k);
                    continue;
                }
                let Some(s) = v.as_str() else {
                    return Err(format!("overrides.{k} 必须是字符串或 null"));
                };
                let m = AgentPermissionMode::parse(s)?;
                map.insert(k.clone(), m.as_str().to_string());
            }
        } else {
            return Err("overrides 必须是对象".into());
        }
        prefs.agent_permission_overrides = if map.is_empty() {
            None
        } else {
            Some(map)
        };
    }

    let _ = migrate_permission_prefs(prefs);
    Ok(AgentPermissionsView::from_prefs(prefs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::capabilities::CapabilityKind;

    fn cap(readonly: bool, requires_confirmation: bool) -> Capability {
        Capability {
            id: "t".into(),
            kind: CapabilityKind::Core,
            name: "t".into(),
            description: String::new(),
            tags: vec![],
            requires_confirmation,
            readonly,
            input_schema: None,
            example: None,
            tool_id: None,
            action_id: None,
        }
    }

    #[test]
    fn effective_own_uses_override() {
        assert_eq!(
            effective_permission_mode(AgentPermissionMode::Own, Some(AgentPermissionMode::Auto)),
            AgentPermissionMode::Auto
        );
        assert_eq!(
            effective_permission_mode(AgentPermissionMode::Own, Some(AgentPermissionMode::Own)),
            AgentPermissionMode::Ask
        );
        assert_eq!(
            effective_permission_mode(AgentPermissionMode::Own, None),
            AgentPermissionMode::Ask
        );
        assert_eq!(
            effective_permission_mode(
                AgentPermissionMode::FullAccess,
                Some(AgentPermissionMode::Ask)
            ),
            AgentPermissionMode::FullAccess
        );
    }

    #[test]
    fn gate_ask_auto_full() {
        let ro = cap(true, false);
        let write_ok = cap(false, false);
        let danger = cap(false, true);

        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Ask, &ro, false),
            PermissionDecision::Allow
        );
        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Ask, &write_ok, false),
            PermissionDecision::NeedsConfirmation
        );
        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Ask, &danger, false),
            PermissionDecision::NeedsConfirmation
        );

        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Auto, &ro, false),
            PermissionDecision::Allow
        );
        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Auto, &write_ok, false),
            PermissionDecision::Allow
        );
        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Auto, &danger, false),
            PermissionDecision::NeedsConfirmation
        );

        assert_eq!(
            decide_capability_permission(AgentPermissionMode::FullAccess, &danger, false),
            PermissionDecision::Allow
        );
        assert_eq!(
            decide_capability_permission(AgentPermissionMode::Ask, &danger, true),
            PermissionDecision::Allow
        );
    }

    #[test]
    fn parse_modes() {
        assert_eq!(
            AgentPermissionMode::parse("full-access").unwrap(),
            AgentPermissionMode::FullAccess
        );
        assert!(AgentPermissionMode::parse("nope").is_err());
    }
}
