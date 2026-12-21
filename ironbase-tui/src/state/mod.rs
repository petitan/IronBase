//! Application state module
//!
//! This module contains all the state structs and enums for the TUI application.
//! The main App struct remains in app.rs and imports from this module.

pub mod bulk;
pub mod connect;
pub mod database;
pub mod distinct;
pub mod export;
pub mod filter;
pub mod fulltext;
pub mod fuzzy;
pub mod index;
pub mod insert;
pub mod query;
pub mod rag;
pub mod schema;
pub mod script;
pub mod search;
pub mod transaction;
pub mod types;
pub mod vector;

// Re-export all types for convenience
pub use bulk::*;
pub use connect::*;
pub use database::*;
pub use distinct::*;
pub use export::*;
pub use filter::*;
pub use fulltext::*;
pub use fuzzy::*;
pub use index::*;
pub use insert::*;
pub use query::*;
pub use rag::*;
pub use schema::*;
pub use script::*;
pub use search::*;
pub use transaction::*;
pub use types::*;
pub use vector::*;
