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

/// Quickbar effort label → Pi `--thinking` level (`default` keeps Pi's own default).
fn pi_thinking_level(effort: &str) -> &'static str {
    match effort.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "minimal" => "off",
        "low" => "low",
        "medium" => "medium",
        "high" | "xhigh" | "max" => "high",
        _ => "off",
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

    let related_section = if req.related_tools_summary.trim().is_empty() {
        None
    } else {
        Some(req.related_tools_summary.clone())
    };
    let hints = PromptHints {
        tool_id: req.tool_id_hint.clone(),
        name: req.name_hint.clone(),
        runtime: req.runtime_pref.clone(),
        related_tools_section: related_section,
    };
    let assembled = write_prompt_snapshot(
        &req.draft_dir,
        &req.prompt,
        req.retry_errors.as_deref(),
        &hints,
    )?;
    let user_message = build_user_message(&req.prompt, &hints);

    let mut cmd = crate::core::pi::pi_command(&bin);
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

    // Reasoning effort follows the creator module (设置 → 模块默认模型).
    let effort = crate::core::agent::module_effort(
        crate::core::agent::AiFeature::Creator,
        &crate::core::prefs::Prefs::load(),
    );
    cmd.arg("--thinking").arg(pi_thinking_level(&effort));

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

    crate::core::pi::guard_no_real_pi(&cmd);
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
        emit_pi_json_event(sink, stream, &v);
        return;
    }
    // Plain text (never dump accidental JSON fragments).
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return;
    }
    sink(CreatorEvent::log(stream, trimmed));
}

/// Map pi `--mode json` NDJSON into chat-friendly CreatorEvents (no raw dumps).
fn emit_pi_json_event(sink: &EventSink, stream: &str, v: &Value) {
    let typ = v
        .get("type")
        .or_else(|| v.get("kind"))
        .or_else(|| v.get("event"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Protocol / metering noise — never surface in the UI.
    if matches!(
        typ.as_str(),
        "message_start"
            | "message_end"
            | "turn_begin"
            | "turn_end"
            | "agent_start"
            | "agent_end"
            | "usage"
            | "usage_update"
            | "ping"
            | "heartbeat"
    ) {
        return;
    }

    // Assistant text streaming: keep only the delta text (UI concatenates).
    if typ == "message_update" || typ == "assistant_message" || typ == "message.delta" {
        if let Some(delta) = extract_assistant_delta(v) {
            if !delta.is_empty() {
                sink(CreatorEvent::log("assistant", delta));
            }
        }
        return;
    }

    // Tool streaming: ignore arg-fragment deltas; announce start / completed path only.
    if typ.contains("toolcall") || typ.contains("tool_call") || typ.contains("tool") {
        let is_delta = typ.contains("delta") || typ.contains("partial");
        if !is_delta {
            let name = extract_tool_name(v).unwrap_or_else(|| "tool".into());
            let detail = v
                .get("input")
                .or_else(|| v.get("args"))
                .map(|x| x.to_string())
                .unwrap_or_default();
            if !name.is_empty() {
                sink(CreatorEvent::ToolCall { name, detail });
            }
        } else if typ.contains("start") {
            if let Some(name) = extract_tool_name(v) {
                sink(CreatorEvent::status(format!("正在调用 {name}…")));
            }
        }
        if let Some(path) = extract_tool_path(v) {
            sink(CreatorEvent::FileWritten { path });
        }
        return;
    }

    if typ == "error" || typ == "agent_error" {
        let msg = v
            .get("message")
            .or_else(|| v.get("error"))
            .and_then(|x| x.as_str())
            .unwrap_or("pi error");
        sink(CreatorEvent::error(msg));
        return;
    }

    // Human-readable string fields only — never the whole JSON object.
    if let Some(msg) = v
        .get("message")
        .or_else(|| v.get("text"))
        .or_else(|| v.get("content"))
        .or_else(|| v.get("summary"))
        .and_then(|x| x.as_str())
    {
        let msg = msg.trim();
        if !msg.is_empty() {
            sink(CreatorEvent::log(stream, msg));
        }
        return;
    }
    // Unknown JSON shape: drop (UI stays chat-clean).
}

fn extract_assistant_delta(v: &Value) -> Option<String> {
    if let Some(ame) = v.get("assistantMessageEvent") {
        let ame_type = ame
            .get("type")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ame_type.contains("delta") || ame_type == "text" || ame_type.is_empty() {
            if let Some(d) = ame
                .get("delta")
                .or_else(|| ame.get("content"))
                .or_else(|| ame.get("text"))
                .and_then(|x| x.as_str())
            {
                return Some(d.to_string());
            }
        }
        // Non-text assistant events (thinking markers, etc.) — skip.
        return None;
    }
    v.get("delta")
        .or_else(|| v.pointer("/message/delta"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
}

fn extract_tool_name(v: &Value) -> Option<String> {
    v.get("toolName")
        .or_else(|| v.get("tool_name"))
        .or_else(|| v.get("name"))
        .or_else(|| v.pointer("/toolCall/name"))
        .or_else(|| v.pointer("/tool_call/name"))
        .or_else(|| v.pointer("/delta/name"))
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn extract_tool_path(v: &Value) -> Option<String> {
    v.pointer("/input/path")
        .or_else(|| v.pointer("/args/path"))
        .or_else(|| v.pointer("/toolCall/input/path"))
        .or_else(|| v.pointer("/delta/input/path"))
        .or_else(|| v.pointer("/partial/path"))
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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
    use crate::core::paths::TEST_ENV_LOCK;
    use std::sync::atomic::AtomicBool;

    fn with_pi_probe<R>(installed: bool, f: impl FnOnce() -> R) -> R {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("QUICKBAR_AGENT_PROBE_PI");
        std::env::set_var(
            "QUICKBAR_AGENT_PROBE_PI",
            if installed { "installed" } else { "missing" },
        );
        let out = f();
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_AGENT_PROBE_PI", v),
            None => std::env::remove_var("QUICKBAR_AGENT_PROBE_PI"),
        }
        out
    }

    fn base_req(dir: PathBuf, model_provider: Option<&str>, model: Option<&str>) -> GenerateRequest {
        GenerateRequest {
            draft_id: "d1".into(),
            draft_dir: dir,
            prompt: "make a hello tool".into(),
            retry_errors: None,
            runtime_pref: Some("bash".into()),
            tool_id_hint: Some("hello".into()),
            name_hint: None,
            related_tools_summary: String::new(),
            model_provider: model_provider.map(|s| s.to_string()),
            model: model.map(|s| s.to_string()),
            timeout_secs: 180,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn argv_includes_safety_flags_for_splash() {
        with_pi_probe(true, || {
            let dir = std::env::temp_dir().join(format!("qb-pi-argv-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let req = base_req(dir.clone(), None, Some("local/demo"));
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
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn argv_uses_deepseek_provider_and_model() {
        with_pi_probe(true, || {
            let dir = std::env::temp_dir().join(format!("qb-pi-argv-ds-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let req = base_req(dir.clone(), Some("deepseek"), Some("deepseek-flash"));
            let argv = pi_argv_for_test(&req, None).expect("argv");
            let joined = argv.join(" ");
            assert!(joined.contains("--provider"));
            assert!(joined.contains("deepseek"));
            assert!(joined.contains("--model"));
            assert!(joined.contains("deepseek-flash"));
            assert!(!joined.contains("--provider splash"));
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn status_available_for_pi_deepseek_without_splash() {
        with_pi_probe(true, || {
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
                ..Default::default()
            });
            assert!(st.available, "deepseek should not require splash_running");
            assert!(
                !st.hints.iter().any(|h| h.code == "splash_stopped"),
                "no splash_stopped hint for pi models"
            );
            assert_eq!(st.model.as_deref(), Some("deepseek/deepseek-flash"));
            assert!(st.model_label.as_deref().unwrap_or("").contains("DeepSeek"));
        });
    }

    #[test]
    fn status_unavailable_when_pi_fixture_missing() {
        with_pi_probe(false, || {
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
                ..Default::default()
            });
            assert!(!st.available);
            assert!(st.hints.iter().any(|h| h.code == "pi_missing"));
        });
    }

    #[test]
    fn status_hints_when_splash_path_and_splash_down() {
        with_pi_probe(false, || {
            let p = PiProvider;
            let st = p.status(&ProviderContext {
                splash_running: false,
                splash_weights_released: false,
                splash_model: None,
                splash_model_label: None,
                skill_path: None,
                ai_target: SuggestionTarget::Off,
                ..Default::default()
            });
            assert!(!st.available);
            assert!(
                st.hints.iter().any(|h| h.code == "pi_missing"),
                "expected pi_missing hint, got {:?}",
                st.hints
            );
        });
    }

    #[test]
    fn uses_local_splash_for_off_and_splash_only() {
        assert!(uses_local_splash(&SuggestionTarget::Off));
        assert!(uses_local_splash(&SuggestionTarget::FollowDefault));
        assert!(uses_local_splash(&SuggestionTarget::Splash { model: None }));
        assert!(!uses_local_splash(&SuggestionTarget::Pi {
            provider: "deepseek".into(),
            model: "deepseek-flash".into(),
        }));
    }

    fn collect_parse(line: &str) -> Vec<CreatorEvent> {
        let out = Arc::new(std::sync::Mutex::new(Vec::new()));
        let out_c = out.clone();
        let sink: EventSink = Arc::new(move |ev| {
            out_c.lock().unwrap().push(ev);
        });
        parse_and_emit(&sink, "stdout", line);
        let cloned = out.lock().unwrap().clone();
        cloned
    }

    #[test]
    fn parse_message_update_keeps_text_delta_only() {
        let line = r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"打开"},"message":{"role":"assistant","content":[]},"usage":{"input":0}}"#;
        let evs = collect_parse(line);
        assert_eq!(evs.len(), 1);
        assert_eq!(
            evs[0],
            CreatorEvent::Log {
                stream: "assistant".into(),
                line: "打开".into()
            }
        );
    }

    #[test]
    fn parse_toolcall_delta_does_not_dump_raw_json() {
        let line = r#"{"type":"toolcall_delta","delta":{"arguments":":"},"usage":{"cost":0}}"#;
        let evs = collect_parse(line);
        assert!(evs.is_empty(), "arg deltas must be silent, got {evs:?}");
    }

    #[test]
    fn parse_unknown_json_is_dropped() {
        let line = r#"{"type":"usage_update","usage":{"totalTokens":0}}"#;
        assert!(collect_parse(line).is_empty());
        let line2 = r#"{"type":"mystery","foo":1}"#;
        assert!(collect_parse(line2).is_empty());
    }
}
