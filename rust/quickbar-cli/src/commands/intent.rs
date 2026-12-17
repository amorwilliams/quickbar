//! Natural-language intent routing CLI.
use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;

pub fn intent(cli: &Cli, client: &ApiClient, query: &str) -> Result<(), ApiError> {
    let v = client.call("route_intent", json!({ "query": query }))?;
    if cli.json {
        println!("{}", pretty(&v));
    } else {
        let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("?");
        let conf = v.get("confidence").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let reason = v.get("reason").and_then(|x| x.as_str()).unwrap_or("");
        println!("{kind}  ({conf:.2})  {reason}");
    }
    Ok(())
}
