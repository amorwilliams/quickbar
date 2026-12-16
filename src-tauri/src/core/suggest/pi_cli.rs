//! Pi CLI–backed SuggestionProvider: `pi --list-models` + `pi --print --no-session`.

use super::http::HttpSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::{
    is_cancelled, SuggestionCandidate, SuggestionProvider, SuggestionProviderStatus, SuggestRequest,
};
use crate::core::creator::load_template;
use crate::core::logging;
use crate::core::pi::probe_pi;
use crate::core::platform::enriched_path;
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIMEOUT_SECS: u64 = 25;
const PROMPT_FILE: &str = "suggestion-system.md";

/// Provider that discovers models via `pi --list-models` and runs suggest via `pi --print`.
#[derive(Debug, Clone)]
pub struct PiSuggestionProvider {
    /// When set, this instance is bound to one `pi:<provider>/<model>` target for suggest/status.
    pub target: Option<(String, String)>,
}

impl Default for PiSuggestionProvider {
    fn default() -> Self {
        Self { target: None }
    }
}

impl PiSuggestionProvider {
    pub fn catalog() -> Self {
        Self { target: None }
    }

    pub fn for_model(provider: &str, model: &str) -> Self {
        Self {
            target: Some((provider.to_string(), model.to_string())),
        }
    }

    pub fn model_ref(&self) -> Option<String> {
        self.target
            .as_ref()
            .map(|(p, m)| format!("{p}/{m}"))
    }

    /// Parse `pi --list-models` table stdout into options (`pi:provider/model`).
    pub fn parse_list_models_output(stdout: &str) -> Vec<SuggestionModelOption> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("provider") && lower.contains("model") {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let Some(provider) = parts.next() else {
                continue;
            };
            let Some(model) = parts.next() else {
                continue;
            };
            if provider.contains('/') || model.is_empty() {
                continue;
            }
            let storage = SuggestionTarget::Pi {
                provider: provider.to_string(),
                model: model.to_string(),
            }
            .as_storage_str();
            let group = title_case_provider(provider);
            out.push(SuggestionModelOption {
                id: storage,
                label: format!("{group}/{model}"),
                kind: "pi".into(),
                available: true,
                detail: Some("via pi --list-models".into()),
                locality: Some(infer_locality(provider)),
                group: Some(group),
            });
        }
        out
    }

    fn run_list_models_cli() -> Result<String, String> {
        if let Ok(fixture) = std::env::var("QUICKBAR_PI_LIST_MODELS_FIXTURE") {
            let path = PathBuf::from(fixture.trim());
            return fs::read_to_string(&path)
                .map_err(|e| format!("read QUICKBAR_PI_LIST_MODELS_FIXTURE: {e}"));
        }
        let probe = probe_pi();
        let bin = probe
            .path
            .ok_or_else(|| "未找到 pi（请安装 pi 或检查 PATH / nvm）".to_string())?;
        let output = Command::new(&bin)
            .arg("--list-models")
            .env("PATH", enriched_path())
            .env("PI_OFFLINE", "1")
            .output()
            .map_err(|e| format!("pi --list-models 失败: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "pi --list-models exit {}: {}",
                output.status.code().unwrap_or(-1),
                err.trim()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn write_system_snapshot(system: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join("quickbar-suggest");
        fs::create_dir_all(&dir).map_err(|e| format!("suggest temp dir: {e}"))?;
        let path = dir.join(format!("system-{}.md", std::process::id()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true).mode(0o600);
            let mut f = opts
                .open(&path)
                .map_err(|e| format!("create snapshot 0600: {e}"))?;
            f.write_all(system.as_bytes())
                .map_err(|e| format!("write snapshot: {e}"))?;
        }
        #[cfg(not(unix))]
        {
            let mut f = fs::File::create(&path).map_err(|e| format!("create snapshot: {e}"))?;
            f.write_all(system.as_bytes())
                .map_err(|e| format!("write snapshot: {e}"))?;
        }
        Ok(path)
    }

    /// Build argv for tests (no spawn).
    pub fn suggest_argv_for_test(
        provider: &str,
        model: &str,
        snapshot: &Path,
        user_message: &str,
    ) -> Result<Vec<String>, String> {
        let probe = probe_pi();
        let bin = probe
            .path
            .unwrap_or_else(|| "pi".into());
        Ok(vec![
            bin,
            "--print".into(),
            "--mode".into(),
            "text".into(),
            "--no-session".into(),
            "--no-tools".into(),
            "--no-extensions".into(),
            "--no-mcp".into(),
            "--no-skills".into(),
            "--no-context-files".into(),
            "--offline".into(),
            "--thinking".into(),
            "off".into(),
            "--model".into(),
            format!("{provider}/{model}"),
            "--append-system-prompt".into(),
            snapshot.display().to_string(),
            "--".into(),
            user_message.to_string(),
        ])
    }

    fn run_suggest_cli(
        provider: &str,
        model: &str,
        snapshot: &Path,
        user_message: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        if let Ok(fixture) = std::env::var("QUICKBAR_PI_SUGGEST_FIXTURE") {
            let path = PathBuf::from(fixture.trim());
            return fs::read_to_string(&path)
                .map_err(|e| format!("read QUICKBAR_PI_SUGGEST_FIXTURE: {e}"));
        }
        let probe = probe_pi();
        let bin = probe
            .path
            .ok_or_else(|| "未找到 pi".to_string())?;
        let mut cmd = Command::new(&bin);
        cmd.env("PATH", enriched_path())
            .env("PI_OFFLINE", "1")
            .arg("--print")
            .arg("--mode")
            .arg("text")
            .arg("--no-session")
            .arg("--no-tools")
            .arg("--no-extensions")
            .arg("--no-mcp")
            .arg("--no-skills")
            .arg("--no-context-files")
            .arg("--offline")
            .arg("--thinking")
            .arg("off")
            .arg("--model")
            .arg(format!("{provider}/{model}"))
            .arg("--append-system-prompt")
            .arg(snapshot)
            .arg("--")
            .arg(user_message)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spawn pi suggest: {e}"))?;
        let started = Instant::now();
        let timeout = Duration::from_secs(TIMEOUT_SECS);
        loop {
            if is_cancelled(cancel) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("cancelled".into());
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if started.elapsed() > timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("pi suggest 超时（{TIMEOUT_SECS}s）"));
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(e) => return Err(format!("pi wait: {e}")),
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("pi output: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "pi suggest exit {}: {}",
                output.status.code().unwrap_or(-1),
                err.trim().chars().take(240).collect::<String>()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn title_case_provider(id: &str) -> String {
    match id {
        "deepseek" => "DeepSeek".into(),
        "openai" => "OpenAI".into(),
        "ollama" => "Ollama".into(),
        "splash" => "Splash".into(),
        _ => {
            let mut chars = id.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => id.to_string(),
            }
        }
    }
}

fn infer_locality(provider_id: &str) -> String {
    if provider_id == "splash" || provider_id == "ollama" {
        "local".into()
    } else {
        "cloud".into()
    }
}

impl SuggestionProvider for PiSuggestionProvider {
    fn id(&self) -> &str {
        "pi"
    }

    fn display_name(&self) -> &str {
        "Pi"
    }

    fn status(&self) -> SuggestionProviderStatus {
        let probe = probe_pi();
        if !probe.found {
            return SuggestionProviderStatus {
                id: self
                    .model_ref()
                    .unwrap_or_else(|| "pi".into()),
                display_name: self
                    .model_ref()
                    .unwrap_or_else(|| "Pi".into()),
                available: false,
                detail: Some("未找到 pi".into()),
            };
        }
        SuggestionProviderStatus {
            id: self
                .model_ref()
                .unwrap_or_else(|| "pi".into()),
            display_name: self
                .model_ref()
                .map(|m| format!("Pi · {m}"))
                .unwrap_or_else(|| "Pi".into()),
            available: true,
            detail: probe.version.map(|v| format!("pi {v}")),
        }
    }

    fn list_models(&self) -> Vec<SuggestionModelOption> {
        match Self::run_list_models_cli() {
            Ok(stdout) => {
                let mut opts = Self::parse_list_models_output(&stdout);
                if opts.is_empty() {
                    opts.push(SuggestionModelOption {
                        id: "pi".into(),
                        label: "Pi（无可用模型）".into(),
                        kind: "pi".into(),
                        available: false,
                        detail: Some("pi --list-models 无输出".into()),
                        locality: None,
                        group: Some("Pi".into()),
                    });
                }
                opts
            }
            Err(e) => vec![SuggestionModelOption {
                id: "pi".into(),
                label: "Pi（不可用）".into(),
                kind: "pi".into(),
                available: false,
                detail: Some(e),
                locality: None,
                group: Some("Pi".into()),
            }],
        }
    }

    fn suggest(
        &self,
        request: &SuggestRequest,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Vec<SuggestionCandidate>, String> {
        let (provider, model) = self
            .target
            .clone()
            .ok_or_else(|| "Pi provider 未绑定具体模型".to_string())?;
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        let system = load_template(PROMPT_FILE)?;
        let snapshot = Self::write_system_snapshot(&system)?;
        let user = format!(
            "## Query\n{}\n\n## Catalog\n{}\n\n## Pinned / frequent\n{}\n\n## Recent\n{}\n\nReturn a JSON array only.",
            request.query,
            request.catalog_summary,
            request.pinned_top.join(", "),
            request.recent_actions.join(", ")
        );
        logging::info(
            "suggest_pi_cli",
            json!({
                "provider": provider,
                "model": model,
                "query_len": request.query.len(),
            }),
        );
        let stdout = Self::run_suggest_cli(&provider, &model, &snapshot, &user, cancel)?;
        let _ = fs::remove_file(&snapshot);
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        HttpSuggestionProvider::parse_candidates(&stdout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_list_models_table_includes_deepseek() {
        let sample = r#"provider  model                 context  max-out  thinking  images
deepseek  deepseek-flash        1M       384K     yes       yes   
deepseek  deepseek-v4-pro       1M       384K     yes       no    
ollama    qwen4:35b-a3b         262.1K   16.4K    no        no    
splash    local/qwen3.8-27b-q8  262.1K   32.8K    yes       yes   
"#;
        let opts = PiSuggestionProvider::parse_list_models_output(sample);
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-v4-pro"));
        assert!(opts.iter().any(|o| o.id == "pi:ollama/qwen4:35b-a3b"));
        assert!(opts.iter().any(|o| o.id == "pi:splash/local/qwen3.8-27b-q8"));
        let flash = opts
            .iter()
            .find(|o| o.id == "pi:deepseek/deepseek-flash")
            .unwrap();
        assert_eq!(flash.group.as_deref(), Some("DeepSeek"));
        assert!(flash.label.contains("DeepSeek"));
        let json = serde_json::to_string(&opts).unwrap();
        assert!(!json.to_ascii_lowercase().contains("apikey"));
    }

    #[test]
    fn list_models_fixture_env() {
        let dir = std::env::temp_dir().join(format!(
            "qb-pi-list-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        fs::write(
            &path,
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let opts = PiSuggestionProvider::catalog().list_models();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
    }

    #[test]
    fn suggest_argv_includes_model_and_no_tools() {
        let snap = PathBuf::from("/tmp/qb-suggest-test.md");
        let argv = PiSuggestionProvider::suggest_argv_for_test(
            "deepseek",
            "deepseek-flash",
            &snap,
            "hello",
        )
        .unwrap();
        let joined = argv.join(" ");
        assert!(joined.contains("--print"));
        assert!(joined.contains("--no-session"));
        assert!(joined.contains("--no-tools"));
        assert!(joined.contains("deepseek/deepseek-flash"));
        assert!(joined.contains("--append-system-prompt"));
    }
}
