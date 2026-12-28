// Index operations for CollectionCore
// B+ tree index creation, management, and query optimization

use serde_json::Value;

use crate::error::{IronBaseError, Result};
use crate::find_options::FindOptions;
use crate::index::{IndexKey, IndexManager, IndexMetadata, IndexStats};
use crate::query::Query;
use crate::query_planner::QueryPlanner;
use crate::storage::{RawStorage, Storage};
use crate::value_utils::{get_all_nested_values, get_nested_value, path_crosses_array};

use super::index_persistence::persist_index_to_disk;
use super::{CollectionCore, QueryExecutionContext, TopKHeap};

/// Index statistics information for monitoring
#[derive(Debug, Clone)]
pub struct IndexStatisticsInfo {
    /// Index name
    pub name: String,
    /// Primary field (first field for compound indexes)
    pub field: String,
    /// Total number of keys in the index
    pub num_keys: u64,
    /// Distinct value count (for selectivity estimation)
    pub distinct_count: u64,
    /// Whether histogram data is available (for range queries)
    pub has_histogram: bool,
    /// Whether MCV data is available (for equality queries on skewed data)
    pub has_mcv: bool,
}

/// Index operations for CollectionCore
impl<S: Storage + RawStorage> CollectionCore<S> {
    /// Explain query execution plan without executing
    pub fn explain(&self, query_json: &Value) -> Result<Value> {
        let indexes = self.indexes.read();
        let index_fields = indexes.list_indexes_with_compound_info();

        let plan = QueryPlanner::explain_query_with_fields(query_json, &index_fields);
        Ok(plan)
    }

    /// ANALYZE - Refresh index statistics for better query planning
    ///
    /// Updates selectivity statistics (distinct count, MCV, histogram) for
    /// improved query optimizer cost estimation.
    ///
    /// # Arguments
    /// * `index_name` - Optional index name. If None, refreshes all indexes.
    ///
    /// # Example
    /// ```rust,ignore
    /// // Refresh all indexes
    /// collection.analyze(None)?;
    ///
    /// // Refresh specific index
    /// collection.analyze(Some("users_email_idx"))?;
    /// ```
    pub fn analyze(&self, index_name: Option<&str>) -> Result<()> {
        let mut indexes = self.indexes.write();
        if let Some(name) = index_name {
            indexes.refresh_index_stats(name)
        } else {
            indexes.refresh_all_stats();
            Ok(())
        }
    }

    /// Get statistics for all indexes
    ///
    /// Returns information about index statistics including staleness,
    /// distinct counts, and whether MCV/histogram data is available.
    pub fn get_index_statistics(&self) -> Vec<IndexStatisticsInfo> {
        let indexes = self.indexes.read();
        let mut result = Vec::new();

        for info in indexes.list_indexes_with_compound_info() {
            result.push(IndexStatisticsInfo {
                name: info.index_name,
                field: info.prefix_field,
                num_keys: info.num_keys,
                distinct_count: info.distinct_count,
                has_histogram: info.histogram.is_some(),
                has_mcv: info.mcv.is_some(),
            });
        }

        result
    }

    /// Check and refresh stale index statistics after batch operations
    ///
    /// Called automatically after insert_many with 100+ documents.
    /// Only refreshes indexes that have become stale (>10% change or >10K writes).
    ///
    /// # Returns
    /// Number of indexes that were refreshed
    pub(crate) fn maybe_refresh_stale_stats(&self) -> usize {
        let mut indexes = self.indexes.write();
        indexes.check_and_refresh_stale_stats()
    }

    /// Find with manual index hint (basic version)
    ///
    /// For sort/skip/limit/projection support, use `find_with_hint_ext` instead.
    pub fn find_with_hint(&self, query_json: &Value, hint: &str) -> Result<Vec<Value>> {
        // Batch mode: see the inserts acknowledged before this call
        self.flush_pending_writes()?;
        let parsed_query = Query::from_json(query_json)?;

        // Verify hint index exists
        {
            let indexes = self.indexes.read();
            if indexes.get_btree_index(hint).is_none() {
                return Err(IronBaseError::IndexError(format!(
                    "Index '{}' not found (hint)",
                    hint
                )));
            }
        }

        // Try to create a plan using the hinted index
        // For now, we try to match the query to the index field
        let field = self.extract_field_from_index_name(hint);

        // Create a forced plan; a hint the filter cannot use answers the
        // query unhinted, as MongoDB answers it (#325)
        let Some(plan) = self.create_plan_for_hint(query_json, hint, &field)? else {
            return self.find(query_json);
        };

        // Execute with the forced plan
        // Note: find_with_hint doesn't support ExecutionContext yet
        // Use find_with_options with hint parameter for deadline/cancellation support
        self.find_with_index(parsed_query, plan, None, None)
    }

    /// Find with manual index hint and full options support
    ///
    /// Extended version of `find_with_hint` that supports:
    /// - Sort (with Top-K optimization when limit is set)
    /// - Skip/Limit (pagination)
    /// - Projection (field inclusion/exclusion)
    /// - max_response_bytes (OOM protection)
    /// - cancel_flag/deadline (cooperative timeout)
    ///
    /// # Arguments
    /// * `query_json` - MongoDB-style query filter
    /// * `hint` - Name of the B+ tree index to force
    /// * `options` - FindOptions with sort, skip, limit, projection, etc.
    ///
    /// # Example
    /// ```rust,ignore
    /// let options = FindOptions::new()
    ///     .with_sort(vec![("date".to_string(), -1)])  // DESC
    ///     .with_skip(10)
    ///     .with_limit(20)
    ///     .with_projection(HashMap::from([("_id".to_string(), 1), ("name".to_string(), 1)]));
    ///
    /// let results = collection.find_with_hint_ext(
    ///     &json!({"status": "active"}),
    ///     "myindex_status",
    ///     options
    /// )?;
    /// ```
    pub fn find_with_hint_ext(
        &self,
        query_json: &Value,
        hint: &str,
        options: FindOptions,
    ) -> Result<Vec<Value>> {
        // Batch mode: see the inserts acknowledged before this call
        self.flush_pending_writes()?;
        self.check_not_closed()?;

        let parsed_query = Query::from_json(query_json)?;

        // Verify hint index exists and extract field name
        // Note: There's a TOCTOU window between this check and create_plan_for_hint,
        // but if the index is dropped between these calls, create_plan_for_hint will
        // fail gracefully with an IndexError. This is acceptable for a hint-based API.
        let field = {
            let indexes = self.indexes.read();
            if indexes.get_btree_index(hint).is_none() {
                return Err(IronBaseError::IndexError(format!(
                    "Index '{}' not found (hint)",
                    hint
                )));
            }
            self.extract_field_from_index_name(hint)
        };

        // Build execution context from options
        let ctx = QueryExecutionContext::from_options(&options);

        // Reject invalid sort directions up front (the top-k heap path bypasses
        // apply_sort, the only other validator).
        if let Some(ref sort_spec) = ctx.sort_spec {
            crate::find_options::validate_sort_directions(sort_spec)?;
        }

        // Create plan using the hinted index (may fail if index dropped - graceful failure);
        // a hint the filter cannot use answers the query unhinted, as MongoDB
        // answers it (#325)
        let Some(plan) = self.create_plan_for_hint(query_json, hint, &field)? else {
            return self.find_with_options(query_json, options);
        };

        // Execute with the forced plan and cancellation support
        let doc_ids = {
            let (ids, _) = self.collect_doc_ids_from_plan(
                &parsed_query,
                plan,
                None,  // sort_field handled in post-processing
                false, // sort_descending
                0,     // fetch all, paginate after
                None,  // fetch all
                ctx.cancel_flag.as_ref(),
                ctx.deadline,
            )?;
            ids
        };

        // Load documents with OOM protection
        let doc_count = doc_ids.len();

        // Top-K streaming (P1-5): the hinted index orders by the FILTER field, not
        // the sort field, so any sort here is always an in-memory sort. With a
        // positive limit, stream the scan into an O(k) heap (k = skip + limit)
        // instead of materializing every matched doc and full-sorting it.
        let mut topk_heap = match (&ctx.sort_spec, ctx.original_limit) {
            (Some(sort), Some(limit)) if limit > 0 => {
                Some(TopKHeap::new(ctx.original_skip, limit, sort))
            }
            _ => None,
        };

        // The top-k path bounds memory with the heap, so it must NOT pre-allocate
        // O(n) for the Vec here.
        let mut docs: Vec<Value> = Vec::new();
        if topk_heap.is_none() {
            docs.try_reserve(doc_count).map_err(|e| {
                IronBaseError::InvalidQuery(format!(
                    "Out of memory: cannot allocate space for {} documents ({}). \
                    Solutions: 1) Add 'limit' to your query, 2) Use projection to reduce response size.",
                    doc_count, e
                ))
            })?;
        }

        // P1-5 guard: a full in-memory sort (the hint orders by the filter field,
        // not the sort field) with NO limit and NO explicit response cap would
        // materialize every matched doc → OOM on large collections. Apply an
        // implicit RAM-derived cap so the per-doc guard below fails typed instead.
        let max_response_bytes = match ctx.max_response_bytes {
            Some(explicit) => Some(explicit),
            None if topk_heap.is_none() && ctx.sort_spec.is_some() => {
                Some(crate::find_options::calculate_safe_response_limit())
            }
            None => None,
        };
        let mut total_response_bytes: usize = 0;
        // The top-k heap holds skip + limit documents, so a deep skip can keep
        // far more than the final page: its byte total is checked during the
        // scan against the explicit cap, or the RAM-derived one (audit
        // 2026-10-07 M6; the page itself is checked again after the scan).
        let topk_byte_limit = topk_heap.as_ref().map(|_| {
            ctx.max_response_bytes
                .unwrap_or_else(crate::find_options::calculate_safe_response_limit)
        });

        for (i, doc_id) in doc_ids.into_iter().enumerate() {
            // Check for cancellation/timeout every 100 documents
            if i % 100 == 0 {
                if let Some(ref flag) = ctx.cancel_flag {
                    if flag.load(std::sync::atomic::Ordering::Relaxed) {
                        return Err(IronBaseError::Cancelled(format!(
                            "Query cancelled after loading {} documents.",
                            i
                        )));
                    }
                }
                if let Some(dl) = ctx.deadline {
                    if std::time::Instant::now() >= dl {
                        return Err(IronBaseError::Timeout(format!(
                            "Query timed out after loading {} documents.",
                            i
                        )));
                    }
                }
            }

            if let Some(doc) = self.read_document_by_id(&doc_id)? {
                if let Some(ref mut heap) = topk_heap {
                    // Top-K path: heap keeps only k docs; the response-size guard is
                    // applied to the final ≤limit result after the scan; the
                    // heap's own size is checked here.
                    heap.push(doc);
                    super::check_topk_bytes(heap, topk_byte_limit)?;
                } else {
                    // Track response size for OOM protection
                    if let Some(max_bytes) = max_response_bytes {
                        let doc_size = crate::find_options::estimate_json_size(&doc);
                        if total_response_bytes.saturating_add(doc_size) > max_bytes {
                            return Err(IronBaseError::InvalidQuery(format!(
                                "Response size limit exceeded: loaded {} documents ({} bytes), \
                                next document would exceed {} byte limit. \
                                Solutions: 1) Add 'limit', 2) Use 'projection' to exclude large fields.",
                                i, total_response_bytes, max_bytes
                            )));
                        }
                        total_response_bytes += doc_size;
                    }
                    docs.push(doc);
                }
            }
        }

        // Post-processing pipeline (consistent with find_with_options)
        let docs = if let Some(heap) = topk_heap {
            // Top-K already produced a sorted result with skip + limit applied;
            // skip the in-memory sort and pagination. Apply the response-size guard
            // to the bounded result.
            let docs = heap.into_sorted();
            if let Some(max_bytes) = max_response_bytes {
                let mut total = 0usize;
                for d in &docs {
                    total = total.saturating_add(crate::find_options::estimate_json_size(d));
                    if total > max_bytes {
                        return Err(IronBaseError::InvalidQuery(format!(
                            "Response size limit exceeded: top-{} result exceeds {} byte limit \
                            ({}+ bytes). Solutions: 1) Reduce 'limit', \
                            2) Use 'projection' to exclude large fields.",
                            docs.len(),
                            max_bytes,
                            total
                        )));
                    }
                }
            }
            docs
        } else {
            // 1. Apply sort if specified
            if let Some(ref sort_spec) = ctx.sort_spec {
                crate::find_options::apply_sort(&mut docs, sort_spec)?;
            }
            // 2. Apply skip/limit after sorting
            ctx.apply_post_sort_pagination(docs)
        };

        // 3. Apply projection
        let docs = ctx.apply_projection_to_docs(docs)?;

        Ok(docs)
    }

    /// Persist a B+ tree index to disk, mark it ready, and flush collection metadata.
    ///
    /// Shared finalization logic for `create_index`, `create_compound_index`,
    /// and `create_ci_index`. Performs three steps:
    /// 1. Save B+ tree to `.idx` file and capture `root_offset`
    /// 2. `set_index_ready()` — clears `building` flag
    /// 3. Push `IndexMetadata` into collection metadata and `flush()`
    fn persist_and_finalize_btree_index(
        &self,
        index_name: &str,
        field: &str,
        fields: &[String],
        unique: bool,
        sparse: bool,
        multikey_seen: bool,
        case_insensitive: bool,
    ) -> Result<()> {
        // STEP 1: Persist .idx file to get correct root_offset
        let root_offset = {
            let storage = self.storage.read();
            let db_file_path = storage.get_file_path().to_string();
            drop(storage);

            if !db_file_path.is_empty() {
                let mut indexes = self.indexes.write();
                if let Some(index) = indexes.get_btree_index_mut(index_name) {
                    persist_index_to_disk(&db_file_path, index_name, |file| {
                        index.save_to_file(file)
                    })?;
                    index.metadata.root_offset
                } else {
                    0
                }
            } else {
                0
            }
        };

        // STEP 2: Mark index as ready BEFORE persisting metadata
        // This ensures the saved metadata has building=false
        {
            let mut indexes = self.indexes.write();
            if let Err(e) = indexes.set_index_ready(index_name) {
                tracing::warn!(
                    index_name = %index_name,
                    error = %e,
                    "Failed to mark index as ready"
                );
            }
        }

        // STEP 3: Persist metadata with correct root_offset
        {
            let mut storage = self.storage.write();
            if let Some(meta) = storage.get_collection_meta_mut(&self.name) {
                let index_meta = self
                    .indexes
                    .read()
                    .get_btree_index(index_name)
                    .map(|index| {
                        let mut meta = index.metadata.clone();
                        meta.root_offset = root_offset;
                        meta
                    })
                    .unwrap_or_else(|| IndexMetadata {
                        name: index_name.to_string(),
                        field: field.to_string(),
                        fields: fields.to_vec(),
                        unique,
                        sparse,
                        multikey: multikey_seen,
                        case_insensitive,
                        num_keys: 0,
                        tree_height: 1,
                        root_offset,
                        stats: IndexStats::default(),
                        building: false,
                        last_flushed_tx_id: 0,
                    });

                meta.indexes.push(index_meta);
                storage.persist_metadata()?;
            }
        }

        Ok(())
    }

    /// Create a compound B+ tree index on multiple fields
    ///
    /// Compound indexes allow efficient queries on multiple fields in order.
    /// The field order matters - queries can use the index if they query
    /// the first N fields in order (prefix matching).
    ///
    /// # Arguments
    /// * `fields` - Ordered list of fields (e.g., ["country", "city"])
    /// * `unique` - Whether the compound key must be unique
    /// * `sparse` - If true, documents missing any field are not indexed
    ///
    /// # Example
    /// ```rust,ignore
    /// // Create compound index on (country, city)
    /// collection.create_compound_index(
    ///     vec!["country".to_string(), "city".to_string()],
    ///     false,
    ///     false
    /// )?;
    ///
    /// // These queries can use the index:
    /// // - {"country": "US"}                    (prefix match)
    /// // - {"country": "US", "city": "NYC"}    (full match)
    ///
    /// // This query CANNOT use the index efficiently:
    /// // - {"city": "NYC"}                      (not a prefix)
    /// ```
    pub fn create_compound_index(
        &self,
        fields: Vec<String>,
        unique: bool,
        sparse: bool,
    ) -> Result<String> {
        // Batch mode: index (and unique-check) the buffered inserts too
        self.flush_pending_writes()?;
        if fields.is_empty() {
            return Err(IronBaseError::IndexError(
                "Compound index must have at least one field".to_string(),
            ));
        }

        // Create index name from all fields: users_country_city
        let index_name = format!("{}_{}", self.name, fields.join("_"));

        tracing::info!(
            collection = %self.name,
            fields = ?fields,
            index_name = %index_name,
            unique = unique,
            "Starting compound index creation"
        );

        let mut indexes = self.indexes.write();
        indexes.create_compound_index(index_name.clone(), fields.clone(), unique, sparse)?;
        // Writers maintain the index while the scan below fills it (T2)
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.begin_build();
        }
        drop(indexes); // Release index lock before batch scanning

        // Insert entries in batches to avoid full materialization (memory-safe).
        use crate::limits::INDEX_BUILD_BATCH_SIZE;
        const PROGRESS_LOG_INTERVAL: usize = 10_000; // Log every 10K docs
        let mut indexed_entries: usize = 0;
        let mut total_scanned: usize = 0;
        let mut multikey_seen = false;
        let fields_clone = fields.clone();
        let collection_name = self.name.clone();
        let scan =
            self.scan_documents_in_batches(INDEX_BUILD_BATCH_SIZE, |_batch_num, batch_docs| {
                let mut indexes = self.indexes.write();
                let index = indexes.get_btree_index_mut(&index_name).ok_or_else(|| {
                    IronBaseError::IndexError(format!("Index '{}' not found", index_name))
                })?;
                for (doc_id, doc) in batch_docs {
                    if !multikey_seen
                        && fields_clone
                            .iter()
                            .any(|field| path_crosses_array(&doc, field))
                    {
                        multikey_seen = true;
                    }
                    // Replicate extract_keys logic inline to avoid holding index lock
                    let mut field_values: Vec<Vec<IndexKey>> =
                        Vec::with_capacity(fields_clone.len());
                    let mut missing_field = false;
                    let mut all_fields_exist = true;
                    for field in &fields_clone {
                        let values = get_all_nested_values(&doc, field);
                        if values.is_empty() {
                            // Check if field actually exists (empty array vs truly missing)
                            // Empty arrays should be indexed (field exists), missing fields should not
                            let field_exists = get_nested_value(&doc, field).is_some();
                            if !field_exists {
                                missing_field = true;
                                all_fields_exist = false;
                            }
                            field_values.push(vec![IndexKey::Null]);
                        } else {
                            field_values.push(values.into_iter().map(IndexKey::from).collect());
                        }
                    }
                    if sparse && missing_field {
                        total_scanned += 1;
                        continue;
                    }

                    let mut combinations: Vec<Vec<IndexKey>> = vec![Vec::new()];
                    for values in field_values {
                        let mut next = Vec::new();
                        for prefix in &combinations {
                            for value in &values {
                                let mut key = prefix.clone();
                                key.push(value.clone());
                                next.push(key);
                            }
                        }
                        combinations = next;
                    }

                    let mut seen = std::collections::HashSet::new();
                    for keys in combinations {
                        let index_key = IndexKey::Compound(keys);
                        if !seen.insert(index_key.clone()) {
                            continue;
                        }
                        let is_null = IndexManager::is_key_all_null(&index_key);
                        // For sparse index with all fields existing (even empty arrays), always index
                        let should_index =
                            (sparse && all_fields_exist) || !is_null || (unique && !sparse);
                        if should_index {
                            index.build_insert(index_key, doc_id.clone())?;
                            indexed_entries += 1;
                        }
                    }
                    total_scanned += 1;
                }
                // Log progress every PROGRESS_LOG_INTERVAL documents
                if total_scanned % PROGRESS_LOG_INTERVAL == 0 {
                    tracing::info!(
                        collection = %collection_name,
                        scanned = total_scanned,
                        indexed = indexed_entries,
                        "Compound index build progress: scanning documents"
                    );
                }
                Ok(())
            });
        if let Err(e) = scan {
            // A failed build (e.g. a real unique violation) leaves no index
            let _ = self.indexes.write().drop_index(&index_name);
            return Err(e);
        }

        tracing::info!(
            collection = %self.name,
            total_scanned = total_scanned,
            indexed = indexed_entries,
            "Document scan complete, setting index metadata"
        );

        // Update metadata after streaming index build.
        let mut indexes = self.indexes.write();
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.end_build();
        }
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            if multikey_seen {
                index.metadata.multikey = true;
            }
        }
        drop(indexes); // Release index lock

        tracing::info!(
            collection = %self.name,
            "B+ tree built, persisting to disk"
        );

        self.persist_and_finalize_btree_index(
            &index_name,
            &fields[0], // Primary field for backward compat
            &fields,
            unique,
            sparse,
            multikey_seen,
            false, // case_insensitive
        )?;

        tracing::info!(
            collection = %self.name,
            index_name = %index_name,
            "Compound index creation complete"
        );

        Ok(index_name)
    }

    /// Create a B+ tree index on a field
    ///
    /// # Arguments
    /// * `field` - Field to index
    /// * `unique` - Whether values must be unique
    /// * `sparse` - If true, documents missing the field are not indexed
    pub fn create_index(&self, field: String, unique: bool, sparse: bool) -> Result<String> {
        // Batch mode: index (and unique-check) the buffered inserts too
        self.flush_pending_writes()?;
        self.check_not_closed()?;
        let index_name = format!("{}_{}", self.name, field);

        tracing::info!(
            collection = %self.name,
            field = %field,
            index_name = %index_name,
            unique = unique,
            sparse = sparse,
            "Starting index creation"
        );

        let mut indexes = self.indexes.write();
        indexes.create_btree_index(index_name.clone(), field.clone(), unique, sparse)?;
        // Writers maintain the index while the scan below fills it (T2)
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.begin_build();
        }

        // Release index lock before batch scanning
        drop(indexes);

        // Insert index entries in batches to avoid full materialization.
        use crate::limits::INDEX_BUILD_BATCH_SIZE;
        const PROGRESS_LOG_INTERVAL: usize = 10_000; // Log every 10K docs
        let mut indexed_entries: usize = 0;
        let mut total_scanned: usize = 0;
        let mut multikey_seen = false;
        let field_clone = field.clone();
        let collection_name = self.name.clone();
        let scan =
            self.scan_documents_in_batches(INDEX_BUILD_BATCH_SIZE, |_batch_num, batch_docs| {
                let mut indexes = self.indexes.write();
                let index = indexes.get_btree_index_mut(&index_name).ok_or_else(|| {
                    IronBaseError::IndexError(format!("Index '{}' not found", index_name))
                })?;
                for (doc_id, doc) in batch_docs {
                    if !multikey_seen && path_crosses_array(&doc, &field_clone) {
                        multikey_seen = true;
                    }
                    let values = get_all_nested_values(&doc, &field_clone);
                    if values.is_empty() {
                        // Check if field actually exists (empty array vs truly missing)
                        // Sparse index: skip only if field is truly missing, not for empty arrays
                        let field_exists = get_nested_value(&doc, &field_clone).is_some();
                        if sparse && !field_exists {
                            total_scanned += 1;
                            continue;
                        }
                        let index_key = IndexKey::Null;
                        // For sparse index with existing field (empty array), always index
                        // For non-sparse: index null only if unique (to enforce uniqueness)
                        let should_index = (sparse && field_exists)
                            || !IndexManager::is_key_all_null(&index_key)
                            || (unique && !sparse);
                        if should_index {
                            index.build_insert(index_key, doc_id.clone())?;
                            indexed_entries += 1;
                        }
                    } else {
                        let mut seen = std::collections::HashSet::new();
                        for value in values {
                            let index_key = IndexKey::from(value);
                            if !seen.insert(index_key.clone()) {
                                continue;
                            }
                            let should_index =
                                !IndexManager::is_key_all_null(&index_key) || (unique && !sparse);
                            if should_index {
                                index.build_insert(index_key, doc_id.clone())?;
                                indexed_entries += 1;
                            }
                        }
                    }
                    total_scanned += 1;
                }
                // Log progress every PROGRESS_LOG_INTERVAL documents
                if total_scanned % PROGRESS_LOG_INTERVAL == 0 {
                    tracing::info!(
                        collection = %collection_name,
                        scanned = total_scanned,
                        indexed = indexed_entries,
                        "Index build progress: scanning documents"
                    );
                }
                Ok(())
            });
        if let Err(e) = scan {
            // A failed build (e.g. a real unique violation) leaves no index
            let _ = self.indexes.write().drop_index(&index_name);
            return Err(e);
        }

        tracing::info!(
            collection = %self.name,
            total_scanned = total_scanned,
            indexed = indexed_entries,
            "Document scan complete, setting index metadata"
        );

        // Update metadata after streaming index build.
        let mut indexes = self.indexes.write();
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.end_build();
        }
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            if multikey_seen {
                index.metadata.multikey = true;
            }
        }
        drop(indexes); // Release index lock

        tracing::info!(
            collection = %self.name,
            "B+ tree built, persisting to disk"
        );

        self.persist_and_finalize_btree_index(
            &index_name,
            &field,
            std::slice::from_ref(&field),
            unique,
            sparse,
            multikey_seen,
            false, // case_insensitive
        )?;

        tracing::info!(
            collection = %self.name,
            index_name = %index_name,
            "Index creation complete"
        );

        Ok(index_name)
    }

    /// Create a case-insensitive B+ tree index on a field
    ///
    /// String values are lowercased before indexing, allowing case-insensitive
    /// queries using `$regex` with `(?i)` prefix.
    ///
    /// # Arguments
    /// * `field` - Field to index
    /// * `unique` - Whether lowercased values must be unique
    ///
    /// # Example
    /// ```rust,ignore
    /// collection.create_ci_index("email".to_string(), true)?;
    /// // Now queries like {"email": {"$regex": "(?i)^john"}} will use this index
    /// ```
    pub fn create_ci_index(&self, field: String, unique: bool) -> Result<String> {
        self.check_not_closed()?;
        let index_name = format!("{}_{}_ci", self.name, field);

        tracing::info!(
            collection = %self.name,
            field = %field,
            index_name = %index_name,
            unique = unique,
            "Starting case-insensitive index creation"
        );

        let mut indexes = self.indexes.write();
        indexes.create_btree_index_ci(index_name.clone(), field.clone(), unique)?;
        // Writers maintain the index while the scan below fills it (T2)
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.begin_build();
        }

        // Release index lock before batch scanning
        drop(indexes);

        // Insert index entries in batches - lowercase strings for CI.
        use crate::limits::INDEX_BUILD_BATCH_SIZE;
        const PROGRESS_LOG_INTERVAL: usize = 10_000;
        let mut indexed_entries: usize = 0;
        let mut total_scanned: usize = 0;
        let mut multikey_seen = false;
        let field_clone = field.clone();
        let collection_name = self.name.clone();

        let scan =
            self.scan_documents_in_batches(INDEX_BUILD_BATCH_SIZE, |_batch_num, batch_docs| {
                let mut indexes = self.indexes.write();
                let index = indexes.get_btree_index_mut(&index_name).ok_or_else(|| {
                    IronBaseError::IndexError(format!("Index '{}' not found", index_name))
                })?;
                for (doc_id, doc) in batch_docs {
                    if !multikey_seen && path_crosses_array(&doc, &field_clone) {
                        multikey_seen = true;
                    }
                    let values = get_all_nested_values(&doc, &field_clone);
                    if values.is_empty() {
                        // CI index is always sparse - skip missing values
                        total_scanned += 1;
                        continue;
                    } else {
                        let mut seen = std::collections::HashSet::new();
                        for value in values {
                            // Lowercase string values for case-insensitive matching
                            let index_key = match value {
                                Value::String(s) => IndexKey::String(s.to_lowercase()),
                                other => IndexKey::from(other),
                            };
                            if !seen.insert(index_key.clone()) {
                                continue;
                            }
                            // Skip nulls - CI indexes are implicitly sparse
                            if !IndexManager::is_key_all_null(&index_key) {
                                index.build_insert(index_key, doc_id.clone())?;
                                indexed_entries += 1;
                            }
                        }
                    }
                    total_scanned += 1;
                }
                if total_scanned % PROGRESS_LOG_INTERVAL == 0 {
                    tracing::info!(
                        collection = %collection_name,
                        scanned = total_scanned,
                        indexed = indexed_entries,
                        "CI index build progress: scanning documents"
                    );
                }
                Ok(())
            });
        if let Err(e) = scan {
            // A failed build (e.g. a real unique violation) leaves no index
            let _ = self.indexes.write().drop_index(&index_name);
            return Err(e);
        }

        tracing::info!(
            collection = %self.name,
            total_scanned = total_scanned,
            indexed = indexed_entries,
            "Document scan complete, setting index metadata"
        );

        // Update metadata after streaming index build.
        let mut indexes = self.indexes.write();
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            index.end_build();
        }
        if let Some(index) = indexes.get_btree_index_mut(&index_name) {
            if multikey_seen {
                index.metadata.multikey = true;
            }
        }
        drop(indexes);

        tracing::info!(
            collection = %self.name,
            "B+ tree built, persisting to disk"
        );

        self.persist_and_finalize_btree_index(
            &index_name,
            &field,
            std::slice::from_ref(&field),
            unique,
            true, // sparse — CI indexes are implicitly sparse
            multikey_seen,
            true, // case_insensitive
        )?;

        tracing::info!(
            collection = %self.name,
            index_name = %index_name,
            "Case-insensitive index creation complete"
        );

        Ok(index_name)
    }

    /// Drop an index
    ///
    /// The automatic `_id` index cannot be dropped (MongoDB: "cannot drop _id
    /// index"): every write path checks `_id` uniqueness through it and skips
    /// the check when it is missing, so dropping it allowed duplicate `_id`s
    /// until the collection was reopened.
    pub fn drop_index(&self, index_name: &str) -> Result<()> {
        self.check_not_closed()?;
        if index_name == format!("{}_id", self.name) {
            return Err(IronBaseError::IndexError(format!(
                "cannot drop _id index '{}'",
                index_name
            )));
        }
        // LOCK ORDER (issue #75): acquire `storage` BEFORE `indexes` to match the
        // global storage→indexes order used by the write paths (insert/update *_raw)
        // and by count_with_plan. Acquiring indexes-then-storage here previously
        // risked an ABBA deadlock against concurrent storage→indexes writers.
        // Both locks are held simultaneously so the metadata update stays atomic.
        let mut storage = self.storage.write();
        let mut indexes = self.indexes.write();
        indexes.drop_index(index_name)?;

        // Hold both locks while updating metadata to prevent a race where another
        // thread sees inconsistent state (index gone but metadata present).
        if let Some(meta) = storage.get_collection_meta_mut(&self.name) {
            // Remove from B+ tree indexes
            meta.indexes.retain(|idx| idx.name != index_name);
            // Remove from fuzzy indexes
            meta.fuzzy_indexes.retain(|idx| idx.name != index_name);
            // Remove from fulltext indexes
            meta.fulltext_indexes.retain(|idx| idx.name != index_name);
            storage.persist_metadata()?;
        }
        // Both locks released here atomically

        Ok(())
    }

    /// List all indexes
    pub fn list_indexes(&self) -> Result<Vec<String>> {
        self.check_not_closed()?;
        let indexes = self.indexes.read();
        Ok(indexes.list_indexes())
    }

    /// List all indexes with their prefix field (for QueryPlanner)
    ///
    /// Returns tuples of (index_name, first_field) - compound indexes only
    /// return their FIRST field, as they can only be used for prefix queries.
    pub fn list_indexes_with_prefix_field(&self) -> Result<Vec<(String, String)>> {
        self.check_not_closed()?;
        let indexes = self.indexes.read();
        Ok(indexes.list_indexes_with_prefix_field())
    }

    /// Refresh statistics for all B+ tree indexes in this collection.
    ///
    /// This method scans all leaf nodes in each index to compute:
    /// - `distinct_count`: number of unique key values
    /// - `null_count`: number of null key values
    ///
    /// The query planner uses these statistics to estimate selectivity
    /// and choose the best index for a query.
    ///
    /// # Example
    /// ```ignore
    /// collection.refresh_index_stats()?;
    /// // Now explain() will show accurate distinct_count values
    /// ```
    pub fn refresh_index_stats(&self) -> Result<()> {
        self.check_not_closed()?;
        let mut indexes = self.indexes.write();
        indexes.refresh_all_stats();
        Ok(())
    }
}

/// Whether a single-field B+ tree index holds every live document exactly
/// once, under a non-null scalar key: it is not multikey (an array is held
/// once per element), not case-insensitive (keys are lowercased) and its
/// entries outside the `Null` key cover the whole catalog (a non-unique or
/// sparse index holds no key for a null / missing / object value; a unique
/// index files all three under `Null`). Only such an index can stand in for
/// a scan in an empty-filter sort, distinct or `$group` (audit 2026-10-07 Q1,
/// Q13, A4). O(entries) leaf walk, no document loads.
///
/// The target is the live document count, not the catalog size: a runtime
/// delete (`write_document_raw` with the tombstone, file or memory storage)
/// keeps the document's id in the catalog, pointing at the tombstone; only a
/// reload, compaction or WAL replay drops it. So after one delete the catalog size never
/// matched and every empty-filter `$group`, distinct and index sort fell
/// back to a scan (speed review 2026-10-25, F).
pub(crate) fn index_covers_every_doc(
    index: &crate::index::BPlusTree,
    meta: &crate::storage::CollectionMeta,
) -> bool {
    !index.metadata.multikey
        && !index.metadata.case_insensitive
        && !index.metadata.is_compound()
        && index.count_range_validated(
            &IndexKey::Null,
            &IndexKey::MaxKey,
            false,
            true,
            &meta.document_catalog,
        ) as u64
            == meta.live_document_count
}

/// Whether every entry of the index lies in one key-type bucket in which the
/// index order equals the in-memory sort order (`compare_values`): all Int,
/// all Float, all String or all Bool. Mixed Int/Float fails — the B+ tree
/// orders every Int before every Float (audit 2026-10-07 Q1).
pub(crate) fn index_keys_single_type(
    index: &crate::index::BPlusTree,
    meta: &crate::storage::CollectionMeta,
) -> bool {
    use crate::index::OrderedFloat;
    // Live documents, as in `index_covers_every_doc`
    let total = meta.live_document_count as usize;
    let catalog = &meta.document_catalog;
    let buckets = [
        (IndexKey::Bool(false), IndexKey::Bool(true), true),
        (IndexKey::Int(i64::MIN), IndexKey::Int(i64::MAX), true),
        (
            IndexKey::Float(OrderedFloat(f64::NEG_INFINITY)),
            IndexKey::Float(OrderedFloat(f64::INFINITY)),
            true,
        ),
        (IndexKey::String(String::new()), IndexKey::MaxKey, false),
    ];
    buckets.iter().any(|(lo, hi, hi_incl)| {
        index.count_range_validated(lo, hi, true, *hi_incl, catalog) == total
    })
}

/// Cache key of a derived index fact: the index name plus the flags the fact
/// depends on, so a dropped and recreated index of the same name never reuses
/// a stale entry.
pub(crate) fn index_fact_key(fact: &str, index: &crate::index::BPlusTree) -> String {
    let m = &index.metadata;
    format!(
        "{fact}:{}:{}{}{}{}",
        m.name, m.multikey as u8, m.sparse as u8, m.unique as u8, m.case_insensitive as u8
    )
}

impl<S: Storage + RawStorage> CollectionCore<S> {
    /// `index_covers_every_doc` for the index an empty-filter distinct or
    /// `$group` on `field` would use (first single-field, case-sensitive
    /// index on it). Lock order: storage, then indexes.
    pub(crate) fn field_index_covers_every_doc(&self, field: &str) -> bool {
        let storage = self.storage.read();
        let Some(meta) = storage.get_collection_meta(&self.name) else {
            return false;
        };
        let indexes = self.indexes.read();
        indexes
            .list_indexes_with_compound_info()
            .iter()
            .find(|info| !info.is_compound && !info.case_insensitive && info.prefix_field == field)
            .filter(|info| !info.building)
            .and_then(|info| indexes.get_btree_index(&info.index_name))
            .is_some_and(|index| {
                self.query_cache
                    .fact(&self.name, &index_fact_key("covers", index), || {
                        index_covers_every_doc(index, meta)
                    })
            })
    }
}
