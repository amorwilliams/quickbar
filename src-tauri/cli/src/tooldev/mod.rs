//! Offline-only authoring helpers kept in the thin CLI crate:
//! JSON Schema + AI guide. Validate / test / install / uninstall run via daemon IPC.

mod guide;
mod schema;

pub use guide::{build_ai_guide, print_ai_guide};
pub use schema::tool_json_schema;
