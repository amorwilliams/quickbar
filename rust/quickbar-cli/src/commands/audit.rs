use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;

use crate::args::AuditCmd;

pub fn handle(
    cli: &Cli,
    client: &ApiClient,
    limit: usize,
    query: Option<&str>,
    since: Option<u64>,
    action: &Option<AuditCmd>,
) -> Result<(), ApiError> {
    match action {
        Some(AuditCmd::Clear) => {
            let v = client.call("audit_clear", json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                println!("audit cleared");
            }
        }
        None => {
            if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
                let mut params = json!({ "query": q, "limit": limit });
                if let Some(ts) = since {
                    params["sinceTs"] = json!(ts);
                }
                let v = client.call("search_history", params)?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_history_hits(&v);
                }
            } else {
                let v = client.call("audit", json!({ "limit": limit }))?;
                if cli.json {
                    println!("{}", pretty(&v));
                } else {
                    print_audit(&v);
                }
            }
        }
    }
    Ok(())
}

pub fn metrics(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    let v = client.call("metrics", json!({}))?;
    if cli.json {
        println!("{}", pretty(&v));
    } else {
        print_metrics(&v);
    }
    Ok(())
}
