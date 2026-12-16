//! Thin Quickbar CLI — talks to the tray daemon over a Unix domain socket.
mod client;
mod paths;
mod scaffold;
mod tooldev;

use clap::{Parser, Subcommand};
use client::{ensure_daemon, try_daemon, ApiClient, ApiError};
use scaffold::{default_tools_dir, print_templates, scaffold, templates_json, RuntimeKind, ScaffoldRequest};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;
use tooldev::{
    build_ai_guide, install_tool, print_ai_guide, test_tool, tool_json_schema, uninstall_tool,
    validate_path, InstallTarget, TestOptions,
};

#[derive(Parser, Debug)]
#[command(
    name = "quickbar",
    version,
    about = "Quickbar CLI — thin client for the tray daemon"
)]
struct Cli {
    #[arg(long, global = true)]
    json: bool,

    /// Override data directory (QUICKBAR_DATA / runtime.json / socket)
    #[arg(long, global = true)]
    data_dir: Option<String>,

    /// Do not auto-launch the tray app if the daemon is down
    #[arg(long, global = true)]
    no_spawn: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    List,
    Status { tool: Option<String> },
    Models {
        #[arg(default_value = "splash")]
        tool: String,
    },
    Run {
        tool: String,
        action: String,
        model: Option<String>,
        /// Skip confirm prompts for actions with `confirm: true`
        #[arg(long)]
        yes: bool,
    },
    Pin { tool: String },
    Unpin { tool: String },
    Move {
        tool: String,
        direction: String,
    },
    Stats {
        #[arg(long)]
        clear: bool,
    },
    Prefs,
    /// Get/set Splash path overrides (shared preferences.json)
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    /// Diagnose Splash/Homebrew/paths/daemon
    Doctor,
    /// Dependency status / install
    Deps {
        #[command(subcommand)]
        action: DepsCmd,
    },
    /// Detect / configure pi coding agent Splash provider
    Pi {
        #[command(subcommand)]
        action: PiCmd,
    },
    Autostart {
        /// status | on | off
        action: String,
    },
    /// Appearance theme: status (default) | follow | light | dark
    Theme {
        /// follow_system|follow|light|dark — omit to show current preference
        action: Option<String>,
    },
    /// Show daemon socket path / pid
    Daemon,
    /// Open / list local log files
    Logs {
        #[command(subcommand)]
        action: LogsCmd,
    },
    /// Scaffold a new script plugin under ~/.quickbar/tools (or --dir)
    New {
        /// Tool id / folder name (letters, digits, `_`, `-`)
        name: Option<String>,
        /// Script runtime: bash | node | deno
        #[arg(long, value_name = "bash|node|deno")]
        runtime: Option<String>,
        /// Parent tools directory (default: QUICKBAR_USER_TOOLS or ~/.quickbar/tools)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Overwrite an existing tool directory
        #[arg(long)]
        force: bool,
        /// List available script templates and exit
        #[arg(long)]
        list_templates: bool,
    },
    /// Show recent action audit records (JSONL under data dir)
    Audit {
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[command(subcommand)]
        action: Option<AuditCmd>,
    },
    /// Daemon health / action counters / log paths
    Metrics,
    /// Declared script permissions per tool
    Permissions,
    /// AI / agent authoring guide (schema, protocol, runtimes, dirs)
    AiGuide,
    /// Emit tool.yaml JSON Schema
    Schema,
    /// Validate tool.yaml or a tool directory
    Validate {
        path: PathBuf,
    },
    /// Run a tool from a directory without installing
    Test {
        path: PathBuf,
        /// Action id (default: first non-confirm action)
        action: Option<String>,
        /// Same as positional action id
        #[arg(long = "action", value_name = "ID")]
        action_flag: Option<String>,
        #[arg(long)]
        all_actions: bool,
        /// Confirm confirm:true actions
        #[arg(long)]
        yes: bool,
    },
    /// Validate + copy a tool into home/data tools dir
    Install {
        path: PathBuf,
        /// home | data | <path> (default home → ~/.quickbar/tools)
        #[arg(long, default_value = "home")]
        dir: String,
        #[arg(long)]
        force: bool,
    },
    /// Remove a user extension tool (home/data only; never builtin)
    Uninstall {
        id: String,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
enum AuditCmd {
    /// Delete audit.jsonl (+ rotated backups)
    Clear,
}

#[derive(Subcommand, Debug)]
enum ConfigCmd {
    /// Show effective models_root / draft_root and sources
    Get,
    /// Set a key (splash-models-root | splash-draft-root)
    Set {
        key: String,
        value: String,
    },
    /// Clear a key so env/YAML defaults apply again
    Unset {
        key: String,
    },
}

#[derive(Subcommand, Debug)]
enum DepsCmd {
    /// Show Splash / Homebrew detection
    Status,
    /// Install a dependency (splash / brew / node / deno via brew when needed)
    Install {
        /// Package name: splash | brew | node | deno
        package: String,
    },
}

#[derive(Subcommand, Debug)]
enum PiCmd {
    /// Show pi binary + models.json / splash provider status
    Status,
    /// Write/update providers.splash from discovered Splash models
    Configure,
}

#[derive(Subcommand, Debug)]
enum LogsCmd {
    /// List /tmp/splash-*.log (optionally open the newest in Finder)
    Splash {
        /// Open the newest log with the system default app / Finder
        #[arg(long)]
        open: bool,
    },
}

fn list_splash_logs() -> Vec<String> {
    let mut logs: Vec<_> = std::fs::read_dir("/tmp")
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("splash-") && n.ends_with(".log"))
                .unwrap_or(false)
        })
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    logs.sort();
    logs
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(dir) = &cli.data_dir {
        std::env::set_var("QUICKBAR_DATA", dir);
    }

    // Prefs path does not need the daemon.
    if matches!(cli.command, Commands::Prefs) {
        let dir = paths::resolve_data_dir();
        let prefs = dir.join("preferences.json");
        if cli.json {
            println!("{}", json!({ "data_dir": dir, "prefs": prefs }));
        } else {
            println!("data_dir  {}", dir.display());
            println!("prefs     {}", prefs.display());
        }
        return ExitCode::SUCCESS;
    }

    // Splash logs live under /tmp; no daemon required.
    if let Commands::Logs { action } = &cli.command {
        match action {
            LogsCmd::Splash { open } => {
                let logs = list_splash_logs();
                if cli.json {
                    println!("{}", json!({ "logs": logs }));
                } else if logs.is_empty() {
                    println!("(no /tmp/splash-*.log yet — start a Splash model first)");
                } else {
                    for p in &logs {
                        println!("{p}");
                    }
                }
                if *open {
                    let Some(last) = logs.last() else {
                        emit_err(&cli, "no splash log to open");
                        return ExitCode::from(1);
                    };
                    if let Err(e) = std::process::Command::new("open").arg(last).status() {
                        emit_err(&cli, &format!("open {last}: {e}"));
                        return ExitCode::from(1);
                    }
                }
                return ExitCode::SUCCESS;
            }
        }
    }

    // Scaffold writes to disk; daemon optional (best-effort reload).
    if let Commands::New {
        name,
        runtime,
        dir,
        force,
        list_templates,
    } = &cli.command
    {
        return match run_new(
            &cli,
            name.as_deref(),
            runtime.as_deref(),
            dir.as_ref(),
            *force,
            *list_templates,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                emit_err(&cli, &e);
                ExitCode::from(1)
            }
        };
    }

    // Offline tool-authoring commands (daemon optional for reload / live tool list).
    match &cli.command {
        Commands::Schema => {
            let schema = tool_json_schema();
            if cli.json {
                println!("{}", pretty(&schema));
            } else {
                println!("{}", pretty(&schema));
            }
            return ExitCode::SUCCESS;
        }
        Commands::Validate { path } => {
            return match validate_path(path) {
                Ok(report) => {
                    if cli.json {
                        println!("{}", pretty(&serde_json::to_value(&report).unwrap_or_default()));
                    } else {
                        print_validate(&report);
                    }
                    if report.ok {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(1)
                    }
                }
                Err(e) => {
                    emit_err(&cli, &e);
                    ExitCode::from(1)
                }
            };
        }
        Commands::Test {
            path,
            action,
            action_flag,
            all_actions,
            yes,
        } => {
            let action_id = action_flag.clone().or_else(|| action.clone());
            let opts = TestOptions {
                action: action_id,
                all_actions: *all_actions,
                yes: *yes,
            };
            return match test_tool(path, &opts) {
                Ok(results) => {
                    let all_ok = results.iter().all(|r| r.ok);
                    if cli.json {
                        if results.len() == 1 {
                            println!("{}", pretty(&serde_json::to_value(&results[0]).unwrap_or_default()));
                        } else {
                            println!("{}", pretty(&serde_json::to_value(&results).unwrap_or_default()));
                        }
                    } else {
                        for r in &results {
                            print_test_result(r);
                        }
                    }
                    if all_ok {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(1)
                    }
                }
                Err(e) => {
                    emit_err(&cli, &e);
                    ExitCode::from(1)
                }
            };
        }
        Commands::Install { path, dir, force } => {
            return match run_install(&cli, path, dir, *force) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    emit_err(&cli, &e);
                    ExitCode::from(1)
                }
            };
        }
        Commands::Uninstall { id, force } => {
            return match run_uninstall(&cli, id, *force) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    emit_err(&cli, &e);
                    ExitCode::from(1)
                }
            };
        }
        Commands::AiGuide => {
            return run_ai_guide(&cli);
        }
        _ => {}
    }

    let client = match ensure_daemon(!cli.no_spawn) {
        Ok(c) => c,
        Err(e) => {
            emit_err(&cli, &e.to_string());
            return ExitCode::from(1);
        }
    };

    match run_cmd(&cli, &client) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            emit_err(&cli, &e.to_string());
            ExitCode::from(3)
        }
    }
}

fn run_cmd(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    match &cli.command {
        Commands::List => {
            let v = client.call("list_tools", json!({}))?;
            let load_errors = client
                .call("load_errors", json!({}))
                .unwrap_or_else(|_| json!([]));
            if cli.json {
                println!(
                    "{}",
                    pretty(&json!({
                        "tools": v,
                        "loadErrors": load_errors,
                    }))
                );
            } else {
                print_tools(&v);
                print_load_errors(&load_errors);
            }
        }
        Commands::Status { tool } => {
            let params = match tool {
                Some(id) => json!({ "tool": id }),
                None => json!({}),
            };
            let v = client.call("status", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_status(&v);
            }
        }
        Commands::Models { tool } => {
            let v = client.call("models", json!({ "tool": tool }))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_models(&v);
            }
        }
        Commands::Run {
            tool,
            action,
            model,
            yes,
        } => {
            let mut confirmed = *yes;
            if !confirmed {
                // Prompt when daemon reports requires_confirm / confirm / dangerous perms.
                // Declining still calls daemon with confirmed=false so audit records "denied".
                if let Ok(list) = client.call("list_tools", json!({})) {
                    if let Some(arr) = list.as_array() {
                        if let Some(t) = arr.iter().find(|t| {
                            t.get("id").and_then(|x| x.as_str()) == Some(tool.as_str())
                        }) {
                            let need = t
                                .get("actions")
                                .and_then(|a| a.as_array())
                                .and_then(|actions| {
                                    actions.iter().find(|a| {
                                        a.get("id").and_then(|x| x.as_str())
                                            == Some(action.as_str())
                                    })
                                })
                                .map(|a| {
                                    a.get("requires_confirm")
                                        .and_then(|c| c.as_bool())
                                        .unwrap_or(false)
                                        || a.get("confirm")
                                            .and_then(|c| c.as_bool())
                                            .unwrap_or(false)
                                })
                                .unwrap_or(false)
                                || (t
                                    .get("dangerous_permissions")
                                    .and_then(|c| c.as_bool())
                                    .unwrap_or(false)
                                    && !t
                                        .get("permissions_acked")
                                        .and_then(|c| c.as_bool())
                                        .unwrap_or(false));
                            if need {
                                use std::io::IsTerminal;
                                if std::io::stdin().is_terminal() {
                                    eprint!("confirm run {tool}/{action}? [y/N] ");
                                    let mut line = String::new();
                                    let _ = std::io::stdin().read_line(&mut line);
                                    let ans = line.trim().to_ascii_lowercase();
                                    confirmed = ans == "y" || ans == "yes";
                                } else {
                                    confirmed = false;
                                }
                            } else {
                                confirmed = true;
                            }
                        } else {
                            confirmed = true;
                        }
                    } else {
                        confirmed = true;
                    }
                } else {
                    confirmed = true;
                }
            }
            let params = json!({
                "tool": tool,
                "action": action,
                "model": model,
                "confirmed": confirmed,
                "source": "cli",
            });
            let v = client.call("run", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                let msg = v
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("ok");
                println!("{msg}");
            }
        }
        Commands::Pin { tool } => {
            let v = client.call("pin", json!({ "tool": tool }))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("pinned {tool}");
                print_tools(&v);
            }
        }
        Commands::Unpin { tool } => {
            let v = client.call("unpin", json!({ "tool": tool }))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("unpinned {tool}");
                print_tools(&v);
            }
        }
        Commands::Move { tool, direction } => {
            let v = client.call(
                "move",
                json!({ "tool": tool, "direction": direction }),
            )?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("moved {tool} {direction}");
                print_tools(&v);
            }
        }
        Commands::Stats { clear } => {
            if *clear {
                let v = client.call("stats_clear", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    println!("usage stats cleared");
                }
            } else {
                let v = client.call("stats", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_stats(&v);
                }
            }
        }
        Commands::Config { action } => match action {
            ConfigCmd::Get => {
                let v = client.call("config_get", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_config(&v);
                }
            }
            ConfigCmd::Set { key, value } => {
                let v = client.call("config_set", json!({ "key": key, "value": value }))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    println!("set {key}");
                    print_config(&v);
                }
            }
            ConfigCmd::Unset { key } => {
                let v = client.call("config_unset", json!({ "key": key }))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    println!("unset {key}");
                    print_config(&v);
                }
            }
        },
        Commands::Doctor => {
            let v = client.call("doctor", json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_doctor(&v);
            }
        }
        Commands::Deps { action } => match action {
            DepsCmd::Status => {
                let v = client.call("deps_status", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_deps(&v);
                }
            }
            DepsCmd::Install { package } => {
                if package != "splash" {
                    return Err(ApiError::Message(format!(
                        "unsupported package `{package}` (only splash)"
                    )));
                }
                eprintln!("installing splash via brew install incoai/tap/splash…");
                let v = client.call("deps_install", json!({ "package": "splash" }))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                    let msg = v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or(if ok { "ok" } else { "failed" });
                    if ok {
                        println!("{msg}");
                    } else {
                        eprintln!("error: {msg}");
                    }
                    if let Some(tail) = v.get("outputTail").and_then(|x| x.as_str()) {
                        if !tail.is_empty() {
                            eprintln!("--- brew output (tail) ---\n{tail}");
                        }
                    }
                    if let Some(deps) = v.get("deps") {
                        print_deps(deps);
                    }
                    if !ok {
                        return Err(ApiError::Message(msg.to_string()));
                    }
                }
            }
        },
        Commands::Pi { action } => match action {
            PiCmd::Status => {
                let v = client.call("pi_status", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_pi_status(&v);
                }
            }
            PiCmd::Configure => {
                let v = client.call("pi_configure", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_pi_configure(&v)?;
                }
            }
        },
        Commands::Autostart { action } => {
            let st = match action.as_str() {
                "status" => client.call("autostart_get", json!({}))?,
                "on" | "enable" => {
                    client.call("autostart_set", json!({ "enabled": true }))?
                }
                "off" | "disable" => {
                    client.call("autostart_set", json!({ "enabled": false }))?
                }
                other => {
                    return Err(ApiError::Message(format!(
                        "autostart action must be status|on|off, got {other}"
                    )));
                }
            };
            if cli.json {
                println!("{}", pretty(&st));
            } else {
                let on = st.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false);
                let path = st
                    .get("app_path")
                    .and_then(|p| p.as_str())
                    .unwrap_or("?");
                println!(
                    "autostart {}  app={path}",
                    if on { "on" } else { "off" }
                );
            }
        }
        Commands::Theme { action } => {
            let st = match action.as_deref().unwrap_or("status") {
                "status" | "get" | "show" => client.call("theme_get", json!({}))?,
                "follow" | "follow_system" | "system" | "auto" => {
                    client.call("theme_set", json!({ "preference": "follow_system" }))?
                }
                "light" => client.call("theme_set", json!({ "preference": "light" }))?,
                "dark" => client.call("theme_set", json!({ "preference": "dark" }))?,
                other => {
                    return Err(ApiError::Message(format!(
                        "theme action must be status|follow|light|dark, got {other}"
                    )));
                }
            };
            if cli.json {
                println!("{}", pretty(&st));
            } else {
                let pref = st
                    .get("preferenceId")
                    .or_else(|| st.get("preference_id"))
                    .or_else(|| st.get("preference"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("?");
                println!("theme {pref}");
            }
        }
        Commands::Daemon => {
            let info = client.info();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(info).unwrap());
            } else {
                println!("socket  {}", info.socket);
                println!("pid     {}", info.pid);
            }
        }
        Commands::Audit { limit, action } => match action {
            Some(AuditCmd::Clear) => {
                let v = client.call("audit_clear", json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    println!("audit cleared");
                }
            }
            None => {
                let v = client.call("audit", json!({ "limit": limit }))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_audit(&v);
                }
            }
        },
        Commands::Metrics => {
            let v = client.call("metrics", json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_metrics(&v);
            }
        }
        Commands::Permissions => {
            let v = client.call("permissions", json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_permissions(&v);
            }
        }
        Commands::Prefs
        | Commands::Logs { .. }
        | Commands::New { .. }
        | Commands::Schema
        | Commands::Validate { .. }
        | Commands::Test { .. }
        | Commands::Install { .. }
        | Commands::Uninstall { .. }
        | Commands::AiGuide => unreachable!(),
    }
    Ok(())
}

fn print_audit(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    if arr.is_empty() {
        println!("(no audit records)");
        return;
    }
    for row in arr {
        let ts = row.get("ts_end").or_else(|| row.get("ts_start")).unwrap_or(&Value::Null);
        let tool = row.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let action = row.get("action_id").and_then(|x| x.as_str()).unwrap_or("?");
        let outcome = row.get("outcome").and_then(|x| x.as_str()).unwrap_or("?");
        let source = row.get("source").and_then(|x| x.as_str()).unwrap_or("?");
        let ms = row.get("duration_ms").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("{ts}  {source:5}  {outcome:7}  {tool}/{action}  {ms}ms");
        if let Some(err) = row.get("error").and_then(|e| e.as_str()) {
            println!("         error: {err}");
        }
    }
}

fn print_metrics(v: &Value) {
    println!(
        "pid {}  uptime {}s  tools {}",
        v.get("pid").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("uptime_secs").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("tool_count").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    println!(
        "actions  ok={} fail={} denied={}",
        v.get("actions_ok").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("actions_fail").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("actions_denied").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    if let Some(p) = v.get("audit_path").and_then(|x| x.as_str()) {
        let n = v.get("audit_bytes").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("audit   {p}  ({n} bytes)");
    }
    if let Some(p) = v.get("daemon_log_path").and_then(|x| x.as_str()) {
        let n = v.get("daemon_log_bytes").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("log     {p}  ({n} bytes)");
    }
    if let Some(p) = v.get("socket").and_then(|x| x.as_str()) {
        println!("socket  {p}");
    }
}

fn print_permissions(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for row in arr {
        let id = row.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let rt = row
            .get("runtime")
            .and_then(|x| x.as_str())
            .unwrap_or("-");
        let danger = row
            .get("dangerous")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let acked = row.get("acked").and_then(|x| x.as_bool()).unwrap_or(false);
        let perms = row
            .get("permissions")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let flag = if danger {
            if acked {
                "danger:acked"
            } else {
                "danger:need-confirm"
            }
        } else {
            "ok"
        };
        println!("{id:16}  runtime={rt:5}  {flag}  {perms}");
    }
}

fn run_new(
    cli: &Cli,
    name: Option<&str>,
    runtime: Option<&str>,
    dir: Option<&PathBuf>,
    force: bool,
    list_templates: bool,
) -> Result<(), String> {
    if list_templates {
        if cli.json {
            println!("{}", pretty(&templates_json()));
        } else {
            print_templates();
        }
        return Ok(());
    }

    let name = name.ok_or_else(|| {
        "missing <name> (or pass --list-templates). Example: quickbar new my-tool --runtime bash"
            .to_string()
    })?;
    let runtime_s = runtime.ok_or_else(|| {
        "missing --runtime bash|node|deno (or pass --list-templates)".to_string()
    })?;
    let runtime = RuntimeKind::parse(runtime_s)?;
    let parent = dir.cloned().unwrap_or_else(default_tools_dir);

    let result = scaffold(&ScaffoldRequest {
        name: name.to_string(),
        runtime,
        parent_dir: parent,
        force,
    })?;

    let mut reloaded = false;
    let mut reload_error: Option<String> = None;
    if let Some(client) = try_daemon() {
        match client.call("reload", json!({})) {
            Ok(_) => reloaded = true,
            Err(e) => reload_error = Some(e.to_string()),
        }
    }

    if cli.json {
        println!(
            "{}",
            pretty(&json!({
                "ok": true,
                "tool_id": result.tool_id,
                "tool_dir": result.tool_dir,
                "runtime": result.runtime.as_str(),
                "entry": result.entry,
                "yaml": result.yaml_path,
                "script": result.script_path,
                "action": result.action_id,
                "reloaded": reloaded,
                "reload_error": reload_error,
                "run": format!("quickbar run {} {} --yes", result.tool_id, result.action_id),
            }))
        );
    } else {
        println!("created script plugin `{}`", result.tool_id);
        println!("  dir     {}", result.tool_dir.display());
        println!("  runtime {}", result.runtime.as_str());
        println!("  entry   {}", result.entry);
        println!("  edit    {}", result.yaml_path.display());
        println!(
            "  run     quickbar run {} {} --yes",
            result.tool_id, result.action_id
        );
        if reloaded {
            println!("  reload  daemon registry refreshed");
        } else if let Some(err) = reload_error {
            println!("  reload  failed: {err} (restart Quickbar or wait for file watcher)");
        } else {
            println!("  reload  daemon not running (start Quickbar to pick up the tool)");
        }
    }
    Ok(())
}

fn print_config(v: &Value) {
    let models = v.get("splash_models_root");
    let draft = v.get("splash_draft_root");
    let mv = models
        .and_then(|m| m.get("value"))
        .and_then(|x| x.as_str())
        .unwrap_or("(unset)");
    let ms = models
        .and_then(|m| m.get("source"))
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    let dv = draft
        .and_then(|m| m.get("value"))
        .and_then(|x| x.as_str())
        .unwrap_or("(unset)");
    let ds = draft
        .and_then(|m| m.get("source"))
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    println!("splash-models-root  {mv}  [{ms}]");
    println!("splash-draft-root   {dv}  [{ds}]");
    if let Some(p) = v.get("prefs_path").and_then(|x| x.as_str()) {
        println!("prefs               {p}");
    }
    let bin_ok = v
        .get("binary_found")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let bin = v.get("binary").and_then(|x| x.as_str()).unwrap_or("(missing)");
    println!(
        "splash binary       {}{}",
        bin,
        if bin_ok { "" } else { "  ← 设置里安装 / brew install incoai/tap/splash" }
    );
}

fn print_probe(label: &str, v: &Value) {
    let found = v.get("found").and_then(|x| x.as_bool()).unwrap_or(false);
    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("-");
    let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("-");
    if found {
        println!("{label:<10} ok  path={path}  version={ver}");
    } else {
        println!("{label:<10} MISSING");
    }
}

fn print_deps(v: &Value) {
    if let Some(s) = v.get("splash") {
        print_probe("splash", s);
    }
    if let Some(b) = v.get("brew") {
        print_probe("brew", b);
    }
    if let Some(n) = v.get("node") {
        print_probe("node", n);
    }
    if let Some(d) = v.get("deno") {
        print_probe("deno", d);
    }
    if !v
        .get("node")
        .and_then(|n| n.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        let cmd = v
            .get("nodeInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install node");
        println!("node hint   {cmd}");
    }
    if !v
        .get("deno")
        .and_then(|d| d.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        let cmd = v
            .get("denoInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install deno");
        println!("deno hint   {cmd}");
    }
    let splash_ok = v
        .get("splash")
        .and_then(|s| s.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if !splash_ok {
        let cmd = v
            .get("splashInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install incoai/tap/splash");
        println!("splash hint  {cmd}");
    }
    if let Some(plat) = v.get("platform") {
        let arch = plat.get("arch").and_then(|x| x.as_str()).unwrap_or("?");
        let ver = plat
            .get("osVersion")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let ok = plat
            .get("splashBrewSupported")
            .and_then(|x| x.as_bool())
            .unwrap_or(true);
        println!("platform   {arch}  macos={ver}  brew_splash={}", if ok { "ok" } else { "unsupported" });
        if let Some(b) = plat.get("splashBrewBlocker").and_then(|x| x.as_str()) {
            println!("platform!  {b}");
        }
    }
    if !v
        .get("brew")
        .and_then(|b| b.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        if let Some(url) = v.get("brewInstallUrl").and_then(|x| x.as_str()) {
            println!("brew hint  install Homebrew: {url}");
        }
    }
}

fn print_pi_status(v: &Value) {
    if let Some(pi) = v.get("pi") {
        print_probe("pi", pi);
    }
    let dir = v.get("configDir").and_then(|x| x.as_str()).unwrap_or("-");
    let src = v
        .get("configDirSource")
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    let path = v.get("modelsPath").and_then(|x| x.as_str()).unwrap_or("-");
    let exists = v
        .get("modelsExists")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let configured = v
        .get("splashConfigured")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let count = v
        .get("splashModelCount")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    println!("config dir {dir}  [{src}]");
    println!(
        "models.json {}  {}",
        path,
        if exists { "exists" } else { "missing" }
    );
    println!(
        "splash      {}  models={count}",
        if configured { "configured" } else { "not configured" }
    );
    if let Some(ids) = v.get("splashModelIds").and_then(|x| x.as_array()) {
        for id in ids {
            if let Some(s) = id.as_str() {
                println!("  - {s}");
            }
        }
    }
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        eprintln!("error: {err}");
    }
    if !v
        .get("pi")
        .and_then(|p| p.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        println!("hint       未检测到 pi（~/.local/bin/pi 或 PATH）");
    }
}

fn print_pi_configure(v: &Value) -> Result<(), ApiError> {
    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
    let msg = v
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or(if ok { "ok" } else { "failed" });
    if ok {
        println!("{msg}");
    } else {
        eprintln!("error: {msg}");
    }
    if let Some(path) = v.get("modelsPath").and_then(|x| x.as_str()) {
        println!("path       {path}");
    }
    if v.get("backedUp").and_then(|x| x.as_bool()).unwrap_or(false) {
        let bak = v
            .get("backupPath")
            .and_then(|x| x.as_str())
            .unwrap_or("(backup)");
        println!("backup     {bak}");
    }
    if let Some(ids) = v.get("modelIds").and_then(|x| x.as_array()) {
        println!("models     {}", ids.len());
        for id in ids {
            if let Some(s) = id.as_str() {
                println!("  - {s}");
            }
        }
    }
    if let Some(st) = v.get("status") {
        println!("-- status --");
        print_pi_status(st);
    }
    if !ok {
        return Err(ApiError::Message(msg.to_string()));
    }
    Ok(())
}

fn print_doctor(v: &Value) {
    if let Some(data) = v.get("dataDir").or_else(|| v.get("data_dir")).and_then(|x| x.as_str()) {
        println!("data_dir   {data}");
    }
    if let Some(prefs) = v.get("prefsPath").or_else(|| v.get("prefs_path")).and_then(|x| x.as_str()) {
        println!("prefs      {prefs}");
    }
    if let Some(logs) = v
        .get("splashLogs")
        .or_else(|| v.get("splash_logs"))
        .and_then(|x| x.as_array())
    {
        if logs.is_empty() {
            println!("splash_log (none)");
        } else {
            for (i, log) in logs.iter().enumerate() {
                if let Some(p) = log.as_str() {
                    println!("splash_log[{i}] {p}");
                }
            }
        }
    }
    if let Some(deps) = v.get("deps") {
        println!("== deps ==");
        print_deps(deps);
    }
    if let Some(paths) = v.get("paths") {
        println!("== paths ==");
        let mr = paths.get("modelsRoot");
        let dr = paths.get("draftRoot");
        let mv = mr
            .and_then(|m| m.get("value"))
            .and_then(|x| x.as_str())
            .unwrap_or("(unset)");
        let ms = mr
            .and_then(|m| m.get("source"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let m_ok = paths
            .get("modelsRootExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let dv = dr
            .and_then(|m| m.get("value"))
            .and_then(|x| x.as_str())
            .unwrap_or("(unset)");
        let ds = dr
            .and_then(|m| m.get("source"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let d_ok = paths
            .get("draftRootExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        println!(
            "models     {mv}  [{ms}]  {}",
            if m_ok { "exists" } else { "missing" }
        );
        println!(
            "draft      {dv}  [{ds}]  {}",
            if d_ok { "exists" } else { "missing" }
        );
    }
    if let Some(t) = v.get("tools") {
        println!("== tools ==");
        if let Some(p) = t.get("priority").and_then(|x| x.as_str()) {
            println!("priority   {p}");
        }
        let builtin = t.get("builtinDir").and_then(|x| x.as_str()).unwrap_or("-");
        let b_ok = t
            .get("builtinExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let b_n = t
            .get("builtinYamlCount")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let data = t.get("dataDir").and_then(|x| x.as_str()).unwrap_or("-");
        let d_ok = t.get("dataExists").and_then(|x| x.as_bool()).unwrap_or(false);
        let d_n = t
            .get("dataYamlCount")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let home = t
            .get("homeDirDisplay")
            .or_else(|| t.get("userDirDisplay"))
            .and_then(|x| x.as_str())
            .or_else(|| t.get("homeDir").and_then(|x| x.as_str()))
            .or_else(|| t.get("userDir").and_then(|x| x.as_str()))
            .unwrap_or("-");
        let u_src = t
            .get("userDirSource")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let u_ok = t
            .get("homeExists")
            .or_else(|| t.get("userExists"))
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let u_n = t
            .get("homeYamlCount")
            .or_else(|| t.get("userYamlCount"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        println!(
            "builtin    {builtin}  {}  yaml={b_n}",
            if b_ok { "exists" } else { "missing" }
        );
        println!(
            "data       {data}  {}  yaml={d_n}",
            if d_ok { "exists" } else { "missing" }
        );
        println!(
            "home       {home}  [{u_src}]  {}  yaml={u_n}  (highest)",
            if u_ok { "exists" } else { "missing" }
        );
        if t.get("overrideOnly").and_then(|x| x.as_bool()).unwrap_or(false) {
            let ov = t
                .get("overrideDir")
                .and_then(|x| x.as_str())
                .unwrap_or("(set)");
            println!("override   QUICKBAR_TOOLS={ov}  (merge disabled)");
        }
    }
    if let Some(d) = v.get("daemon") {
        let running = d.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
        let pid = d
            .get("pid")
            .and_then(|x| x.as_u64())
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        let sock = d.get("socket").and_then(|x| x.as_str()).unwrap_or("-");
        println!("== daemon ==");
        println!(
            "daemon     {}  pid={pid}  socket={sock}",
            if running { "up" } else { "down" }
        );
    }
    if let Some(errs) = v
        .get("loadErrors")
        .or_else(|| v.get("load_errors"))
    {
        print_load_errors(errs);
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}

fn print_tools(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for t in arr {
        let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let ty = t.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let pinned = t.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false);
        let score = t.get("usage_score").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let score = if score.abs() < 1e-9 { 0.0 } else { score };
        let st = t.get("status");
        let label = st
            .and_then(|s| s.get("label"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let detail = st
            .and_then(|s| s.get("detail"))
            .and_then(|x| x.as_str())
            .map(|d| format!(" · {d}"))
            .unwrap_or_default();
        let group = t
            .get("group")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty());
        let group_s = group.map(|g| format!(" [{g}]")).unwrap_or_default();
        let pin = if pinned { "★" } else { " " };
        let source = t
            .get("source")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        println!(
            "{pin} {id}  {name}  [{ty}/{source}]{group_s}  score={score:.2}  {label}{detail}"
        );
        if let Some(actions) = t.get("actions").and_then(|a| a.as_array()) {
            for a in actions {
                let aid = a.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let al = a.get("label").and_then(|x| x.as_str()).unwrap_or("");
                println!("  - {aid}  {al}");
            }
        }
    }
}

fn print_status(v: &Value) {
    let arr = if let Some(a) = v.as_array() {
        a.clone()
    } else {
        vec![v.clone()]
    };
    for s in arr {
        let id = s.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let label = s.get("label").and_then(|x| x.as_str()).unwrap_or("");
        let released = s
            .get("weights_released")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let label = if released && label == "运行中" {
            "已休眠".to_string()
        } else {
            label.to_string()
        };
        let detail = s
            .get("detail")
            .and_then(|x| x.as_str())
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();
        let model = s
            .get("model")
            .and_then(|x| x.as_str())
            .map(|m| format!(" model={m}"))
            .unwrap_or_default();
        println!("{id}  {label}{detail}{model}");
    }
}

fn print_models(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    if arr.is_empty() {
        println!("(no models — set splash-models-root: quickbar config set splash-models-root <path>)");
    }
    for m in arr {
        let mark = if m.get("active").and_then(|x| x.as_bool()).unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let label = m.get("label").and_then(|x| x.as_str()).unwrap_or("");
        let model = m.get("model").and_then(|x| x.as_str()).unwrap_or("");
        println!("{mark} {id}  {label}  [{model}]");
    }
    println!("(* = currently running)");
}

fn print_stats(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for s in arr {
        let pin = if s.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false) {
            "★"
        } else {
            " "
        };
        let id = s.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let score = s.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let events = s.get("events").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("{pin} {id:<16} score={score:.3}  events={events}");
    }
}

fn emit_err(cli: &Cli, msg: &str) {
    if cli.json {
        eprintln!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
}

fn print_load_errors(v: &Value) {
    let Some(arr) = v.as_array() else {
        return;
    };
    if arr.is_empty() {
        return;
    }
    println!("== load errors ({}) ==", arr.len());
    for e in arr {
        let path = e.get("path").and_then(|x| x.as_str()).unwrap_or("?");
        let msg = e.get("message").and_then(|x| x.as_str()).unwrap_or("?");
        println!("  {path}: {msg}");
    }
}

fn print_validate(report: &tooldev::ValidateReport) {
    println!(
        "validate  {}  ({} file{})",
        if report.ok { "ok" } else { "FAILED" },
        report.files.len(),
        if report.files.len() == 1 { "" } else { "s" }
    );
    for f in &report.files {
        println!("  file  {f}");
    }
    for e in &report.errors {
        println!("  error  {}: {}", e.path, e.message);
    }
    for w in &report.warnings {
        println!("  warn   {}: {}", w.message, w.path);
    }
}

fn print_test_result(r: &tooldev::TestResult) {
    println!(
        "test  {}/{}  {}  ({}ms)",
        r.tool_id,
        r.action_id,
        if r.ok { "ok" } else { "FAIL" },
        r.duration_ms
    );
    if !r.message.is_empty() {
        println!("  message  {}", r.message);
    }
    if let Some(code) = r.exit_code {
        println!("  exit     {code}");
    }
    if let Some(err) = &r.error {
        if !r.ok {
            println!("  error    {err}");
        }
    }
    if !r.available_actions.is_empty() {
        println!("  actions  {}", r.available_actions.join(", "));
    }
}

fn run_ai_guide(cli: &Cli) -> ExitCode {
    let (tools, load_errors) = match try_daemon() {
        Some(client) => {
            let tools = client.call("list_tools", json!({})).ok();
            let errs = client
                .call("load_errors", json!({}))
                .or_else(|_| {
                    client.call("doctor", json!({})).map(|d| {
                        d.get("loadErrors")
                            .or_else(|| d.get("load_errors"))
                            .cloned()
                            .unwrap_or(json!([]))
                    })
                })
                .ok();
            (tools, errs)
        }
        None => (None, None),
    };
    let report = build_ai_guide(tools, load_errors);
    print_ai_guide(&report, cli.json);
    ExitCode::SUCCESS
}

fn run_install(cli: &Cli, path: &PathBuf, dir: &str, force: bool) -> Result<(), String> {
    let target = InstallTarget::parse(dir)?;
    let result = install_tool(path, &target, force)?;
    let (reloaded, reload_error) = best_effort_reload();
    if cli.json {
        println!(
            "{}",
            pretty(&json!({
                "ok": result.ok,
                "id": result.id,
                "path": result.path,
                "target": result.target,
                "backup": result.backup,
                "next": result.next,
                "reloaded": reloaded,
                "reloadError": reload_error,
            }))
        );
    } else {
        println!("installed  {} → {}", result.id, result.path);
        println!("target     {}", result.target);
        if let Some(b) = &result.backup {
            println!("backup     {b}");
        }
        for n in &result.next {
            println!("next       {n}");
        }
        if reloaded {
            println!("reload     daemon registry refreshed");
        } else if let Some(err) = reload_error {
            println!("reload     failed: {err}");
        } else {
            println!("reload     daemon not running");
        }
    }
    Ok(())
}

fn run_uninstall(cli: &Cli, id: &str, force: bool) -> Result<(), String> {
    let _ = force; // backup always; reserved for future prompt skip
    let result = uninstall_tool(id, force)?;
    let (reloaded, reload_error) = best_effort_reload();
    if cli.json {
        println!(
            "{}",
            pretty(&json!({
                "ok": result.ok,
                "id": result.id,
                "removed": result.removed,
                "backup": result.backup,
                "source": result.source,
                "reloaded": reloaded,
                "reloadError": reload_error,
            }))
        );
    } else {
        println!("uninstalled  {} ({})", result.id, result.source);
        if let Some(p) = &result.removed {
            println!("removed      {p}");
        }
        if let Some(b) = &result.backup {
            println!("backup       {b}");
        }
        if reloaded {
            println!("reload       daemon registry refreshed");
        } else if let Some(err) = reload_error {
            println!("reload       failed: {err}");
        } else {
            println!("reload       daemon not running");
        }
    }
    Ok(())
}

fn best_effort_reload() -> (bool, Option<String>) {
    if let Some(client) = try_daemon() {
        match client.call("reload", json!({})) {
            Ok(_) => (true, None),
            Err(e) => (false, Some(e.to_string())),
        }
    } else {
        (false, None)
    }
}
