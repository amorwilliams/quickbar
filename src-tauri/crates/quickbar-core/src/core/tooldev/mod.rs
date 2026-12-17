//! Shared tool authoring: validate / test / install / uninstall / scaffold.
//! Used by daemon IPC, creator window, and (via IPC) the CLI.

mod install;
mod metadata;
mod model;
mod runner;
mod scaffold;
mod validate;

pub use install::{
    install_tool, uninstall_tool, InstallResult as ToolInstallResult, InstallTarget,
    UninstallResult,
};
pub use metadata::{update_tool_metadata, MetadataPatch, UpdateMetadataResult};
pub use model::{find_tool_yamls, load_tool_file, ToolDoc, ToolLoadError};
pub use runner::{test_tool, TestOptions, TestResult};
pub use scaffold::{
    default_tools_dir, print_templates, scaffold, templates_json, RuntimeKind, ScaffoldRequest,
    ScaffoldResult,
};
pub use validate::{validate_path, Issue, ValidateReport};
