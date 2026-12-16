//! Offline tool authoring helpers: schema, validate, test, install, uninstall, ai-guide.

mod guide;
mod install;
mod model;
mod runner;
mod schema;
mod validate;

pub use guide::{build_ai_guide, print_ai_guide};
pub use install::{install_tool, uninstall_tool, InstallTarget};
pub use runner::{test_tool, TestOptions, TestResult};
pub use schema::tool_json_schema;
pub use validate::{validate_path, ValidateReport};
