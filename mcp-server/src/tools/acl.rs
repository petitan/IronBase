//! ACL management tool handlers
//!
//! Uses typed parameter structs for compile-time validation.

use crate::acl::{Permissions, Principal, SYSTEM_ACL_COLLECTION};
use crate::adapter::{FindOptions, IronBaseAdapter};
use crate::error::{McpError, Result};
use serde_json::{json, Value};
use std::sync::Arc;

use super::params::{AclCollectionParams, AclSetParams, ParseParams};
use ironbase_mcp_types::responses::{
    AclCleanupResponse, AclDeleteResponse, AclDocument, AclGetResponse, AclListResponse,
    AclSetResponse,
};

/// Dispatch ACL tool calls
pub fn dispatch(name: &str, params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    match name {
        "acl_list" => handle_acl_list(adapter),
        "acl_get" => handle_acl_get(params, adapter),
        "acl_set" => handle_acl_set(params, adapter),
        "acl_delete" => handle_acl_delete(params, adapter),
        "acl_cleanup" => handle_acl_cleanup(adapter),
        _ => Err(McpError::invalid_params(format!(
            "Unknown ACL tool: {}",
            name
        ))),
    }
}

fn handle_acl_list(adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let response = match adapter.find(SYSTEM_ACL_COLLECTION, json!({}), FindOptions::default()) {
        Ok(result) => {
            // A document of another shape is skipped, as the live ACL loader
            // skips it (it is not enforced either); one bad entry must not
            // hide the others. acl_get on its collection names the problem.
            let rules: Vec<AclDocument> = result
                .documents
                .into_iter()
                .filter_map(|doc| match acl_document(doc) {
                    Ok(doc) => Some(doc),
                    Err(e) => {
                        tracing::warn!("acl_list: skipping a stored ACL document: {}", e.message);
                        None
                    }
                })
                .collect();
            AclListResponse {
                count: rules.len(),
                rules,
                note: "Built-in rules (_system.* protection) are not shown here".to_string(),
            }
        }
        // Collection doesn't exist yet - no custom rules
        Err(_) => AclListResponse {
            rules: vec![],
            count: 0,
            note: "No custom ACL rules defined. Default rules apply.".to_string(),
        },
    };
    Ok(serde_json::to_value(response)?)
}

/// A stored ACL document as the ACL tools report it
fn acl_document(doc: Value) -> Result<AclDocument> {
    serde_json::from_value(doc)
        .map_err(|e| McpError::internal(format!("Invalid stored ACL document: {}", e)))
}

fn handle_acl_get(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: AclCollectionParams = AclCollectionParams::parse(params)?;

    let response =
        match adapter.find_one(SYSTEM_ACL_COLLECTION, json!({"collection": &p.collection})) {
            Ok(Some(doc)) => AclGetResponse::Set(acl_document(doc)?),
            Ok(None) | Err(_) => AclGetResponse::NotSet {
                collection: p.collection,
                rules: (),
                note: "No custom ACL for this collection. Default rules apply.".to_string(),
            },
        };
    Ok(serde_json::to_value(response)?)
}

fn handle_acl_set(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: AclSetParams = AclSetParams::parse(params)?;

    // Validate that collection exists (except for wildcard "*")
    if p.collection != "*" {
        let collections = adapter.list_collections();
        if !collections.contains(&p.collection) {
            return Err(McpError::invalid_params(format!(
                "Collection '{}' does not exist. Create it first before setting ACL.",
                p.collection
            )));
        }
    }

    // Parse rules
    let mut parsed_rules: Vec<Value> = Vec::new();
    for rule_value in &p.rules {
        let principal_str = rule_value
            .get("principal")
            .and_then(|v| v.as_str())
            .ok_or_else(|| McpError::invalid_params("Rule missing 'principal'"))?;

        let permissions_str = rule_value
            .get("permissions")
            .and_then(|v| v.as_str())
            .ok_or_else(|| McpError::invalid_params("Rule missing 'permissions'"))?;

        // Validate principal format
        let principal = Principal::parse(principal_str)?;
        let permissions = Permissions::parse(permissions_str);

        parsed_rules.push(json!({
            "principal": principal,
            "permissions": permissions
        }));
    }

    let acl_doc = json!({
        "collection": &p.collection,
        "rules": parsed_rules
    });

    // Atomic upsert into _system.acl (TOCTOU fix: no find_one + update/insert race)
    let filter = json!({"collection": &p.collection});
    adapter.update_one_with_options(
        SYSTEM_ACL_COLLECTION,
        filter,
        json!({"$set": acl_doc}),
        true, // upsert = true
    )?;

    Ok(serde_json::to_value(AclSetResponse {
        success: true,
        collection: p.collection,
        rules_count: parsed_rules.len(),
        note: "ACL updated and live config reloaded. Changes are active immediately.".to_string(),
    })?)
}

fn handle_acl_delete(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    let p: AclCollectionParams = AclCollectionParams::parse(params)?;

    // Prevent deleting built-in rules
    if p.collection == "_system.*" {
        return Err(McpError::invalid_params(
            "Cannot delete built-in _system.* ACL rules",
        ));
    }

    let filter = json!({"collection": &p.collection});
    let deleted = adapter.delete_one(SYSTEM_ACL_COLLECTION, filter)?;

    Ok(serde_json::to_value(AclDeleteResponse {
        success: true,
        collection: p.collection,
        deleted: deleted > 0,
        note: if deleted > 0 {
            "ACL deleted and live config reloaded. Default rules now apply."
        } else {
            "No custom ACL found for this collection."
        }
        .to_string(),
    })?)
}

fn handle_acl_cleanup(adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    // Every collection, the hidden ones too: a hidden collection exists, and
    // its rules are no orphans (`list_collections` leaves it out)
    let existing_collections = adapter.list_all_collections();

    // Get all ACL rules
    let acl_result = adapter.find(SYSTEM_ACL_COLLECTION, json!({}), FindOptions::default())?;

    let mut orphans: Vec<String> = Vec::new();
    for doc in &acl_result.documents {
        if let Some(coll) = doc.get("collection").and_then(|v| v.as_str()) {
            // Skip wildcard rules: `*` and `prefix.*` are patterns, which the
            // ACL matcher applies to every collection they cover
            if coll.contains('*') {
                continue;
            }
            // Check if collection exists
            if !existing_collections.contains(&coll.to_string()) {
                orphans.push(coll.to_string());
            }
        }
    }

    // Delete orphan ACLs
    let mut deleted_count = 0;
    for orphan in &orphans {
        let filter = json!({"collection": orphan});
        if adapter
            .delete_one(SYSTEM_ACL_COLLECTION, filter)
            .unwrap_or(0)
            > 0
        {
            deleted_count += 1;
        }
    }

    Ok(serde_json::to_value(AclCleanupResponse {
        success: true,
        orphans_found: orphans.len(),
        orphans_deleted: deleted_count,
        collections: orphans,
    })?)
}
