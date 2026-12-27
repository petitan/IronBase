//! IronBase database wrapper for TUI - MCP client based
//!
//! This module provides async database operations via MCP protocol.

use crate::mcp::{McpClient, McpError};
use crate::state::index::IndexEntry;
use anyhow::Result;
use ironbase_mcp_types::params::{
    CountParams, FindParams, IndexListParams, NoParams, SchemaGetParams, VectorSearchParams,
};
use ironbase_mcp_types::protocol::{Prompt, PromptsGetResponse, Resource, ResourcesReadResponse};
use ironbase_mcp_types::responses::{
    BTreeIndexStats, FulltextIndexInfo, FuzzyIndexInfo, IndexListResponse, IndexStatsResponse,
    VectorIndexInfo, VectorSearchHit,
};
use ironbase_mcp_types::tools::{
    CollectionList, Count, Find, IndexList, IndexStats, SchemaGet, VectorSearch,
};
use ironbase_mcp_types::Tool;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// `sort` with `_id` as its last key (unless `_id` is a key already):
/// documents equal in the sort keys then keep one order, so pages read with
/// `skip` neither repeat nor skip any of them
pub(crate) fn sort_with_id_tiebreak(sort: &Value) -> Value {
    let mut sort = sort.clone();
    if let Some(keys) = sort.as_object_mut() {
        keys.entry("_id").or_insert(Value::from(1));
    }
    sort
}

/// Collection information for display
#[derive(Debug, Clone)]
pub struct CollectionInfo {
    pub name: String,
    /// Document count (None = not yet loaded)
    pub doc_count: Option<usize>,
    /// Index count (None = not yet loaded)
    pub index_count: Option<usize>,
}

impl CollectionInfo {
    /// Create unloaded collection info (fast, no MCP calls)
    pub fn unloaded(name: String) -> Self {
        Self {
            name,
            doc_count: None,
            index_count: None,
        }
    }

    /// Format doc_count for display ("?" if not loaded)
    pub fn doc_count_display(&self) -> String {
        match self.doc_count {
            Some(n) => n.to_string(),
            None => "?".to_string(),
        }
    }
}

/// Field information from schema inference
#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
}

/// Wrapper around MCP client for TUI operations (a clone shares the connection)
#[derive(Clone)]
pub struct DbWrapper {
    client: McpClient,
}

impl DbWrapper {
    /// Connect via HTTP transport with TLS options
    pub async fn connect_http_with_options(
        url: &str,
        api_key: Option<String>,
        insecure: bool,
    ) -> Result<Self> {
        let client = McpClient::connect_http_with_options(url, api_key, insecure).await?;
        Ok(Self { client })
    }

    /// Wrapper connected to the in-memory test server
    #[cfg(test)]
    pub(crate) async fn in_process(server: &std::sync::Arc<crate::testing::FakeServer>) -> Self {
        Self {
            client: McpClient::in_process(crate::testing::FakeHandler(server.clone())).await,
        }
    }

    /// Connect via stdio transport (spawns MCP server)
    pub async fn connect_stdio(server_path: &Path, db_path: &Path) -> Result<Self> {
        let client = McpClient::connect_stdio(server_path, db_path).await?;
        Ok(Self { client })
    }

    /// Call the tool `T` with typed arguments (see [`McpClient::call`])
    pub async fn call<T: Tool>(&self, args: &T::Args) -> Result<T::Resp> {
        Ok(self.client.call::<T>(args).await?)
    }

    /// List all collections (fast - names only, no counts)
    pub async fn list_collections(&self) -> Result<Vec<CollectionInfo>> {
        let mut names = self
            .client
            .call::<CollectionList>(&NoParams {})
            .await?
            .collections;
        // The server lists collections in HashMap order: sort for a stable list
        names.sort();

        // Fast path: just names, counts will be loaded lazily on selection
        let infos = names.into_iter().map(CollectionInfo::unloaded).collect();

        Ok(infos)
    }

    /// Load collection details (count + index names) - parallel requests
    /// Returns (doc_count, index_names)
    pub async fn load_collection_details(&self, name: &str) -> Result<(usize, Vec<String>)> {
        let count_args = CountParams {
            collection: name.to_string(),
            query: serde_json::json!({}),
        };

        // Parallel requests for count and indexes
        let (count_result, indexes_result) = tokio::join!(
            self.client.call::<Count>(&count_args),
            self.index_entries(name)
        );

        let doc_count = count_result?.count as usize;
        let index_names = indexes_result?.into_iter().map(|e| e.name).collect();

        Ok((doc_count, index_names))
    }

    /// Every index of a collection with its type (`index_list` without `type`)
    pub async fn index_entries(&self, collection: &str) -> Result<Vec<IndexEntry>> {
        let args = IndexListParams {
            collection: collection.to_string(),
            index_type: None,
        };
        match self.client.call::<IndexList>(&args).await? {
            IndexListResponse::All(all) => Ok(IndexEntry::from_index_list(all)),
            other => Err(anyhow::anyhow!(
                "index_list: expected every index subtype, got {:?}",
                other
            )),
        }
    }

    /// Vector indexes of a collection (`index_list` with `type: vector`)
    pub async fn vector_indexes(&self, collection: &str) -> Result<Vec<VectorIndexInfo>> {
        let args = IndexListParams {
            collection: collection.to_string(),
            index_type: Some("vector".to_string()),
        };
        match self.client.call::<IndexList>(&args).await? {
            IndexListResponse::Vector(list) => Ok(list.indexes),
            // An empty typed list has no item to tell its subtype by
            IndexListResponse::BTree(list) if list.indexes.is_empty() => Ok(Vec::new()),
            other => Err(anyhow::anyhow!(
                "index_list: expected vector indexes, got {:?}",
                other
            )),
        }
    }

    /// Fulltext indexes of a collection (`index_list` with `type: fulltext`)
    pub async fn fulltext_indexes(&self, collection: &str) -> Result<Vec<FulltextIndexInfo>> {
        let args = IndexListParams {
            collection: collection.to_string(),
            index_type: Some("fulltext".to_string()),
        };
        match self.client.call::<IndexList>(&args).await? {
            IndexListResponse::Fulltext(list) => Ok(list.indexes),
            // An empty typed list has no item to tell its subtype by
            IndexListResponse::BTree(list) if list.indexes.is_empty() => Ok(Vec::new()),
            other => Err(anyhow::anyhow!(
                "index_list: expected fulltext indexes, got {:?}",
                other
            )),
        }
    }

    /// Fuzzy indexes of a collection (`index_list` with `type: fuzzy`)
    pub async fn fuzzy_indexes(&self, collection: &str) -> Result<Vec<FuzzyIndexInfo>> {
        let args = IndexListParams {
            collection: collection.to_string(),
            index_type: Some("fuzzy".to_string()),
        };
        match self.client.call::<IndexList>(&args).await? {
            IndexListResponse::Fuzzy(list) => Ok(list.indexes),
            // An empty typed list has no item to tell its subtype by
            IndexListResponse::BTree(list) if list.indexes.is_empty() => Ok(Vec::new()),
            other => Err(anyhow::anyhow!(
                "index_list: expected fuzzy indexes, got {:?}",
                other
            )),
        }
    }

    /// `vector_search` with a metadata filter, applied here: the server's
    /// `vector_search` takes no filter (the `vector_search_filter` tool was
    /// removed). Runs over a wider candidate pool (5 × `limit`, at most 500) and
    /// keeps the hits matching every condition. Only equality filters
    /// (`{"field": value}`, dotted paths supported) are honored; an operator
    /// filter (e.g. `{"x": {"$gt": 1}}`) is an explicit error rather than a
    /// silent mismatch.
    pub async fn vector_search_filter(
        &self,
        args: &VectorSearchParams,
        filter: &Value,
    ) -> Result<Vec<VectorSearchHit>> {
        let conds = filter_equality_conditions(filter)?;
        let pool = VectorSearchParams {
            limit: args.limit.saturating_mul(5).clamp(args.limit.max(1), 500),
            ..args.clone()
        };
        let candidates = self.client.call::<VectorSearch>(&pool).await?.results;
        Ok(candidates
            .into_iter()
            .filter(|hit| {
                conds
                    .iter()
                    .all(|(path, want)| get_nested(&hit.document, path) == Some(want))
            })
            .take(args.limit)
            .collect())
    }

    /// Statistics of the B+ tree indexes (`index_stats`, default `type`)
    pub async fn btree_index_statistics(&self, collection: &str) -> Result<Vec<BTreeIndexStats>> {
        let args = IndexListParams {
            collection: collection.to_string(),
            index_type: None,
        };
        match self.client.call::<IndexStats>(&args).await? {
            IndexStatsResponse::BTree(list) => Ok(list.indexes),
            other => Err(anyhow::anyhow!(
                "index_stats: expected B+ tree statistics, got {:?}",
                other
            )),
        }
    }

    /// Get list of available MCP tools
    pub async fn tools_list(&self) -> Result<Vec<Value>> {
        self.client
            .tools_list()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// Every prompt of the server (`prompts/list`)
    pub async fn prompts_list(&self) -> Result<Vec<Prompt>> {
        self.client
            .prompts_list()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// A prompt's messages, with its arguments (`prompts/get`)
    pub async fn prompts_get(
        &self,
        name: &str,
        arguments: &BTreeMap<String, String>,
    ) -> Result<PromptsGetResponse> {
        self.client
            .prompts_get(name, arguments)
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// Every resource of the server (`resources/list`)
    pub async fn resources_list(&self) -> Result<Vec<Resource>> {
        self.client
            .resources_list()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// A resource's content (`resources/read`)
    pub async fn resources_read(&self, uri: &str) -> Result<ResourcesReadResponse> {
        self.client
            .resources_read(uri)
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// The server's answer time (`ping`)
    pub async fn ping(&self) -> Result<std::time::Duration> {
        self.client
            .ping()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// Get server version from MCP server info
    pub async fn get_server_version(&self) -> Result<String> {
        let info = self
            .client
            .server_info()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))?;
        let version = info
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        Ok(version)
    }

    /// Get collection schema (field names and types from sample)
    pub async fn infer_schema(
        &self,
        collection: &str,
        sample_size: usize,
    ) -> Result<Vec<FieldInfo>> {
        let args = FindParams {
            collection: collection.to_string(),
            query: serde_json::json!({}),
            projection: None,
            sort: None,
            limit: Some(sample_size),
            skip: None,
            include_total: false,
        };
        let docs = self.client.call::<Find>(&args).await?.documents;

        let mut fields: std::collections::HashMap<String, std::collections::HashSet<String>> =
            std::collections::HashMap::new();

        for doc in &docs {
            if let Value::Object(obj) = doc {
                collect_fields(obj, "", &mut fields);
            }
        }

        let mut result: Vec<FieldInfo> =
            fields.into_keys().map(|name| FieldInfo { name }).collect();

        result.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(result)
    }

    /// The field paths the collection's JSON Schema (`schema_set`) declares;
    /// none when it has no schema
    pub async fn schema_fields(&self, collection: &str) -> Result<Vec<String>> {
        let args = SchemaGetParams {
            collection: collection.to_string(),
        };
        let schema = self.client.call::<SchemaGet>(&args).await?.schema;
        Ok(schema.as_ref().map(schema_field_paths).unwrap_or_default())
    }

    /// Search collections by name (case-insensitive substring match)
    pub async fn search_collections(&self, query: &str) -> Result<Vec<CollectionInfo>> {
        let query_lower = query.to_lowercase();
        let all_collections = self.list_collections().await?;

        let filtered: Vec<CollectionInfo> = all_collections
            .into_iter()
            .filter(|c| c.name.to_lowercase().contains(&query_lower))
            .collect();

        Ok(filtered)
    }

    /// Close the connection
    pub async fn close(&self) -> Result<()> {
        self.client.close().await?;
        Ok(())
    }
}

/// How many levels of nested fields [`schema_field_paths`] reads: a path has
/// at most this many parts
const MAX_SCHEMA_DEPTH: usize = 32;

/// The field paths a JSON Schema declares, sorted: the keys of `properties`,
/// dotted into nested objects; array `items` and the branches of
/// `allOf` / `anyOf` / `oneOf` add their fields at the same path (as a
/// filter reaches into array elements with dot notation). `$ref` is not
/// followed.
pub(crate) fn schema_field_paths(schema: &Value) -> Vec<String> {
    /// `depth`: the parts of `prefix`, or for `items` and the branches the
    /// subschemas followed to reach `node` (each counts, so a cycle of them
    /// cannot recurse without bound)
    fn walk(node: &Value, prefix: &str, depth: usize, out: &mut Vec<String>) {
        if depth >= MAX_SCHEMA_DEPTH {
            return;
        }
        if let Some(properties) = node.get("properties").and_then(Value::as_object) {
            for (key, sub) in properties {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                walk(sub, &path, depth + 1, out);
                out.push(path);
            }
        }
        if let Some(items) = node.get("items") {
            walk(items, prefix, depth + 1, out);
        }
        for branch in ["allOf", "anyOf", "oneOf"] {
            for sub in node
                .get(branch)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                walk(sub, prefix, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(schema, "", 0, &mut out);
    out.sort();
    out.dedup();
    out
}

/// Recursively collect field names and types
fn collect_fields(
    obj: &serde_json::Map<String, Value>,
    prefix: &str,
    fields: &mut std::collections::HashMap<String, std::collections::HashSet<String>>,
) {
    for (key, value) in obj {
        let full_name = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{}.{}", prefix, key)
        };

        let type_name = match value {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };

        fields
            .entry(full_name.clone())
            .or_default()
            .insert(type_name.to_string());

        // Recurse into nested objects
        if let Value::Object(nested) = value {
            collect_fields(nested, &full_name, fields);
        }
    }
}

/// Flatten a simple equality filter object into (dotted_path, expected_value)
/// pairs. An operator key (`$...`) or a nested object/array value, which the
/// client-side matcher cannot honor, is an explicit error, so a removed-tool gap
/// never silently degrades into wrong results.
fn filter_equality_conditions(filter: &Value) -> Result<Vec<(String, Value)>> {
    let Some(obj) = filter.as_object() else {
        return Ok(vec![]); // no / non-object filter → no constraint
    };
    let mut out = Vec::with_capacity(obj.len());
    for (k, v) in obj {
        if k.starts_with('$') || v.is_object() || v.is_array() {
            return Err(McpError::tool(format!(
                "client-side vector filter supports only equality matches; \
                 unsupported filter key '{k}' (the vector_search_filter tool was removed)"
            ))
            .into());
        }
        out.push((k.clone(), v.clone()));
    }
    Ok(out)
}

/// Resolve a dotted path (e.g. `"a.b"`) against a document's fields
fn get_nested<'a>(document: &'a serde_json::Map<String, Value>, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let mut cur = document.get(parts.next()?)?;
    for part in parts {
        cur = cur.get(part)?;
    }
    Some(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_schema_field_paths_follow_nested_objects_items_and_branches() {
        let schema = json!({
            "type": "object",
            "properties": {
                "name": {"type": "string"},
                "address": {"type": "object", "properties": {"city": {"type": "string"}}},
                "tags": {"type": "array", "items": {"type": "object", "properties": {"label": {}}}},
                "contact": {"anyOf": [
                    {"properties": {"email": {}}},
                    {"properties": {"phone": {}}}
                ]}
            },
            "allOf": [{"properties": {"created": {}}}]
        });
        assert_eq!(
            schema_field_paths(&schema),
            [
                "address",
                "address.city",
                "contact",
                "contact.email",
                "contact.phone",
                "created",
                "name",
                "tags",
                "tags.label"
            ]
        );
    }

    #[test]
    fn test_schema_field_paths_without_properties_is_empty() {
        assert!(schema_field_paths(&json!({"type": "object"})).is_empty());
        assert!(schema_field_paths(&json!(true)).is_empty());
        assert!(schema_field_paths(&json!({"properties": [1, 2]})).is_empty());
    }

    /// A schema nested deeper than the limit stops there instead of
    /// recursing without bound
    #[test]
    fn test_schema_field_paths_stop_at_the_depth_limit() {
        let mut schema = json!({});
        for _ in 0..200 {
            schema = json!({"items": schema});
        }
        assert!(schema_field_paths(&schema).is_empty());
        let mut schema = json!({"type": "string"});
        for _ in 0..40 {
            schema = json!({"properties": {"a": schema}});
        }
        // At most `MAX_SCHEMA_DEPTH` parts: `a`, `a.a`, …
        let paths = schema_field_paths(&schema);
        assert_eq!(paths.len(), MAX_SCHEMA_DEPTH);
        let deepest = paths.iter().map(|p| p.split('.').count()).max();
        assert_eq!(deepest, Some(MAX_SCHEMA_DEPTH));
    }
}
