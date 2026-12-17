use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;


pub fn list(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    let v = client.call("list_tools", json!({}))?;
    let load_errors = client.call("load_errors", json!({})).unwrap_or_else(|_| json!([]));
    if cli.json {
        println!("{}", pretty(&json!({ "tools": v, "loadErrors": load_errors })));
    } else {
        print_tools(&v);
        print_load_errors(&load_errors);
    }
    Ok(())
}

pub fn suggest(cli: &Cli, client: &ApiClient, query: &str) -> Result<(), ApiError> {
    let v = client.call("suggest_tools", json!({ "query": query }))?;
    if cli.json {
        println!("{}", pretty(&v));
    } else if let Some(arr) = v.as_array() {
        if arr.is_empty() {
            println!("(no suggestions — weak match + semantic/LLM pipeline returned empty)");
        } else {
            for hit in arr {
                let kind = hit.get("kind").and_then(|x| x.as_str()).unwrap_or("?");
                let label = hit.get("label").and_then(|x| x.as_str()).unwrap_or("?");
                let tool = hit.get("toolId").or_else(|| hit.get("tool_id")).and_then(|x| x.as_str()).unwrap_or("");
                let action = hit.get("actionId").or_else(|| hit.get("action_id")).and_then(|x| x.as_str()).unwrap_or("");
                let conf = hit.get("confidence").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let reason = hit.get("reason").and_then(|x| x.as_str()).unwrap_or("");
                let source = hit.get("source").and_then(|x| x.as_str()).unwrap_or("");
                let src = if source.is_empty() { "" } else { &format!(" [{source}]") };
                if tool.is_empty() {
                    println!("[{kind}]{src} {label}  ({conf:.2}) {reason}");
                } else {
                    println!("[{kind}]{src} {label}  {tool}/{action}  ({conf:.2}) {reason}");
                }
            }
        }
    } else {
        println!("{}", pretty(&v));
    }
    Ok(())
}

pub fn search(cli: &Cli, client: &ApiClient, query: &str, limit: usize) -> Result<(), ApiError> {
    let v = client.call("search_tools", json!({ "query": query, "limit": limit }))?;
    if cli.json {
        println!("{}", pretty(&v));
    } else if let Some(arr) = v.as_array() {
        if arr.is_empty() {
            println!("(no matches)");
        } else {
            for hit in arr {
                let label = hit.get("label").and_then(|x| x.as_str()).unwrap_or("?");
                let tool = hit.get("toolName").or_else(|| hit.get("tool_name")).and_then(|x| x.as_str()).unwrap_or("");
                let action = hit.get("actionId").or_else(|| hit.get("action_id")).and_then(|x| x.as_str()).unwrap_or("");
                let model = hit
                    .get("modelId")
                    .or_else(|| hit.get("model_id"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                let score = hit.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let kind = hit
                    .get("matchKind")
                    .or_else(|| hit.get("match_kind"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if model.is_empty() {
                    println!("{label:<24} {tool}/{action}  ({kind} {score:.1})");
                } else {
                    println!("{label:<24} {tool}/{action}:{model}  ({kind} {score:.1})");
                }
            }
        }
    } else {
        println!("{}", pretty(&v));
    }
    Ok(())
}

pub fn status(cli: &Cli, client: &ApiClient, tool: &Option<String>) -> Result<(), ApiError> {
    let params = match tool {
        Some(id) => json!({ "tool": id }),
        None => json!({}),
    };
    let v = client.call("status", params)?;
    if cli.json { println!("{}", pretty(&v)); } else { print_status(&v); }
    Ok(())
}

pub fn models(cli: &Cli, client: &ApiClient, tool: &str) -> Result<(), ApiError> {
    let v = client.call("models", json!({ "tool": tool }))?;
    if cli.json { println!("{}", pretty(&v)); } else { print_models(&v); }
    Ok(())
}

pub fn run(cli: &Cli, client: &ApiClient, tool: &str, action: &str, model: &Option<String>, yes: bool) -> Result<(), ApiError> {
    let mut confirmed = yes;
    if !confirmed {
        if let Ok(list) = client.call("list_tools", json!({})) {
            if let Some(arr) = list.as_array() {
                if let Some(t) = arr.iter().find(|t| t.get("id").and_then(|x| x.as_str()) == Some(tool)) {
                    let need = t.get("actions").and_then(|a| a.as_array()).and_then(|actions| {
                        actions.iter().find(|a| a.get("id").and_then(|x| x.as_str()) == Some(action))
                    }).map(|a| {
                        a.get("requires_confirm").and_then(|c| c.as_bool()).unwrap_or(false)
                            || a.get("confirm").and_then(|c| c.as_bool()).unwrap_or(false)
                    }).unwrap_or(false)
                        || (t.get("dangerous_permissions").and_then(|c| c.as_bool()).unwrap_or(false)
                            && !t.get("permissions_acked").and_then(|c| c.as_bool()).unwrap_or(false));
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
                } else { confirmed = true; }
            } else { confirmed = true; }
        } else { confirmed = true; }
    }
    let params = json!({ "tool": tool, "action": action, "model": model, "confirmed": confirmed, "source": "cli" });
    let v = client.call("run", params)?;
    if cli.json {
        println!("{}", pretty(&v));
    } else {
        let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("ok");
        println!("{msg}");
    }
    Ok(())
}

pub fn pin(cli: &Cli, client: &ApiClient, tool: &str) -> Result<(), ApiError> {
    let v = client.call("pin", json!({ "tool": tool }))?;
    if cli.json { println!("{}", pretty(&v)); } else { println!("pinned {tool}"); print_tools(&v); }
    Ok(())
}

pub fn unpin(cli: &Cli, client: &ApiClient, tool: &str) -> Result<(), ApiError> {
    let v = client.call("unpin", json!({ "tool": tool }))?;
    if cli.json { println!("{}", pretty(&v)); } else { println!("unpinned {tool}"); print_tools(&v); }
    Ok(())
}

pub fn move_pin(cli: &Cli, client: &ApiClient, tool: &str, direction: &str) -> Result<(), ApiError> {
    let v = client.call("move", json!({ "tool": tool, "direction": direction }))?;
    if cli.json { println!("{}", pretty(&v)); } else { println!("moved {tool} {direction}"); print_tools(&v); }
    Ok(())
}

pub fn stats(cli: &Cli, client: &ApiClient, clear: bool) -> Result<(), ApiError> {
    if clear {
        let v = client.call("stats_clear", json!({}))?;
        if cli.json { println!("{}", pretty(&v)); } else { println!("usage stats cleared"); }
    } else {
        let v = client.call("stats", json!({}))?;
        if cli.json { println!("{}", pretty(&v)); } else { print_stats(&v); }
    }
    Ok(())
}

pub fn permissions(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    let v = client.call("permissions", json!({}))?;
    if cli.json { println!("{}", pretty(&v)); } else { print_permissions(&v); }
    Ok(())
}
