//! Built-in and adapter plugins registered with the core plugin runtime.

pub mod declarative;
pub mod script;
pub mod splash;

use crate::core::plugin::{install_runtime, PluginRuntime, ToolPlugin};
use declarative::DeclarativePlugin;
use script::ScriptPlugin;
use splash::SplashPlugin;

static SPLASH: SplashPlugin = SplashPlugin;
static SCRIPT: ScriptPlugin = ScriptPlugin;
static DECLARATIVE: DeclarativePlugin = DeclarativePlugin;

/// Default plugin order: specific backends first, declarative catch-all last.
pub fn build_default_runtime() -> PluginRuntime {
    PluginRuntime::new(vec![
        &SPLASH as &dyn ToolPlugin,
        &SCRIPT as &dyn ToolPlugin,
        &DECLARATIVE as &dyn ToolPlugin,
    ])
}

pub fn install_default_runtime() {
    install_runtime(build_default_runtime());
}
