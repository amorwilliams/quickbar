pub mod actions;
pub mod agent;
pub mod engine;
pub mod audit;
pub mod automation;
pub mod autostart;
pub mod capabilities;
pub mod capability_bridge;
pub mod chat;
pub mod confirm_token;
pub mod chat_context;
pub mod creator;
pub mod daemon;
pub mod deps;
pub mod detach;
pub mod embed;
pub mod events;
pub mod health;
pub mod history;
pub mod icons;
pub mod intent;
pub mod ipc;
pub mod logging;
pub mod paths;
pub mod perf;
pub mod pi;
pub mod platform;
pub mod plugin;
pub mod prefs;
pub mod registry;
pub mod rotate;
pub mod runtime;
pub mod version_check;
pub mod script;
pub mod search;
pub mod seed;
pub mod status;
pub mod store;
pub mod suggest;
pub mod tooldev;
pub mod watcher;
pub mod window_state;

pub use actions::{run_action, run_action_with_model, ActionError, ActionResult, ActionRunner};
pub use autostart::{
    disable as autostart_disable, enable as autostart_enable, is_enabled as autostart_is_enabled,
    status_report as autostart_status, AutostartStatus,
};
pub use daemon::{Daemon, MetricsReport, PermissionRow, PrefsInfo, ShortcutStatus, ToolView};
pub use events::{EventBus, EventFrame};
pub use audit::{ActionSource, AuditRecord};
pub use embed::{
    EmbeddingProvider, LexicalEmbeddingProvider, OllamaEmbeddingProvider, OllamaEnsureResult,
    OllamaPullResult, RecommendedEmbeddingModel,
};
pub use history::{HistoryHit, HistoryIndex, HistorySearchQuery, HistorySearchResult};
pub use creator::{
    CreatorBootstrap, CreatorDraftView, CreatorEvent, CreatorInstallResult, CreatorService,
    DraftPhase, ProviderStatus,
};
pub use icons::{resolve_tool_icon, tool_icon_data_url, ResolvedIcon};
pub use paths::{
    ensure_data_tools_dir, ensure_extension_tools_dirs, ensure_user_tools_dir, prefs_path,
    resolve_data_dir, resolve_tools_dir, resolve_user_tools_dir, runtime_path, socket_path,
    ToolsPaths, DEFAULT_HOME_TOOLS_DISPLAY, DEFAULT_USER_TOOLS_DISPLAY,
};
pub use seed::{seed_default_tools, seed_from_paths, SeedReport};
pub use plugin::{
    runtime as plugin_runtime, tool_has_live_status, ActionParams, ActionView, ModelListing,
    PluginRuntime, ToolPlugin, ViewEnrichment,
};
pub use prefs::{
    clamp_spotlight_opacity, record_usage, resolved_creator_shortcut, resolved_global_shortcut,
    resolved_spotlight_opacity, resolved_theme_preference, sort_tools, Prefs, PrefsError,
    ThemePreference, ThemeStatus, ToolScore, DEFAULT_CREATOR_SHORTCUT, DEFAULT_GLOBAL_SHORTCUT,
    DEFAULT_SPOTLIGHT_OPACITY, MAX_SPOTLIGHT_OPACITY, MIN_SPOTLIGHT_OPACITY,
};
pub use registry::{
    load_tools, load_tools_merged, Tool, ToolAction, ToolLoadError, ToolRegistry, ToolSource,
    ToolType,
};
pub use runtime::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, read_runtime, RuntimeInfo,
};
pub use version_check::{
    bundle_mismatch_for_current_exe, find_bundle_info_plist, parse_bundle_short_version,
    should_exit_for_bundle_mismatch,
};
pub use deps::{
    deps_status, doctor_report, install_dep, install_splash_via_brew, wizard_status_from,
    DepsStatus, DoctorReport, InstallResult, ToolsDirsView, WizardStatus,
};
pub use pi::{configure as pi_configure, status as pi_status, PiConfigureResult, PiStatus};
pub use crate::plugins::splash::{list_models as list_splash_models, SplashConfigView};
pub use search::{MatchKind, SearchHit, SearchIndex};
pub use status::{probe_tool_status, ToolRuntimeStatus};
pub use suggest::{
    SemanticSettingsView, SuggestionCandidate, SuggestionModelOption, SuggestionProviderId,
    SuggestionProviderStatus, SuggestionTarget,
};
