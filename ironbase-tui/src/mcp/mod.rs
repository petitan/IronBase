//! MCP (Model Context Protocol) client module for IronBase TUI
//!
//! The protocol is the official Rust SDK's (`rmcp`): the client speaks
//! MCP 2026-07-28 to an IronBase server over Streamable HTTP or over the
//! stdio of a server process it starts.

mod client;
mod error;

pub use client::McpClient;
pub use error::{McpError, McpResult};
