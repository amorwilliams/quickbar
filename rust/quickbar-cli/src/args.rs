//! Clap CLI definition (kept separate so command modules can match on Commands).
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "quickbar",
    version,
    about = "Quickbar CLI — thin client for the tray daemon"
)]
pub struct Cli {
    #[arg(long, global = true)]
    pub json: bool,

    /// Override data directory (QUICKBAR_DATA / runtime.json / socket)
    #[arg(long, global = true)]
    pub data_dir: Option<String>,

    /// Deprecated no-op: the CLI never launches the tray app (kept so existing
    /// scripts that pass `--no-spawn` keep working).
    #[arg(long, global = true, hide = true)]
    pub no_spawn: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    List,
    /// Search tools / actions / models (daemon SearchIndex)
    Search {
        query: String,
        #[arg(long, default_value_t = 40)]
        limit: usize,
    },
    /// AI Spotlight suggestions (prefs ai_suggestions: off|on|pi:provider/model)
    Suggest {
        query: String,
    },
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
        /// Semantic / keyword search over recent history
        #[arg(long)]
        query: Option<String>,
        /// Only include records with ts_end >= this unix timestamp
        #[arg(long)]
        since: Option<u64>,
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
    /// Unified capability catalog (tools + core + context)
    Capabilities {
        #[command(subcommand)]
        action: CapabilitiesCmd,
    },
    /// Invoke a capability by id
    Capability {
        #[command(subcommand)]
        action: CapabilityCmd,
    },
    /// AI-native automations (trigger + prompt + agent)
    Automation {
        #[command(subcommand)]
        action: AutomationCmd,
    },
    /// Quick Chat sessions (JSONL under data/chats)
    Chat {
        #[command(subcommand)]
        action: ChatCmd,
    },
    /// Route a natural-language intent
    Intent {
        query: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum CapabilitiesCmd {
    List {
        #[arg(long)]
        query: Option<String>,
    },
    Show {
        id: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum CapabilityCmd {
    Invoke {
        id: String,
        #[arg(long)]
        args: Option<String>,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        unattended: bool,
        /// Mark the invoke as AI-initiated (same gate as unattended)
        #[arg(long)]
        ai: bool,
        /// One-time confirmation token from a prior needs_confirmation result
        #[arg(long)]
        token: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum AutomationCmd {
    List,
    Show { id: String },
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        cron: Option<String>,
        #[arg(long)]
        timezone: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        overwrite: bool,
    },
    Update {
        id: String,
        #[arg(long)]
        patch: String,
    },
    Delete { id: String },
    Enable { id: String },
    Disable { id: String },
    Run {
        id: String,
        #[arg(long)]
        scheduled: bool,
    },
    Runs {
        #[arg(long)]
        id: Option<String>,
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    Logs {
        id: String,
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    Draft {
        query: String,
    },
    Cancel {
        #[arg(long)]
        run_id: String,
    },
    /// Confirm a paused automation run with its one-time token
    Confirm {
        #[arg(long)]
        run_id: String,
        #[arg(long)]
        capability_id: String,
        #[arg(long)]
        token: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum ChatCmd {
    List {
        #[arg(long)]
        query: Option<String>,
    },
    Show { id: String },
    New {
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
    },
    Delete { id: String },
    Rename {
        id: String,
        title: String,
    },
    Clear { id: String },
    Send {
        id: String,
        message: String,
        #[arg(long)]
        model: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum AuditCmd {
    /// Delete audit.jsonl (+ rotated backups)
    Clear,
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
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
pub enum DepsCmd {
    /// Show Splash / Homebrew detection
    Status,
    /// Install a dependency (splash / brew / node / deno via brew when needed)
    Install {
        /// Package name: splash | brew | node | deno
        package: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum PiCmd {
    /// Show pi binary + models.json / splash provider status
    Status,
    /// Write/update providers.splash from discovered Splash models
    Configure,
}

#[derive(Subcommand, Debug)]
pub enum LogsCmd {
    /// List /tmp/splash-*.log (optionally open the newest in Finder)
    Splash {
        /// Open the newest log with the system default app / Finder
        #[arg(long)]
        open: bool,
    },
}
