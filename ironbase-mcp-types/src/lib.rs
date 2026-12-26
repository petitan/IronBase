//! Shared types of the IronBase MCP tools
//!
//! One definition of each tool's wire format, used by the server
//! (`mcp-ironbase-server`) and by its clients, so the two cannot drift apart:
//! - `params` - Argument structs (what a tool accepts)
//! - `defaults` - Default constants and serde default functions of the arguments
//! - `fields` - Names of the fields the server writes into documents
//! - `responses` - Response structs (what a tool returns), per tool group
//! - `tools` - The `Tool` trait and one marker type per tool (name, arguments, response)
//! - `protocol` - Results of the MCP methods that are not tool calls (resources, prompts)

pub mod defaults;
pub mod fields;
pub mod params;
pub mod protocol;
pub mod responses;
pub mod tools;

pub use tools::Tool;
