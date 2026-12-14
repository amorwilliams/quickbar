use clap::{Parser, Subcommand};
use quickbar_lib::core::{
    autostart_disable, autostart_enable, autostart_status, load_tools, probe_tool_status,
    record_usage, resolve_data_dir, resolve_tools_dir, run_action_with_model, sort_tools, splash,
    Prefs,
};
use serde::Serialize;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "quickbar",
    version,
    about = "Quickbar CLI — list / status / run / models / pin / stats / autostart"
)]
struct Cli {
    /// Emit JSON instead of human-readable text
    #[arg(long, global = true)]
    json: bool,

    /// Override tools directory (also reads QUICKBAR_TOOLS)
    #[arg(long, global = true)]
    tools_dir: Option<String>,

    /// Override prefs/data directory (also reads QUICKBAR_DATA)
    #[arg(long, global = true)]
    data_dir: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List registered tools (sorted: pinned → usage → status)
    List,
    /// Show runtime status for one tool or all tools
    Status {
        /// Tool id (optional; omit for all)
        tool: Option<String>,
    },
    /// List discovered Splash models (scans models_root)
    Models {
        /// Tool id (default: splash)
        #[arg(default_value = "splash")]
        tool: String,
    },
    /// Trigger a tool action (records usage)
    Run {
        /// Tool id
        tool: String,
        /// Action id (`start` / `stop` for splash)
        action: String,
        /// Model id/label/api-id for `splash start` (optional).
        model: Option<String>,
    },
    /// Pin a tool to the top (manual order among pins)
    Pin {
        tool: String,
    },
    /// Remove a tool from the pinned list
    Unpin {
        tool: String,
    },
    /// Move a pinned tool up or down
    Move {
        tool: String,
        /// `up` or `down`
        direction: String,
    },
    /// Show usage scores / pin state (or clear with --clear)
    Stats {
        /// Clear all usage events (pins kept)
        #[arg(long)]
        clear: bool,
    },
    /// Print preferences file path and data directory
    Prefs,
    /// Login autostart (LaunchAgent on macOS). Default is off.
    Autostart {
        /// `status` | `on` | `off`
        action: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(dir) = &cli.tools_dir {
        std::env::set_var("QUICKBAR_TOOLS", dir);
    }
    if let Some(dir) = &cli.data_dir {
        std::env::set_var("QUICKBAR_DATA", dir);
    }

    // Prefs-only commands do not need a tools dir.
    match &cli.command {
        Commands::Prefs => {
            let dir = resolve_data_dir();
            let path = Prefs::path();
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({ "data_dir": dir, "prefs": path })
                );
            } else {
                println!("data_dir  {}", dir.display());
                println!("prefs     {}", path.display());
            }
            return ExitCode::SUCCESS;
        }
        Commands::Autostart { action } => {
            let result = match action.as_str() {
                "status" => autostart_status().map_err(|e| e.to_string()),
                "on" | "enable" => autostart_enable()
                    .map_err(|e| e.to_string())
                    .and_then(|_| autostart_status().map_err(|e| e.to_string())),
                "off" | "disable" => autostart_disable()
                    .map_err(|e| e.to_string())
                    .and_then(|_| autostart_status().map_err(|e| e.to_string())),
                other => {
                    emit_err(
                        &cli,
                        &format!("autostart action must be status|on|off, got {other}"),
                    );
                    return ExitCode::from(2);
                }
            };
            return match result {
                Ok(st) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&st).unwrap());
                    } else {
                        println!(
                            "autostart {}  app={}",
                            if st.enabled { "on" } else { "off" },
                            st.app_path
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    emit_err(&cli, &e);
                    ExitCode::from(3)
                }
            };
        }
        Commands::Stats { clear } if *clear => {
            let mut prefs = Prefs::load();
            prefs.clear_usage();
            if let Err(e) = prefs.save() {
                emit_err(&cli, &e.to_string());
                return ExitCode::from(3);
            }
            if cli.json {
                println!("{}", serde_json::json!({ "ok": true, "cleared": true }));
            } else {
                println!("usage stats cleared ({})", Prefs::path().display());
            }
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    let tools_dir = resolve_tools_dir();
    let registry = match load_tools(&tools_dir) {
        Ok(r) => r,
        Err(e) => {
            emit_err(
                &cli,
                &format!("failed to load tools from {}: {e}", tools_dir.display()),
            );
            return ExitCode::from(1);
        }
    };

    match &cli.command {
        Commands::List => {
            #[derive(Serialize)]
            struct ActionOut<'a> {
                id: &'a str,
                label: &'a str,
            }
            #[derive(Serialize)]
            struct ToolOut<'a> {
                id: &'a str,
                name: &'a str,
                #[serde(rename = "type")]
                tool_type: String,
                #[serde(skip_serializing_if = "Option::is_none")]
                plugin: Option<&'a str>,
                pinned: bool,
                usage_score: f64,
                actions: Vec<ActionOut<'a>>,
                status: quickbar_lib::core::ToolRuntimeStatus,
            }

            let prefs = Prefs::load();
            let mut tools = registry.tools.clone();
            let statuses: Vec<_> = tools.iter().map(probe_tool_status).collect();
            sort_tools(&mut tools, &prefs, &statuses);

            let out: Vec<ToolOut> = tools
                .iter()
                .map(|t| {
                    let mut actions: Vec<ActionOut> = t
                        .actions
                        .iter()
                        .map(|a| ActionOut {
                            id: &a.id,
                            label: &a.label,
                        })
                        .collect();
                    if splash::is_splash_tool(t) && !actions.iter().any(|a| a.id == "start") {
                        actions.insert(
                            0,
                            ActionOut {
                                id: "start",
                                label: "启动/切换模型",
                            },
                        );
                    }
                    let status = statuses
                        .iter()
                        .find(|s| s.tool_id == t.id)
                        .cloned()
                        .unwrap_or_else(|| probe_tool_status(t));
                    ToolOut {
                        id: &t.id,
                        name: &t.name,
                        tool_type: match t.tool_type {
                            quickbar_lib::core::ToolType::Command => "command".into(),
                            quickbar_lib::core::ToolType::App => "app".into(),
                            quickbar_lib::core::ToolType::Url => "url".into(),
                            quickbar_lib::core::ToolType::Builtin => "builtin".into(),
                            quickbar_lib::core::ToolType::Unknown => "unknown".into(),
                        },
                        plugin: t.plugin.as_deref(),
                        pinned: prefs.is_pinned(&t.id),
                        usage_score: prefs.score_for(&t.id),
                        actions,
                        status,
                    }
                })
                .collect();

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                if out.is_empty() {
                    println!("(no tools in {})", tools_dir.display());
                }
                for t in &out {
                    let st = &t.status;
                    let detail = st
                        .detail
                        .as_ref()
                        .map(|d| format!(" · {d}"))
                        .unwrap_or_default();
                    let pin = if t.pinned { "★" } else { " " };
                    let score = if t.usage_score.abs() < 1e-9 {
                        0.0
                    } else {
                        t.usage_score
                    };
                    println!(
                        "{pin} {}  {}  [{}]  score={score:.2}  {}{}",
                        t.id, t.name, t.tool_type, st.label, detail
                    );
                    for a in &t.actions {
                        println!("  - {}  {}", a.id, a.label);
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Status { tool } => {
            let tools: Vec<_> = match tool {
                Some(id) => match registry.get(id) {
                    Some(t) => vec![t],
                    None => {
                        emit_err(&cli, &format!("tool not found: {id}"));
                        return ExitCode::from(2);
                    }
                },
                None => registry.tools.iter().collect(),
            };

            let statuses: Vec<_> = tools.iter().map(|t| probe_tool_status(t)).collect();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&statuses).unwrap());
            } else {
                for s in &statuses {
                    let detail = s
                        .detail
                        .as_ref()
                        .map(|d| format!(" ({d})"))
                        .unwrap_or_default();
                    let model = s
                        .model
                        .as_ref()
                        .map(|m| format!(" model={m}"))
                        .unwrap_or_default();
                    println!("{}  {}{}{}", s.tool_id, s.label, detail, model);
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Models { tool } => {
            let t = match registry.get(tool) {
                Some(t) if splash::is_splash_tool(t) => t,
                Some(_) => {
                    emit_err(&cli, &format!("tool `{tool}` is not a splash builtin"));
                    return ExitCode::from(2);
                }
                None => {
                    emit_err(&cli, &format!("tool not found: {tool}"));
                    return ExitCode::from(2);
                }
            };
            match splash::list_models(t) {
                Ok(models) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&models).unwrap());
                    } else {
                        if models.is_empty() {
                            println!(
                                "(no models under {})",
                                t.models_root.as_deref().unwrap_or("?")
                            );
                        }
                        for m in &models {
                            let mark = if m.active { "*" } else { " " };
                            let mm = if m.has_mmproj { "mmproj" } else { "lang-only" };
                            let draft = if m.has_draft { "draft" } else { "no-draft" };
                            println!(
                                "{mark} {}  {}  [{}]  {mm}  {draft}",
                                m.id, m.label, m.model
                            );
                        }
                        println!("(* = currently running)");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    emit_err(&cli, &e.to_string());
                    ExitCode::from(3)
                }
            }
        }
        Commands::Run {
            tool,
            action,
            model,
        } => {
            let t = match registry.get(tool) {
                Some(t) => t,
                None => {
                    emit_err(&cli, &format!("tool not found: {tool}"));
                    return ExitCode::from(2);
                }
            };
            record_usage(tool, action);
            match run_action_with_model(t, action, model.as_deref()) {
                Ok(result) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&result).unwrap());
                    } else {
                        println!("{}", result.message);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    emit_err(&cli, &e.to_string());
                    ExitCode::from(3)
                }
            }
        }
        Commands::Pin { tool } => {
            if registry.get(tool).is_none() {
                emit_err(&cli, &format!("tool not found: {tool}"));
                return ExitCode::from(2);
            }
            let mut prefs = Prefs::load();
            let added = prefs.pin(tool);
            if let Err(e) = prefs.save() {
                emit_err(&cli, &e.to_string());
                return ExitCode::from(3);
            }
            if cli.json {
                println!("{}", serde_json::json!({ "ok": true, "pinned": tool, "added": added }));
            } else if added {
                println!("pinned {tool}");
            } else {
                println!("{tool} already pinned");
            }
            ExitCode::SUCCESS
        }
        Commands::Unpin { tool } => {
            let mut prefs = Prefs::load();
            let removed = prefs.unpin(tool);
            if let Err(e) = prefs.save() {
                emit_err(&cli, &e.to_string());
                return ExitCode::from(3);
            }
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "unpinned": tool, "removed": removed })
                );
            } else if removed {
                println!("unpinned {tool}");
            } else {
                println!("{tool} was not pinned");
            }
            ExitCode::SUCCESS
        }
        Commands::Move { tool, direction } => {
            let delta = match direction.as_str() {
                "up" => -1,
                "down" => 1,
                other => {
                    emit_err(&cli, &format!("direction must be up|down, got {other}"));
                    return ExitCode::from(2);
                }
            };
            let mut prefs = Prefs::load();
            if let Err(e) = prefs.move_pin(tool, delta) {
                emit_err(&cli, &e.to_string());
                return ExitCode::from(2);
            }
            if let Err(e) = prefs.save() {
                emit_err(&cli, &e.to_string());
                return ExitCode::from(3);
            }
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "tool": tool, "direction": direction, "pinned": prefs.pinned })
                );
            } else {
                println!("moved {tool} {direction}: {}", prefs.pinned.join(", "));
            }
            ExitCode::SUCCESS
        }
        Commands::Stats { clear: false } => {
            let prefs = Prefs::load();
            let mut ids: Vec<String> = registry.tools.iter().map(|t| t.id.clone()).collect();
            for e in &prefs.usage {
                if !ids.iter().any(|id| id == &e.tool) {
                    ids.push(e.tool.clone());
                }
            }
            for id in &prefs.pinned {
                if !ids.iter().any(|x| x == id) {
                    ids.push(id.clone());
                }
            }
            let summary = prefs.scores_summary(&ids);
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({
                        "prefs": Prefs::path(),
                        "pinned": prefs.pinned,
                        "events": prefs.usage.len(),
                        "tools": summary,
                    })
                );
            } else {
                println!("prefs  {}", Prefs::path().display());
                println!("events {}", prefs.usage.len());
                if prefs.pinned.is_empty() {
                    println!("pinned (none)");
                } else {
                    println!("pinned {}", prefs.pinned.join(", "));
                }
                for s in &summary {
                    let pin = if s.pinned { "★" } else { " " };
                    println!(
                        "{pin} {:<16} score={:.3}  events={}",
                        s.tool_id, s.score, s.events
                    );
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Stats { clear: true } | Commands::Prefs | Commands::Autostart { .. } => {
            unreachable!()
        }
    }
}

fn emit_err(cli: &Cli, msg: &str) {
    if cli.json {
        let v = serde_json::json!({ "ok": false, "error": msg });
        eprintln!("{v}");
    } else {
        eprintln!("error: {msg}");
    }
}
