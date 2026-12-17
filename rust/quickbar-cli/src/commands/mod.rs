//! CLI command handlers (domain-oriented).
pub mod audit;
pub mod automation;
pub mod autostart;
pub mod capabilities;
pub mod chat;
pub mod config;
pub mod daemon;
pub mod deps;
pub mod guide;
pub mod intent;
pub mod logs;
pub mod new;
pub mod pi;
pub mod tooldev;
pub mod tools;

use crate::args::{Cli, Commands};
use crate::client::{ApiClient, ApiError};

pub fn run_cmd(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    match &cli.command {
        Commands::List => tools::list(cli, client),
        Commands::Search { query, limit } => tools::search(cli, client, query, *limit),
        Commands::Suggest { query } => tools::suggest(cli, client, query),
        Commands::Status { tool } => tools::status(cli, client, tool),
        Commands::Models { tool } => tools::models(cli, client, tool),
        Commands::Run { tool, action, model, yes } => tools::run(cli, client, tool, action, model, *yes),
        Commands::Pin { tool } => tools::pin(cli, client, tool),
        Commands::Unpin { tool } => tools::unpin(cli, client, tool),
        Commands::Move { tool, direction } => tools::move_pin(cli, client, tool, direction),
        Commands::Stats { clear } => tools::stats(cli, client, *clear),
        Commands::Permissions => tools::permissions(cli, client),
        Commands::Config { action } => config::handle(cli, client, action),
        Commands::Doctor => deps::doctor(cli, client),
        Commands::Deps { action } => deps::handle(cli, client, action),
        Commands::Pi { action } => pi::handle(cli, client, action),
        Commands::Autostart { action } => autostart::handle(cli, client, action),
        Commands::Theme { action } => autostart::theme(cli, client, action),
        Commands::Daemon => daemon::handle(cli, client),
        Commands::Audit {
            limit,
            query,
            since,
            action,
        } => audit::handle(cli, client, *limit, query.as_deref(), *since, action),
        Commands::Metrics => audit::metrics(cli, client),
        Commands::Capabilities { action } => capabilities::capabilities(cli, client, action),
        Commands::Capability { action } => capabilities::capability(cli, client, action),
        Commands::Automation { action } => automation::automation(cli, client, action),
        Commands::Chat { action } => chat::chat(cli, client, action),
        Commands::Intent { query } => intent::intent(cli, client, query),
        Commands::Prefs
        | Commands::Logs { .. }
        | Commands::New { .. }
        | Commands::Schema
        | Commands::Validate { .. }
        | Commands::Test { .. }
        | Commands::Install { .. }
        | Commands::Uninstall { .. }
        | Commands::AiGuide => unreachable!("handled before run_cmd"),
    }
}
