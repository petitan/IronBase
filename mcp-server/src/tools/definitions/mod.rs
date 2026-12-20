//! Tool JSON definitions for MCP tools/list
//!
//! This module is organized by domain for better maintainability:
//! - `common` - Reusable field definitions (DRY)
//! - `database` - Database management (db_open, db_stats, etc.)
//! - `collection` - Collection management
//! - `document` - Document CRUD operations
//! - `index` - Index management (B+ tree, fuzzy, fulltext)
//! - `vector` - Vector index and similarity search (HNSW)
//! - `schema` - Schema validation
//! - `script` - Rhai script management
//! - `transaction` - Transaction management
//! - `admin` - Admin operations (require IRONBASE_ADMIN_KEY)
//! - `acl` - Access Control List management
//! - `listener` - HTTP/HTTPS listener configuration

mod acl;
mod admin;
mod auto_embed;
mod collection;
pub mod common;
mod database;
mod document;
mod embedding;
mod index;
mod jobs;
mod listener;
mod rag;
mod retrieval;
mod schema;
mod script;
mod transaction;
mod vector;

use serde_json::{json, Value};

/// Get all tool definitions as JSON
///
/// Returns a JSON object with a "tools" array containing all available
/// MCP tool definitions organized by category.
pub fn get_all_tools_json() -> Value {
    let mut tools = Vec::with_capacity(64);

    // Database Management
    tools.extend(database::tools());

    // Collection Management
    tools.extend(collection::tools());

    // Document CRUD
    tools.extend(document::tools());

    // Index Management & Search
    tools.extend(index::tools());

    // Schema Management
    tools.extend(schema::tools());

    // Script Management
    tools.extend(script::tools());

    // Transaction Management
    tools.extend(transaction::tools());

    // Admin Operations
    tools.extend(admin::tools());

    // ACL Management
    tools.extend(acl::tools());

    // Listener Management
    tools.extend(listener::tools());

    // Vector Index & Similarity Search
    tools.extend(vector::tools());

    // Intent-shaped retrieval (Stage A redesign; supersedes the removed hybrid_search)
    tools.extend(retrieval::tools());

    // Embedding Generation
    tools.extend(embedding::tools());

    // Auto-Embedding Configuration
    tools.extend(auto_embed::tools());

    // Job Management
    tools.extend(jobs::tools());

    // RAG Operations (semantic search with auto-embedding)
    tools.extend(rag::tools());

    json!({ "tools": tools })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_tools_have_required_fields() {
        let tools_json = get_all_tools_json();
        let tools = tools_json["tools"].as_array().unwrap();

        for tool in tools {
            assert!(tool.get("name").is_some(), "Tool missing name: {:?}", tool);
            assert!(
                tool.get("title").is_some(),
                "Tool missing title: {:?}",
                tool
            );
            assert!(
                tool.get("description").is_some(),
                "Tool missing description: {:?}",
                tool
            );
            assert!(
                tool.get("inputSchema").is_some(),
                "Tool missing inputSchema: {:?}",
                tool
            );
        }
    }

    /// `distinct` declares every argument the server accepts (`limit` was
    /// accepted but missing from the schema)
    #[test]
    fn test_distinct_schema_declares_its_params() {
        let params = serde_json::to_value(ironbase_mcp_types::params::DistinctParams {
            collection: "c".into(),
            field: "f".into(),
            query: serde_json::json!({}),
            limit: Some(1),
        })
        .unwrap();
        let tools_json = get_all_tools_json();
        let distinct = tools_json["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "distinct")
            .unwrap();
        let properties = distinct["inputSchema"]["properties"].as_object().unwrap();
        for key in params.as_object().unwrap().keys() {
            assert!(
                properties.contains_key(key),
                "distinct schema lacks `{key}`"
            );
        }
    }

    #[test]
    fn test_tool_count() {
        let tools_json = get_all_tools_json();
        let tools = tools_json["tools"].as_array().unwrap();

        // Verify we have the expected number of tools
        // Database: 4, Collection: 4, Document: 11, Index: 10, Schema: 2,
        // Script: 12, Transaction: 7, Admin: 8, ACL: 5, Listener: 6,
        // Vector: 1, Retrieval(search): 1, Embedding: 6, AutoEmbed: 3, Jobs: 3, RAG: 4 = 87 total
        // (Index consolidation v1.0.5xx: index_create/list/drop/stats are now generic
        //  across subtypes via a `type` param. Removed 6 per-subtype tools:
        //  index_create_fulltext/fuzzy/vector, index_list_fulltext/vector, index_drop_vector.
        //  Vector keeps only vector_search.)
        assert_eq!(tools.len(), 87, "Expected 87 tools, got {}", tools.len());
    }

    /// Every shared `Tool` marker (`ironbase_mcp_types::tools`) names a registered
    /// tool, exactly once; the tools without a marker are the ones listed here.
    #[test]
    fn test_tool_markers_match_registered_tools() {
        use ironbase_mcp_types::tools::TOOL_NAMES;
        use std::collections::HashSet;

        let tools_json = get_all_tools_json();
        let registered: Vec<&str> = tools_json["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();

        let mut markers = HashSet::new();
        for name in TOOL_NAMES {
            assert!(
                registered.contains(name),
                "Tool::NAME '{}' is not a registered tool",
                name
            );
            assert!(markers.insert(*name), "Duplicate Tool::NAME '{}'", name);
        }

        // No marker yet: tools without arguments (except collection_list,
        // db_stats, the embedding model / cache tools, acl_list, acl_cleanup
        // and listener_list, which take `NoParams`).
        let mut without_marker: Vec<&str> = registered
            .iter()
            .copied()
            .filter(|name| !markers.contains(name))
            .collect();
        without_marker.sort_unstable();
        assert_eq!(
            without_marker,
            [
                "db_checkpoint",
                "db_compact",
                "transaction_begin",
                "transaction_status",
            ]
        );
    }

    #[test]
    fn test_no_duplicate_tool_names() {
        let tools_json = get_all_tools_json();
        let tools = tools_json["tools"].as_array().unwrap();

        let mut names: Vec<&str> = tools
            .iter()
            .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
            .collect();

        let original_len = names.len();
        names.sort();
        names.dedup();

        assert_eq!(names.len(), original_len, "Duplicate tool names detected");
    }

    #[test]
    fn test_input_schema_structure() {
        let tools_json = get_all_tools_json();
        let tools = tools_json["tools"].as_array().unwrap();

        for tool in tools {
            let name = tool
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("unknown");
            let schema = tool.get("inputSchema").expect("Missing inputSchema");

            // Every schema should have type = "object"
            assert_eq!(
                schema.get("type").and_then(|t| t.as_str()),
                Some("object"),
                "Tool '{}' inputSchema type is not 'object'",
                name
            );

            // Every schema should have properties (even if empty)
            assert!(
                schema.get("properties").is_some(),
                "Tool '{}' missing properties in inputSchema",
                name
            );
        }
    }

    #[test]
    fn test_no_top_level_oneof_allof_anyof() {
        // Anthropic API rejects oneOf/allOf/anyOf at the top level of inputSchema.
        // Nested usage (inside properties) is allowed.
        let tools_json = get_all_tools_json();
        let tools = tools_json["tools"].as_array().unwrap();

        for tool in tools {
            let name = tool
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("unknown");
            let schema = tool.get("inputSchema").expect("Missing inputSchema");

            for keyword in &["oneOf", "allOf", "anyOf"] {
                assert!(
                    schema.get(keyword).is_none(),
                    "Tool '{}' has '{}' at top level of inputSchema. \
                     Anthropic API does not support this. \
                     Move the logic into the description or handle it server-side.",
                    name,
                    keyword
                );
            }
        }
    }
}
