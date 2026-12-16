use super::model::{load_tool_file, which_bin, ActionDoc, PermissionsDoc, ToolDoc};
use super::validate::validate_path;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Clone)]
pub struct TestOptions {
    pub action: Option<String>,
    pub all_actions: bool,
    pub yes: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub ok: bool,
    pub tool_id: String,
    pub action_id: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub available_actions: Vec<String>,
}

pub fn test_tool(path: &Path, opts: &TestOptions) -> Result<Vec<TestResult>, String> {
    // Prefer directory containing tool.yaml
    let yaml = resolve_primary_yaml(path)?;
    let report = validate_path(&yaml)?;
    if !report.ok {
        let msg = report
            .errors
            .iter()
            .map(|e| format!("{}: {}", e.path, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("validate failed: {msg}"));
    }

    let tool = load_tool_file(&yaml).map_err(|e| format!("{}: {}", e.path, e.message))?;
    if !tool.is_script() {
        return Err(format!(
            "quickbar test currently supports script tools only (got type={})",
            tool.tool_type
        ));
    }

    let available: Vec<String> = tool.actions.iter().map(|a| a.id.clone()).collect();
    if available.is_empty() {
        return Err("tool has no actions".into());
    }

    let actions: Vec<&ActionDoc> = if opts.all_actions {
        tool.actions.iter().collect()
    } else if let Some(id) = &opts.action {
        let a = tool
            .actions
            .iter()
            .find(|a| a.id == *id)
            .ok_or_else(|| {
                format!(
                    "action `{id}` not found; available: {}",
                    available.join(", ")
                )
            })?;
        vec![a]
    } else {
        // First non-confirm action, else first.
        let a = tool
            .actions
            .iter()
            .find(|a| !a.confirm)
            .unwrap_or(&tool.actions[0]);
        vec![a]
    };

    let mut results = Vec::new();
    for action in actions {
        if action.confirm && !opts.yes {
            results.push(TestResult {
                ok: false,
                tool_id: tool.id.clone(),
                action_id: action.id.clone(),
                message: format!(
                    "action `{}` requires confirm; pass --yes to run",
                    action.id
                ),
                output: None,
                error: Some("confirm required".into()),
                exit_code: None,
                duration_ms: 0,
                available_actions: available.clone(),
            });
            continue;
        }
        results.push(run_one(&tool, action, &available));
    }
    Ok(results)
}

fn resolve_primary_yaml(path: &Path) -> Result<PathBuf, String> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let nested = path.join("tool.yaml");
    if nested.is_file() {
        return Ok(nested);
    }
    let yamls = super::model::find_tool_yamls(path)?;
    yamls
        .into_iter()
        .next()
        .ok_or_else(|| format!("no tool.yaml under {}", path.display()))
}

fn run_one(tool: &ToolDoc, action: &ActionDoc, available: &[String]) -> TestResult {
    let start = Instant::now();
    match run_script(tool, action) {
        Ok((code, stdout, stderr)) => {
            let duration_ms = start.elapsed().as_millis() as u64;
            let interpreted = interpret(&tool.id, &action.id, code, &stdout, &stderr);
            match interpreted {
                Ok(message) => TestResult {
                    ok: true,
                    tool_id: tool.id.clone(),
                    action_id: action.id.clone(),
                    message: message.clone(),
                    output: Some(if stdout.trim().is_empty() {
                        message
                    } else {
                        stdout
                    }),
                    error: None,
                    exit_code: Some(code),
                    duration_ms,
                    available_actions: available.to_vec(),
                },
                Err(err) => TestResult {
                    ok: false,
                    tool_id: tool.id.clone(),
                    action_id: action.id.clone(),
                    message: err.clone(),
                    output: if stdout.trim().is_empty() {
                        None
                    } else {
                        Some(stdout)
                    },
                    error: Some(if stderr.trim().is_empty() {
                        err
                    } else {
                        stderr.trim().to_string()
                    }),
                    exit_code: Some(code),
                    duration_ms,
                    available_actions: available.to_vec(),
                },
            }
        }
        Err(e) => TestResult {
            ok: false,
            tool_id: tool.id.clone(),
            action_id: action.id.clone(),
            message: e.clone(),
            output: None,
            error: Some(e),
            exit_code: None,
            duration_ms: start.elapsed().as_millis() as u64,
            available_actions: available.to_vec(),
        },
    }
}

fn run_script(
    tool: &ToolDoc,
    action: &ActionDoc,
) -> Result<(i32, String, String), String> {
    let runtime = tool
        .runtime_kind()
        .ok_or_else(|| "missing runtime".to_string())?
        .to_ascii_lowercase();
    let entry_rel = tool
        .entry
        .as_deref()
        .ok_or_else(|| "missing entry".to_string())?;
    let dir = tool
        .tool_dir()
        .ok_or_else(|| "missing tool dir".to_string())?;
    let entry = resolve_entry(&dir, entry_rel)?;
    let timeout = Duration::from_secs(
        action
            .timeout
            .or(tool.timeout)
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .max(1),
    );

    let mut cmd = build_command(&runtime, &entry, tool.permissions.as_ref())?;
    for a in &action.args {
        cmd.arg(a);
    }
    cmd.current_dir(&dir)
        .env("QUICKBAR_TOOL_ID", &tool.id)
        .env("QUICKBAR_TOOL_DIR", dir.as_os_str())
        .env("QUICKBAR_ACTION_ID", &action.id)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(src) = &tool.source_path {
        cmd.env("QUICKBAR_TOOL_YAML", src.as_os_str());
    }

    run_with_timeout(cmd, timeout)
}

fn resolve_entry(dir: &Path, entry: &str) -> Result<PathBuf, String> {
    let raw = entry.trim();
    if raw.contains("..") {
        return Err(format!("entry must not contain '..': {raw}"));
    }
    let path = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        dir.join(raw)
    };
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
        return Err(format!(
            "entry directory has no index script: {}",
            path.display()
        ));
    }
    if !path.is_file() {
        return Err(format!("script entry not found: {}", path.display()));
    }
    Ok(path)
}

fn build_command(
    runtime: &str,
    entry: &Path,
    perms: Option<&PermissionsDoc>,
) -> Result<Command, String> {
    match runtime {
        "bash" => {
            let bash = which_bin("bash")
                .or_else(|| {
                    let p = PathBuf::from("/bin/bash");
                    p.is_file().then_some(p)
                })
                .ok_or_else(|| "bash not found".to_string())?;
            let mut c = Command::new(bash);
            c.arg(entry);
            Ok(c)
        }
        "node" => {
            let node = which_bin("node").ok_or_else(|| "node not found".to_string())?;
            let mut c = Command::new(node);
            c.arg(entry);
            Ok(c)
        }
        "deno" => {
            let deno = which_bin("deno").ok_or_else(|| "deno not found".to_string())?;
            let mut c = Command::new(deno);
            c.arg("run");
            c.arg("--no-prompt");
            for flag in deno_allow_flags(perms) {
                c.arg(flag);
            }
            c.arg(entry);
            Ok(c)
        }
        other => Err(format!("unsupported runtime `{other}`")),
    }
}

fn deno_allow_flags(perms: Option<&PermissionsDoc>) -> Vec<String> {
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

fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<(i32, String, String), String> {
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

    let child = cmd
        .spawn()
        .map_err(|e| format!("spawn failed: {e}"))?;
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
        Ok(Err(e)) => Err(format!("wait failed: {e}")),
        Err(_) => {
            #[cfg(unix)]
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
            let _ = rx.recv_timeout(Duration::from_secs(2));
            Err(format!(
                "script timed out after {}s",
                timeout.as_secs()
            ))
        }
    }
}

fn interpret(
    _tool_id: &str,
    _action_id: &str,
    code: i32,
    stdout: &str,
    stderr: &str,
) -> Result<String, String> {
    let stdout_trim = stdout.trim();
    let stderr_trim = stderr.trim();

    if !stdout_trim.is_empty() {
        if let Ok(j) = serde_json::from_str::<Value>(stdout_trim) {
            if j.get("ok").is_some() || j.get("message").is_some() {
                let message = j
                    .get("message")
                    .or_else(|| j.get("output"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(stdout_trim)
                    .to_string();
                let ok = j.get("ok").and_then(|v| v.as_bool()).unwrap_or(code == 0);
                if ok && code == 0 {
                    return Ok(message);
                }
                return Err(if message.is_empty() {
                    format!("script reported ok:false (exit {code})")
                } else {
                    message
                });
            }
        }
    }

    if code == 0 {
        return Ok(if stdout_trim.is_empty() {
            "ok".into()
        } else {
            stdout_trim.to_string()
        });
    }

    let last_err = stderr_trim
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string();
    Err(if last_err.is_empty() {
        if stdout_trim.is_empty() {
            format!("exit {code}")
        } else {
            stdout_trim.to_string()
        }
    } else {
        last_err
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn tool_dir(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("qb-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn write_bash_tool(dir: &Path, timeout: u64, body: &str) {
        fs::write(
            dir.join("tool.yaml"),
            format!(
                "id: t\nname: T\ntype: script\nruntime: bash\nentry: ./run.sh\ntimeout: {timeout}\nactions:\n  - id: run\n    label: Run\n  - id: boom\n    label: Boom\n    confirm: true\n"
            ),
        )
        .unwrap();
        let sh = dir.join("run.sh");
        fs::write(&sh, body).unwrap();
        let mut p = fs::metadata(&sh).unwrap().permissions();
        p.set_mode(0o755);
        fs::set_permissions(&sh, p).unwrap();
    }

    #[test]
    fn test_success() {
        let dir = tool_dir("ok");
        write_bash_tool(&dir, 10, "#!/bin/bash\necho hello-test\n");
        let results = test_tool(
            &dir,
            &TestOptions {
                action: None,
                all_actions: false,
                yes: false,
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].ok, "{:?}", results[0]);
        assert!(results[0].message.contains("hello-test"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_failure_exit() {
        let dir = tool_dir("fail");
        write_bash_tool(&dir, 10, "#!/bin/bash\necho nope >&2\nexit 2\n");
        let results = test_tool(
            &dir,
            &TestOptions {
                action: Some("run".into()),
                all_actions: false,
                yes: false,
            },
        )
        .unwrap();
        assert!(!results[0].ok);
        assert_eq!(results[0].exit_code, Some(2));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_timeout() {
        let dir = tool_dir("to");
        write_bash_tool(&dir, 1, "#!/bin/bash\nsleep 30\n");
        let results = test_tool(
            &dir,
            &TestOptions {
                action: Some("run".into()),
                all_actions: false,
                yes: false,
            },
        )
        .unwrap();
        assert!(!results[0].ok);
        assert!(
            results[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("timed out")
                || results[0].message.contains("timed out"),
            "{:?}",
            results[0]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn confirm_requires_yes() {
        let dir = tool_dir("cfm");
        write_bash_tool(&dir, 10, "#!/bin/bash\necho ok\n");
        let results = test_tool(
            &dir,
            &TestOptions {
                action: Some("boom".into()),
                all_actions: false,
                yes: false,
            },
        )
        .unwrap();
        assert!(!results[0].ok);
        assert!(results[0].message.contains("confirm"));
        let _ = fs::remove_dir_all(&dir);
    }
}
