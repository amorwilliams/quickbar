pub mod actions;
pub mod autostart;
pub mod icons;
pub mod paths;
pub mod platform;
pub mod prefs;
pub mod registry;
pub mod splash;
pub mod status;

pub use actions::{run_action, run_action_with_model, ActionError, ActionResult, ActionRunner};
pub use autostart::{
    disable as autostart_disable, enable as autostart_enable, is_enabled as autostart_is_enabled,
    status_report as autostart_status, AutostartStatus,
};
pub use icons::tool_icon_data_url;
pub use paths::{prefs_path, resolve_data_dir, resolve_tools_dir};
pub use prefs::{record_usage, sort_tools, Prefs, PrefsError, ToolScore};
pub use registry::{load_tools, Tool, ToolAction, ToolRegistry, ToolType};
pub use splash::{list_models as list_splash_models, ModelListing};
pub use status::{probe_tool_status, ToolRuntimeStatus};
