//! `pi` coding-agent provider for Quickbar tool generation.

use super::prompt::{
    build_user_message, resolve_skill_path, write_prompt_snapshot, PromptHints,
};
use super::provider::{
    CreatorEvent, EventSink, GenerateRequest, JobHandle, ProviderCapabilities, ProviderContext,
    ProviderHint, ProviderStatus, ToolGenerationProvider,
};
use crate::core::pi::probe_pi;
use crate::core::platform::enriched_path;
use crate::core::suggest::SuggestionTarget;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub struct PiProvider;

impl Default for PiProvider {
    fn default() -> Self {
        Self
    }
}

/// Creation uses Splash when prefs are `off` or `splash`; otherwise the selected pi model.
fn uses_local_splash(target: &SuggestionTarget) -> bool {
    !matches!(target, SuggestionTarget::Pi { .. })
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

impl ToolGenerationProvider for PiProvider {
    fn id(&self) -> &'static str {
        "pi"
    }

    fn display_name(&self) -> &'static str {
        "Pi"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            streaming: true,
            file_tools: true,
            cancelable: true,
            models: true,
        }
    }

    fn status(&self, ctx: &ProviderContext) -> ProviderStatus {
        let probe = probe_pi();
        let mut hints = Vec::new();
        let mut available = probe.found;

        if !probe.found {
            hints.push(ProviderHint {
                code: "pi_missing".into(),
                message: "未找到 pi。安装：npm i -g @mariozechner/pi-coding-agent".into(),
                action: Some("install_pi".into()),
            });
        }

        if let SuggestionTarget::Pi {
            provider,
            model: model_id,
        } = &ctx.ai_target
        {
            // Cloud / non-splash pi models: only need the pi binary (credentials via pi).
            return ProviderStatus {
                id: self.id().into(),
                display_name: self.display_name().into(),
                available,
                model: Some(format!("{provider}/{model_id}")),
                model_label: Some(format!(
                    "{}/{}",
                    title_case_provider(provider),
                    model_id
                )),
                detail: available.then(|| format!("pi · {provider}/{model_id}")),
                hints,
                capabilities: self.capabilities(),
            };
        }

        // Local Splash path (prefs splash or off).
        let pi_status = crate::core::pi::status();
        if probe.found && !pi_status.splash_configured {
            available = false;
            hints.push(ProviderHint {
                code: "pi_splash_unconfigured".into(),
                message: "Pi 未配置 Splash provider。可在设置中「配置 Pi」".into(),
                action: Some("configure_pi".into()),
            });
        }

        if !ctx.splash_running {
            available = false;
            hints.push(ProviderHint {
                code: "splash_stopped".into(),
                message: if ctx.splash_weights_released {
                    "Splash 已休眠，下次请求会唤醒；也可先在面板启动模型".into()
                } else {
                    "Splash 未运行。请在面板启动一个模型后再生成".into()
                },
                action: Some("start_splash".into()),
            });
        }

        let detail = ctx.splash_running.then(|| {
            if ctx.splash_weights_released {
                "Splash 运行中（已休眠）".into()
            } else {
                "Splash 运行中".into()
            }
        });
        let model = ctx.splash_model.clone();
        let model_label = ctx
            .splash_model_label
            .clone()
            .or_else(|| ctx.splash_model.clone())
            .map(|m| {
                if m.contains('/') {
                    format!("Splash {m}")
                } else {
                    format!("Splash · {m}")
                }
            });

        ProviderStatus {
            id: self.id().into(),
            display_name: self.display_name().into(),
            available: available && ctx.splash_running,
            model,
            model_label,
            detail,
            hints,
            capabilities: self.capabilities(),
        }
    }

    fn start_generate(&self, req: GenerateRequest, sink: EventSink) -> Result<JobHandle, String> {
        let cancel = req.cancel.clone();
        let handle = JobHandle::new(cancel.clone());
        let skill = resolve_skill_path();
        let (cmd, snapshot) = build_pi_command(&req, skill.as_deref())?;
        let model_disp = match (&req.model_provider, &req.model) {
            (Some(p), Some(m)) => format!("{p}/{m}"),
            (_, Some(m)) => m.clone(),
            _ => "(default)".into(),
        };
        sink(CreatorEvent::status(format!(
            "启动 pi · model={model_disp} · prompt={}",
            snapshot.display()
        )));
        sink(CreatorEvent::FileWritten {
            path: "prompt.md".into(),
        });
        thread::spawn(move || {
            run_pi_job(cmd, req, sink, cancel);
        });
        Ok(handle)
    }
}

/// Build pi command and write `draft_dir/prompt.md` snapshot (0600).
pub fn build_pi_command(
    req: &GenerateRequest,
    skill: Option<&Path>,
) -> Result<(Command, PathBuf), String> {
    let probe = probe_pi();
    let bin = probe
        .path
        .ok_or_else(|| "pi binary not found".to_string())?;

    let hints = PromptHints {
        tool_id: req.tool_id_hint.clone(),
        name: req.name_hint.clone(),
        runtime: req.runtime_pref.clone(),
    };
    let assembled = write_prompt_snapshot(
        &req.draft_dir,
        &req.prompt,
        req.retry_errors.as_deref(),
        &hints,
    )?;
    let user_message = build_user_message(&req.prompt, &hints);

    let mut cmd = Command::new(&bin);
    cmd.current_dir(&req.draft_dir)
        .env("PATH", enriched_path())
        .env("PI_OFFLINE", "1")
        .arg("--print")
        .arg("--mode")
        .arg("json")
        .arg("--no-session")
        .arg("--no-context-files")
        .arg("--no-extensions")
        .arg("--no-mcp")
        .arg("--offline")
        .arg("--tools")
        .arg("read,write,edit")
        // Pass file path (pi loads file contents) — avoid huge CLI argv.
        .arg("--append-system-prompt")
        .arg(&assembled.snapshot_path);

    if let Some(skill) = skill {
        cmd.arg("--skill").arg(skill);
    } else {
        cmd.arg("--no-skills");
    }

    let provider = req
        .model_provider
        .as_deref()
        .unwrap_or("splash");
    cmd.arg("--provider").arg(provider);
    if let Some(model) = &req.model {
        cmd.arg("--model").arg(model);
    }

    cmd.arg("--").arg(user_message);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }

    Ok((cmd, assembled.snapshot_path))
}

/// Expose argv for unit tests (without spawning).
pub fn pi_argv_for_test(req: &GenerateRequest, skill: Option<&Path>) -> Result<Vec<String>, String> {
    let (cmd, snapshot) = build_pi_command(req, skill)?;
    let mut out = Vec::new();
    out.push(cmd.get_program().to_string_lossy().into_owned());
    for a in cmd.get_args() {
        out.push(a.to_string_lossy().into_owned());
    }
    out.push(format!("#snapshot={}", snapshot.display()));
    Ok(out)
}
fn run_pi_job(mut cmd: Command, req: GenerateRequest, sink: EventSink, cancel: Arc<AtomicBool>) {
    let started = Instant::now();
    let timeout = Duration::from_secs(req.timeout_secs.max(30));

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            sink(CreatorEvent::error(format!("spawn pi failed: {e}")));
            return;
        }
    };
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let sink_out = sink.clone();
    let out_thread = thread::spawn(move || {
        if let Some(out) = stdout {
            let reader = BufReader::new(out);
            for line in reader.lines().flatten() {
                parse_and_emit(&sink_out, "stdout", &line);
            }
        }
    });
    let sink_err = sink.clone();
    let err_thread = thread::spawn(move || {
        if let Some(err) = stderr {
            let reader = BufReader::new(err);
            for line in reader.lines().flatten() {
                sink_err(CreatorEvent::log("stderr", line));
            }
        }
    });

    // Wait with cancel + timeout
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });

    loop {
        if cancel.load(Ordering::SeqCst) {
            kill_process_group(pid);
            sink(CreatorEvent::error("已取消"));
            let _ = rx.recv_timeout(Duration::from_secs(2));
            let _ = out_thread.join();
            let _ = err_thread.join();
            return;
        }
        if started.elapsed() > timeout {
            kill_process_group(pid);
            sink(CreatorEvent::error(format!(
                "生成超时（{}s）",
                timeout.as_secs()
            )));
            let _ = rx.recv_timeout(Duration::from_secs(2));
            let _ = out_thread.join();
            let _ = err_thread.join();
            return;
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(output)) => {
                let _ = out_thread.join();
                let _ = err_thread.join();
                // Drain remaining stderr already done
                let code = output.status.code().unwrap_or(-1);
                // Scan draft dir for written files
                emit_written_files(&sink, &req.draft_dir);
                if code == 0 {
                    sink(CreatorEvent::Done {
                        summary: format!(
                            "pi 完成（{}ms）",
                            started.elapsed().as_millis()
                        ),
                    });
                } else {
                    let err_tail = String::from_utf8_lossy(&output.stderr);
                    let msg = err_tail
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("pi exited with error")
                        .to_string();
                    sink(CreatorEvent::error(format!("pi exit {code}: {msg}")));
                }
                return;
            }
            Ok(Err(e)) => {
                sink(CreatorEvent::error(format!("wait failed: {e}")));
                return;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => {
                sink(CreatorEvent::error("pi wait channel closed"));
                return;
            }
        }
    }
}

fn parse_and_emit(sink: &EventSink, stream: &str, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        // Heuristic JSON event shapes from pi --mode json
        let typ = v
            .get("type")
            .or_else(|| v.get("kind"))
            .or_else(|| v.get("event"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if typ.contains("tool") || v.get("toolName").is_some() || v.get("tool_name").is_some() {
            let name = v
                .get("toolName")
                .or_else(|| v.get("tool_name"))
                .or_else(|| v.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or("tool")
                .to_string();
            let detail = v
                .get("input")
                .or_else(|| v.get("args"))
                .map(|x| x.to_string())
                .unwrap_or_default();
            sink(CreatorEvent::ToolCall { name, detail });
            // Detect write paths
            if let Some(path) = v
                .pointer("/input/path")
                .or_else(|| v.pointer("/args/path"))
                .and_then(|x| x.as_str())
            {
                sink(CreatorEvent::FileWritten {
                    path: path.to_string(),
                });
            }
            return;
        }
        if let Some(msg) = v
            .get("message")
            .or_else(|| v.get("text"))
            .or_else(|| v.get("content"))
            .and_then(|x| x.as_str())
        {
            sink(CreatorEvent::log(stream, msg));
            return;
        }
        sink(CreatorEvent::log(stream, trimmed));
        return;
    }
    sink(CreatorEvent::log(stream, trimmed));
}

fn emit_written_files(sink: &EventSink, dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_file() {
            sink(CreatorEvent::FileWritten {
                path: ent.file_name().to_string_lossy().into_owned(),
            });
        }
    }
}

fn kill_process_group(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
    }
    #[cfg(not(unix))]
    {
        let _ = Command::new("kill")
            .arg("-9")
            .arg(pid.to_string())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn base_req(dir: PathBuf, model_provider: Option<&str>, model: Option<&str>) -> GenerateRequest {
        GenerateRequest {
            draft_id: "d1".into(),
            draft_dir: dir,
            prompt: "make a hello tool".into(),
            retry_errors: None,
            runtime_pref: Some("bash".into()),
            tool_id_hint: Some("hello".into()),
            name_hint: None,
            model_provider: model_provider.map(|s| s.to_string()),
            model: model.map(|s| s.to_string()),
            timeout_secs: 180,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn argv_includes_safety_flags_for_splash() {
        let dir = std::env::temp_dir().join(format!("qb-pi-argv-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let req = base_req(dir.clone(), None, Some("local/demo"));
        if probe_pi().found {
            let argv = pi_argv_for_test(&req, None).expect("argv");
            let joined = argv.join(" ");
            assert!(joined.contains("--print"));
            assert!(joined.contains("--mode"));
            assert!(joined.contains("json"));
            assert!(joined.contains("--no-session"));
            assert!(joined.contains("--no-context-files"));
            assert!(joined.contains("read,write,edit"));
            assert!(joined.contains("--provider"));
            assert!(joined.contains("splash"));
            assert!(joined.contains("local/demo"));
            assert!(joined.contains("--append-system-prompt"));
            assert!(
                joined.contains("prompt.md"),
                "should pass prompt snapshot file, got {joined}"
            );
            assert!(dir.join("prompt.md").is_file());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn argv_uses_deepseek_provider_and_model() {
        let dir = std::env::temp_dir().join(format!("qb-pi-argv-ds-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let req = base_req(dir.clone(), Some("deepseek"), Some("deepseek-flash"));
        if probe_pi().found {
            let argv = pi_argv_for_test(&req, None).expect("argv");
            let joined = argv.join(" ");
            assert!(joined.contains("--provider"));
            assert!(joined.contains("deepseek"));
            assert!(joined.contains("--model"));
            assert!(joined.contains("deepseek-flash"));
            assert!(!joined.contains("--provider splash"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_available_for_pi_deepseek_without_splash() {
        let p = PiProvider;
        let st = p.status(&ProviderContext {
            splash_running: false,
            splash_weights_released: false,
            splash_model: None,
            splash_model_label: None,
            skill_path: None,
            ai_target: SuggestionTarget::Pi {
                provider: "deepseek".into(),
                model: "deepseek-flash".into(),
            },
        });
        if probe_pi().found {
            assert!(st.available, "deepseek should not require splash_running");
            assert!(
                !st.hints.iter().any(|h| h.code == "splash_stopped"),
                "no splash_stopped hint for pi models"
            );
            assert_eq!(st.model.as_deref(), Some("deepseek/deepseek-flash"));
            assert!(st.model_label.as_deref().unwrap_or("").contains("DeepSeek"));
        } else {
            assert!(!st.available);
            assert!(st.hints.iter().any(|h| h.code == "pi_missing"));
        }
    }

    #[test]
    fn status_hints_when_splash_path_and_splash_down() {
        let p = PiProvider;
        let st = p.status(&ProviderContext {
            splash_running: false,
            splash_weights_released: false,
            splash_model: None,
            splash_model_label: None,
            skill_path: None,
            ai_target: SuggestionTarget::Off,
        });
        assert!(!st.available);
        assert!(!st.hints.is_empty());
        assert!(
            st.hints.iter().any(|h| {
                h.code == "splash_stopped"
                    || h.code == "pi_missing"
                    || h.code == "pi_splash_unconfigured"
            }),
            "expected splash/pi hint, got {:?}",
            st.hints
        );
    }

    #[test]
    fn uses_local_splash_for_off_and_splash_only() {
        assert!(uses_local_splash(&SuggestionTarget::Off));
        assert!(uses_local_splash(&SuggestionTarget::Splash { model: None }));
        assert!(!uses_local_splash(&SuggestionTarget::Pi {
            provider: "deepseek".into(),
            model: "deepseek-flash".into(),
        }));
    }
}
