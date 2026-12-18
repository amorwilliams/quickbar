//! AI suggestion target stored in `prefs.ai_suggestions`.
//!
//! Compatible values (after P1 unification):
//! - `off` (default) — AI suggestions disabled
//! - `on` / `default` / `follow` — enabled; model follows unified `default_llm_model`
//! - `splash` / `local` — treated as `on` (follow default); legacy `splash:<model>`
//!   migrates into `default_llm_model` + `on`
//! - `pi:<provider>/<model>` — optional advanced override (kept for compatibility;
//!   main Settings UI is a toggle, not a second model picker)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SuggestionTarget {
    #[default]
    Off,
    /// Enabled; use unified default local model resolver.
    FollowDefault,
    /// Legacy Splash with optional explicit model (advanced / pre-migration).
    Splash {
        model: Option<String>,
    },
    /// Model from pi CLI (`provider` / `model` as listed by `pi --list-models`).
    /// Advanced optional override — not shown as a parallel picker in main Settings.
    Pi {
        provider: String,
        model: String,
    },
}

impl SuggestionTarget {
    pub fn as_storage_str(&self) -> String {
        match self {
            Self::Off => "off".into(),
            Self::FollowDefault => "on".into(),
            Self::Splash { model: None } => "on".into(),
            Self::Splash {
                model: Some(model),
            } => format!("splash:{model}"),
            Self::Pi { provider, model } => format!("pi:{provider}/{model}"),
        }
    }

    pub fn parse(raw: &str) -> Self {
        let s = raw.trim();
        if s.is_empty() {
            return Self::Off;
        }
        let lower = s.to_ascii_lowercase();
        if lower == "off" || lower == "none" || lower == "disabled" {
            return Self::Off;
        }
        if lower == "on"
            || lower == "default"
            || lower == "follow"
            || lower == "follow_default"
            || lower == "auto"
        {
            return Self::FollowDefault;
        }
        // Legacy local toggles → follow unified default (migration normalizes storage).
        if lower == "splash" || lower == "local" {
            return Self::FollowDefault;
        }
        if let Some(rest) = lower.strip_prefix("splash:") {
            // Preserve original model id casing from `s`.
            let orig = s[s.len() - rest.len()..].trim();
            if orig.is_empty() {
                return Self::FollowDefault;
            }
            return Self::Splash {
                model: Some(orig.to_string()),
            };
        }
        if let Some(rest) = lower.strip_prefix("pi:") {
            let orig = s[s.len() - rest.len()..].trim();
            if let Some((provider, model)) = orig.split_once('/') {
                let provider = provider.trim();
                let model = model.trim();
                if !provider.is_empty() && !model.is_empty() {
                    return Self::Pi {
                        provider: provider.to_string(),
                        model: model.to_string(),
                    };
                }
            }
            return Self::Off;
        }
        // Unknown legacy → off (safe default).
        Self::Off
    }

    pub fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    pub fn is_enabled(&self) -> bool {
        !self.is_off()
    }

    /// True when suggestions should use the unified default model (not pi override).
    pub fn follows_default_model(&self) -> bool {
        matches!(
            self,
            Self::FollowDefault | Self::Splash { model: None }
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionModelOption {
    /// Storage id (`off` / `on` / `splash` / `pi:provider/model`).
    pub id: String,
    pub label: String,
    /// `off` | `on` | `splash` | `pi`
    pub kind: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Local vs cloud hint for UI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locality: Option<String>,
    /// Optional `<optgroup>` label in settings (e.g. provider display name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_legacy_and_pi() {
        assert_eq!(SuggestionTarget::parse("off"), SuggestionTarget::Off);
        assert_eq!(
            SuggestionTarget::parse("splash"),
            SuggestionTarget::FollowDefault
        );
        assert_eq!(
            SuggestionTarget::parse("on"),
            SuggestionTarget::FollowDefault
        );
        assert_eq!(
            SuggestionTarget::parse("local"),
            SuggestionTarget::FollowDefault
        );
        assert_eq!(
            SuggestionTarget::parse("splash:local/qwen"),
            SuggestionTarget::Splash {
                model: Some("local/qwen".into())
            }
        );
        assert_eq!(
            SuggestionTarget::parse("pi:ollama/qwen4:35b"),
            SuggestionTarget::Pi {
                provider: "ollama".into(),
                model: "qwen4:35b".into()
            }
        );
        assert_eq!(
            SuggestionTarget::parse("pi:splash/local/qwen3.8"),
            SuggestionTarget::Pi {
                provider: "splash".into(),
                model: "local/qwen3.8".into()
            }
        );
        assert_eq!(SuggestionTarget::parse("pi:bad"), SuggestionTarget::Off);
        assert_eq!(
            SuggestionTarget::parse("on").as_storage_str(),
            "on"
        );
        assert_eq!(
            SuggestionTarget::parse("splash").as_storage_str(),
            "on"
        );
        assert_eq!(
            SuggestionTarget::parse("pi:a/b/c").as_storage_str(),
            "pi:a/b/c"
        );
    }
}
