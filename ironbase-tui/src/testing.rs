//! Test support: a scriptable in-memory MCP server, an `App` connected to it,
//! key-press helpers that drive the real handler entry, and a renderer that
//! returns the screen as text

use crate::app::App;
use crate::config::Config;
use crate::db::DbWrapper;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ironbase_mcp_types::params::{
    AutoEmbedStatusParams, CollectionCreateParams, CollectionDropParams, CollectionRenameParams,
    DeleteParams, FulltextSearchParams, IndexCreateArgs, IndexDropParams, IndexListParams,
    InsertManyParams, InsertOneParams, SchemaGetParams, SchemaSetParams, SearchParams,
    UpdateManyParams, UpdateOneParams, VectorSearchParams,
};
use ironbase_mcp_types::responses::{
    AutoEmbedStatusResponse, BTreeIndexCreated, CollectionCreateResponse, CollectionDropResponse,
    CollectionListResponse, CollectionRenameResponse, CompoundIndexCreated, CountResponse,
    DeleteResponse, DistinctResponse, EmbedModelsListResponse, FindResponse, Flag, FulltextHit,
    FulltextIndexCreated, FulltextSearchResponse, FuzzyIndexCreated, HnswParams,
    IndexCreateResponse, IndexDropResponse, IndexListAll, IndexListResponse,
    IndexStatsRefreshResponse, InsertManyResponse, InsertOneResponse, MatchScope, ModelInfo,
    SchemaGetResponse, SchemaSetResponse, ScorePosition, SearchBody, SearchDocument, SearchPassage,
    SearchResponse, SearchVerdict, TypedIndexList, UpdateManyResponse, UpdateOneResponse,
    VectorIndexCreated, VectorSearchHit, VectorSearchResponse,
};
use ironbase_mcp_types::tools::{
    AutoEmbedStatus, CollectionCreate, CollectionDrop, CollectionList, CollectionRename, Count,
    DeleteMany, DeleteOne, Distinct, EmbedModelsList, Find, FindWithHint, FulltextSearch,
    IndexCreate, IndexDrop, IndexList, IndexStatsRefresh, InsertMany, InsertOne, SchemaGet,
    SchemaSet, Search, UpdateMany, UpdateOne, VectorSearch,
};
use ironbase_mcp_types::Tool;
use ratatui::{backend::TestBackend, Terminal};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// In-memory stand-in for the MCP server.
///
/// Built in, over `collections` and answering with the shared response structs
/// (so their shape is the server's): just enough of collection_list / find /
/// count / index_list (no indexes), insert_one / update_one (`$set` only) /
/// delete_one with top-level equality filters, collection_create /
/// collection_drop / collection_rename, index_create / index_drop / index_stats_refresh (echoed,
/// not stored), and the searches: fulltext_search (case-insensitive substring
/// of the field), vector_search (dot product) and search (substring of any
/// string field; the document's `content` is its passage), and what the RAG
/// modal loads when it opens: embed_models_list (one provider, `length`) and
/// auto_embed_status (not configured), and schema_get / schema_set (stored). Any tool can be scripted with
/// [`FakeServer::respond`] / [`FakeServer::fail`] (scripted answers win over
/// the built-in ones); an unscripted, unknown tool is an error. Every call is
/// logged.
#[derive(Default)]
pub(crate) struct FakeServer {
    /// (name, documents) in the order the server lists them
    pub(crate) collections: Mutex<Vec<(String, Vec<Value>)>>,
    /// `find` on this collection fails
    pub(crate) failing_find: Mutex<Option<String>>,
    /// A `find` page longer than this many bytes (its documents' JSON)
    /// fails with the server's response byte limit
    pub(crate) max_find_bytes: Mutex<Option<usize>>,
    /// collection -> the JSON Schema `schema_set` stored for it
    pub(crate) schemas: Mutex<HashMap<String, Value>>,
    /// tool name -> canned result (`Ok`) or tool error (`Err`)
    scripted: Mutex<HashMap<String, Result<Value, String>>>,
    /// (tool name, arguments) of every call, in order
    calls: Mutex<Vec<(String, Value)>>,
}

impl FakeServer {
    pub(crate) fn new(collections: Vec<(&str, Vec<Value>)>) -> Arc<Self> {
        Arc::new(Self {
            collections: Mutex::new(
                collections
                    .into_iter()
                    .map(|(name, docs)| (name.to_string(), docs))
                    .collect(),
            ),
            ..Default::default()
        })
    }

    /// Every later call of `tool` returns `result`
    pub(crate) fn respond(&self, tool: &str, result: Value) {
        self.scripted
            .lock()
            .unwrap()
            .insert(tool.to_string(), Ok(result));
    }

    /// Every later call of `tool` fails with `message`
    pub(crate) fn fail(&self, tool: &str, message: &str) {
        self.scripted
            .lock()
            .unwrap()
            .insert(tool.to_string(), Err(message.to_string()));
    }

    /// The call log: (tool name, arguments) in call order
    pub(crate) fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().unwrap().clone()
    }

    /// Arguments of every call of `tool`, in call order
    pub(crate) fn calls_to(&self, tool: &str) -> Vec<Value> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| name == tool)
            .map(|(_, args)| args.clone())
            .collect()
    }

    /// Forget the calls logged so far
    pub(crate) fn clear_calls(&self) {
        self.calls.lock().unwrap().clear();
    }

    /// Documents matching a query of top-level equalities
    fn matching(&self, args: &Value) -> Vec<Value> {
        let name = args["collection"].as_str().unwrap_or_default();
        let collections = self.collections.lock().unwrap();
        let docs = collections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, docs)| docs.clone())
            .unwrap_or_default();
        docs.into_iter()
            .filter(|doc| matches(doc, &args["query"]))
            .collect()
    }

    /// Change the documents of `collection` (another client's write)
    pub(crate) fn with_docs_mut(&self, collection: &str, f: impl FnOnce(&mut Vec<Value>)) {
        self.with_docs(collection, f)
            .expect("the collection exists");
    }

    /// Run `f` on the documents of `collection` (an error if it does not exist)
    fn with_docs<T>(
        &self,
        collection: &str,
        f: impl FnOnce(&mut Vec<Value>) -> T,
    ) -> Result<T, String> {
        let mut collections = self.collections.lock().unwrap();
        collections
            .iter_mut()
            .find(|(n, _)| n == collection)
            .map(|(_, docs)| f(docs))
            .ok_or_else(|| format!("Collection '{}' not found", collection))
    }

    fn insert_one(&self, p: InsertOneParams) -> Result<Value, String> {
        let mut collections = self.collections.lock().unwrap();
        if !collections.iter().any(|(n, _)| *n == p.collection) {
            collections.push((p.collection.clone(), Vec::new()));
        }
        let docs = &mut collections
            .iter_mut()
            .find(|(n, _)| *n == p.collection)
            .unwrap()
            .1;
        let mut document = p.document;
        let id = match document.get("_id") {
            Some(id) => id.clone(),
            None => {
                let next = docs.iter().filter_map(|d| d["_id"].as_i64()).max();
                Value::from(next.map_or(1, |n| n + 1))
            }
        };
        document["_id"] = id.clone();
        docs.push(document);
        // The server reports every `_id` as a string
        let inserted_id = id.as_str().map_or_else(|| id.to_string(), String::from);
        to_result(InsertOneResponse {
            inserted_id,
            auto_embedded: None,
        })
    }

    fn update_one(&self, p: UpdateOneParams) -> Result<Value, String> {
        let (matched_count, modified_count, upserted_id) =
            self.with_docs(&p.collection, |docs| {
                let Some(doc) = docs.iter_mut().find(|doc| matches(doc, &p.filter)) else {
                    if !p.upsert {
                        return (0, 0, None);
                    }
                    // As the server: the filter's plain fields, then the `$set`
                    let mut doc = json!({});
                    for (k, v) in p.filter.as_object().into_iter().flatten() {
                        if !k.starts_with('$') && !v.is_object() {
                            doc[k] = v.clone();
                        }
                    }
                    apply_set(&mut doc, &p.update);
                    let next = docs.iter().filter_map(|d| d["_id"].as_i64()).max();
                    doc["_id"] = Value::from(next.map_or(1, |n| n + 1));
                    let id = doc["_id"].to_string();
                    docs.push(doc);
                    return (0, 0, Some(id));
                };
                let before = doc.clone();
                apply_set(doc, &p.update);
                (1, u64::from(*doc != before), None)
            })?;
        to_result(UpdateOneResponse {
            matched_count,
            modified_count,
            upserted_id,
            auto_embedded: None,
            auto_embedded_count: None,
            auto_embed_error: None,
        })
    }

    fn update_many(&self, p: UpdateManyParams) -> Result<Value, String> {
        let (matched_count, modified_count) = self.with_docs(&p.collection, |docs| {
            let (mut matched, mut modified) = (0, 0);
            for doc in docs.iter_mut().filter(|doc| matches(doc, &p.filter)) {
                let before = doc.clone();
                apply_set(doc, &p.update);
                matched += 1;
                modified += u64::from(*doc != before);
            }
            (matched, modified)
        })?;
        to_result(UpdateManyResponse {
            matched_count,
            modified_count,
            auto_embedded_count: None,
            auto_embed_error: None,
        })
    }

    fn delete_many(&self, p: DeleteParams) -> Result<Value, String> {
        let deleted_count = self.with_docs(&p.collection, |docs| {
            let before = docs.len();
            docs.retain(|doc| !matches(doc, &p.filter));
            (before - docs.len()) as u64
        })?;
        to_result(DeleteResponse { deleted_count })
    }

    fn insert_many(&self, p: InsertManyParams) -> Result<Value, String> {
        let mut inserted_ids = Vec::new();
        for document in p.documents {
            let inserted: InsertOneResponse =
                serde_json::from_value(self.insert_one(InsertOneParams {
                    collection: p.collection.clone(),
                    document,
                })?)
                .map_err(|e| e.to_string())?;
            inserted_ids.push(inserted.inserted_id);
        }
        to_result(InsertManyResponse {
            inserted_count: inserted_ids.len(),
            inserted_ids,
            auto_embedded_count: None,
        })
    }

    fn delete_one(&self, p: DeleteParams) -> Result<Value, String> {
        let deleted_count = self.with_docs(&p.collection, |docs| {
            match docs.iter().position(|doc| matches(doc, &p.filter)) {
                Some(i) => {
                    docs.remove(i);
                    1
                }
                None => 0,
            }
        })?;
        to_result(DeleteResponse { deleted_count })
    }

    fn collection_create(&self, p: CollectionCreateParams) -> Result<Value, String> {
        let mut collections = self.collections.lock().unwrap();
        if !collections.iter().any(|(n, _)| *n == p.collection) {
            collections.push((p.collection.clone(), Vec::new()));
        }
        to_result(CollectionCreateResponse {
            success: true,
            collection: p.collection,
        })
    }

    fn collection_drop(&self, p: CollectionDropParams) -> Result<Value, String> {
        let mut collections = self.collections.lock().unwrap();
        let before = collections.len();
        collections.retain(|(n, _)| *n != p.collection);
        if collections.len() == before {
            return Err(format!("Collection '{}' not found", p.collection));
        }
        to_result(CollectionDropResponse {
            success: true,
            dropped: p.collection,
            acl_deleted: false,
        })
    }

    fn collection_rename(&self, p: CollectionRenameParams) -> Result<Value, String> {
        let mut collections = self.collections.lock().unwrap();
        if collections.iter().any(|(n, _)| *n == p.new_collection) {
            return Err(format!("Collection '{}' already exists", p.new_collection));
        }
        let Some(entry) = collections.iter_mut().find(|(n, _)| *n == p.old_collection) else {
            return Err(format!("Collection '{}' not found", p.old_collection));
        };
        entry.0 = p.new_collection.clone();
        to_result(CollectionRenameResponse {
            success: true,
            old_collection: p.old_collection,
            new_collection: p.new_collection,
            acl_entries_migrated: 0,
            rag_config_migrated: 0,
        })
    }

    /// The documents of `collection` (none if it does not exist)
    fn docs(&self, collection: &str) -> Vec<Value> {
        self.with_docs(collection, |docs| docs.clone())
            .unwrap_or_default()
    }

    fn fulltext_search(&self, p: FulltextSearchParams) -> Result<Value, String> {
        let query = p.query.to_lowercase();
        let results: Vec<FulltextHit> = self
            .docs(&p.collection)
            .into_iter()
            .filter(|doc| {
                doc[&p.field]
                    .as_str()
                    .is_some_and(|text| text.to_lowercase().contains(&query))
            })
            .take(p.limit.unwrap_or(usize::MAX))
            .map(|doc| FulltextHit {
                document: object(doc),
                score: 1.0,
                matched_tokens: vec![query.clone()],
                highlights: None,
            })
            .collect();
        to_result(FulltextSearchResponse {
            count: results.len(),
            results,
            match_scope: MatchScope::Chunk,
            qualified_doc_ids: None,
        })
    }

    fn vector_search(&self, p: VectorSearchParams) -> Result<Value, String> {
        let mut results: Vec<VectorSearchHit> = self
            .docs(&p.collection)
            .into_iter()
            .filter_map(|doc| {
                let stored = doc[&p.field].as_array()?;
                let score = stored
                    .iter()
                    .zip(&p.vector)
                    .map(|(a, b)| a.as_f64().unwrap_or(0.0) * b)
                    .sum();
                Some(VectorSearchHit {
                    document: object(doc),
                    score: Some(score),
                    score_position: ScorePosition::Last,
                })
            })
            .collect();
        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
        results.truncate(p.limit);
        to_result(VectorSearchResponse {
            count: results.len(),
            results,
        })
    }

    fn search(&self, p: SearchParams) -> Result<Value, String> {
        let query = p.query.to_lowercase();
        let documents: Vec<SearchDocument> = self
            .docs(&p.collection)
            .into_iter()
            .filter(|doc| {
                doc.as_object().is_some_and(|fields| {
                    fields.values().any(|v| {
                        v.as_str()
                            .is_some_and(|text| text.to_lowercase().contains(&query))
                    })
                })
            })
            .take(p.limit)
            .enumerate()
            .map(|(rank, doc)| {
                let mut fields = object(doc);
                let id = fields.shift_remove("_id").unwrap_or_default();
                let doc_id = match fields.shift_remove("doc_id") {
                    Some(Value::String(doc_id)) => doc_id,
                    _ => id.as_str().map_or_else(|| id.to_string(), String::from),
                };
                let passages = match fields.shift_remove("content") {
                    Some(Value::String(text)) => vec![SearchPassage { text }],
                    _ => vec![],
                };
                SearchDocument {
                    doc_id: Value::String(doc_id),
                    fields,
                    relevance: 1.0 / (rank as f64 + 2.0),
                    passages,
                }
            })
            .collect();
        to_result(SearchResponse {
            verdict: SearchVerdict::Unknown,
            count: documents.len(),
            body: SearchBody::Documents(documents),
            trimmed: false,
            dropped_empty_documents: None,
            dropped_due_to_budget: None,
            diagnostics: None,
            degraded: None,
        })
    }

    pub(crate) fn call(&self, name: &str, args: &Value) -> Result<Value, String> {
        self.calls
            .lock()
            .unwrap()
            .push((name.to_string(), args.clone()));
        if let Some(scripted) = self.scripted.lock().unwrap().get(name) {
            return scripted.clone();
        }
        match name {
            CollectionList::NAME => {
                let collections = self.collections.lock().unwrap();
                let collections = collections.iter().map(|(n, _)| n.clone()).collect();
                to_result(CollectionListResponse { collections })
            }
            // `find_with_hint` has no `include_total`: never a total
            Find::NAME | FindWithHint::NAME => {
                let collection = args["collection"].as_str().map(String::from);
                if *self.failing_find.lock().unwrap() == collection {
                    return Err("find failed".to_string());
                }
                let mut docs = self.matching(args);
                if let Some(sort) = args["sort"].as_object() {
                    docs.sort_by(|a, b| {
                        sort.iter()
                            .fold(std::cmp::Ordering::Equal, |order, (field, dir)| {
                                order.then_with(|| {
                                    let o = compare_for_sort(a.get(field), b.get(field));
                                    if dir.as_i64() == Some(-1) {
                                        o.reverse()
                                    } else {
                                        o
                                    }
                                })
                            })
                    });
                }
                let total = docs.len();
                let skip = args["skip"].as_u64().unwrap_or(0) as usize;
                let limit = args["limit"].as_u64().unwrap_or(u64::MAX) as usize;
                let documents: Vec<Value> = docs
                    .into_iter()
                    .skip(skip)
                    .take(limit)
                    .map(|doc| project(doc, &args["projection"]))
                    .collect();
                if let Some(max) = *self.max_find_bytes.lock().unwrap() {
                    let bytes: usize = documents.iter().map(|d| d.to_string().len()).sum();
                    if bytes > max {
                        return Err(format!(
                            "[Error 2] Invalid query: Response size limit exceeded: \
                             {bytes} bytes, more than the {max} byte limit"
                        ));
                    }
                }
                to_result(FindResponse {
                    count: documents.len(),
                    documents,
                    total: (args["include_total"] == true).then_some(total),
                })
            }
            Count::NAME => to_result(CountResponse {
                count: self.matching(args).len() as u64,
            }),
            // The top-level field's values in document order, first seen
            // first, at most `limit` (as the server's scan)
            Distinct::NAME => {
                let field = args["field"].as_str().unwrap_or_default();
                let mut values: Vec<Value> = Vec::new();
                for doc in self.matching(args) {
                    if let Some(value) = doc.get(field) {
                        if !values.contains(value) {
                            values.push(value.clone());
                        }
                    }
                }
                if let Some(limit) = args["limit"].as_u64() {
                    values.truncate(limit as usize);
                }
                to_result(DistinctResponse {
                    count: values.len(),
                    values,
                })
            }
            // No indexes: every subtype empty, or the asked one
            IndexList::NAME => match args["type"].as_str() {
                None => to_result(IndexListResponse::All(IndexListAll::new(
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ))),
                Some(_) => to_result(IndexListResponse::BTree(TypedIndexList::new(vec![]))),
            },
            InsertOne::NAME => self.insert_one(parse(args)?),
            UpdateOne::NAME => self.update_one(parse(args)?),
            DeleteOne::NAME => self.delete_one(parse(args)?),
            UpdateMany::NAME => self.update_many(parse(args)?),
            DeleteMany::NAME => self.delete_many(parse(args)?),
            InsertMany::NAME => self.insert_many(parse(args)?),
            CollectionCreate::NAME => self.collection_create(parse(args)?),
            CollectionDrop::NAME => self.collection_drop(parse(args)?),
            CollectionRename::NAME => self.collection_rename(parse(args)?),
            IndexCreate::NAME => to_result(index_created(parse(args)?)),
            IndexDrop::NAME => {
                let p: IndexDropParams = parse(args)?;
                to_result(IndexDropResponse {
                    success: true,
                    dropped: p.index_name,
                })
            }
            IndexStatsRefresh::NAME => {
                let p: IndexListParams = parse(args)?;
                to_result(IndexStatsRefreshResponse {
                    success: true,
                    message: format!(
                        "Index statistics refreshed for collection '{}'",
                        p.collection
                    ),
                })
            }
            FulltextSearch::NAME => self.fulltext_search(parse(args)?),
            VectorSearch::NAME => self.vector_search(parse(args)?),
            Search::NAME => self.search(parse(args)?),
            EmbedModelsList::NAME => to_result(EmbedModelsListResponse {
                models: vec![model_info("length")],
                count: 1,
                default_provider: "length".to_string(),
            }),
            AutoEmbedStatus::NAME => {
                let p: AutoEmbedStatusParams = parse(args)?;
                to_result(AutoEmbedStatusResponse::NotConfigured {
                    collection: p.collection,
                    enabled: Flag,
                    config: (),
                })
            }
            // The schema `schema_set` stored (none by default)
            SchemaGet::NAME => {
                let p: SchemaGetParams = parse(args)?;
                let schema = self.schemas.lock().unwrap().get(&p.collection).cloned();
                to_result(SchemaGetResponse { schema })
            }
            SchemaSet::NAME => {
                let p: SchemaSetParams = parse(args)?;
                let mut schemas = self.schemas.lock().unwrap();
                let schema_set = match p.schema.filter(|s| !s.is_null()) {
                    Some(schema) if !schema.is_object() => {
                        return Err("Schema must be a JSON object".to_string())
                    }
                    Some(schema) => {
                        schemas.insert(p.collection, schema);
                        true
                    }
                    None => {
                        schemas.remove(&p.collection);
                        false
                    }
                };
                to_result(SchemaSetResponse {
                    success: true,
                    schema_set,
                })
            }
            other => Err(format!("unexpected tool: {}", other)),
        }
    }
}

impl FakeServer {
    /// An MCP method that is not a tool call, logged like one under its
    /// method name; `respond`/`fail` script it by that name. Unscripted, the
    /// lists are empty and `ping` answers.
    fn method(&self, method: &str, params: &Value) -> Result<Value, String> {
        self.calls
            .lock()
            .unwrap()
            .push((method.to_string(), params.clone()));
        if let Some(scripted) = self.scripted.lock().unwrap().get(method) {
            return scripted.clone();
        }
        match method {
            "server/discover" => Ok(serde_json::json!({})),
            "tools/list" => Ok(serde_json::json!({"tools": []})),
            "prompts/list" => Ok(serde_json::json!({"prompts": []})),
            "resources/list" => Ok(serde_json::json!({"resources": []})),
            other => Err(format!("Method not found: {}", other)),
        }
    }
}

/// The fake as an MCP server: the client talks to it through the SDK, as
/// to the real server (an in-memory pipe instead of stdio or HTTP)
#[derive(Clone)]
pub(crate) struct FakeHandler(pub(crate) Arc<FakeServer>);

impl FakeHandler {
    /// A method's answer as the SDK type; its error as a JSON-RPC error
    fn answer<T: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T, rmcp::ErrorData> {
        let value = self
            .0
            .method(method, &params)
            .map_err(|message| rmcp::ErrorData::invalid_params(message, None))?;
        serde_json::from_value(value)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("{method}: {e}"), None))
    }
}

/// A request's parameters as JSON (what the call log records)
fn params_json(params: impl serde::Serialize) -> Value {
    let mut value = serde_json::to_value(params).unwrap_or_default();
    if let Some(map) = value.as_object_mut() {
        map.remove("_meta");
    }
    value
}

impl rmcp::ServerHandler for FakeHandler {
    async fn discover(
        &self,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::DiscoverResult, rmcp::ErrorData> {
        self.0
            .method("server/discover", &json!({}))
            .map_err(|message| rmcp::ErrorData::invalid_params(message, None))?;
        Ok(rmcp::model::DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            self.get_info(),
        ))
    }

    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(
            rmcp::model::ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .enable_resources()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new("fake", "0.0.0"))
    }

    async fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListToolsResult, rmcp::ErrorData> {
        self.answer("tools/list", json!({}))
    }

    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        let arguments = request.arguments.map(Value::Object).unwrap_or(json!({}));
        let result = match self.0.call(&request.name, &arguments) {
            Ok(value) => {
                rmcp::model::CallToolResult::success(vec![rmcp::model::ContentBlock::text(
                    value.to_string(),
                )])
            }
            Err(message) => {
                rmcp::model::CallToolResult::error(vec![rmcp::model::ContentBlock::text(message)])
            }
        };
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListPromptsResult, rmcp::ErrorData> {
        self.answer("prompts/list", json!({}))
    }

    async fn get_prompt(
        &self,
        request: rmcp::model::GetPromptRequestParams,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::GetPromptResponse, rmcp::ErrorData> {
        let result: rmcp::model::GetPromptResult =
            self.answer("prompts/get", params_json(request))?;
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListResourcesResult, rmcp::ErrorData> {
        self.answer("resources/list", json!({}))
    }

    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, rmcp::ErrorData> {
        let result: rmcp::model::ReadResourceResult =
            self.answer("resources/read", params_json(request))?;
        Ok(result.into())
    }
}

/// A 2-dimensional embedding provider registered as `provider`
pub(crate) fn model_info(provider: &str) -> ModelInfo {
    ModelInfo {
        provider: provider.to_string(),
        model: format!("{}-model", provider),
        dimension: 2,
        description: format!("{} embedding provider", provider),
        available: true,
    }
}

/// A built-in answer: the response struct as the server serializes it
fn to_result<T: serde::Serialize>(response: T) -> Result<Value, String> {
    serde_json::to_value(response).map_err(|e| e.to_string())
}

/// A stored document's fields (the fake stores objects)
fn object(doc: Value) -> serde_json::Map<String, Value> {
    match doc {
        Value::Object(fields) => fields,
        _ => serde_json::Map::new(),
    }
}

/// The tool's arguments, parsed with the shared argument type
fn parse<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| e.to_string())
}

/// `doc` matches a filter of top-level equalities (no filter: everything)
/// Whether `doc` matches `filter`: top-level equalities, `$and`, and the
/// field operators `$type` ("number" / "string"), `$gt` (one type only,
/// as the engine compares) and `$in`
fn matches(doc: &Value, filter: &Value) -> bool {
    filter.as_object().is_none_or(|f| {
        f.iter().all(|(k, v)| match (k.as_str(), v) {
            ("$and", Value::Array(all)) => all.iter().all(|f| matches(doc, f)),
            (_, Value::Object(ops)) if ops.keys().all(|op| op.starts_with('$')) => {
                let value = doc.get(k);
                ops.iter().all(|(op, arg)| match op.as_str() {
                    "$type" => match arg.as_str() {
                        Some("number") => value.is_some_and(Value::is_number),
                        Some("string") => value.is_some_and(Value::is_string),
                        _ => false,
                    },
                    "$gt" => value.is_some_and(|value| {
                        compare_same_type(value, arg) == Some(std::cmp::Ordering::Greater)
                    }),
                    "$in" => value.is_some_and(|value| {
                        arg.as_array().is_some_and(|items| items.contains(value))
                    }),
                    _ => false,
                })
            }
            _ => doc.get(k) == Some(v),
        })
    })
}

/// The top-level fields of an update's `$set`
fn apply_set(doc: &mut Value, update: &Value) {
    if let Some(set) = update["$set"].as_object() {
        for (k, v) in set {
            doc[k] = v.clone();
        }
    }
}

/// An inclusion projection of top-level fields (`_id` always kept); no
/// projection: the whole document
fn project(doc: Value, projection: &Value) -> Value {
    let (Some(fields), Value::Object(doc)) = (projection.as_object(), &doc) else {
        return doc;
    };
    Value::Object(
        doc.iter()
            .filter(|(key, _)| *key == "_id" || fields.contains_key(*key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

/// Numbers with numbers, strings with strings, booleans with booleans
/// (`false` first); other pairs do not compare
fn compare_same_type(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64()?.partial_cmp(&b.as_f64()?),
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

/// The engine's sort order of one field: missing, numbers, strings
fn compare_for_sort(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    let rank = |v: Option<&Value>| match v {
        None | Some(Value::Null) => 0,
        Some(Value::Number(_)) => 1,
        Some(Value::String(_)) => 2,
        Some(_) => 3,
    };
    rank(a).cmp(&rank(b)).then_with(|| match (a, b) {
        (Some(a), Some(b)) => compare_same_type(a, b).unwrap_or(std::cmp::Ordering::Equal),
        _ => std::cmp::Ordering::Equal,
    })
}

/// The `index_create` answer for `args`, named the way the server names indexes
fn index_created(args: IndexCreateArgs) -> IndexCreateResponse {
    match args {
        IndexCreateArgs::BTree(p) => match p.fields {
            Some(fields) => IndexCreateResponse::Compound(CompoundIndexCreated {
                index_name: format!("{}_{}", p.collection, fields.join("_")),
                fields,
                unique: p.unique,
                sparse: p.sparse,
            }),
            None => {
                let field = p.field.unwrap_or_default();
                IndexCreateResponse::BTree(BTreeIndexCreated {
                    index_name: format!("{}_{}", p.collection, field),
                    field,
                    unique: p.unique,
                    sparse: p.sparse,
                })
            }
        },
        IndexCreateArgs::Fulltext(p) => IndexCreateResponse::Fulltext(FulltextIndexCreated {
            index_name: format!("{}_{}_fts", p.collection, p.field),
            field: p.field,
            language: p.language,
            min_word_length: p.min_word_length.unwrap_or(2),
            accent_folding: p.accent_folding.unwrap_or(true),
        }),
        IndexCreateArgs::Fuzzy(p) => IndexCreateResponse::Fuzzy(FuzzyIndexCreated {
            index_name: format!("{}_{}_fuzzy", p.collection, p.field),
            field: p.field,
            algorithm: p.algorithm,
            threshold: p.threshold,
        }),
        IndexCreateArgs::Vector(p) => IndexCreateResponse::Vector(VectorIndexCreated {
            index_name: format!("{}_vec_{}", p.collection, p.field),
            field: p.field,
            dim: p.dim,
            metric: p.metric,
            max_vectors: p.max_vectors,
            hnsw_params: HnswParams {
                m: p.m,
                ef_construction: p.ef_construction,
                ef_search: p.ef_search,
            },
        }),
    }
}

/// `count` documents: {"_id": i, "n": i, "even": i % 2 == 0}
pub(crate) fn numbered_docs(count: i64) -> Vec<Value> {
    (0..count)
        .map(|i| serde_json::json!({"_id": i, "n": i, "even": i % 2 == 0}))
        .collect()
}

/// An `App` connected to `server`, collections and first page loaded
pub(crate) async fn app_with_server(server: &Arc<FakeServer>) -> App {
    let mut app = App::new(Config::default());
    app.db = Some(DbWrapper::in_process(server).await);
    app.refresh_collections_async().await.unwrap();
    app
}

/// Send one key (no modifiers) through the real handler entry, then let
/// the background work it started finish (the next key of a test sees its
/// result, like a user who waits for the screen)
pub(crate) async fn press(app: &mut App, code: KeyCode) {
    press_with(app, code, KeyModifiers::NONE).await;
}

/// Send one key with modifiers through the real handler entry, then let the
/// background work it started finish
pub(crate) async fn press_with(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    crate::handlers::handle_key(app, KeyEvent::new(code, modifiers)).await;
    app.settle().await;
}

/// Type `text` the way a terminal reports it: one `Char` key per character,
/// uppercase letters with SHIFT
pub(crate) async fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        let modifiers = if c.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        press_with(app, KeyCode::Char(c), modifiers).await;
    }
}

/// Render `app` into a `width` x `height` test terminal and return the
/// screen: lines joined by `\n`, trailing spaces trimmed
pub(crate) fn render_to_string(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| crate::ui::render_ui(frame, app))
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            let line: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
            line.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A [`FakeServer`] behind a real HTTP endpoint on loopback, for the code
/// that connects by URL: `initialize` and notifications are accepted,
/// `tools/call` goes to the fake server. One request per connection.
pub(crate) struct HttpFront {
    /// `http://127.0.0.1:<port>/mcp`
    pub(crate) url: String,
    /// The `Authorization` header of every request, in order
    pub(crate) auth: Arc<Mutex<Vec<Option<String>>>>,
}

pub(crate) async fn serve_http(server: Arc<FakeServer>) -> HttpFront {
    use rmcp::transport::streamable_http_server::{
        session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let auth: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    // The server's own transport: stateless, JSON answers, as `mcp-server`
    let mcp = StreamableHttpService::new(
        move || Ok(FakeHandler(server.clone())),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let seen = auth.clone();
    let app = axum::Router::new()
        .route_service("/mcp", mcp)
        .layer(axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                let header = request
                    .headers()
                    .get(axum::http::header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .map(String::from);
                seen.lock().unwrap().push(header);
                next.run(request)
            },
        ));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    HttpFront { url, auth }
}

/// A loopback URL where nothing listens (the port was free a moment ago)
pub(crate) async fn dead_url() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}/mcp")
}
