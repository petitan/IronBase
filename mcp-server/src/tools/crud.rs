//! CRUD tool handlers: find, insert, update, delete, count, distinct, aggregate
//!
//! Uses typed parameter structs for compile-time validation.
//! Supports auto-embedding: if enabled on a collection, embeddings are
//! automatically generated from source fields on insert/update.

use crate::adapter::{FindOptions, IronBaseAdapter};
use crate::embedding::EmbeddingManager;
use crate::error::{McpError, Result};
use crate::scripting::ScriptLimits;
use ironbase_mcp_types::responses::{
    AggregateResponse, CountResponse, DeleteResponse, DistinctResponse, FindResponse,
    InsertManyResponse, InsertOneResponse, UpdateManyResponse, UpdateOneResponse,
};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::auto_embed::{source_hash, source_hash_field, write_fields};
use super::helpers::{
    check_cancelled, parse_sort_value, validate_collection_name, validate_document,
    validate_filter, validate_update, DEFAULT_QUERY_LIMIT,
};
use super::params::{
    AggregateParams, CountParams, DeleteParams, DistinctParams, FindOneParams, FindParams,
    InsertManyParams, InsertOneParams, ParseParams, UpdateManyParams, UpdateOneParams,
};
use ironbase_core::value_utils::{get_nested_value, set_nested_value};

/// Dispatch CRUD tool calls
pub fn dispatch(
    name: &str,
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    limits: Option<&ScriptLimits>,
    cancel_flag: Option<Arc<AtomicBool>>,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Result<Value> {
    match name {
        "insert_one" => handle_insert_one(params, adapter, embedding_manager),
        "insert_many" => handle_insert_many(params, adapter, embedding_manager),
        "find" => handle_find(params, adapter, limits, cancel_flag),
        "find_one" => handle_find_one(params, adapter),
        "update_one" => handle_update_one(params, adapter, embedding_manager),
        "update_many" => handle_update_many(params, adapter, embedding_manager),
        "delete_one" => handle_delete_one(params, adapter),
        "delete_many" => handle_delete_many(params, adapter),
        "count" => handle_count_documents(params, adapter),
        "distinct" => handle_distinct(params, adapter),
        "aggregate" => handle_aggregate(params, adapter),
        _ => Err(McpError::invalid_params(format!(
            "Unknown CRUD tool: {}",
            name
        ))),
    }
}

/// Apply auto-embedding to a document if configured for the collection
fn apply_auto_embedding(
    document: &mut Value,
    config: &ironbase_core::storage::AutoEmbeddingConfig,
    manager: &EmbeddingManager,
) -> Result<bool> {
    // Skip if target field already exists and skip_if_exists is true
    if config.skip_if_exists && get_nested_value(document, &config.target_field).is_some() {
        return Ok(false);
    }

    // Get source text
    let source_text = match get_nested_value(document, &config.source_field) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(), // Convert non-strings to JSON string
        None => return Ok(false),         // No source field, skip
    };

    if source_text.is_empty() {
        return Ok(false);
    }

    // Generate embedding
    let provider = manager.get_provider(&config.provider).ok_or_else(|| {
        McpError::internal(format!(
            "Embedding provider '{}' not available",
            config.provider
        ))
    })?;

    let embedding = provider
        .embed(&source_text)
        .map_err(|e| McpError::internal(format!("Embedding generation failed: {}", e)))?;

    // Validate dimension if specified
    if let Some(expected_dim) = config.dimension {
        if embedding.len() != expected_dim {
            return Err(McpError::internal(format!(
                "Embedding dimension mismatch: expected {}, got {}",
                expected_dim,
                embedding.len()
            )));
        }
    }

    Ok(store_embedding_in(
        document,
        config,
        &source_text,
        &embedding,
    ))
}

/// Write `embedding` into `document` with the hash of `source_text` (D4),
/// during a re-embed also into its shadow field (D3). A dotted field name is
/// a path, as in the `$set` the update path writes with (#296: the insert
/// paths wrote a literal `"a.b"` key, which queries, the vector index and
/// later updates do not see). Returns whether the vector was written: a path
/// through a non-object value cannot hold it.
fn store_embedding_in(
    document: &mut Value,
    config: &ironbase_core::storage::AutoEmbeddingConfig,
    source_text: &str,
    embedding: &[f32],
) -> bool {
    if !path_runs_through_objects(document, &config.target_field) {
        return false;
    }
    let hash = source_hash(source_text);
    let mut stored = true;
    for field in write_fields(config) {
        set_nested_value(document, &source_hash_field(&field), json!(hash));
        set_nested_value(document, &field, json!(embedding));
        stored &= get_nested_value(document, &field).is_some();
    }
    stored
}

/// Whether every existing value above `path` in `document` is an object, so
/// writing at `path` adds fields and nothing else. Through an array a
/// numeric part is an index, which `set_nested_value` extends the array to
/// (a huge index allocates without bound) and a non-numeric part (the source
/// hash `<n>_source_hash`) is dropped; a scalar cannot hold a field at all.
fn path_runs_through_objects(document: &Value, path: &str) -> bool {
    let mut current = document;
    for part in path.split('.') {
        match current {
            Value::Object(map) => match map.get(part) {
                Some(next) => current = next,
                None => return true,
            },
            _ => return false,
        }
    }
    true
}

/// The `$set` that writes the vectors and source hashes `document` holds
/// (after `store_embedding_in`) into the stored document
fn embedding_set(document: &Value, config: &ironbase_core::storage::AutoEmbeddingConfig) -> Value {
    let mut set = serde_json::Map::new();
    for field in write_fields(config) {
        for path in [source_hash_field(&field), field] {
            if let Some(value) = get_nested_value(document, &path) {
                set.insert(path, value.clone());
            }
        }
    }
    json!({ "$set": set })
}

/// Whether `update` writes `field`, or a path above or below it. A
/// replacement document (no `$` operators) writes every field.
fn update_touches_field(update: &Value, field: &str) -> bool {
    let Some(ops) = update.as_object() else {
        return false;
    };
    let related = |path: &str| {
        path == field
            || path.starts_with(&format!("{}.", field))
            || field.starts_with(&format!("{}.", path))
    };
    ops.iter().any(|(op, spec)| {
        if !op.starts_with('$') {
            return true;
        }
        spec.as_object().is_some_and(|paths| {
            paths.iter().any(|(path, value)| {
                // $rename also writes the new name
                related(path) || (op == "$rename" && value.as_str().is_some_and(related))
            })
        })
    })
}

/// The auto-embedding config of `collection` when `update` changes its
/// source field and does not write the target itself (a caller-supplied
/// embedding is kept). Updates used to leave the old embedding in place
/// (hybrid review F3).
fn reembed_config_for_update(
    adapter: &IronBaseAdapter,
    collection: &str,
    update: &Value,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Option<ironbase_core::storage::AutoEmbeddingConfig> {
    embedding_manager.as_ref()?;
    let config = adapter.get_auto_embedding_config(collection).ok()??;
    (config.enabled
        && update_touches_field(update, &config.source_field)
        && !update_touches_field(update, &config.target_field))
    .then_some(config)
}

/// Documents re-embedded per provider batch after an update
const REEMBED_BATCH: usize = 64;

/// Re-embed the documents `ids` from their current source field after an
/// update changed it. `skip_if_exists` does not apply: the existing
/// embedding was made from the old text. A document whose source is gone
/// or empty loses its embedding instead of keeping a stale one; one whose
/// stored source hash shows the text did not change keeps its embedding
/// (D4). Returns how many documents were re-embedded.
fn refresh_auto_embeddings(
    adapter: &IronBaseAdapter,
    collection: &str,
    config: &ironbase_core::storage::AutoEmbeddingConfig,
    manager: &EmbeddingManager,
    ids: &[Value],
) -> Result<usize> {
    let provider = manager.get_provider(&config.provider).ok_or_else(|| {
        McpError::internal(format!(
            "Embedding provider '{}' not available",
            config.provider
        ))
    })?;
    let fields = write_fields(config);
    let vector_and_hash = |hash: Option<&str>, embedding: Option<&[f32]>| {
        let mut map = serde_json::Map::new();
        for field in &fields {
            map.insert(field.clone(), embedding.map_or(json!(""), |e| json!(e)));
            map.insert(source_hash_field(field), json!(hash.unwrap_or("")));
        }
        Value::Object(map)
    };
    let mut refreshed = 0;
    for batch in ids.chunks(REEMBED_BATCH) {
        check_cancelled()?;
        let mut texts: Vec<(Value, String)> = Vec::new();
        for id in batch {
            let Some(doc) = adapter.find_one(collection, json!({"_id": id}))? else {
                continue; // deleted since
            };
            let text = match get_nested_value(&doc, &config.source_field) {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            if text.is_empty() {
                adapter.update_one(
                    collection,
                    json!({"_id": id}),
                    json!({"$unset": vector_and_hash(None, None)}),
                )?;
            } else if fields.iter().any(|field| {
                get_nested_value(&doc, field).is_none()
                    || get_nested_value(&doc, &source_hash_field(field)).and_then(|h| h.as_str())
                        != Some(&source_hash(&text))
            }) {
                texts.push((id.clone(), text));
            }
        }
        if texts.is_empty() {
            continue;
        }
        let refs: Vec<&str> = texts.iter().map(|(_, t)| t.as_str()).collect();
        let embeddings = provider
            .embed_batch(&refs)
            .map_err(|e| McpError::internal(format!("Embedding generation failed: {}", e)))?;
        for ((id, text), embedding) in texts.iter().zip(embeddings) {
            if let Some(expected_dim) = config.dimension {
                if embedding.len() != expected_dim {
                    return Err(McpError::internal(format!(
                        "Embedding dimension mismatch: expected {}, got {}",
                        expected_dim,
                        embedding.len()
                    )));
                }
            }
            adapter.update_one(
                collection,
                json!({"_id": id}),
                json!({"$set": vector_and_hash(Some(&source_hash(text)), Some(&embedding))}),
            )?;
            refreshed += 1;
        }
    }
    Ok(refreshed)
}

/// Outcome of re-embedding after an update, as the update responses report
/// it: the number of re-embedded documents (absent when none) or the error
#[derive(Default)]
struct RefreshReport {
    auto_embedded_count: Option<usize>,
    auto_embed_error: Option<String>,
}

/// Re-embed after an update and report the outcome. The update is already
/// stored, so an embedding failure is reported, not returned as the tool's
/// error.
fn report_refresh(
    adapter: &IronBaseAdapter,
    collection: &str,
    config: &ironbase_core::storage::AutoEmbeddingConfig,
    manager: &EmbeddingManager,
    ids: &[Value],
) -> RefreshReport {
    match refresh_auto_embeddings(adapter, collection, config, manager, ids) {
        Ok(0) => RefreshReport::default(),
        Ok(n) => RefreshReport {
            auto_embedded_count: Some(n),
            auto_embed_error: None,
        },
        Err(e) => {
            tracing::warn!(
                "Auto-embedding after update failed in '{}': {}",
                collection,
                e
            );
            RefreshReport {
                auto_embedded_count: None,
                auto_embed_error: Some(e.to_string()),
            }
        }
    }
}

fn handle_insert_one(
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Result<Value> {
    check_cancelled()?;

    let p: InsertOneParams = InsertOneParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    validate_document(&p.document)?;

    let mut document = p.document;

    // Apply auto-embedding if configured
    let mut embedding_applied = false;
    if let Some(manager) = embedding_manager.as_ref() {
        if let Ok(Some(config)) = adapter.get_auto_embedding_config(&p.collection) {
            if config.enabled {
                embedding_applied = apply_auto_embedding(&mut document, &config, manager)?;
            }
        }
    }

    let inserted_id = adapter.insert_one(&p.collection, document)?;

    Ok(serde_json::to_value(InsertOneResponse {
        inserted_id,
        auto_embedded: embedding_applied.then_some(true),
    })?)
}

fn handle_insert_many(
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Result<Value> {
    check_cancelled()?;

    let p: InsertManyParams = InsertManyParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    let mut documents = p.documents;
    let mut embeddings_applied = 0;

    // Apply auto-embedding if configured
    if let Some(manager) = embedding_manager.as_ref() {
        if let Ok(Some(config)) = adapter.get_auto_embedding_config(&p.collection) {
            if config.enabled {
                // Batch embedding for efficiency
                let provider = manager.get_provider(&config.provider);

                if let Some(provider) = provider {
                    // Collect texts that need embedding
                    let texts_with_indices: Vec<(usize, String)> = documents
                        .iter()
                        .enumerate()
                        .filter_map(|(i, doc)| {
                            // Skip if target exists and skip_if_exists is true
                            if config.skip_if_exists
                                && get_nested_value(doc, &config.target_field).is_some()
                            {
                                return None;
                            }
                            // Get source text
                            match get_nested_value(doc, &config.source_field) {
                                Some(Value::String(text)) if !text.is_empty() => {
                                    Some((i, text.clone()))
                                }
                                Some(other) => {
                                    let text = other.to_string();
                                    if !text.is_empty() {
                                        Some((i, text))
                                    } else {
                                        None
                                    }
                                }
                                None => None,
                            }
                        })
                        .collect();

                    if !texts_with_indices.is_empty() {
                        let text_refs: Vec<&str> =
                            texts_with_indices.iter().map(|(_, t)| t.as_str()).collect();

                        // Generate embeddings in batch
                        let embeddings = provider.embed_batch(&text_refs).map_err(|e| {
                            McpError::internal(format!("Batch embedding failed: {}", e))
                        })?;

                        // Apply embeddings to documents
                        for ((idx, text), embedding) in
                            texts_with_indices.iter().zip(embeddings.iter())
                        {
                            if store_embedding_in(&mut documents[*idx], &config, text, embedding) {
                                embeddings_applied += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    let inserted_ids = adapter.insert_many(&p.collection, documents)?;

    Ok(serde_json::to_value(InsertManyResponse {
        inserted_count: inserted_ids.len(),
        inserted_ids,
        auto_embedded_count: (embeddings_applied > 0).then_some(embeddings_applied),
    })?)
}

fn handle_find(
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    limits: Option<&ScriptLimits>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<Value> {
    // Check for cancellation before starting potentially slow operation
    check_cancelled()?;

    let p: FindParams = FindParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    // Use dynamic limit from ScriptLimits if available, otherwise default
    let max_limit = limits
        .map(|l| l.max_find_documents)
        .unwrap_or(DEFAULT_QUERY_LIMIT);

    // Apply limit: user's limit capped at max_limit, or max_limit if not specified
    let effective_limit = p.limit.map(|l| l.min(max_limit)).or(Some(max_limit));

    // Get max_result_size from ScriptLimits for OOM protection; without
    // ScriptLimits (stdio transport) fall back to the RAM-based default
    let max_response_bytes = Some(
        limits
            .map(|l| l.max_result_size)
            .unwrap_or_else(ironbase_core::calculate_safe_response_limit),
    );

    let options = FindOptions {
        projection: p.projection,
        sort: parse_sort_value(p.sort)?,
        limit: effective_limit,
        skip: p.skip,
        include_total: p.include_total,
        max_response_bytes,
        cancel_flag,
    };

    let result = adapter.find(&p.collection, p.query, options)?;
    Ok(serde_json::to_value(FindResponse {
        count: result.documents.len(),
        documents: result.documents,
        total: result.total,
    })?)
}

fn handle_find_one(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: FindOneParams = FindOneParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    // Build FindOptions with projection (core handles projection)
    let options = if let Some(proj) = p.projection {
        let proj_map: std::collections::HashMap<String, i32> = serde_json::from_value(proj)
            .map_err(|e| McpError::invalid_params(format!("Invalid projection format: {}", e)))?;
        ironbase_core::find_options::FindOptions::new().with_projection(proj_map)
    } else {
        ironbase_core::find_options::FindOptions::new()
    };

    // Core handles projection - consistent with find_with_options
    let document = adapter.find_one_with_options(&p.collection, p.query, options)?;
    Ok(json!({"document": document}))
}

fn handle_update_one(
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Result<Value> {
    check_cancelled()?;

    let p: UpdateOneParams = UpdateOneParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    validate_filter(&p.filter)?;
    validate_update(&p.update)?;

    // When the source field changes, pin the update to the document it
    // matches now, so the re-embedded document is the one that changed
    let reembed = reembed_config_for_update(adapter, &p.collection, &p.update, embedding_manager);
    let mut filter = p.filter;
    let mut target_id = None;
    if reembed.is_some() {
        target_id = adapter
            .find_one(&p.collection, filter.clone())?
            .and_then(|doc| doc.get("_id").cloned());
        if let Some(ref id) = target_id {
            filter = json!({"$and": [filter, {"_id": id}]});
        }
    }

    // Use update_one_with_options for upsert support
    let result = adapter.update_one_with_options(&p.collection, filter, p.update, p.upsert)?;

    let mut embedding_applied = false;
    let mut upsert_embed_error = None;

    if let Some(ref upserted_id) = result.upserted_doc_id {
        // FIX: Apply auto-embedding to newly upserted document
        // When upsert creates a new document, it bypasses the insert_one handler
        // which normally applies auto-embedding. We need to do it here.
        if let Some(manager) = embedding_manager.as_ref() {
            if let Ok(Some(config)) = adapter.get_auto_embedding_config(&p.collection) {
                if config.enabled {
                    // Fetch the newly inserted document by its typed `_id`
                    // (the text `upserted_id` also matches a string `_id`
                    // of the same text, and the vector went to that one)
                    let query = json!({"_id": upserted_id});
                    if let Ok(Some(mut doc)) = adapter.find_one(&p.collection, query.clone()) {
                        // Embed, then write the embedding with its source hash
                        // and shadow (the target alone lost them). The
                        // document is stored, so a failure is reported, not
                        // returned as the tool's error
                        let stored =
                            apply_auto_embedding(&mut doc, &config, manager).and_then(|embedded| {
                                match embedded {
                                    true => adapter
                                        .update_one(
                                            &p.collection,
                                            query,
                                            embedding_set(&doc, &config),
                                        )
                                        .map(|r| r.matched_count > 0),
                                    false => Ok(false),
                                }
                            });
                        match stored {
                            Ok(applied) => embedding_applied = applied,
                            Err(e) => {
                                tracing::warn!(
                                    "Auto-embedding of the upserted document failed in '{}': {}",
                                    p.collection,
                                    e
                                );
                                upsert_embed_error = Some(e.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    // Matched, not modified: an update that leaves the document as it was
    // still refreshes a vector stored without a source hash (the hash
    // check skips documents whose vector matches their text)
    let mut refresh = RefreshReport::default();
    if let (Some(config), Some(id), Some(manager)) = (&reembed, target_id, embedding_manager) {
        if result.matched_count > 0 {
            refresh = report_refresh(adapter, &p.collection, config, manager, &[id]);
        }
    }

    // upserted_id only when the upsert inserted
    Ok(serde_json::to_value(UpdateOneResponse {
        matched_count: result.matched_count,
        modified_count: result.modified_count,
        upserted_id: result.upserted_id,
        auto_embedded: embedding_applied.then_some(true),
        auto_embedded_count: refresh.auto_embedded_count,
        auto_embed_error: refresh.auto_embed_error.or(upsert_embed_error),
    })?)
}

fn handle_update_many(
    params: Value,
    adapter: &Arc<IronBaseAdapter>,
    embedding_manager: &Option<Arc<EmbeddingManager>>,
) -> Result<Value> {
    check_cancelled()?;

    // Note: UpdateManyParams doesn't have upsert field - this is by design.
    // MongoDB supports upsert for updateMany, but our API explicitly doesn't
    // to prevent accidental bulk upserts. Use update_one with upsert=true instead.
    let p: UpdateManyParams = UpdateManyParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    validate_filter(&p.filter)?;
    validate_update(&p.update)?;

    // When the source field changes, note the matching documents first:
    // the update may make them stop matching the filter
    let reembed = reembed_config_for_update(adapter, &p.collection, &p.update, embedding_manager);
    let ids: Vec<Value> = if reembed.is_some() {
        let options = FindOptions {
            projection: Some(json!({"_id": 1})),
            ..Default::default()
        };
        adapter
            .find(&p.collection, p.filter.clone(), options)?
            .documents
            .into_iter()
            .filter_map(|doc| doc.get("_id").cloned())
            .collect()
    } else {
        Vec::new()
    };

    let result = adapter.update_many(&p.collection, p.filter, p.update)?;
    let mut refresh = RefreshReport::default();
    if let (Some(config), Some(manager)) = (&reembed, embedding_manager) {
        if result.matched_count > 0 {
            refresh = report_refresh(adapter, &p.collection, config, manager, &ids);
        }
    }
    Ok(serde_json::to_value(UpdateManyResponse {
        matched_count: result.matched_count,
        modified_count: result.modified_count,
        auto_embedded_count: refresh.auto_embedded_count,
        auto_embed_error: refresh.auto_embed_error,
    })?)
}

fn handle_delete_one(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: DeleteParams = DeleteParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    validate_filter(&p.filter)?;

    let deleted_count = adapter.delete_one(&p.collection, p.filter)?;
    Ok(serde_json::to_value(DeleteResponse { deleted_count })?)
}

fn handle_delete_many(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: DeleteParams = DeleteParams::parse(params)?;
    validate_collection_name(&p.collection)?;
    validate_filter(&p.filter)?;

    let deleted_count = adapter.delete_many(&p.collection, p.filter)?;
    Ok(serde_json::to_value(DeleteResponse { deleted_count })?)
}

fn handle_count_documents(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: CountParams = CountParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    let count = adapter.count_documents(&p.collection, p.query)?;
    Ok(serde_json::to_value(CountResponse { count })?)
}

fn handle_distinct(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: DistinctParams = DistinctParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    let all_values = adapter.distinct(&p.collection, &p.field, p.query)?;

    // Apply limit if specified (bounded by DEFAULT_QUERY_LIMIT for safety)
    let limit = p
        .limit
        .map(|l| l.min(DEFAULT_QUERY_LIMIT))
        .unwrap_or(all_values.len());
    let values: Vec<_> = all_values.into_iter().take(limit).collect();

    Ok(serde_json::to_value(DistinctResponse {
        count: values.len(),
        values,
    })?)
}

fn handle_aggregate(params: Value, adapter: &Arc<IronBaseAdapter>) -> Result<Value> {
    check_cancelled()?;

    let p: AggregateParams = AggregateParams::parse(params)?;
    validate_collection_name(&p.collection)?;

    let results = adapter.aggregate(&p.collection, p.pipeline)?;
    Ok(serde_json::to_value(AggregateResponse {
        count: results.len(),
        results,
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedding::{EmbeddingProvider, EmbeddingResult};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::TempDir;

    /// Embeds a text as [length, 1]; counts the texts it embedded
    struct CountingProvider(Arc<AtomicUsize>);

    impl EmbeddingProvider for CountingProvider {
        fn embed(&self, text: &str) -> EmbeddingResult<Vec<f32>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(vec![text.chars().count() as f32, 1.0])
        }
        fn dimension(&self) -> usize {
            2
        }
        fn model_name(&self) -> &str {
            "counting"
        }
        fn provider_name(&self) -> &str {
            "counting"
        }
    }

    fn setup() -> (
        Arc<IronBaseAdapter>,
        Option<Arc<EmbeddingManager>>,
        Arc<AtomicUsize>,
        TempDir,
    ) {
        let tmp = TempDir::new().unwrap();
        let adapter = Arc::new(
            IronBaseAdapter::new(tmp.path().join("t.mlite").to_string_lossy().to_string()).unwrap(),
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let mut manager = EmbeddingManager::new();
        manager.register_provider("counting", Arc::new(CountingProvider(calls.clone())));
        let manager = Some(Arc::new(manager));
        for (id, content) in [(1, "abc"), (2, "abcd"), (3, "xy")] {
            adapter
                .insert_one(
                    "kb",
                    json!({"_id": id, "group": "g", "content": content, "embedding": [0.0, 0.0]}),
                )
                .unwrap();
        }
        adapter
            .set_auto_embedding_config(
                "kb",
                Some(ironbase_core::storage::AutoEmbeddingConfig {
                    enabled: true,
                    source_field: "content".to_string(),
                    target_field: "embedding".to_string(),
                    provider: "counting".to_string(),
                    dimension: Some(2),
                    skip_if_exists: true,
                    ..Default::default()
                }),
            )
            .unwrap();
        (adapter, manager, calls, tmp)
    }

    fn embedding_of(adapter: &IronBaseAdapter, id: i64) -> Option<Value> {
        adapter
            .find_one("kb", json!({"_id": id}))
            .unwrap()
            .unwrap()
            .get("embedding")
            .cloned()
    }

    /// Hybrid review F3: an update that changes the source field re-embeds
    /// the document, even with skip_if_exists (the old vector is stale)
    #[test]
    fn update_one_reembeds_changed_source() {
        let (a, m, calls, _t) = setup();
        let out = handle_update_one(
            json!({"collection":"kb","filter":{"content":"abc"},"update":{"$set":{"content":"abcdefg"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded_count"], json!(1));
        assert_eq!(embedding_of(&a, 1), Some(json!([7.0, 1.0])));
        assert_eq!(embedding_of(&a, 2), Some(json!([0.0, 0.0])));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn update_without_source_change_does_not_embed() {
        let (a, m, calls, _t) = setup();
        handle_update_one(
            json!({"collection":"kb","filter":{"_id":1},"update":{"$set":{"group":"h"}}}),
            &a,
            &m,
        )
        .unwrap();
        // A caller-supplied embedding next to the new text is kept
        handle_update_one(
            json!({"collection":"kb","filter":{"_id":2},
                   "update":{"$set":{"content":"zz","embedding":[9.0, 9.0]}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(embedding_of(&a, 2), Some(json!([9.0, 9.0])));
    }

    #[test]
    fn update_many_reembeds_every_changed_document() {
        let (a, m, _calls, _t) = setup();
        // The update makes the documents stop matching the filter
        let out = handle_update_many(
            json!({"collection":"kb","filter":{"group":"g"},
                   "update":{"$set":{"content":"hello","group":"done"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded_count"], json!(3));
        for id in 1..=3 {
            assert_eq!(embedding_of(&a, id), Some(json!([5.0, 1.0])));
        }
    }

    #[test]
    fn unsetting_the_source_drops_the_embedding() {
        let (a, m, _calls, _t) = setup();
        handle_update_one(
            json!({"collection":"kb","filter":{"_id":3},"update":{"$set":{"content":"new"}}}),
            &a,
            &m,
        )
        .unwrap();
        handle_update_one(
            json!({"collection":"kb","filter":{"_id":3},"update":{"$unset":{"content":""}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(embedding_of(&a, 3), None);
        assert_eq!(
            hash_of(&a, 3),
            None,
            "the source hash goes with the embedding"
        );
    }

    fn hash_of(adapter: &IronBaseAdapter, id: i64) -> Option<Value> {
        adapter
            .find_one("kb", json!({"_id": id}))
            .unwrap()
            .unwrap()
            .get("embedding_source_hash")
            .cloned()
    }

    /// D4: an embedding written on insert records the hash of its source
    #[test]
    fn inserts_record_the_source_hash() {
        let (a, m, _calls, _t) = setup();
        handle_insert_one(
            json!({"collection":"kb","document":{"_id": 10, "content": "abcde"}}),
            &a,
            &m,
        )
        .unwrap();
        handle_insert_many(
            json!({"collection":"kb","documents":[{"_id": 11, "content": "xyz"}]}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(embedding_of(&a, 10), Some(json!([5.0, 1.0])));
        assert_eq!(hash_of(&a, 10), Some(json!(source_hash("abcde"))));
        assert_eq!(hash_of(&a, 11), Some(json!(source_hash("xyz"))));
        assert_ne!(source_hash("abcde"), source_hash("abcdf"));
        assert_eq!(source_hash("abcde").len(), 16);
    }

    /// #296: a collection whose auto-embed source and target are dotted paths
    fn nested_setup() -> (Arc<IronBaseAdapter>, Option<Arc<EmbeddingManager>>, TempDir) {
        let (a, m, _calls, t) = setup();
        a.set_auto_embedding_config(
            "nested",
            Some(ironbase_core::storage::AutoEmbeddingConfig {
                enabled: true,
                source_field: "body.text".to_string(),
                target_field: "meta.emb".to_string(),
                provider: "counting".to_string(),
                dimension: Some(2),
                ..Default::default()
            }),
        )
        .unwrap();
        a.create_vector_index("nested", "meta.emb", 2, "cosine", 1_000, 16, 200, 50)
            .unwrap();
        (a, m, t)
    }

    fn nested_doc(adapter: &IronBaseAdapter, id: i64) -> Value {
        adapter
            .find_one("nested", json!({"_id": id}))
            .unwrap()
            .unwrap()
    }

    /// The vector of a dotted target is stored at its path, next to its
    /// source hash, with no literal `"meta.emb"` key
    fn assert_nested_vector(doc: &Value, vector: Value, text: &str) {
        assert_eq!(doc["meta"]["emb"], vector, "{doc}");
        assert_eq!(
            doc["meta"]["emb_source_hash"],
            json!(source_hash(text)),
            "{doc}"
        );
        let literal: Vec<_> = doc
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| k.contains('.'))
            .collect();
        assert!(
            literal.is_empty(),
            "literal dotted keys {literal:?} in {doc}"
        );
    }

    /// #296: inserts wrote a dotted target as a literal top-level key and read
    /// a dotted source the same way, so the vector index and later updates did
    /// not see the vector
    #[test]
    fn inserts_write_a_dotted_target_at_its_path() {
        let (a, m, _t) = nested_setup();
        let out = handle_insert_one(
            json!({"collection":"nested","document":{"_id": 1, "body": {"text": "abc"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded"], json!(true));
        let out = handle_insert_many(
            json!({"collection":"nested","documents":[{"_id": 2, "body": {"text": "abcd"}}]}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded_count"], json!(1));
        assert_nested_vector(&nested_doc(&a, 1), json!([3.0, 1.0]), "abc");
        assert_nested_vector(&nested_doc(&a, 2), json!([4.0, 1.0]), "abcd");

        let hits = a
            .vector_search("nested", "meta.emb", &[3.0, 1.0], 10)
            .unwrap();
        let mut ids: Vec<_> = hits.iter().map(|(doc, _)| doc["_id"].clone()).collect();
        ids.sort_by_key(|id| id.as_i64());
        assert_eq!(ids, vec![json!(1), json!(2)], "the vector index sees both");
    }

    /// #296: an update after an insert leaves one vector, at the path
    #[test]
    fn an_update_replaces_the_inserted_dotted_vector() {
        let (a, m, _t) = nested_setup();
        handle_insert_one(
            json!({"collection":"nested","document":{"_id": 1, "body": {"text": "abc"}}}),
            &a,
            &m,
        )
        .unwrap();
        handle_update_one(
            json!({"collection":"nested","filter":{"_id":1},
                   "update":{"$set":{"body.text":"abcdefg"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_nested_vector(&nested_doc(&a, 1), json!([7.0, 1.0]), "abcdefg");
    }

    /// An upserted document gets the source hash and the shadow vector with
    /// its embedding (the upsert wrote the target alone), at a dotted path too
    #[test]
    fn an_upsert_stores_the_hash_and_shadow_with_the_vector() {
        let (a, m, _t) = nested_setup();
        let mut config = a.get_auto_embedding_config("nested").unwrap().unwrap();
        config.reembed_field = Some("meta.emb__next".to_string());
        a.set_auto_embedding_config("nested", Some(config)).unwrap();
        let out = handle_update_one(
            json!({"collection":"nested","filter":{"_id": 5},
                   "update":{"$set":{"body.text":"abcde"}},"upsert": true}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded"], json!(true), "{out}");
        let doc = nested_doc(&a, 5);
        assert_nested_vector(&doc, json!([5.0, 1.0]), "abcde");
        assert_eq!(doc["meta"]["emb__next"], json!([5.0, 1.0]), "{doc}");
        assert_eq!(
            doc["meta"]["emb__next_source_hash"],
            json!(source_hash("abcde")),
            "{doc}"
        );
    }

    /// An upsert embeds the document it inserted, not a string `_id` with the
    /// same text: it looked the new document up by the text `upserted_id`
    #[test]
    fn an_upsert_embeds_its_own_document_beside_a_same_text_string_id() {
        let (a, m, _t) = nested_setup();
        a.insert_one("nested", json!({"_id": "6", "body": {"text": "zz"}}))
            .unwrap();
        let out = handle_update_one(
            json!({"collection":"nested","filter":{"_id": 6},
                   "update":{"$set":{"body.text":"abcde"}},"upsert": true}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["auto_embedded"], json!(true), "{out}");
        assert_nested_vector(&nested_doc(&a, 6), json!([5.0, 1.0]), "abcde");
        let other = a.find_one("nested", json!({"_id": "6"})).unwrap().unwrap();
        assert!(
            other.get("meta").is_none(),
            "the string _id is untouched: {other}"
        );
    }

    /// A target path through an array is not written: a numeric part is an
    /// index the array was extended to (a huge one allocated without bound)
    /// and the source hash next to it was dropped
    #[test]
    fn a_target_path_through_an_array_is_not_written() {
        let (a, m, _t) = nested_setup();
        let mut config = a.get_auto_embedding_config("nested").unwrap().unwrap();
        config.target_field = "list.3.emb".to_string();
        a.set_auto_embedding_config("nested", Some(config)).unwrap();
        let out = handle_insert_one(
            json!({"collection":"nested","document":{"_id": 1, "list": [0], "body": {"text": "abc"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out.get("auto_embedded"), None, "{out}");
        assert_eq!(nested_doc(&a, 1)["list"], json!([0]));
    }

    /// An upsert whose embedding fails reports the error next to the stored
    /// document (it was dropped)
    #[test]
    fn an_upsert_reports_its_embedding_error() {
        let (a, m, _t) = nested_setup();
        let mut config = a.get_auto_embedding_config("nested").unwrap().unwrap();
        config.dimension = Some(3);
        a.set_auto_embedding_config("nested", Some(config)).unwrap();
        let out = handle_update_one(
            json!({"collection":"nested","filter":{"_id": 5},
                   "update":{"$set":{"body.text":"abcde"}},"upsert": true}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out["upserted_id"], json!("5"), "{out}");
        assert!(
            out["auto_embed_error"]
                .as_str()
                .is_some_and(|e| e.contains("dimension mismatch")),
            "{out}"
        );
    }

    /// A dotted target under a non-object value cannot hold the vector: the
    /// insert is not reported as embedded
    #[test]
    fn a_dotted_target_under_a_scalar_is_not_reported_as_embedded() {
        let (a, m, _t) = nested_setup();
        let out = handle_insert_one(
            json!({"collection":"nested","document":{"_id": 1, "meta": 7, "body": {"text": "abc"}}}),
            &a,
            &m,
        )
        .unwrap();
        assert_eq!(out.get("auto_embedded"), None, "{out}");
        assert_eq!(nested_doc(&a, 1)["meta"], json!(7));
    }

    /// D3: during a re-embed a new vector goes to the target and the shadow
    #[test]
    fn writes_during_a_reembed_fill_the_shadow_too() {
        let (a, m, _calls, _t) = setup();
        let mut config = a.get_auto_embedding_config("kb").unwrap().unwrap();
        config.reembed_field = Some("embedding__next".to_string());
        a.set_auto_embedding_config("kb", Some(config)).unwrap();

        handle_insert_one(
            json!({"collection":"kb","document":{"_id": 10, "content": "abcde"}}),
            &a,
            &m,
        )
        .unwrap();
        handle_update_one(
            json!({"collection":"kb","filter":{"_id":1},"update":{"$set":{"content":"xyz"}}}),
            &a,
            &m,
        )
        .unwrap();
        for (id, text) in [(10, "abcde"), (1, "xyz")] {
            let doc = a.find_one("kb", json!({"_id": id})).unwrap().unwrap();
            assert_eq!(doc["embedding__next"], doc["embedding"], "{doc}");
            assert_eq!(doc["embedding__next_source_hash"], json!(source_hash(text)));
            assert_eq!(doc["embedding_source_hash"], json!(source_hash(text)));
        }
    }

    /// D4: an update that writes the same source text again keeps the
    /// embedding; a changed text is re-embedded and its hash updated. A
    /// document without a hash (embedded before D4) is re-embedded.
    #[test]
    fn unchanged_source_is_not_reembedded() {
        let (a, m, calls, _t) = setup();
        let set_content = |text: &str| {
            handle_update_one(
                json!({"collection":"kb","filter":{"_id":1},"update":{"$set":{"content":text}}}),
                &a,
                &m,
            )
            .unwrap()
        };
        // "abc" has no hash yet: re-embedded
        assert_eq!(set_content("abc")["auto_embedded_count"], json!(1));
        assert_eq!(hash_of(&a, 1), Some(json!(source_hash("abc"))));

        let out = set_content("abc");
        assert!(out.get("auto_embedded_count").is_none(), "{out}");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        assert_eq!(set_content("abcdef")["auto_embedded_count"], json!(1));
        assert_eq!(embedding_of(&a, 1), Some(json!([6.0, 1.0])));
        assert_eq!(hash_of(&a, 1), Some(json!(source_hash("abcdef"))));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn touches_field_paths() {
        assert!(update_touches_field(
            &json!({"$set":{"content":1}}),
            "content"
        ));
        assert!(update_touches_field(
            &json!({"$set":{"content.title":1}}),
            "content"
        ));
        assert!(update_touches_field(&json!({"$set":{"doc":1}}), "doc.text"));
        assert!(update_touches_field(
            &json!({"$rename":{"old":"content"}}),
            "content"
        ));
        assert!(!update_touches_field(
            &json!({"$set":{"contents":1}}),
            "content"
        ));
        assert!(update_touches_field(
            &json!({"content":"replacement"}),
            "content"
        ));
    }
}
