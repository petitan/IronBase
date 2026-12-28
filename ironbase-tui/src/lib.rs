//! IronBase TUI library - everything except the binary's CLI, terminal
//! setup and event loop (`main.rs`)

pub mod app;
pub mod base64_detect;
pub mod config;
pub mod db;
pub(crate) mod export;
pub mod handlers;
pub mod i18n;
pub mod keymap;
pub mod logging;
pub mod mcp;
pub mod modals;
pub mod panes;
#[cfg(test)]
mod readme_keys;
pub mod runtime;
pub mod state;
#[cfg(test)]
pub(crate) mod testing;
pub mod theme;
pub mod ui;
pub mod widgets;
