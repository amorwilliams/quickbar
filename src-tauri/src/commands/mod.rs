//! Domain-split Tauri commands.

pub mod tools;
pub mod panel;
pub mod hotkey;
pub mod autostart;
pub mod theme;
pub mod splash;
pub mod windows;
pub mod creator;
pub mod wizard;
pub mod deps;
pub mod observability;
pub mod pi;
pub mod update;

pub(crate) use tools::*;
pub(crate) use panel::*;
pub(crate) use hotkey::*;
pub(crate) use autostart::*;
pub(crate) use theme::*;
pub(crate) use splash::*;
pub(crate) use windows::*;
pub(crate) use creator::*;
pub(crate) use wizard::*;
pub(crate) use deps::*;
pub(crate) use observability::*;
pub(crate) use pi::*;
pub(crate) use update::*;
