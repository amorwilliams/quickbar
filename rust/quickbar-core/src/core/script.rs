//! Script tools: YAML declares capability; implementation lives in sibling files.
//! Runtimes: bash | node | deno (.sh / .js / .mjs / .ts).

use crate::core::actions::{ActionError, ActionResult};
use crate::core::platform::enriched_path;
use crate::core::registry::{
    ScriptPermissions, ScriptRuntime, StatusSpec, Tool, ToolAction, ToolType,
};
use crate::core::status::{StatusKind, ToolRuntimeStatus};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const DEFAULT_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Deserialize)]
struct JsonResult {
    ok: Option<bool>,
    message: Option<String>,
    #[serde(default)]
    output: Option<String>,
}

pub fn is_script_tool(tool: &Tool) -> bool {
    tool.tool_type == ToolType::Script || tool.runtime.is_some()
}

pub fn tool_dir(tool: &Tool) -> Result<PathBuf, ActionError> {
    let src = tool
        .source_path
        .as_ref()
        .ok_or_else(|| ActionError::Exec("script tool missing source_path".into()))?;
    src.parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| ActionError::Exec("script tool has no parent directory".into()))
}

pub fn resolve_entry(tool: &Tool, entry: &str) -> Result<PathBuf, ActionError> {
    let dir = tool_dir(tool)?;
    let raw = entry.trim();
    if raw.is_empty() {
        return Err(ActionError::MissingField("entry".into()));
    }
    if raw.contains("..") {
        return Err(ActionError::Exec(format!(
            "entry must not contain '..': {raw}"
        )));
    }
    let path = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        dir.join(raw)
    };
    // Directory index: prefer run.sh / index.js / main.ts etc. when entry is a dir.
    if path.is_dir() {
        for name in [
            "run.sh",
            "index.sh",
            "index.js",
            "index.mjs",
            "main.js",
            "main.mjs",
            "main.ts",
            "index.ts",
            "mod.ts",
        ] {
            let cand = path.join(name);
            if cand.is_file() {
                return Ok(cand);
            }
        }
        return Err(ActionError::Exec(format!(
            "entry directory has no index script: {}",
            path.display()
        )));
    }
    if !path.is_file() {
        return Err(ActionError::Exec(format!(
            "script entry not found: {} (tool dir {})",
            path.display(),
            dir.display()
        )));
    }
    Ok(path)
}

pub fn runtime_of(tool: &Tool) -> Result<ScriptRuntime, ActionError> {
    tool.runtime.ok_or_else(|| {
        ActionError::MissingField("runtime (bash|node|deno) required for script tools".into())
    })
}

pub fn timeout_secs(tool: &Tool, action: &ToolAction) -> u64 {
    action
        .timeout
        .or(tool.timeout)
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .max(1)
}

/// Build Deno CLI permission flags from YAML permissions.
pub fn deno_allow_flags(perms: Option<&ScriptPermissions>) -> Vec<String> {
    let Some(p) = perms else {
        return Vec::new();
    };
    if p.allow_all {
        return vec!["--allow-all".into()];
    }
    let mut flags = Vec::new();
    push_allow(&mut flags, "--allow-read", &p.read);
    push_allow(&mut flags, "--allow-write", &p.write);
    push_allow(&mut flags, "--allow-net", &p.net);
    push_allow(&mut flags, "--allow-env", &p.env);
    push_allow(&mut flags, "--allow-run", &p.run);
    flags
}

fn push_allow(flags: &mut Vec<String>, flag: &str, list: &[String]) {
    if list.is_empty() {
        return;
    }
    // Empty string in list means bare flag (all for that category).
    if list.iter().any(|s| s.trim().is_empty()) {
        flags.push(flag.to_string());
        return;
    }
    let joined = list
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    if !joined.is_empty() {
        flags.push(format!("{flag}={joined}"));
    }
}

fn which_runtime(bin: &str) -> Option<PathBuf> {
    crate::core::platform::resolve_binary(bin)
}

fn missing_runtime_hint(runtime: ScriptRuntime) -> String {
    match runtime {
        ScriptRuntime::Bash => {
            "找不到 bash（macOS 应有 /bin/bash）".into()
        }
        ScriptRuntime::Node => {
            "找不到 node。安装：brew install node  或 https://nodejs.org".into()
        }
        ScriptRuntime::Deno => {
            "找不到 deno。安装：brew install deno  或 https://deno.land".into()
        }
    }
}

fn build_command(
    tool: &Tool,
    runtime: ScriptRuntime,
    entry: &Path,
    args: &[String],
) -> Result<Command, ActionError> {
    let dir = tool_dir(tool)?;
    let mut cmd = match runtime {
        ScriptRuntime::Bash => {
            let bash = which_runtime("bash")
                .or_else(|| Some(PathBuf::from("/bin/bash")))
                .filter(|p| p.is_file())
                .ok_or_else(|| ActionError::Exec(missing_runtime_hint(runtime)))?;
            let mut c = Command::new(bash);
            c.arg(entry);
            c
        }
        ScriptRuntime::Node => {
            let node = which_runtime("node")
                .ok_or_else(|| ActionError::Exec(missing_runtime_hint(runtime)))?;
            let mut c = Command::new(node);
            c.arg(entry);
            c
        }
        ScriptRuntime::Deno => {
            let deno = which_runtime("deno")
                .ok_or_else(|| ActionError::Exec(missing_runtime_hint(runtime)))?;
            let mut c = Command::new(deno);
            c.arg("run");
            c.arg("--no-prompt");
            for flag in deno_allow_flags(tool.permissions.as_ref()) {
                c.arg(flag);
            }
            c.arg(entry);
            c
        }
    };
    for a in args {
        cmd.arg(a);
    }
    cmd.current_dir(&dir)
        .env("PATH", enriched_path())
        .env("QUICKBAR_TOOL_ID", &tool.id)
        .env("QUICKBAR_TOOL_DIR", dir.as_os_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(src) = &tool.source_path {
        cmd.env("QUICKBAR_TOOL_YAML", src.as_os_str());
    }
    Ok(cmd)
}

fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<(i32, String, String), ActionError> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let child = cmd
        .spawn()
        .map_err(|e| ActionError::Exec(format!("spawn failed: {e}")))?;
    let pid = child.id();

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });

    match rx.recv_timeout(timeout) {
        Ok(Ok(output)) => {
            let code = output
                .status
                .code()
                .unwrap_or(if output.status.success() { 0 } else { -1 });
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            Ok((code, stdout, stderr))
        }
        Ok(Err(e)) => Err(ActionError::Exec(format!("wait failed: {e}"))),
        Err(_) => {
            #[cfg(unix)]
            {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            #[cfg(not(unix))]
            {
                let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            }
            // Drain the waiter so we don't leave a zombie forever.
            let _ = rx.recv_timeout(Duration::from_secs(2));
            Err(ActionError::Exec(format!(
                "script timed out after {}s",
                timeout.as_secs()
            )))
        }
    }
}

fn interpret_output(
    tool_id: &str,
    action_id: &str,
    code: i32,
    stdout: &str,
    stderr: &str,
) -> Result<ActionResult, ActionError> {
    let stdout_trim = stdout.trim();
    let stderr_trim = stderr.trim();

    if !stdout_trim.is_empty() {
        if let Ok(j) = serde_json::from_str::<JsonResult>(stdout_trim) {
            let message = j
                .message
                .or(j.output)
                .unwrap_or_else(|| stdout_trim.to_string());
            let ok = j.ok.unwrap_or(code == 0);
            if ok && code == 0 {
                return Ok(ActionResult {
                    tool_id: tool_id.into(),
                    action_id: action_id.into(),
                    ok: true,
                    message,
                });
            }
            let err = if message.is_empty() {
                format!("script reported ok:false (exit {code})")
            } else {
                message
            };
            return Err(ActionError::ExitStatus(code, err));
        }
    }

    if code == 0 {
        let message = if stdout_trim.is_empty() {
            "ok".into()
        } else {
            stdout_trim.to_string()
        };
        return Ok(ActionResult {
            tool_id: tool_id.into(),
            action_id: action_id.into(),
            ok: true,
            message,
        });
    }

    let last_err = stderr_trim
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string();
    let detail = if last_err.is_empty() {
        if stdout_trim.is_empty() {
            format!("exit {code}")
        } else {
            stdout_trim.to_string()
        }
    } else {
        last_err
    };
    // Log full stderr for debugging without putting it all in the user-facing error.
    if !stderr_trim.is_empty() {
        eprintln!(
            "quickbar: script {tool_id}/{action_id} stderr:\n{stderr_trim}"
        );
    }
    Err(ActionError::ExitStatus(code, detail))
}

pub fn run_action(tool: &Tool, action: &ToolAction) -> Result<ActionResult, ActionError> {
    let runtime = runtime_of(tool)?;
    let entry_rel = tool
        .entry
        .as_deref()
        .ok_or_else(|| ActionError::MissingField("entry".into()))?;
    let entry = resolve_entry(tool, entry_rel)?;
    let args = action.args.clone();
    let timeout = Duration::from_secs(timeout_secs(tool, action));

    let mut cmd = build_command(tool, runtime, &entry, &args)?;
    cmd.env("QUICKBAR_ACTION_ID", &action.id);

    let (code, stdout, stderr) = run_with_timeout(cmd, timeout)?;
    interpret_output(&tool.id, &action.id, code, &stdout, &stderr)
}

/// Status probe: exit 0 = running, non-zero = stopped; stdout → detail.
pub fn probe_status(tool: &Tool, spec: &StatusSpec) -> ToolRuntimeStatus {
    let entry_rel = spec
        .entry
        .as_deref()
        .or(tool.entry.as_deref())
        .unwrap_or("");
    if entry_rel.is_empty() {
        return ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Unknown,
            label: "script 状态缺少 entry".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        };
    }
    let runtime = match runtime_of(tool) {
        Ok(r) => r,
        Err(e) => {
            return ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Unknown,
                label: e.to_string(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            };
        }
    };
    let entry = match resolve_entry(tool, entry_rel) {
        Ok(p) => p,
        Err(e) => {
            return ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Unknown,
                label: e.to_string(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            };
        }
    };
    let mut cmd = match build_command(tool, runtime, &entry, &[]) {
        Ok(c) => c,
        Err(e) => {
            return ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Unknown,
                label: e.to_string(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            };
        }
    };
    cmd.env("QUICKBAR_ACTION_ID", "status");
    let timeout = Duration::from_secs(tool.timeout.unwrap_or(5).min(15).max(1));
    match run_with_timeout(cmd, timeout) {
        Ok((0, stdout, _)) => {
            let detail = {
                let t = stdout.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.lines().next().unwrap_or(t).to_string())
                }
            };
            ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Running,
                label: "运行中".into(),
                detail,
                model: None,
                weights_released: false,
                extras: None,
            }
        }
        Ok((_, stdout, stderr)) => {
            let detail = {
                let t = stdout.trim();
                if !t.is_empty() {
                    Some(t.lines().next().unwrap_or(t).to_string())
                } else {
                    let e = stderr.trim();
                    if e.is_empty() {
                        None
                    } else {
                        Some(e.lines().next().unwrap_or(e).to_string())
                    }
                }
            };
            ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Stopped,
                label: "已停止".into(),
                detail,
                model: None,
                weights_released: false,
                extras: None,
            }
        }
        Err(e) => ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Unknown,
            label: e.to_string(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        },
    }
}

/// Validate script tool has required fields (used after YAML load).
pub fn validate_script_tool(tool: &Tool) -> Result<(), String> {
    if !is_script_tool(tool) {
        return Ok(());
    }
    if tool.runtime.is_none() {
        return Err("script tool requires runtime: bash|node|deno".into());
    }
    if tool.entry.as_deref().unwrap_or("").trim().is_empty() {
        return Err("script tool requires entry: ./run.sh".into());
    }
    // Soft-check entry exists; missing entry is shown at run time.
    if let Some(entry) = &tool.entry {
        if let Ok(path) = resolve_entry(tool, entry) {
            let _ = path;
        } else if let Ok(dir) = tool_dir(tool) {
            let p = dir.join(entry);
            if !p.exists() {
                eprintln!(
                    "quickbar: script tool `{}` entry missing at load: {}",
                    tool.id,
                    p.display()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{Tool, ToolType};
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn write_exec(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }

    fn sample_tool(dir: &Path, runtime: ScriptRuntime, entry: &str) -> Tool {
        Tool {
            id: "demo".into(),
            name: "Demo".into(),
            group: None,
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![],
            status: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: Some(dir.join("tool.yaml")),
            source: Default::default(),
            runtime: Some(runtime),
            entry: Some(entry.into()),
            permissions: None,
            timeout: Some(5),
        }
    }

    #[test]
    fn deno_flags_allow_all() {
        let p = ScriptPermissions {
            allow_all: true,
            ..Default::default()
        };
        assert_eq!(deno_allow_flags(Some(&p)), vec!["--allow-all".to_string()]);
    }

    #[test]
    fn deno_flags_mapped_lists() {
        let p = ScriptPermissions {
            allow_all: false,
            read: vec![".".into(), "/tmp".into()],
            write: vec![],
            net: vec!["api.example.com".into()],
            env: vec!["".into()], // bare --allow-env
            run: vec![],
        };
        let flags = deno_allow_flags(Some(&p));
        assert!(flags.iter().any(|f| f.starts_with("--allow-read=")));
        assert!(flags.iter().any(|f| f == "--allow-env"));
        assert!(flags.iter().any(|f| f.starts_with("--allow-net=")));
        assert!(!flags.iter().any(|f| f.contains("allow-write")));
        assert!(!flags.iter().any(|f| f == "--allow-all"));
    }

    #[test]
    fn deno_flags_none_when_undeclared() {
        assert!(deno_allow_flags(None).is_empty());
        assert!(deno_allow_flags(Some(&ScriptPermissions::default())).is_empty());
    }

    #[test]
    fn bash_success_and_json() {
        let dir = std::env::temp_dir().join(format!("qb-script-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        write_exec(
            &dir.join("run.sh"),
            "#!/bin/bash\necho '{\"ok\":true,\"message\":\"hello\"}'\n",
        );
        let tool = sample_tool(&dir, ScriptRuntime::Bash, "./run.sh");
        let action = ToolAction {
            id: "go".into(),
            label: "Go".into(),
            command: None,
            path: None,
            url: None,
            app: None,
            model: None,
            args: vec![],
            confirm: false,
            readonly: false,
            timeout: None,
        
            description: None,
            keywords: vec![],
            aliases: vec![],
};
        let result = run_action(&tool, &action).expect("run");
        assert!(result.ok);
        assert_eq!(result.message, "hello");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bash_failure_uses_stderr() {
        let dir = std::env::temp_dir().join(format!("qb-script-fail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        write_exec(
            &dir.join("run.sh"),
            "#!/bin/bash\necho boom >&2\nexit 2\n",
        );
        let tool = sample_tool(&dir, ScriptRuntime::Bash, "./run.sh");
        let action = ToolAction {
            id: "go".into(),
            label: "Go".into(),
            command: None,
            path: None,
            url: None,
            app: None,
            model: None,
            args: vec![],
            confirm: false,
            readonly: false,
            timeout: None,
        
            description: None,
            keywords: vec![],
            aliases: vec![],
};
        let err = run_action(&tool, &action).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("boom") || msg.contains("exit 2"), "{msg}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bash_timeout() {
        let dir = std::env::temp_dir().join(format!("qb-script-to-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        write_exec(&dir.join("run.sh"), "#!/bin/bash\nsleep 5\n");
        let mut tool = sample_tool(&dir, ScriptRuntime::Bash, "./run.sh");
        tool.timeout = Some(1);
        let action = ToolAction {
            id: "go".into(),
            label: "Go".into(),
            command: None,
            path: None,
            url: None,
            app: None,
            model: None,
            args: vec![],
            confirm: false,
            readonly: false,
            timeout: Some(1),
        
            description: None,
            keywords: vec![],
            aliases: vec![],
};
        let err = run_action(&tool, &action).unwrap_err();
        assert!(err.to_string().contains("timed out"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_entry_rejects_dotdot() {
        let dir = std::env::temp_dir().join(format!("qb-script-dd-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let tool = sample_tool(&dir, ScriptRuntime::Bash, "../x.sh");
        assert!(resolve_entry(&tool, "../x.sh").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_example_hello_bash_runs() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo = ["../tools", "../../tools"]
            .iter()
            .map(|rel| manifest.join(rel).join("examples/hello-bash"))
            .find(|p| p.join("tool.yaml").is_file());
        let Some(repo) = repo else {
            eprintln!("skip: example hello-bash missing");
            return;
        };
        let (tools, _) =
            crate::core::registry::load_tools_from_dir_ex(repo.parent().unwrap(), true).unwrap();
        let tool = tools
            .iter()
            .find(|t| t.id == "hello-bash")
            .expect("hello-bash loaded from examples parent");
        assert_eq!(tool.runtime, Some(ScriptRuntime::Bash));
        let action = tool.actions.iter().find(|a| a.id == "run").unwrap();
        let result = run_action(tool, action).expect("run hello-bash");
        assert!(result.ok);
        assert!(result.message.contains("hello from bash"), "{}", result.message);

        let fail = tool.actions.iter().find(|a| a.id == "fail").unwrap();
        assert!(run_action(tool, fail).is_err());
    }
}
