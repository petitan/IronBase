//! Collection management tool handlers
//!
//! Uses typed parameter structs for compile-time validation.

use crate::acl::SYSTEM_ACL_COLLECTION;
use crate::adapter::IronBaseAdapter;
use crate::error::{ErrorCode, McpError, Result};
use crate::scripting::RAG_CONFIG_COLLECTION;
use ironbase_mcp_types::responses::{
    CollectionCreateResponse, CollectionDropResponse, CollectionListResponse,
    CollectionRenameResponse, SchemaGetResponse, SchemaSetResponse,
};
use serde_json::{json, Value};
use std::sync::Arc;

use super::helpers::validate_collection_name;
use super::params::{
    CollectionCreateParams, CollectionDropParams, CollectionRenameParams, ParseParams,
    SchemaGetParams, SchemaSetParams,
};

/// Dispatch collection tool calls
pub fn dispatch(name: &str, params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    match name {
        "collection_list" => handle_collection_list(adapter),
        "collection_create" => handle_collection_create(params, adapter),
        "collection_drop" => handle_collection_drop(params, adapter),
        "collection_rename" => handle_collection_rename(params, adapter),
        "schema_set" => handle_schema_set(params, adapter),
        "schema_get" => handle_schema_get(params, adapter),
        _ => Err(McpError::invalid_params(format!(
            "Unknown collection tool: {}",
            name
        ))),
    }
}

fn handle_collection_list(adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let collections = adapter.list_collections();
    Ok(serde_json::to_value(CollectionListResponse {
        collections,
    })?)
}

fn handle_collection_create(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: CollectionCreateParams = CollectionCreateParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    adapter.create_collection(&p.collection)?;
    Ok(serde_json::to_value(CollectionCreateResponse {
        success: true,
        collection: p.collection,
    })?)
}

fn handle_collection_drop(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: CollectionDropParams = CollectionDropParams::parse(params)?;
    adapter.drop_collection(&p.collection)?;

    // Also delete ACL for this collection
    let acl_deleted = adapter
        .delete_one(SYSTEM_ACL_COLLECTION, json!({"collection": &p.collection}))
        .unwrap_or(0)
        > 0;

    Ok(serde_json::to_value(CollectionDropResponse {
        success: true,
        dropped: p.collection,
        acl_deleted,
    })?)
}

fn handle_collection_rename(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: CollectionRenameParams = CollectionRenameParams::parse(params)?;
    validate_collection_name(&p.old_collection)?;
    validate_collection_name(&p.new_collection)?;
    adapter.rename_collection(&p.old_collection, &p.new_collection)?;

    // Migrate the system-collection references that key on the collection name
    // (ACL entries and RAG config) so they don't orphan under the old name.
    let acl_migrated = migrate_collection_refs(adapter, SYSTEM_ACL_COLLECTION, &p, "ACL entries")?;
    let rag_migrated =
        migrate_collection_refs(adapter, RAG_CONFIG_COLLECTION, &p, "RAG configuration")?;

    Ok(serde_json::to_value(CollectionRenameResponse {
        success: true,
        old_collection: p.old_collection,
        new_collection: p.new_collection,
        acl_entries_migrated: acl_migrated,
        rag_config_migrated: rag_migrated,
    })?)
}

/// Point the documents of `system_collection` that reference the renamed
/// collection at its new name. A system collection that does not exist yet
/// has nothing to move; any other failure is reported (the rename itself is
/// already done, so the error says so instead of claiming a clean success)
fn migrate_collection_refs(
    adapter: &Arc<IronBaseAdapter>,
    system_collection: &str,
    p: &CollectionRenameParams,
    what: &str,
) -> Result<u64> {
    match adapter.update_many(
        system_collection,
        json!({"collection": &p.old_collection}),
        json!({"$set": {"collection": &p.new_collection}}),
    ) {
        Ok(r) => Ok(r.modified_count),
        Err(e) if e.code == ErrorCode::CollectionNotFound => Ok(0),
        Err(e) => Err(McpError::new(
            e.code,
            format!(
                "Collection '{}' was renamed to '{}', but moving its {} failed: {}",
                p.old_collection, p.new_collection, what, e.message
            ),
        )),
    }
}

fn handle_schema_set(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: SchemaSetParams = SchemaSetParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    let schema = p.schema.filter(|v| !v.is_null());
    adapter.set_schema(&p.collection, schema.clone())?;
    Ok(serde_json::to_value(SchemaSetResponse {
        success: true,
        schema_set: schema.is_some(),
    })?)
}

fn handle_schema_get(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: SchemaGetParams = SchemaGetParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    let schema = adapter.get_schema(&p.collection)?;
    Ok(serde_json::to_value(SchemaGetResponse { schema })?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failed ACL/RAG reference move is reported, not answered with a clean
    /// success (it was turned into `0 migrated`); a missing system
    /// collection still counts as nothing to move
    #[test]
    fn test_rename_reports_a_failed_reference_move() {
        let dir = tempfile::tempdir().unwrap();
        let adapter = Arc::new(IronBaseAdapter::new(dir.path().join("r.mlite")).unwrap());
        adapter.insert_one("a", json!({"x": 1})).unwrap();
        let rename = |old: &str, new: &str| {
            handle_collection_rename(
                json!({"old_collection": old, "new_collection": new}),
                &adapter,
            )
        };

        // No `_system.acl` / RAG config collection yet
        let ok = rename("a", "b").unwrap();
        assert_eq!(ok["acl_entries_migrated"], 0);
        assert_eq!(ok["rag_config_migrated"], 0);

        // A RAG config whose schema rejects the new name: the move fails
        adapter
            .insert_one(RAG_CONFIG_COLLECTION, json!({"collection": "b"}))
            .unwrap();
        adapter
            .set_schema(
                RAG_CONFIG_COLLECTION,
                Some(json!({"type": "object", "properties": {
                    "collection": {"type": "string", "enum": ["b"]}}})),
            )
            .unwrap();
        let err = rename("b", "long_name").unwrap_err();
        assert!(
            err.message.contains("was renamed to 'long_name'")
                && err.message.contains("RAG configuration"),
            "{}",
            err.message
        );
    }
}
