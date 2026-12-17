//! AI suggestion target stored in `prefs.ai_suggestions`.
//!
//! Compatible values:
//! - `off` (default)
//! - `splash` / `local` / `on` → local Splash HTTP (model `local`)
//! - `splash:<model>` → Splash with explicit model id
//! - `pi:<provider>/<model>` → pi CLI (`pi --list-models` / `pi --print --model …`)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SuggestionTarget {
    #[default]
    Off,
    Splash {
        model: Option<String>,
    },
    /// Model from pi CLI (`provider` / `model` as listed by `pi --list-models`).
    Pi {
        provider: String,
        model: String,
    },
}

impl SuggestionTarget {
    pub fn as_storage_str(&self) -> String {
        match self {
            Self::Off => "off".into(),
            Self::Splash { model: None } => "splash".into(),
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
        if lower == "splash" || lower == "local" || lower == "on" {
            return Self::Splash { model: None };
        }
        if let Some(rest) = lower.strip_prefix("splash:") {
            // Preserve original model id casing from `s`.
            let orig = s[s.len() - rest.len()..].trim();
            if orig.is_empty() {
                return Self::Splash { model: None };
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionModelOption {
    /// Storage id (`off` / `splash` / `pi:provider/model`).
    pub id: String,
    pub label: String,
    /// `off` | `splash` | `pi`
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
            SuggestionTarget::Splash { model: None }
        );
        assert_eq!(
            SuggestionTarget::parse("SPLASH:local/qwen"),
            SuggestionTarget::Splash {
                model: Some("local/qwen".into())
            }
        );
        // strip_prefix is case-sensitive for "splash:" — uppercase handled via splash exact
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
            SuggestionTarget::parse("splash").as_storage_str(),
            "splash"
        );
        assert_eq!(
            SuggestionTarget::parse("pi:a/b/c").as_storage_str(),
            "pi:a/b/c"
        );
    }
}
