//! Response structs: the server's JSON (taken from
//! `mcp-server/tests/golden/response_wire.txt`) parses into the tool's `Resp` and
//! serializes back to the same bytes; a missing required field is an error.

use ironbase_mcp_types::responses::*;
use ironbase_mcp_types::tools::{self, Tool};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

/// `text` parses as `T` and serializes back to exactly `text`
fn same_bytes<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let parsed: T = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(serde_json::to_string(&parsed).unwrap(), text);
    parsed
}

/// `text` with the first occurrence of `"field":<value>` removed (and its comma)
/// does not parse as `T`
fn requires<T: DeserializeOwned + std::fmt::Debug>(text: &str, field: &str) {
    let mut value: Value = serde_json::from_str(text).unwrap();
    fn remove(v: &mut Value, field: &str) -> bool {
        match v {
            Value::Object(map) => {
                map.shift_remove(field).is_some() || map.values_mut().any(|c| remove(c, field))
            }
            Value::Array(items) => items.iter_mut().any(|c| remove(c, field)),
            _ => false,
        }
    }
    assert!(remove(&mut value, field), "no `{field}` in {text}");
    let result = serde_json::from_value::<T>(value);
    assert!(result.is_err(), "missing `{field}` parsed: {result:?}");
}

const VECTOR: &str = r#"{"name":"users_vec_emb","field":"emb","dim":3,"metric":"dotproduct","max_vectors":100000,"vector_count":3,"cache_file":"users_vec_emb.hnsw","created_at":"2026-11-14T10:00:00Z","hnsw_params":{"m":16,"ef_construction":200,"ef_search":50}}"#;
const FULLTEXT: &str = r#"{"name":"users_bio_fts","field":"bio","language":"hungarian","min_word_length":2,"accent_folding":true,"num_documents":3,"num_tokens":6}"#;
const FUZZY: &str = r#"{"name":"users_name_fuzzy","field":"name","algorithm":"jarowinkler","threshold":0.8,"num_entries":4}"#;

#[test]
fn collection_list_find_count() {
    same_bytes::<<tools::CollectionList as Tool>::Resp>(r#"{"collections":["empty","users"]}"#);
    let find = same_bytes::<<tools::Find as Tool>::Resp>(
        r#"{"documents":[{"_id":1,"name":"Álmos","nick":null,"age":25.5,"tags":["a"],"address":{"zip":"9021"}}],"count":1}"#,
    );
    assert_eq!(find.total, None);
    let find = same_bytes::<FindResponse>(r#"{"documents":[],"count":0,"total":0}"#);
    assert_eq!(find.total, Some(0));
    same_bytes::<<tools::Count as Tool>::Resp>(r#"{"count":4}"#);

    requires::<FindResponse>(r#"{"documents":[],"count":0}"#, "count");
    requires::<FindResponse>(r#"{"documents":[],"count":0}"#, "documents");
    requires::<CountResponse>(r#"{"count":4}"#, "count");
}

#[test]
fn index_list_shapes() {
    let all = format!(
        r#"{{"btree_indexes":["users_age","users_id"],"fulltext_indexes":[{FULLTEXT}],"fuzzy_indexes":[{FUZZY}],"vector_indexes":[{VECTOR}],"summary":{{"btree_count":2,"fulltext_count":1,"fuzzy_count":1,"vector_count":1,"total":5}}}}"#
    );
    match same_bytes::<<tools::IndexList as Tool>::Resp>(&all) {
        IndexListResponse::All(all) => {
            assert_eq!(all.fuzzy_indexes[0].name, "users_name_fuzzy");
            assert_eq!(all.vector_indexes[0].metric, VectorMetric::DotProduct);
            assert_eq!(all.vector_indexes[0].dim, 3);
        }
        other => panic!("{other:?}"),
    }
    requires::<IndexListResponse>(&all, "fuzzy_indexes");

    let typed = [
        (
            r#"{"indexes":["users_age"],"count":1}"#.to_string(),
            "btree",
        ),
        (
            format!(r#"{{"indexes":[{FULLTEXT}],"count":1}}"#),
            "fulltext",
        ),
        (format!(r#"{{"indexes":[{FUZZY}],"count":1}}"#), "fuzzy"),
        (format!(r#"{{"indexes":[{VECTOR}],"count":1}}"#), "vector"),
    ];
    for (text, kind) in typed {
        let got = match same_bytes::<IndexListResponse>(&text) {
            IndexListResponse::BTree(_) => "btree",
            IndexListResponse::Fulltext(_) => "fulltext",
            IndexListResponse::Fuzzy(_) => "fuzzy",
            IndexListResponse::Vector(_) => "vector",
            IndexListResponse::All(_) => "all",
        };
        assert_eq!(got, kind, "{text}");
    }
    // An empty typed list has no item to tell its subtype by
    assert!(matches!(
        same_bytes::<IndexListResponse>(r#"{"indexes":[],"count":0}"#),
        IndexListResponse::BTree(_)
    ));
    // `IndexListAll::new` computes the summary the server sends
    let built = IndexListAll::new(vec!["a".into()], vec![], vec![], vec![]);
    assert_eq!(
        serde_json::to_string(&built).unwrap(),
        r#"{"btree_indexes":["a"],"fulltext_indexes":[],"fuzzy_indexes":[],"vector_indexes":[],"summary":{"btree_count":1,"fulltext_count":0,"fuzzy_count":0,"vector_count":0,"total":1}}"#
    );
}

#[test]
fn index_stats_is_tagged_by_type() {
    let btree = r#"{"type":"btree","indexes":[{"name":"users_age","field":"age","num_keys":4,"distinct_count":4,"has_histogram":false,"has_mcv":false}],"count":1}"#;
    assert!(matches!(
        same_bytes::<<tools::IndexStats as Tool>::Resp>(btree),
        IndexStatsResponse::BTree(_)
    ));
    requires::<IndexStatsResponse>(btree, "has_mcv");
    requires::<IndexStatsResponse>(btree, "type");
    // An empty list keeps its subtype
    assert!(matches!(
        same_bytes::<IndexStatsResponse>(r#"{"type":"vector","indexes":[],"count":0}"#),
        IndexStatsResponse::Vector(_)
    ));
    same_bytes::<IndexStatsResponse>(&format!(
        r#"{{"type":"fulltext","indexes":[{FULLTEXT}],"count":1}}"#
    ));
    same_bytes::<IndexStatsResponse>(&format!(
        r#"{{"type":"fuzzy","indexes":[{FUZZY}],"count":1}}"#
    ));
    same_bytes::<IndexStatsResponse>(&format!(
        r#"{{"type":"vector","indexes":[{VECTOR}],"count":1}}"#
    ));
    assert!(serde_json::from_str::<IndexStatsResponse>(
        r#"{"type":"hash","indexes":[],"count":0}"#
    )
    .is_err());
}

#[test]
fn explain_plan_passes_through_and_summarises() {
    let indexed = r#"{"plan":{"chosenPlan":{"queryPlan":"IndexScan","indexUsed":"users_email","field":"email","stage":"FETCH_WITH_INDEX","indexType":"equality","searchKey":"String(\"bea@example.com\")","estimatedCost":"O(log n)"},"selectionReason":"Index users_email on field email","estimatedRows":1.0,"candidates":[],"candidateCount":1}}"#;
    let plan = same_bytes::<<tools::Explain as Tool>::Resp>(indexed);
    let summary = plan.summary().unwrap();
    assert_eq!(summary.chosen_plan.query_plan, "IndexScan");
    assert_eq!(
        summary.chosen_plan.index_used.as_deref(),
        Some("users_email")
    );
    assert_eq!(
        summary.chosen_plan.stage.as_deref(),
        Some("FETCH_WITH_INDEX")
    );
    assert_eq!(
        summary.chosen_plan.estimated_cost.as_deref(),
        Some("O(log n)")
    );
    assert_eq!(summary.estimated_rows, Some(1.0));

    let scan = r#"{"plan":{"chosenPlan":{"queryPlan":"CollectionScan","indexUsed":null,"stage":"FULL_SCAN","estimatedCost":"O(n)"},"selectionReason":"No suitable index found for query","candidates":[],"candidateCount":0,"availableIndexes":[]}}"#;
    let summary = same_bytes::<ExplainResponse>(scan).summary().unwrap();
    assert_eq!(summary.chosen_plan.index_used, None);
    assert_eq!(summary.estimated_rows, None);

    let logical = r#"{"plan":{"chosenPlan":{"queryPlan":"LogicalIndexScan","operator":"$or","clauseCount":2},"selectionReason":"Logical operator planning","clauses":[],"candidateCount":1}}"#;
    let summary = same_bytes::<ExplainResponse>(logical).summary().unwrap();
    assert_eq!(summary.chosen_plan.query_plan, "LogicalIndexScan");
    assert_eq!(summary.chosen_plan.stage, None);

    let no_plan: ExplainResponse = serde_json::from_str(r#"{"plan":{}}"#).unwrap();
    assert!(no_plan.summary().is_err());
    requires::<ExplainResponse>(scan, "plan");
}

#[test]
fn db_stats_http_and_stdio() {
    let body = r#"{"database":{"path":"/data/x.mlite","file_size_bytes":71483,"file_size":"69.81 KB"},"collections":[{"name":"users","document_count":4,"btree_index_count":2,"btree_indexes":["users_age","users_id"],"vector_index_count":1,"vector_indexes":[{"name":"users_vec_emb","field":"emb","dim":3,"metric":"dotproduct","vector_count":3}],"total_vectors":3}],"summary":{"collection_count":1,"total_documents":4,"total_btree_indexes":2,"total_vector_indexes":1,"total_vectors":3}"#;
    let wastage = r#""storage_wastage":{"file_size_bytes":71483,"file_size_mb":0,"estimated_live_bytes":0,"estimated_live_mb":0,"bloat_ratio":"infinity (never compacted)","total_writes":4,"total_live":4,"dead_writes":0}}"#;
    let stdio = format!(r#"{body},"server":{{"version":"1.0.0","mode":"stdio"}},{wastage}"#);
    let http = format!(
        r#"{body},"server":{{"version":"1.0.0","protocol":"http","host":"127.0.0.1","port":8080,"require_api_key":true}},{wastage}"#
    );
    let parsed = same_bytes::<<tools::DbStats as Tool>::Resp>(&stdio);
    assert!(matches!(parsed.server, DbStatsServer::Stdio { .. }));
    let parsed = same_bytes::<DbStatsResponse>(&http);
    assert!(matches!(
        parsed.server,
        DbStatsServer::Http { port: 8080, .. }
    ));
    assert_eq!(parsed.stats.summary.total_btree_indexes, 2);

    requires::<DbStatsResponse>(&http, "total_btree_indexes");
    requires::<DbStatsResponse>(&http, "storage_wastage");
    requires::<DbStatsResponse>(&http, "database");
    // The `ironbase://stats` resource is the statistics alone
    same_bytes::<DatabaseStats>(&format!("{body}}}"));
}

#[test]
fn no_params_is_an_empty_object() {
    use ironbase_mcp_types::params::NoParams;
    assert_eq!(serde_json::to_string(&NoParams {}).unwrap(), "{}");
    let _: NoParams = serde_json::from_str("{}").unwrap();
    assert_eq!(<tools::CollectionList as Tool>::NAME, "collection_list");
    assert_eq!(<tools::DbStats as Tool>::NAME, "db_stats");
}

#[test]
fn document_writes() {
    let one = same_bytes::<<tools::InsertOne as Tool>::Resp>(r#"{"inserted_id":"10"}"#);
    assert_eq!(one.inserted_id, "10");
    assert_eq!(one.auto_embedded, None);
    same_bytes::<InsertOneResponse>(r#"{"inserted_id":"e-1","auto_embedded":true}"#);
    requires::<InsertOneResponse>(r#"{"inserted_id":"10"}"#, "inserted_id");
    // `_id`s are strings on the wire, an integer one too
    assert!(serde_json::from_str::<InsertOneResponse>(r#"{"inserted_id":10}"#).is_err());

    same_bytes::<<tools::InsertMany as Tool>::Resp>(
        r#"{"inserted_ids":["20","s-21","14"],"inserted_count":3}"#,
    );
    same_bytes::<InsertManyResponse>(
        r#"{"inserted_ids":["20","21","22"],"inserted_count":3,"auto_embedded_count":2}"#,
    );
    requires::<InsertManyResponse>(
        r#"{"inserted_ids":[],"inserted_count":0}"#,
        "inserted_count",
    );

    let update =
        same_bytes::<<tools::UpdateOne as Tool>::Resp>(r#"{"matched_count":1,"modified_count":0}"#);
    assert_eq!((update.matched_count, update.modified_count), (1, 0));
    assert_eq!(update.upserted_id, None);
    same_bytes::<UpdateOneResponse>(
        r#"{"matched_count":0,"modified_count":0,"upserted_id":"30","auto_embedded":true}"#,
    );
    same_bytes::<UpdateOneResponse>(
        r#"{"matched_count":1,"modified_count":1,"auto_embedded_count":1}"#,
    );
    same_bytes::<UpdateOneResponse>(
        r#"{"matched_count":1,"modified_count":1,"auto_embed_error":"Embedding generation failed: x"}"#,
    );
    requires::<UpdateOneResponse>(
        r#"{"matched_count":1,"modified_count":0}"#,
        "modified_count",
    );

    same_bytes::<<tools::UpdateMany as Tool>::Resp>(r#"{"matched_count":3,"modified_count":0}"#);
    same_bytes::<UpdateManyResponse>(
        r#"{"matched_count":1,"modified_count":1,"auto_embed_error":"Embedding generation failed: x"}"#,
    );
    requires::<UpdateManyResponse>(r#"{"matched_count":3,"modified_count":0}"#, "matched_count");

    same_bytes::<<tools::DeleteOne as Tool>::Resp>(r#"{"deleted_count":0}"#);
    same_bytes::<<tools::DeleteMany as Tool>::Resp>(r#"{"deleted_count":2}"#);
    requires::<DeleteResponse>(r#"{"deleted_count":2}"#, "deleted_count");
}

#[test]
fn aggregate() {
    let resp = same_bytes::<<tools::Aggregate as Tool>::Resp>(
        r#"{"results":[{"_id":null,"n":1},{"_id":"Győr","n":2},{"_id":"Pécs","n":1}],"count":3}"#,
    );
    assert_eq!(resp.count, resp.results.len());
    same_bytes::<AggregateResponse>(r#"{"results":[],"count":0}"#);
    requires::<AggregateResponse>(r#"{"results":[],"count":0}"#, "results");
}

#[test]
fn distinct() {
    let resp = same_bytes::<<tools::Distinct as Tool>::Resp>(
        r#"{"values":[["rust","db"],[],["go"]],"count":3}"#,
    );
    assert_eq!(resp.count, resp.values.len());
    same_bytes::<DistinctResponse>(r#"{"values":[null,"B"],"count":2}"#);
    requires::<DistinctResponse>(r#"{"values":[],"count":0}"#, "values");
}

#[test]
fn find_with_hint() {
    // The same shape as `find`, never with a `total`
    let resp = same_bytes::<<tools::FindWithHint as Tool>::Resp>(
        r#"{"documents":[{"name":"Álmos"}],"count":1}"#,
    );
    assert_eq!(resp.total, None);
    same_bytes::<<tools::FindWithHint as Tool>::Resp>(r#"{"documents":[],"count":0}"#);
}

#[test]
fn maintenance() {
    let checkpoint = same_bytes::<<tools::DbCheckpoint as Tool>::Resp>(
        r#"{"success":true,"indexes_flushed":1,"wal_size_before":"7.45 KB","wal_size_after":"0 B","wal_size_before_bytes":7625,"wal_size_after_bytes":0,"wal_ops_cleared":0,"duration_ms":0}"#,
    );
    assert_eq!(checkpoint.wal_size_before_bytes, 7625);
    let compact = same_bytes::<<tools::DbCompact as Tool>::Resp>(
        r#"{"status":"started","job_id":"job_1","message":"Compaction started in background. Use embed_job_status to check progress."}"#,
    );
    assert_eq!(compact.job_id, "job_1");
    requires::<DbCompactResponse>(
        r#"{"status":"started","job_id":"j","message":"m"}"#,
        "job_id",
    );
}

#[test]
fn transactions() {
    let begun = same_bytes::<<tools::TransactionBegin as Tool>::Resp>(
        r#"{"transaction_id":"2","message":"Transaction started. Use _tx operations with this ID. Only one write transaction can be active at a time."}"#,
    );
    assert_eq!(begun.transaction_id, "2");
    for (end, json) in [
        (
            <tools::TransactionCommit as Tool>::NAME,
            r#"{"success":true,"message":"Transaction committed successfully"}"#,
        ),
        (
            <tools::TransactionRollback as Tool>::NAME,
            r#"{"success":true,"message":"Transaction rolled back successfully"}"#,
        ),
    ] {
        assert!(same_bytes::<TransactionEndResponse>(json).success, "{end}");
    }
    let inserted =
        same_bytes::<<tools::TransactionInsertOne as Tool>::Resp>(r#"{"inserted_id":"3"}"#);
    assert_eq!(inserted.inserted_id, "3");
    let updated = same_bytes::<<tools::TransactionUpdateOne as Tool>::Resp>(
        r#"{"matched_count":1,"modified_count":1}"#,
    );
    assert_eq!(updated.modified_count, 1);
    let deleted =
        same_bytes::<<tools::TransactionDeleteOne as Tool>::Resp>(r#"{"deleted_count":0}"#);
    assert_eq!(deleted.deleted_count, 0);
    // The holder is `null` (not absent) without one
    let idle = same_bytes::<<tools::TransactionStatus as Tool>::Resp>(
        r#"{"has_active_write_transaction":false,"write_lock_holder":null}"#,
    );
    assert_eq!(idle.write_lock_holder, None);
    let held = same_bytes::<TransactionStatusResponse>(
        r#"{"has_active_write_transaction":true,"write_lock_holder":"2"}"#,
    );
    assert_eq!(held.write_lock_holder.as_deref(), Some("2"));
    requires::<TransactionBeginResponse>(
        r#"{"transaction_id":"2","message":"m"}"#,
        "transaction_id",
    );
}

#[test]
fn collection_management() {
    same_bytes::<<tools::CollectionCreate as Tool>::Resp>(r#"{"success":true,"collection":"c1"}"#);
    let drop = same_bytes::<<tools::CollectionDrop as Tool>::Resp>(
        r#"{"success":true,"dropped":"drop_me","acl_deleted":false}"#,
    );
    assert_eq!(drop.dropped, "drop_me");
    requires::<CollectionDropResponse>(
        r#"{"success":true,"dropped":"drop_me","acl_deleted":false}"#,
        "acl_deleted",
    );

    let rename = same_bytes::<<tools::CollectionRename as Tool>::Resp>(
        r#"{"success":true,"old_collection":"w","new_collection":"w_renamed","acl_entries_migrated":0,"rag_config_migrated":0}"#,
    );
    assert_eq!(rename.new_collection, "w_renamed");
    requires::<CollectionRenameResponse>(
        r#"{"success":true,"old_collection":"w","new_collection":"w_renamed","acl_entries_migrated":1,"rag_config_migrated":0}"#,
        "new_collection",
    );

    let set =
        same_bytes::<<tools::SchemaSet as Tool>::Resp>(r#"{"success":true,"schema_set":true}"#);
    assert!(set.schema_set);
    let removed = same_bytes::<SchemaSetResponse>(r#"{"success":true,"schema_set":false}"#);
    assert!(!removed.schema_set);
    requires::<SchemaSetResponse>(r#"{"success":true,"schema_set":true}"#, "schema_set");

    let none = same_bytes::<<tools::SchemaGet as Tool>::Resp>(r#"{"schema":null}"#);
    assert_eq!(none.schema, None);
    let nested = same_bytes::<SchemaGetResponse>(
        r#"{"schema":{"type":"object","properties":{"name":{"type":"string"},"address":{"type":"object","properties":{"city":{"type":"string"}}}}}}"#,
    );
    assert!(nested.schema.is_some());
}

#[test]
fn index_create_shapes() {
    let cases = [
        (
            r#"{"index_name":"w_name","field":"name","unique":false,"sparse":false}"#,
            "btree",
        ),
        (
            r#"{"index_name":"w_name_age","fields":["name","age"],"unique":false,"sparse":false}"#,
            "compound",
        ),
        (
            r#"{"index_name":"u_bio_fts","field":"bio","language":"hungarian","min_word_length":3,"accent_folding":false}"#,
            "fulltext",
        ),
        (
            r#"{"index_name":"w_city_fuzzy","field":"city","algorithm":"jaro_winkler","threshold":1.0}"#,
            "fuzzy",
        ),
        (
            r#"{"index_name":"w_vec_emb2","field":"emb2","dim":4,"metric":"dot_product","max_vectors":500,"hnsw_params":{"m":8,"ef_construction":100,"ef_search":20}}"#,
            "vector",
        ),
    ];
    for (text, kind) in cases {
        let parsed = same_bytes::<<tools::IndexCreate as Tool>::Resp>(text);
        let got = match &parsed {
            IndexCreateResponse::BTree(_) => "btree",
            IndexCreateResponse::Compound(_) => "compound",
            IndexCreateResponse::Fulltext(_) => "fulltext",
            IndexCreateResponse::Fuzzy(_) => "fuzzy",
            IndexCreateResponse::Vector(_) => "vector",
        };
        assert_eq!(got, kind, "{text}");
        assert!(text.contains(&format!(r#""index_name":"{}""#, parsed.index_name())));
    }
    // A B+ tree response without `unique` is no shape at all
    requires::<IndexCreateResponse>(cases[0].0, "unique");
    requires::<IndexCreateResponse>(cases[4].0, "ef_search");

    same_bytes::<<tools::IndexDrop as Tool>::Resp>(r#"{"success":true,"dropped":"w_name"}"#);
    requires::<IndexDropResponse>(r#"{"success":true,"dropped":"w_name"}"#, "dropped");
    same_bytes::<<tools::IndexStatsRefresh as Tool>::Resp>(
        r#"{"success":true,"message":"Index statistics refreshed for collection 'w'"}"#,
    );
}

// === Search tool group (golden "fulltext_search" … "search" cases) ===

#[test]
fn fulltext_search_hits_are_flat_documents_with_typed_metadata() {
    let text = r#"{"results":[{"_id":1,"content":"Rust is a safe systems programming language","year":2024,"_score":2.859232119809774,"_matched_tokens":["rust","safe"],"_highlights":[{"field":"content","snippets":["<mark>Rust</mark> is a sa..."]}]},{"_id":4,"content":"An embedded database written in Rust with fast search","_score":0.9381845028807818,"_matched_tokens":["rust"],"_highlights":[{"field":"content","snippets":["...tten in <mark>Rust</mark> with fa..."]}]}],"count":2,"match_scope":"chunk"}"#;
    let r = same_bytes::<<tools::FulltextSearch as Tool>::Resp>(text);
    assert_eq!(r.match_scope, MatchScope::Chunk);
    assert_eq!(r.qualified_doc_ids, None);
    let hit = &r.results[0];
    assert_eq!(hit.score, 2.859232119809774);
    assert_eq!(hit.matched_tokens, ["rust", "safe"]);
    assert_eq!(hit.highlights.as_ref().unwrap()[0].field, "content");
    // The engine metadata is not part of the document
    assert_eq!(
        hit.document.keys().collect::<Vec<_>>(),
        ["_id", "content", "year"]
    );

    let scoped = same_bytes::<FulltextSearchResponse>(
        r#"{"results":[{"_id":4,"_score":2.652041386490226,"_matched_tokens":["rust","search"]}],"count":1,"match_scope":"document","qualified_doc_ids":1}"#,
    );
    assert_eq!(scoped.match_scope, MatchScope::Document);
    assert_eq!(scoped.qualified_doc_ids, Some(1));
    assert_eq!(scoped.results[0].highlights, None);

    for field in ["_score", "_matched_tokens", "match_scope", "count"] {
        requires::<FulltextSearchResponse>(text, field);
    }
}

#[test]
fn fulltext_analyze() {
    let text = r#"{"input":"A királyok és a királynők","language":"Hungarian","accent_folding":true,"min_word_length":2,"tokens":[{"original":"A","normalized":"a","stemmed":"a","kept":false,"filtered_reason":"Too short (min: 2 chars)"},{"original":"királyok","normalized":"kiralyok","stemmed":"kiraly","kept":true},{"original":"és","normalized":"es","stemmed":"es","kept":false,"filtered_reason":"Stop word"},{"original":"a","normalized":"a","stemmed":"a","kept":false,"filtered_reason":"Too short (min: 2 chars)"},{"original":"királynők","normalized":"kiralynok","stemmed":"kiralyno","kept":true}],"stop_words_removed":["és"],"final_tokens":["kiraly","kiralyno"],"inherited_from_index":false}"#;
    let r = same_bytes::<<tools::FulltextAnalyze as Tool>::Resp>(text);
    assert_eq!(r.final_tokens, ["kiraly", "kiralyno"]);
    assert_eq!(r.tokens[1].filtered_reason, None);
    assert!(!r.inherited_from_index);
    requires::<FulltextAnalyzeResponse>(text, "inherited_from_index");
    requires::<FulltextAnalyzeResponse>(text, "kept");
}

#[test]
fn fuzzy_search_hits() {
    let text = r#"{"results":[{"_id":5,"heading":"Gardening","year":2022,"_score":0.9777777777777777,"_matched_value":"Gardening","_highlight":"<mark>Gardening</mark>"}],"count":1}"#;
    let r = same_bytes::<<tools::FuzzySearch as Tool>::Resp>(text);
    assert_eq!(r.results[0].matched_value, "Gardening");
    assert_eq!(
        r.results[0].highlight.as_deref(),
        Some("<mark>Gardening</mark>")
    );
    let plain = same_bytes::<FuzzySearchResponse>(
        r#"{"results":[{"_id":3,"heading":"Python Guide","year":2023,"_score":0.9833333333333333,"_matched_value":"Python Guide"}],"count":1}"#,
    );
    assert_eq!(plain.results[0].highlight, None);
    requires::<FuzzySearchResponse>(text, "_matched_value");
    requires::<FuzzySearchResponse>(text, "_score");
}

#[test]
fn vector_search_score_position_follows_the_projection() {
    // No projection: `_score` after the document's fields
    let last = r#"{"results":[{"_id":3,"embedding":[63.0,1.0],"title":"Python Guide","_score":0.9999997615814209}],"count":1}"#;
    let r = same_bytes::<<tools::VectorSearch as Tool>::Resp>(last);
    assert_eq!(r.results[0].score_position, ScorePosition::Last);
    assert_eq!(r.results[0].score, Some(0.9999997615814209));
    assert!(!r.results[0].document.contains_key("_score"));
    // With a projection: `_score` first
    let first = r#"{"results":[{"_score":0.9999931454658508,"_id":5,"title":"Gardening"},{"_score":1.0,"title":"Rust"}],"count":2}"#;
    let r = same_bytes::<VectorSearchResponse>(first);
    assert_eq!(r.results[0].score_position, ScorePosition::First);
    assert_eq!(r.results[1].document.len(), 1);

    requires::<VectorSearchResponse>(last, "_score");
}

#[test]
fn search_documents_and_context_block() {
    let structured = r#"{"verdict":"unknown","documents":[{"doc_id":"d3","title":"Embedded Databases","year":2025,"relevance":0.04840067340067341,"passages":[{"text":"An embedded database written in Rust with fast search"}]}],"count":1,"trimmed":false}"#;
    let r = same_bytes::<<tools::Search as Tool>::Resp>(structured);
    assert_eq!(r.verdict, SearchVerdict::Unknown);
    let SearchBody::Documents(docs) = &r.body else {
        panic!("{r:?}")
    };
    assert_eq!(docs[0].doc_id, "d3");
    assert_eq!(docs[0].fields.keys().collect::<Vec<_>>(), ["title", "year"]);
    assert_eq!(docs[0].passages.len(), 1);

    let context = r#"{"verdict":"unknown","context":"[d2] Python Guide\nPython is a dynamic language\n\n","count":1,"trimmed":false,"degraded":"semantic search unavailable (no embedding provider configured) — BM25-only"}"#;
    let r = same_bytes::<SearchResponse>(context);
    assert!(matches!(r.body, SearchBody::Context(ref c) if c.starts_with("[d2]")));
    assert!(r.degraded.is_some());

    let budget = r#"{"verdict":"unknown","documents":[],"count":0,"trimmed":true,"dropped_empty_documents":1,"dropped_due_to_budget":2,"diagnostics":{"stage":"A","fusion":"rrf (existing)","calibration":"off","hyde":"off","total_chunks":61,"qualified_doc_ids":null}}"#;
    let r = same_bytes::<SearchResponse>(budget);
    assert_eq!(r.dropped_due_to_budget, Some(2));
    assert_eq!(r.dropped_empty_documents, Some(1));
    assert_eq!(r.diagnostics.as_ref().unwrap().qualified_doc_ids, None);

    for field in [
        "verdict",
        "count",
        "trimmed",
        "relevance",
        "passages",
        "doc_id",
    ] {
        requires::<SearchResponse>(structured, field);
    }
    requires::<SearchResponse>(structured, "documents");
    requires::<SearchResponse>(budget, "total_chunks");
    // A one-chunk document's own non-string `doc_id` reaches the wire as is
    // (golden "search / numeric doc_id field"); it must not fail the whole list
    let numeric: SearchResponse = serde_json::from_str(
        r#"{"verdict":"unknown","documents":[{"doc_id":7,"relevance":0.04285714285714286,"passages":[{"text":"a rust chunk"}]}],"count":1,"trimmed":false}"#,
    )
    .unwrap();
    match numeric.body {
        SearchBody::Documents(docs) => assert_eq!(docs[0].doc_id, serde_json::json!(7)),
        other => panic!("{other:?}"),
    }
}

// === A document's own fields named like the metadata (golden "clash" cases) ===
//
// The server writes `_highlights` / `_highlight` only when highlighting is on,
// lets a projected document `_score` win in `vector_search`, and writes the
// always-sent metadata over a same-named document field in place. None of it
// may fail the whole list, and every response serializes back to its bytes.

#[test]
fn fulltext_hit_with_its_own_highlights_field() {
    // golden "fulltext_search / own _highlights, no highlight": the document's
    // `_highlights: 5` is not the engine's shape
    let r = same_bytes::<FulltextSearchResponse>(
        r#"{"results":[{"_highlights":5,"_id":1,"content":"rust highlights","doc_id":"c1","embedding":[1.0,1.0],"heading":"Clash","_score":1.3862943611198906,"_matched_tokens":["highlight"]}],"count":1,"match_scope":"chunk"}"#,
    );
    let hit = &r.results[0];
    assert_eq!(hit.highlights, None);
    assert_eq!(hit.document["_highlights"], 5);
    assert_eq!(hit.score, 1.3862943611198906);
    assert_eq!(hit.matched_tokens, ["highlight"]);
    assert!(!hit.document.contains_key("_score"));
    // "own _highlights, highlight": the engine's snippets replace it in place
    let r = same_bytes::<FulltextSearchResponse>(
        r#"{"results":[{"_highlights":[{"field":"content","snippets":["rust <mark>highlights</mark>"]}],"_id":1,"content":"rust highlights","doc_id":"c1","embedding":[1.0,1.0],"heading":"Clash","_score":1.3862943611198906,"_matched_tokens":["highlight"]}],"count":1,"match_scope":"chunk"}"#,
    );
    let hit = &r.results[0];
    assert_eq!(
        hit.highlights.as_ref().unwrap()[0].snippets,
        ["rust <mark>highlights</mark>"]
    );
}

#[test]
fn fulltext_hit_with_its_own_score_and_matched_tokens() {
    // golden "fulltext_search / own _score and _matched_tokens": the engine's
    // values stand at the document fields' positions
    let r = same_bytes::<FulltextSearchResponse>(
        r#"{"results":[{"_highlight":"own","_id":2,"_matched_tokens":["overwritten"],"_matched_value":"own","_score":1.3862943611198906,"content":"rust overwritten","doc_id":"c2","embedding":[3.0,1.0],"heading":"Clash Two"}],"count":1,"match_scope":"chunk"}"#,
    );
    let hit = &r.results[0];
    assert_eq!(hit.score, 1.3862943611198906);
    assert_eq!(hit.matched_tokens, ["overwritten"]);
    assert_eq!(hit.highlights, None);
    // "own fields, projection"
    let r = same_bytes::<FulltextSearchResponse>(
        r#"{"results":[{"_highlights":5,"_id":1,"_score":0.6931471805599453,"_matched_tokens":["rust"]},{"_id":2,"_matched_tokens":["rust"],"_score":0.6931471805599453},{"_id":3,"_score":0.6931471805599453,"_matched_tokens":["rust"]}],"count":3,"match_scope":"chunk"}"#,
    );
    assert_eq!(r.results[0].document["_highlights"], 5);
    assert_eq!(r.results[0].highlights, None);
    assert!(r
        .results
        .iter()
        .all(|h| h.score == std::f64::consts::LN_2 && h.matched_tokens == ["rust"]));
}

#[test]
fn fuzzy_hit_with_its_own_highlight_field() {
    // golden "fuzzy_search / own _highlight, no highlight": a string, but not
    // the matched value in `<mark>`: the document's own field
    let r = same_bytes::<FuzzySearchResponse>(
        r#"{"results":[{"_highlight":"own","_id":2,"_matched_tokens":"own","_matched_value":"Clash Two","_score":1.0,"content":"rust overwritten","doc_id":"c2","embedding":[3.0,1.0],"heading":"Clash Two"},{"_highlights":5,"_id":1,"content":"rust highlights","doc_id":"c1","embedding":[1.0,1.0],"heading":"Clash","_score":0.9111111111111111,"_matched_value":"Clash"}],"count":2}"#,
    );
    assert_eq!(r.results[0].highlight, None);
    assert_eq!(r.results[0].document["_highlight"], "own");
    assert_eq!(r.results[0].matched_value, "Clash Two");
    assert_eq!(r.results[0].score, 1.0);
    assert_eq!(r.results[1].highlight, None);
    assert!(!r.results[1].document.contains_key("_highlight"));
    // "own _highlight, highlight": the engine's highlight replaces it in place
    let r = same_bytes::<FuzzySearchResponse>(
        r#"{"results":[{"_highlight":"<mark>Clash Two</mark>","_id":2,"_matched_tokens":"own","_matched_value":"Clash Two","_score":1.0,"content":"rust overwritten","doc_id":"c2","embedding":[3.0,1.0],"heading":"Clash Two"},{"_highlights":5,"_id":1,"content":"rust highlights","doc_id":"c1","embedding":[1.0,1.0],"heading":"Clash","_score":0.9111111111111111,"_matched_value":"Clash","_highlight":"<mark>Clash</mark>"}],"count":2}"#,
    );
    assert_eq!(
        r.results[0].highlight.as_deref(),
        Some("<mark>Clash Two</mark>")
    );
    assert_eq!(
        r.results[1].highlight.as_deref(),
        Some("<mark>Clash</mark>")
    );
    assert!(!r.results[1].document.contains_key("_highlight"));
}

#[test]
fn vector_hit_with_its_own_score_field() {
    // golden "vector_search / own _score, no projection": the engine's score
    // stands at the document field's position
    let r = same_bytes::<VectorSearchResponse>(
        r#"{"results":[{"_highlight":"own","_id":2,"_matched_tokens":"own","_matched_value":"own","_score":1.0,"content":"rust overwritten","doc_id":"c2","embedding":[3.0,1.0],"heading":"Clash Two"},{"_id":3,"content":"rust relevance","doc_id":"c3","embedding":[9.0,1.0],"heading":"Other","passages":"own","relevance":"own","_score":0.9778023958206177},{"_highlights":5,"_id":1,"content":"rust highlights","doc_id":"c1","embedding":[1.0,1.0],"heading":"Clash","_score":0.8944271802902222}],"count":3}"#,
    );
    let scores: Vec<_> = r.results.iter().map(|h| h.score).collect();
    assert_eq!(
        scores,
        [
            Some(1.0),
            Some(0.9778023958206177),
            Some(0.8944271802902222)
        ]
    );
    // "own _score, include projection": the document's `_score` wins
    let r = same_bytes::<VectorSearchResponse>(
        r#"{"results":[{"_score":"own","_id":2,"heading":"Clash Two"},{"_score":0.9778023958206177,"_id":3,"heading":"Other"},{"_score":0.8944271802902222,"_id":1,"heading":"Clash"}],"count":3}"#,
    );
    let hit = &r.results[0];
    assert_eq!(hit.score, None);
    assert_eq!(hit.score_position, ScorePosition::First);
    assert_eq!(hit.document["_score"], "own");
    assert_eq!(r.results[1].score, Some(0.9778023958206177));
    assert!(!r.results[1].document.contains_key("_score"));
}

#[test]
fn vector_hit_without_a_usable_score() {
    // A NaN / infinite score is sent as `null`; an integer, string, … is a
    // document's own `_score`. Score unavailable, the value kept, not an error.
    for (text, position) in [
        (
            r#"{"results":[{"_id":1,"_score":null},{"_id":2,"_score":0.5}],"count":2}"#,
            ScorePosition::Last,
        ),
        (
            r#"{"results":[{"_id":1,"_score":"high"}],"count":1}"#,
            ScorePosition::Last,
        ),
        (
            r#"{"results":[{"_score":7,"_id":1}],"count":1}"#,
            ScorePosition::First,
        ),
    ] {
        let r = same_bytes::<VectorSearchResponse>(text);
        assert_eq!(r.results[0].score, None, "{text}");
        assert!(r.results[0].document.contains_key("_score"), "{text}");
        assert_eq!(r.results[0].score_position, position, "{text}");
    }
}

#[test]
fn search_document_with_its_own_relevance_and_passages() {
    // golden "search / own relevance and passages": the engine's values stand
    // at the document fields' positions (here `passages` before `relevance`)
    let r = same_bytes::<SearchResponse>(
        r#"{"verdict":"unknown","documents":[{"doc_id":"c3","heading":"Other","passages":[{"text":"rust relevance"}],"relevance":0.049523809523809526}],"count":1,"trimmed":false,"degraded":"semantic search unavailable (no embedding provider configured) — BM25-only"}"#,
    );
    let SearchBody::Documents(docs) = &r.body else {
        panic!("{r:?}")
    };
    assert_eq!(docs[0].relevance, 0.049523809523809526);
    assert_eq!(docs[0].passages[0].text, "rust relevance");
    assert_eq!(docs[0].fields["heading"], "Other");
}

// ============================================================================
// Embedding tool group
// ============================================================================

#[test]
fn flag_accepts_only_its_own_value() {
    assert_eq!(serde_json::to_string(&Flag::<true>).unwrap(), "true");
    assert!(serde_json::from_str::<Flag<true>>("true").is_ok());
    assert!(serde_json::from_str::<Flag<true>>("false").is_err());
    assert!(serde_json::from_str::<Flag<false>>("true").is_err());
    assert!(serde_json::from_str::<Flag<false>>("null").is_err());
}

#[test]
fn embed_cache_stats_variants() {
    let text = r#"{"enabled":true,"stats":{"hits":1,"misses":1,"entries":1,"max_entries":100,"bytes_used":84,"hit_rate":50.0}}"#;
    let parsed = same_bytes::<<tools::EmbedCacheStats as Tool>::Resp>(text);
    let EmbedCacheStatsResponse::Enabled { stats, .. } = parsed else {
        panic!("{parsed:?}");
    };
    assert_eq!(stats.hit_rate, 50.0);
    requires::<EmbedCacheStatsResponse>(text, "misses");

    let disabled = r#"{"enabled":false,"message":"Embedding cache is not enabled"}"#;
    assert!(matches!(
        same_bytes::<EmbedCacheStatsResponse>(disabled),
        EmbedCacheStatsResponse::Disabled { .. }
    ));
    // The flag decides the variant: an enabled cache without stats is an error
    assert!(serde_json::from_str::<EmbedCacheStatsResponse>(
        r#"{"enabled":true,"message":"Embedding cache is not enabled"}"#
    )
    .is_err());
}

#[test]
fn auto_embed_status_variants() {
    let configured = r#"{"collection":"plain","enabled":true,"config":{"source_field":"body","target_field":"body_vec","provider":"other","model":"length","dimension":2,"skip_if_exists":false,"chunking":{"mode":"paragraph","chunk_size":200,"overlap":20}},"reembed_pending":false,"reembed_field":null}"#;
    let parsed = same_bytes::<<tools::AutoEmbedStatus as Tool>::Resp>(configured);
    let AutoEmbedStatusResponse::Configured { config, .. } = parsed else {
        panic!("{parsed:?}");
    };
    assert_eq!(config.source_field, "body");
    assert_eq!(config.chunking.unwrap().chunk_size, 200);
    requires::<AutoEmbedStatusResponse>(configured, "target_field");
    requires::<AutoEmbedStatusResponse>(configured, "reembed_pending");

    let none = r#"{"collection":"plain","enabled":false,"config":null}"#;
    assert!(matches!(
        same_bytes::<AutoEmbedStatusResponse>(none),
        AutoEmbedStatusResponse::NotConfigured { .. }
    ));
    // `config: null` with `enabled: true` matches neither shape
    assert!(serde_json::from_str::<AutoEmbedStatusResponse>(
        r#"{"collection":"plain","enabled":true,"config":null}"#
    )
    .is_err());
}

#[test]
fn auto_embed_enable_config_flattens_after_enabled() {
    let text = r#"{"success":true,"collection":"jobbed","config":{"enabled":true,"source_field":"content","target_field":"embedding","provider":"length","model":"length","dimension":2,"skip_if_exists":false,"chunking":null},"existing_documents":1,"backfill_job_id":"job_1","message":"Auto-embedding enabled. Backfill job started for existing documents."}"#;
    let parsed = same_bytes::<<tools::AutoEmbedEnable as Tool>::Resp>(text);
    assert!(parsed.config.enabled);
    assert_eq!(parsed.config.config.target_field, "embedding");
    assert_eq!(parsed.backfill_job_id.as_deref(), Some("job_1"));
    requires::<AutoEmbedEnableResponse>(text, "existing_documents");
    requires::<AutoEmbedEnableResponse>(text, "provider");
}

#[test]
fn job_info_status_and_type_shapes() {
    let text = r#"{"jobs":[{"id":"job_1","job_type":"Compact","status":{"status":"pending"},"created_at_secs":0,"updated_at_secs":0,"items_processed":0,"items_total":null},{"id":"job_2","job_type":{"EmbedBackfill":{"collection":"kb","provider":"length"}},"status":{"status":"running","progress":25.0,"message":"Embedding batch 1"},"created_at_secs":3,"updated_at_secs":1,"items_processed":1,"items_total":4}],"count":2,"active_count":1}"#;
    let parsed = same_bytes::<<tools::EmbedJobList as Tool>::Resp>(text);
    assert_eq!(parsed.jobs[0].job_type, JobType::Compact);
    assert!(matches!(
        parsed.jobs[1].status,
        JobStatus::Running { progress, .. } if progress == 25.0
    ));
    assert!(parsed.jobs[1].status.is_running());
    requires::<EmbedJobListResponse>(text, "active_count");
    requires::<EmbedJobListResponse>(text, "items_processed");

    let not_found = r#"{"found":false,"message":"Job 'job_999' not found"}"#;
    assert!(matches!(
        same_bytes::<<tools::EmbedJobStatus as Tool>::Resp>(not_found),
        EmbedJobStatusResponse::NotFound { .. }
    ));

    let terminal = r#"{"success":false,"job_id":"job_5","message":"Job 'job_5' is already in terminal state","status":{"status":"cancelled"}}"#;
    let parsed = same_bytes::<<tools::EmbedJobCancel as Tool>::Resp>(terminal);
    assert_eq!(parsed.status, Some(JobStatus::Cancelled));
}

/// The server writes `message` before `backfill_job_id` for a re-embed and
/// after it for a plain backfill; both orders round-trip byte for byte
#[test]
fn auto_embed_enable_message_position_follows_the_server() {
    let config = r#""config":{"enabled":true,"source_field":"content","target_field":"embedding","provider":"length","model":"length","dimension":2,"skip_if_exists":false,"chunking":null},"existing_documents":1"#;
    let reembed = format!(
        r#"{{"success":true,"collection":"kb",{config},"reembed":true,"message":"M","backfill_job_id":"job_2"}}"#
    );
    let backfill = format!(
        r#"{{"success":true,"collection":"kb",{config},"backfill_job_id":"job_1","message":"M","warning":"W"}}"#
    );
    same_bytes::<AutoEmbedEnableResponse>(&reembed);
    same_bytes::<AutoEmbedEnableResponse>(&backfill);
}

// ============================================================================
// RAG tool group
// ============================================================================

#[test]
fn rag_document_import_variants() {
    let imported = r#"{"success":true,"collection":"kb","doc_id":"d1","chunks_created":3,"chunks_replaced":0,"dimension":2,"provider":"length","language_ignored":false}"#;
    assert!(matches!(
        same_bytes::<<tools::RagDocumentImport as Tool>::Resp>(imported),
        RagDocumentImportResponse::Imported(RagImported {
            chunks_created: 3,
            ..
        })
    ));
    let skipped = r#"{"success":true,"collection":"kb","doc_id":"d1","chunks_created":0,"skipped":true,"message":"doc_id already exists; skipped (if_exists=skip)"}"#;
    assert!(matches!(
        same_bytes::<RagDocumentImportResponse>(skipped),
        RagDocumentImportResponse::Skipped(_)
    ));
    let empty = r#"{"success":true,"collection":"kb","chunks_created":0,"message":"No chunks generated from content"}"#;
    assert!(matches!(
        same_bytes::<RagDocumentImportResponse>(empty),
        RagDocumentImportResponse::Empty(_)
    ));
    // An imported answer without `language_ignored` is not one of the shapes
    requires::<RagImported>(imported, "language_ignored");
}

#[test]
fn embed_document_provider_may_be_null() {
    let text = r#"{"success":true,"collection":"docs","doc_id":"e1","chunks_created":3,"chunks_replaced":0,"dimension":2,"provider":null,"vector_index_created":true,"inserted_ids":["1","2","3"]}"#;
    let EmbedDocumentResponse::Embedded(parsed) =
        same_bytes::<<tools::EmbedDocument as Tool>::Resp>(text)
    else {
        panic!("not Embedded");
    };
    assert_eq!(parsed.provider, None);
    assert_eq!(parsed.inserted_ids.len(), 3);
}

#[test]
fn rag_collection_stats_without_config() {
    let text = r#"{"collection":"nope","rag_enabled":false,"config":null,"stats":{"chunk_count":0,"source_document_count":0,"vector_indexes":[],"fulltext_indexes":[]},"provider_info":null}"#;
    let parsed = same_bytes::<<tools::RagCollectionStats as Tool>::Resp>(text);
    assert!(parsed.config.is_none());
    requires::<RagCollectionStatsResponse>(text, "source_document_count");
}

// ============================================================================
// ACL and listener tool group
// ============================================================================

/// Every principal shape the server stores round-trips; `anyone` has no value
#[test]
fn acl_principal_shapes() {
    for (text, principal) in [
        (
            r#"{"type":"interface","value":"localhost"}"#,
            AclPrincipal::Interface(AclInterface::Localhost),
        ),
        (
            r#"{"type":"apikey","value":"abc"}"#,
            AclPrincipal::ApiKey("abc".into()),
        ),
        (
            r#"{"type":"ip","value":"10.0.0.5"}"#,
            AclPrincipal::Ip("10.0.0.5".into()),
        ),
        (
            r#"{"type":"iprange","value":"10.0.0.0/8"}"#,
            AclPrincipal::IpRange("10.0.0.0/8".into()),
        ),
        (r#"{"type":"anyone"}"#, AclPrincipal::Anyone),
    ] {
        assert_eq!(same_bytes::<AclPrincipal>(text), principal);
    }
    assert!(serde_json::from_str::<AclPrincipal>(r#"{"type":"interface","value":"lan"}"#).is_err());
}

#[test]
fn acl_get_variants() {
    let set = r#"{"_id":1,"collection":"users","rules":[{"principal":{"type":"apikey","value":"abc"},"permissions":{"read":true,"write":false,"admin":false}}]}"#;
    assert!(matches!(
        same_bytes::<<tools::AclGet as Tool>::Resp>(set),
        AclGetResponse::Set(_)
    ));
    requires::<AclDocument>(set, "permissions");
    let not_set = r#"{"collection":"users","rules":null,"note":"No custom ACL for this collection. Default rules apply."}"#;
    assert!(matches!(
        same_bytes::<AclGetResponse>(not_set),
        AclGetResponse::NotSet { .. }
    ));
}

#[test]
fn listener_info_optional_fields() {
    let http =
        r#"{"_id":"web","bind":"127.0.0.1:9091","tls":false,"enabled":true,"description":"Web"}"#;
    let parsed = same_bytes::<<tools::ListenerGet as Tool>::Resp>(http);
    assert_eq!(parsed.cert_path, None);
    requires::<ListenerInfo>(http, "enabled");
    let created = r#"{"success":true,"id":"web","bind":"127.0.0.1:9090","tls":false,"action":"created","note":"Restart server for changes to take effect"}"#;
    assert_eq!(
        same_bytes::<<tools::ListenerCreate as Tool>::Resp>(created).action,
        ListenerAction::Created
    );
}

/// A stored ACL with fields the types do not know is refused, not trimmed
#[test]
fn acl_types_refuse_unknown_fields() {
    let rule = r#"{"principal":{"type":"apikey","value":"abc"},"permissions":{"read":true,"write":false,"admin":false}"#;
    for text in [
        format!(r#"{{"_id":1,"collection":"c","rules":[{rule}}}],"comment":"x"}}"#),
        format!(r#"{{"_id":1,"collection":"c","rules":[{rule},"expires":"2030"}}]}}"#),
        r#"{"_id":1,"collection":"c","rules":[{"principal":{"type":"apikey","value":"abc","note":1},"permissions":{"read":true,"write":false,"admin":false}}]}"#.to_string(),
        r#"{"_id":1,"collection":"c","rules":[{"principal":{"type":"apikey","value":"abc"},"permissions":{"read":true,"write":false,"admin":false,"deny":true}}]}"#.to_string(),
    ] {
        assert!(serde_json::from_str::<AclDocument>(&text).is_err(), "parsed: {text}");
    }
    // `anyone` with a null value, as the server also accepts
    assert_eq!(
        serde_json::from_str::<AclPrincipal>(r#"{"type":"anyone","value":null}"#).unwrap(),
        AclPrincipal::Anyone
    );
}
