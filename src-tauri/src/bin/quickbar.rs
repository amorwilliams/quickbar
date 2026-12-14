use clap::{Parser, Subcommand};
use quickbar_lib::core::{
    load_tools, probe_tool_status, resolve_tools_dir, run_action_with_model, splash,
};
use serde::Serialize;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "quickbar",
    version,
    about = "Quickbar CLI — list / status / run / models"
)]
struct Cli {
    /// Emit JSON instead of human-readable text
    #[arg(long, global = true)]
    json: bool,

    /// Override tools directory (also reads QUICKBAR_TOOLS)
    #[arg(long, global = true)]
    tools_dir: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List registered tools and their actions (includes runtime status)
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
    /// Trigger a tool action
    Run {
        /// Tool id
        tool: String,
        /// Action id (`start` / `stop` for splash)
        action: String,
        /// Model id/label/api-id for `splash start` (optional).
        /// If omitted and Splash is already running, prints current status;
        /// if stopped, starts the first discovered model.
        model: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(dir) = &cli.tools_dir {
        std::env::set_var("QUICKBAR_TOOLS", dir);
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
                actions: Vec<ActionOut<'a>>,
                status: quickbar_lib::core::ToolRuntimeStatus,
            }

            let out: Vec<ToolOut> = registry
                .tools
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
                        actions,
                        status: probe_tool_status(t),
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
                    println!(
                        "{}  {}  [{}]  {}{}",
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
