//! Thin Quickbar CLI — talks to the tray daemon over local HTTP.
mod client;
mod paths;

use clap::{Parser, Subcommand};
use client::{ensure_daemon, ApiClient, ApiError};
use serde_json::Value;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "quickbar",
    version,
    about = "Quickbar CLI — thin client for the tray daemon"
)]
struct Cli {
    #[arg(long, global = true)]
    json: bool,

    /// Override data directory (QUICKBAR_DATA / runtime.json location)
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
    Autostart {
        /// status | on | off
        action: String,
    },
    /// Show daemon runtime.json / connectivity
    Daemon,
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
            println!(
                "{}",
                serde_json::json!({ "data_dir": dir, "prefs": prefs })
            );
        } else {
            println!("data_dir  {}", dir.display());
            println!("prefs     {}", prefs.display());
        }
        return ExitCode::SUCCESS;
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
            let v = client.get("/v1/tools")?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_tools(&v);
            }
        }
        Commands::Status { tool } => {
            let path = match tool {
                Some(id) => format!("/v1/status/{id}"),
                None => "/v1/status".into(),
            };
            let v = client.get(&path)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                print_status(&v);
            }
        }
        Commands::Models { tool } => {
            let v = client.get(&format!("/v1/models/{tool}"))?;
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
        } => {
            let body = serde_json::json!({
                "tool": tool,
                "action": action,
                "model": model,
            });
            let v = client.post("/v1/run", &body)?;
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
            let v = client.post(&format!("/v1/pin/{tool}"), &serde_json::json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("pinned {tool}");
                print_tools(&v);
            }
        }
        Commands::Unpin { tool } => {
            let v = client.post(&format!("/v1/unpin/{tool}"), &serde_json::json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("unpinned {tool}");
                print_tools(&v);
            }
        }
        Commands::Move { tool, direction } => {
            let body = serde_json::json!({ "direction": direction });
            let v = client.post(&format!("/v1/move/{tool}"), &body)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("moved {tool} {direction}");
                print_tools(&v);
            }
        }
        Commands::Stats { clear } => {
            if *clear {
                let v = client.post("/v1/stats/clear", &serde_json::json!({}))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    println!("usage stats cleared");
                }
            } else {
                let v = client.get("/v1/stats")?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_stats(&v);
                }
            }
        }
        Commands::Autostart { action } => {
            let st = match action.as_str() {
                "status" => client.get("/v1/autostart")?,
                "on" | "enable" => {
                    client.post("/v1/autostart", &serde_json::json!({ "enabled": true }))?
                }
                "off" | "disable" => {
                    client.post("/v1/autostart", &serde_json::json!({ "enabled": false }))?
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
        Commands::Daemon => {
            let info = client.info();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(info).unwrap());
            } else {
                println!("host  {}", info.host);
                println!("port  {}", info.port);
                println!("pid   {}", info.pid);
                println!("token {}", &info.token[..8.min(info.token.len())]);
            }
        }
        Commands::Prefs => unreachable!(),
    }
    Ok(())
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
        let pin = if pinned { "★" } else { " " };
        println!("{pin} {id}  {name}  [{ty}]  score={score:.2}  {label}{detail}");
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
        println!("(no models)");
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
        eprintln!("{}", serde_json::json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
}
