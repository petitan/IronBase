// src/resources.rs
// MCP Resources implementation - exposes database structure as readable resources

use crate::adapter::IronBaseAdapter;
pub use ironbase_mcp_types::protocol::{
    Resource, ResourceContent, ResourcesListResponse, ResourcesReadResponse,
};
use serde_json::{json, Value};

/// Every resource of the database: its statistics, and for each visible,
/// non-system collection (by name) its overview, schema and indexes
pub fn get_resources_list(adapter: &IronBaseAdapter) -> Value {
    let mut resources = vec![Resource {
        uri: "ironbase://stats".to_string(),
        name: "Database Statistics".to_string(),
        description: Some("Overall database statistics and metrics".to_string()),
        mime_type: Some("application/json".to_string()),
    }];

    // Sorted by name: the storage lists collections in hash-map order
    let mut collections = adapter.list_collections();
    collections.sort();
    for coll_name in collections {
        // System collections are not listed (they can still be read if authorized)
        if coll_name.starts_with("_system.") {
            continue;
        }
        resources.push(Resource {
            uri: format!("ironbase://collections/{}", coll_name),
            name: coll_name.clone(),
            description: Some(format!("Collection: {}", coll_name)),
            mime_type: Some("application/json".to_string()),
        });
        resources.push(Resource {
            uri: format!("ironbase://schemas/{}", coll_name),
            name: format!("{} schema", coll_name),
            description: Some(format!("JSON Schema for collection {}", coll_name)),
            mime_type: Some("application/schema+json".to_string()),
        });
        resources.push(Resource {
            uri: format!("ironbase://indexes/{}", coll_name),
            name: format!("{} indexes", coll_name),
            description: Some(format!("Index definitions for collection {}", coll_name)),
            mime_type: Some("application/json".to_string()),
        });
    }

    serde_json::to_value(ResourcesListResponse { resources })
        .unwrap_or_else(|_| json!({"resources": []}))
}

/// One text content, as `resources/read` returns it
fn text_content(uri: String, mime_type: &str, text: String) -> Value {
    serde_json::to_value(ResourcesReadResponse {
        contents: vec![ResourceContent {
            uri,
            mime_type: Some(mime_type.to_string()),
            text: Some(text),
        }],
    })
    .unwrap_or_else(|_| json!({"contents": []}))
}

/// Read a specific resource by URI
pub fn read_resource(adapter: &IronBaseAdapter, uri: &str) -> Result<Value, String> {
    // Parse the URI
    if !uri.starts_with("ironbase://") {
        return Err(format!(
            "Invalid resource URI: {}. Must start with ironbase://",
            uri
        ));
    }

    let path = &uri["ironbase://".len()..];
    let parts: Vec<&str> = path.splitn(2, '/').collect();

    match parts.as_slice() {
        ["stats"] => read_stats_resource(adapter),
        ["collections", name] => read_collection_resource(adapter, name),
        ["schemas", name] => read_schema_resource(adapter, name),
        ["indexes", name] => read_indexes_resource(adapter, name),
        _ => Err(format!("Unknown resource type in URI: {}", uri)),
    }
}

fn read_stats_resource(adapter: &IronBaseAdapter) -> Result<Value, String> {
    let stats = adapter.stats();

    Ok(text_content(
        "ironbase://stats".to_string(),
        "application/json",
        serde_json::to_string_pretty(&stats).unwrap_or_else(|_| "{}".to_string()),
    ))
}

fn read_collection_resource(adapter: &IronBaseAdapter, name: &str) -> Result<Value, String> {
    // Get collection info: document count and sample document structure
    let count = adapter
        .count_documents(name, json!({}))
        .map_err(|e| e.to_string())?;

    // Get one sample document to show structure
    let sample = adapter
        .find_one(name, json!({}))
        .map_err(|e| e.to_string())?;

    let info = json!({
        "collection": name,
        "documentCount": count,
        "sampleDocument": sample
    });

    Ok(text_content(
        format!("ironbase://collections/{}", name),
        "application/json",
        serde_json::to_string_pretty(&info).unwrap_or_else(|_| "{}".to_string()),
    ))
}

fn read_schema_resource(adapter: &IronBaseAdapter, name: &str) -> Result<Value, String> {
    let schema = adapter.get_schema(name).map_err(|e| e.to_string())?;

    let schema_text = match schema {
        Some(s) => serde_json::to_string_pretty(&s).unwrap_or_else(|_| "null".to_string()),
        None => "null".to_string(),
    };

    Ok(text_content(
        format!("ironbase://schemas/{}", name),
        "application/schema+json",
        schema_text,
    ))
}

fn read_indexes_resource(adapter: &IronBaseAdapter, name: &str) -> Result<Value, String> {
    let indexes = adapter.list_indexes(name).map_err(|e| e.to_string())?;

    Ok(text_content(
        format!("ironbase://indexes/{}", name),
        "application/json",
        serde_json::to_string_pretty(&indexes).unwrap_or_else(|_| "[]".to_string()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resource_serialization() {
        let resource = Resource {
            uri: "ironbase://stats".to_string(),
            name: "Database Statistics".to_string(),
            description: Some("Test".to_string()),
            mime_type: Some("application/json".to_string()),
        };

        let json = serde_json::to_value(&resource).unwrap();
        assert_eq!(json["uri"], "ironbase://stats");
        assert_eq!(json["name"], "Database Statistics");
        assert_eq!(json["mimeType"], "application/json");
    }
}
