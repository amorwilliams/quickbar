//! Shared tool authoring: validate / test / install / uninstall.
//! Used by daemon IPC, creator window, and (via IPC) the CLI.

mod install;
mod model;
mod runner;
mod validate;

pub use install::{
    install_tool, uninstall_tool, InstallResult as ToolInstallResult, InstallTarget,
    UninstallResult,
};
pub use model::{find_tool_yamls, load_tool_file, ToolDoc, ToolLoadError};
pub use runner::{test_tool, TestOptions, TestResult};
pub use validate::{validate_path, Issue, ValidateReport};
