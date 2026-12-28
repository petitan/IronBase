//! Behaviour pins: real key events through `handle_key` against the fake
//! MCP server, asserting on the call log and the App state / rendered screen

use crate::app::{App, Modal, Pane};
use crate::config::Config;
use crate::i18n::{t, Op};
use crate::modals::confirm::ConfirmOption;
use crate::state::rag::RagTab;
use crate::state::vector::VectorTab;
use crate::state::{ConnectionType, QueryField, ScriptConfirmAction, ScriptMode};
use crate::testing::{
    app_with_server, dead_url, model_info, numbered_docs, press, press_with, render_to_string,
    serve_http, type_text, FakeServer,
};
use crossterm::event::{KeyCode, KeyModifiers};
use ironbase_mcp_types::responses::{
    AutoEmbedDisableResponse, EmbedCacheClearResponse, EmbedJobCancelResponse,
    EmbedJobListResponse, EmbedJobStatusResponse, EmbedModelsListResponse, EmbedTextResponse, Flag,
    FulltextIndexInfo, FuzzyIndexInfo, HnswParams, IndexListAll, IndexListResponse,
    IndexStatsResponse, JobInfo, JobStatus, JobType, RagCollectionCreateResponse,
    RagCollectionStatsResponse, RagConfigView, RagCreatedConfig, RagCreatedIndexes,
    RagDocumentImportResponse, RagImported, RagStats, TypedIndexList, VectorIndexInfo,
    VectorMetric,
};
use serde_json::{json, to_value, Value};
use std::sync::Arc;

/// "users" (30 docs) and "visits" (5 docs)
fn two_collections() -> Arc<FakeServer> {
    FakeServer::new(vec![
        ("users", numbered_docs(30)),
        ("visits", numbered_docs(5)),
    ])
}

/// An `index_list` answer without `type`, as the server serializes it
fn index_list(
    btree: Vec<&str>,
    fulltext: Vec<FulltextIndexInfo>,
    fuzzy: Vec<FuzzyIndexInfo>,
    vector: Vec<VectorIndexInfo>,
) -> serde_json::Value {
    let btree = btree.into_iter().map(String::from).collect();
    to_value(IndexListResponse::All(IndexListAll::new(
        btree, fulltext, fuzzy, vector,
    )))
    .unwrap()
}

/// A 3-dimensional vector index with 2 vectors
fn vector_index(name: &str, field: &str, metric: VectorMetric) -> VectorIndexInfo {
    VectorIndexInfo {
        name: name.into(),
        field: field.into(),
        dim: 3,
        metric,
        max_vectors: 100_000,
        vector_count: 2,
        cache_file: format!("{name}.hnsw"),
        created_at: "2026-11-14T10:00:00Z".into(),
        hnsw_params: HnswParams {
            m: 16,
            ef_construction: 200,
            ef_search: 50,
        },
    }
}

/// An `index_list` answer with `type: fulltext` (golden "fulltext"): one
/// index per (name, field)
fn fulltext_index_list(indexes: &[(&str, &str)]) -> serde_json::Value {
    let indexes = indexes
        .iter()
        .map(|(name, field)| FulltextIndexInfo {
            name: name.to_string(),
            field: field.to_string(),
            language: "english".into(),
            min_word_length: 2,
            accent_folding: true,
            num_documents: 0,
            num_tokens: 0,
        })
        .collect();
    to_value(IndexListResponse::Fulltext(TypedIndexList::new(indexes))).unwrap()
}

async fn shift(app: &mut App, c: char) {
    press_with(app, KeyCode::Char(c), KeyModifiers::SHIFT).await;
}

// === Global navigation ===

#[tokio::test]
async fn test_tab_cycles_panes() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    assert_eq!(app.active_pane, Pane::Collections);

    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.active_pane, Pane::Documents);
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.active_pane, Pane::Detail);
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.active_pane, Pane::Collections);

    press_with(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    assert_eq!(app.active_pane, Pane::Detail);
}

#[tokio::test]
async fn test_selection_keys_in_documents_pane() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Tab).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('j')).await;
    assert_eq!(app.selected_document, 1);
    press(&mut app, KeyCode::Down).await;
    assert_eq!(app.selected_document, 2);
    press(&mut app, KeyCode::Char('k')).await;
    assert_eq!(app.selected_document, 1);
    press(&mut app, KeyCode::Up).await;
    assert_eq!(app.selected_document, 0);
    // At the top: stays
    press(&mut app, KeyCode::Up).await;
    assert_eq!(app.selected_document, 0);
    // Moving inside the loaded page needs no server call
    assert!(server.calls().is_empty());
}

#[tokio::test]
async fn test_page_down_and_end_in_documents_pane() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    assert_eq!((app.page_size, app.total_docs), (20, 30));
    press(&mut app, KeyCode::Tab).await;
    server.clear_calls();

    // PageDown: the window moves by a page but never past the last full page
    press(&mut app, KeyCode::PageDown).await;
    assert_eq!((app.doc_scroll_offset, app.selected_document), (10, 20));
    let finds = server.calls_to("find");
    assert_eq!(finds.len(), 1);
    assert_eq!(finds[0]["collection"], "users");
    assert_eq!(finds[0]["skip"], 10);
    assert_eq!(finds[0]["limit"], 20);

    // End: last document selected, on the last row of the window
    press(&mut app, KeyCode::End).await;
    assert_eq!((app.doc_scroll_offset, app.selected_document), (10, 29));
    assert_eq!(
        app.get_selected_document().map(|d| d["_id"].clone()),
        Some(json!(29))
    );

    // Home / g: back to the first document
    press(&mut app, KeyCode::Home).await;
    assert_eq!((app.doc_scroll_offset, app.selected_document), (0, 0));
    press_with(&mut app, KeyCode::Char('G'), KeyModifiers::SHIFT).await;
    assert_eq!(app.selected_document, 29);
    press(&mut app, KeyCode::Char('g')).await;
    assert_eq!((app.doc_scroll_offset, app.selected_document), (0, 0));
}

/// Quit is signalled by `App::should_quit`; the event loop returns on it
#[tokio::test]
async fn test_q_and_ctrl_c_quit() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Char('q')).await;
    assert!(app.should_quit);

    let mut app = app_with_server(&server).await;
    press_with(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL).await;
    assert!(app.should_quit);
}

// === Collection switch ===

#[tokio::test]
async fn test_collection_switch_loads_documents_and_clears_filter_and_sort() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.active_filter = Some(json!({"even": true}));
    app.active_sort = Some(json!({"n": -1}));
    server.clear_calls();

    press(&mut app, KeyCode::Char('j')).await;

    assert_eq!(app.current_collection_name(), Some("visits"));
    assert_eq!(app.active_filter, None);
    assert_eq!(app.active_sort, None);
    assert_eq!(app.documents.len(), 5);
    assert_eq!(app.total_docs, 5);
    let finds = server.calls_to("find");
    assert_eq!(finds.len(), 1);
    assert_eq!(finds[0]["collection"], "visits");
    assert_eq!(finds[0]["query"], json!({}));
    assert!(finds[0].get("sort").is_none());
    assert!(render_to_string(&app, 120, 36).contains("visits"));

    // Up / k switch back
    press(&mut app, KeyCode::Char('k')).await;
    assert_eq!(app.current_collection_name(), Some("users"));
    assert_eq!(app.documents.len(), 20);
}

#[tokio::test]
async fn test_failed_document_refresh_after_switch_leaves_empty_list_and_error() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    *server.failing_find.lock().unwrap() = Some("visits".to_string());

    press(&mut app, KeyCode::Down).await;

    assert_eq!(app.current_collection_name(), Some("visits"));
    assert!(app.documents.is_empty());
    assert_eq!(app.total_docs, 0);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(
        error.contains(&t().failed(Op::LoadDocuments, &"")),
        "{}",
        error
    );
    assert!(error.contains("find failed"), "{}", error);
}

// === Delete document ===

/// Without colors (`NO_COLOR`) the selection still shows: the selected
/// document row has its mark, the preselected button its brackets
#[tokio::test]
async fn test_selection_shows_without_colors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.theme = crate::theme::Theme::monochrome();
    press(&mut app, KeyCode::Tab).await;

    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("▶ "), "{screen}");

    press(&mut app, KeyCode::Char('d')).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(&format!("[{}]", t().key_cancel())),
        "{screen}"
    );
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Right).await;
    let selected = app.confirm_state().unwrap().selected;
    let screen = render_to_string(&app, 120, 36);
    let bracketed = match selected {
        ConfirmOption::Cancel => format!("[{}]", t().key_cancel()),
        ConfirmOption::Confirm => format!("[{}]", t().cmd_delete()),
    };
    assert!(screen.contains(&bracketed), "{screen}");
}

#[tokio::test]
async fn test_delete_document_needs_explicit_yes() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char('j')).await;
    server.clear_calls();

    // `d` opens the confirm, Cancel preselected
    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(t().confirm_delete_document_title()),
        "{}",
        screen
    );

    // Enter on the default = cancel: nothing is deleted
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), None);
    assert!(server.calls().is_empty());

    // `y` deletes exactly the selected document
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), None);
    assert_eq!(
        server.calls_to("delete_one"),
        vec![json!({"collection": "users", "filter": {"_id": 1}})]
    );
    assert_eq!(app.status_message.as_deref(), Some("Dokumentum törölve"));

    // The same document again: the server deletes nothing, and says so
    app.documents.insert(1, json!({"_id": 1}));
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        app.error_message.as_deref(),
        Some("Dokumentum nem található")
    );
}

// === Index list ===

#[tokio::test]
async fn test_index_list_drop_flow() {
    let server = two_collections();
    server.respond(
        "index_list",
        index_list(vec!["users_id", "users_age"], vec![], vec![], vec![]),
    );
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    let mut app = app_with_server(&server).await;

    // Actions -> x opens the index modal and loads the list
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.modal(), Some(Modal::Actions));
    press(&mut app, KeyCode::Char('x')).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    assert_eq!(
        app.index_state_mut().unwrap().indexes,
        vec!["users_id", "users_age"]
    );
    server.clear_calls();

    // The primary `<collection>_id` index: no confirm, no call
    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    assert!(app.index_state_mut().unwrap().error.is_some());
    assert!(server.calls().is_empty());

    // Another index: confirm; Esc and Enter (default Cancel) return to the index modal
    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    assert!(server.calls().is_empty());

    // `y`: exactly one index_drop
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    assert_eq!(
        server.calls_to("index_drop"),
        vec![json!({"collection": "users", "index_name": "users_age"})]
    );
    assert_eq!(app.index_state_mut().unwrap().error, None);
    assert_eq!(
        app.index_state_mut().unwrap().message.as_deref(),
        Some("Index törölve: users_age")
    );

    // Closing drops the modal's state; the collections pane keeps the
    // reloaded index list
    press(&mut app, KeyCode::Esc).await;
    assert!(app.index_state().is_none());
    assert_eq!(app.get_current_indexes(), ["users_id", "users_age"]);
}

// === Confirmed actions: the call uses the names captured when the confirm opened ===

/// The modal an open confirm dialog keeps under it
fn modal_under_confirm(app: &mut App) -> &mut crate::app::OpenModal {
    match &mut app.open_modal {
        Some(crate::app::OpenModal::Confirm {
            previous: Some(previous),
            ..
        }) => previous,
        _ => panic!("no confirm dialog over a modal"),
    }
}

#[tokio::test]
async fn test_vector_index_drop_executes_with_captured_names() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // Scripted after loading: only the vector modal asks `index_list` with `type: vector`
    server.respond(
        "index_list",
        to_value(IndexListResponse::Vector(TypedIndexList::new(vec![
            vector_index("users_emb_vec", "emb", VectorMetric::Cosine),
        ])))
        .unwrap(),
    );

    shift(&mut app, 'V').await;
    assert_eq!(app.modal(), Some(Modal::VectorSearch));
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(
        app.vector_state_mut().unwrap().active_tab,
        VectorTab::ListIndexes
    );
    server.clear_calls();

    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    // The modal state changing under the dialog must not change the target
    let crate::app::OpenModal::Vector(state) = modal_under_confirm(&mut app) else {
        panic!("not the vector modal");
    };
    state.collection = "other".to_string();
    state.indexes.clear();

    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::VectorSearch));
    assert_eq!(
        server.calls_to("index_drop"),
        vec![json!({"collection": "users", "index_name": "users_emb_vec"})]
    );
    assert_eq!(app.vector_state_mut().unwrap().error, None);
    assert_eq!(
        app.vector_state_mut().unwrap().message.as_deref(),
        Some(t().index_dropped("users_emb_vec").as_str())
    );
}

#[tokio::test]
async fn test_script_rollback_executes_with_captured_names() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3)], "count": 1}),
    );
    server.respond(
        "script_get",
        json!({
            "name": "cleanup", "code": "1 + 1", "description": null,
            "created_at": "2026-11-15T10:00:00Z", "updated_at": "2026-11-15T10:00:00Z",
            "version": 3, "tags": [], "dependencies": []
        }),
    );
    server.respond(
        "script_history",
        json!({
            "history": [script_version("cleanup", 3, "a"), script_version("cleanup", 2, "b")],
            "count": 2
        }),
    );
    server.respond(
        "script_rollback",
        json!({"success": true, "name": "cleanup", "new_version": 4}),
    );
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    assert_eq!(app.modal(), Some(Modal::Script));
    assert_eq!(app.script_state_mut().unwrap().scripts.len(), 1);
    press(&mut app, KeyCode::Char('h')).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::History);
    press(&mut app, KeyCode::Char('j')).await;
    assert_eq!(app.script_state_mut().unwrap().selected_version, 1);
    server.clear_calls();

    press(&mut app, KeyCode::Char('r')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    let crate::app::OpenModal::Script(state) = modal_under_confirm(&mut app) else {
        panic!("not the script modal");
    };
    state.name.set_value("other");
    state.selected_version = 0;

    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Script));
    assert_eq!(
        server.calls_to("script_rollback"),
        vec![json!({"name": "cleanup", "version": 2})]
    );
    // The script is reloaded into the editor afterwards. (The success
    // message set by the rollback does not survive that reload today - not
    // pinned, see the phase report.)
    assert_eq!(
        server.calls_to("script_get").last(),
        Some(&json!({"name": "cleanup"}))
    );
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::Edit);
}

/// A script's dependencies are loaded, shown and saved back (they were sent
/// as missing, which `script_save` stores as none); the stored script
/// unchanged runs as itself (`script_run`, dependencies first), an edited
/// one as typed
#[tokio::test]
async fn test_script_keeps_dependencies_and_runs_saved_script_by_name() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("report", 2)], "count": 1}),
    );
    server.respond(
        "script_get",
        json!({
            "name": "report", "code": "fmt(1)", "description": "napi",
            "created_at": "2026-11-15T10:00:00Z", "updated_at": "2026-11-15T10:00:00Z",
            "version": 2, "tags": ["etl"], "dependencies": ["helpers"]
        }),
    );
    server.respond(
        "script_save",
        json!({"success": true, "name": "report", "version": 3}),
    );
    server.respond(
        "script_run",
        json!({"success": true, "result": 1, "logs": [], "execution_time_ms": 3}),
    );
    server.respond(
        "script_exec",
        json!({"success": true, "result": 2, "logs": [], "execution_time_ms": 3}),
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        app.script_state_mut().unwrap().dependencies.value(),
        "helpers"
    );
    let screen = render_to_string(&app, 140, 40);
    assert!(screen.contains("helpers"), "{}", screen);

    // Loaded, unchanged: runs as the stored script
    app.run_script_async().await;
    assert_eq!(
        server.calls_to("script_run"),
        vec![json!({"name": "report"})]
    );
    assert!(server.calls_to("script_exec").is_empty());

    // Edited: saved with its dependencies, then run as saved
    type_text(&mut app, "// x").await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("script_save"),
        vec![
            json!({"name": "report", "code": "// xfmt(1)", "description": "napi",
            "tags": ["etl"], "dependencies": ["helpers"]})
        ]
    );
    assert_eq!(
        server.calls_to("script_run"),
        vec![json!({"name": "report"}); 2]
    );

    // A changed description does not change what runs
    app.script_state_mut().unwrap().description.set_value("más");
    app.script_state_mut().unwrap().dirty = true;
    app.run_script_async().await;
    assert_eq!(
        server.calls_to("script_run"),
        vec![json!({"name": "report"}); 3]
    );

    // Unsaved code edit: runs as typed
    type_text(&mut app, "!").await;
    app.run_script_async().await;
    assert_eq!(server.calls_to("script_exec").len(), 1);
}

/// After a rollback the rolled-back script is reloaded, even when the
/// browse list selects another one (a save reloads the list at its top)
#[tokio::test]
async fn test_script_rollback_reloads_the_rolled_back_script() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("aaa", 1), script_info("cleanup", 3)], "count": 2}),
    );
    server.respond(
        "script_get",
        json!({
            "name": "cleanup", "code": "1 + 1", "description": null,
            "created_at": "2026-11-15T10:00:00Z", "updated_at": "2026-11-15T10:00:00Z",
            "version": 4, "tags": [], "dependencies": []
        }),
    );
    server.respond(
        "script_rollback",
        json!({"success": true, "name": "cleanup", "new_version": 4}),
    );
    let mut app = app_with_server(&server).await;
    app.open_script_modal();
    app.load_scripts_async().await;
    assert_eq!(app.script_state_mut().unwrap().selected_script, 0);

    app.rollback_script_async("cleanup", 2).await;
    assert_eq!(
        server.calls_to("script_get"),
        vec![json!({"name": "cleanup"})]
    );
}

/// Shift+E, then BackTab to the Models tab (Tab is text input on Search)
async fn open_rag_models_tab(app: &mut App) {
    shift(app, 'E').await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    press_with(app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    press_with(app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    assert_eq!(app.rag_state_mut().unwrap().active_tab, RagTab::Models);
}

#[tokio::test]
async fn test_auto_embed_disable_executes_with_captured_collection() {
    let server = two_collections();
    server.respond(
        "auto_embed_disable",
        to_value(AutoEmbedDisableResponse {
            success: true,
            collection: "users".to_string(),
            message: "Auto-embedding disabled".to_string(),
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_models_tab(&mut app).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    let crate::app::OpenModal::Rag(state) = modal_under_confirm(&mut app) else {
        panic!("not the RAG modal");
    };
    state.collection = "other".to_string();

    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert_eq!(
        server.calls_to("auto_embed_disable"),
        vec![json!({"collection": "users"})]
    );
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some(t().auto_embed_disabled())
    );
}

#[tokio::test]
async fn test_embed_cache_clear_executes_after_confirm() {
    let server = two_collections();
    server.respond(
        "embed_cache_clear",
        to_value(EmbedCacheClearResponse::Cleared {
            success: Flag,
            entries_cleared: 3,
            message: "Cleared 3 cache entries".to_string(),
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_models_tab(&mut app).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('x')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    // Enter on the default cancels
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert!(server.calls().is_empty());

    press(&mut app, KeyCode::Char('x')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert_eq!(server.calls_to("embed_cache_clear").len(), 1);
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some("Cleared 3 cache entries")
    );
}

/// Without a cache on the server nothing is cleared: the server's
/// `success: false` is shown as an error, not as "cleared"
#[tokio::test]
async fn test_embed_cache_clear_without_a_cache_reports_it() {
    let server = two_collections();
    server.respond(
        "embed_cache_clear",
        to_value(EmbedCacheClearResponse::Disabled {
            success: Flag,
            message: "Embedding cache is not enabled".to_string(),
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_models_tab(&mut app).await;
    press(&mut app, KeyCode::Char('x')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        app.rag_state_mut().unwrap().error.as_deref(),
        Some("Embedding cache is not enabled")
    );
    assert_eq!(app.rag_state_mut().unwrap().message, None);
}

/// A job of the job tools' shape
fn job(n: u64, status: JobStatus) -> JobInfo {
    JobInfo {
        id: format!("job_{}", n),
        job_type: JobType::EmbedBackfill {
            collection: "users".to_string(),
            provider: "length".to_string(),
        },
        status,
        created_at_secs: 10 - n,
        updated_at_secs: 0,
        items_processed: 1,
        items_total: Some(4),
    }
}

fn running() -> JobStatus {
    JobStatus::Running {
        progress: 25.0,
        message: "Embedding batch 1".to_string(),
    }
}

/// The server's job list (hash-map order), as `embed_job_list` answers it
fn job_list(jobs: Vec<JobInfo>) -> serde_json::Value {
    to_value(EmbedJobListResponse {
        count: jobs.len(),
        active_count: jobs.iter().filter(|j| j.status.is_running()).count(),
        jobs,
    })
    .unwrap()
}

#[tokio::test]
async fn test_embed_job_cancel_executes_with_captured_job_id() {
    let server = two_collections();
    // Hash-map order on the server: the TUI lists the newest first
    server.respond(
        "embed_job_list",
        job_list(vec![job(1, running()), job(2, running())]),
    );
    server.respond(
        "embed_job_cancel",
        to_value(EmbedJobCancelResponse {
            success: true,
            job_id: "job_1".to_string(),
            message: "Job 'job_1' cancelled".to_string(),
            status: None,
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'E').await;
    press_with(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    assert_eq!(app.rag_state_mut().unwrap().active_tab, RagTab::Jobs);
    press(&mut app, KeyCode::Char('r')).await;
    let ids: Vec<&str> = app
        .rag_state_mut()
        .unwrap()
        .jobs
        .iter()
        .map(|j| j.id.as_str())
        .collect();
    assert_eq!(ids, ["job_2", "job_1"]);
    press(&mut app, KeyCode::Char('j')).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('x')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().selected, ConfirmOption::Cancel);
    let crate::app::OpenModal::Rag(state) = modal_under_confirm(&mut app) else {
        panic!("not the RAG modal");
    };
    state.selected_job = 0;

    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert_eq!(
        server.calls_to("embed_job_cancel"),
        vec![json!({"job_id": "job_1"})]
    );
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some("Job 'job_1' cancelled")
    );
    // The list is reloaded after the cancel
    assert_eq!(server.calls_to("embed_job_list").len(), 1);
}

/// The jobs are shown with their real fields: the state of the `status`
/// object, the collection of the job type, the item counters (all `?` / empty
/// before: the TUI read `job_id`, a string `status`, `progress`, `total`)
#[tokio::test]
async fn test_rag_jobs_tab_shows_the_job_fields() {
    let server = two_collections();
    let failed = JobStatus::Failed {
        error: "Provider 'nope' not available".to_string(),
    };
    server.respond(
        "embed_job_list",
        job_list(vec![job(1, failed), job(2, running())]),
    );
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'E').await;
    press_with(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    press(&mut app, KeyCode::Char('r')).await;

    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("job_2 | fut 25% | visszamenőleges beágyazás: users 1/4"),
        "{screen}"
    );
    assert!(
        screen.contains("job_1 | sikertelen: Provider 'nope' not available"),
        "{screen}"
    );
}

/// A finished job cannot be cancelled: the server's reason is shown as an
/// error, not "cancelled"
#[tokio::test]
async fn test_embed_job_cancel_of_a_finished_job_reports_it() {
    let server = two_collections();
    server.respond(
        "embed_job_list",
        job_list(vec![job(1, JobStatus::Cancelled)]),
    );
    server.respond(
        "embed_job_cancel",
        to_value(EmbedJobCancelResponse {
            success: false,
            job_id: "job_1".to_string(),
            message: "Job 'job_1' is already in terminal state".to_string(),
            status: Some(JobStatus::Cancelled),
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'E').await;
    press_with(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    press(&mut app, KeyCode::Char('r')).await;
    press(&mut app, KeyCode::Char('x')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        app.rag_state_mut().unwrap().error.as_deref(),
        Some("Job 'job_1' is already in terminal state")
    );
}

/// The test embedding and auto-embed use the provider selected on the
/// Models tab (before: always `ollama`, an error on a server without it)
#[tokio::test]
async fn test_rag_models_tab_uses_the_selected_provider() {
    let server = two_collections();
    server.respond(
        "embed_models_list",
        to_value(EmbedModelsListResponse {
            models: vec![model_info("vllm"), model_info("openai")],
            count: 2,
            default_provider: "vllm".to_string(),
        })
        .unwrap(),
    );
    server.respond(
        "embed_text",
        to_value(EmbedTextResponse {
            vector: vec![0.5, 1.0],
            dimension: 2,
            provider: "vllm".to_string(),
            model: "vllm-model".to_string(),
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_models_tab(&mut app).await;
    // Sorted by name: openai, vllm
    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::Char('t')).await;
    type_text(&mut app, "hi").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("embed_text"),
        vec![json!({"text": "hi", "provider": "vllm"})]
    );
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("Szolgáltató: vllm (vllm-model) | Dim: 2 | [0.5000, 1.0000]"),
        "{screen}"
    );

    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('e')).await;
    assert!(server.calls_to("auto_embed_enable").is_empty());
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("auto_embed_enable"),
        vec![json!({"collection": "users", "source_field": "content",
            "target_field": "embedding", "provider": "vllm", "skip_if_exists": false})]
    );
}

/// A failing provider list is reported, not shown as "Loading models..."
#[tokio::test]
async fn test_rag_open_reports_a_failing_models_list() {
    let server = two_collections();
    server.fail("embed_models_list", "Embedding not available");
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'E').await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert!(
        app.rag_state_mut()
            .unwrap()
            .error
            .as_deref()
            .is_some_and(|e| e.contains("Embedding not available")),
        "{:?}",
        app.rag_state_mut().unwrap().error
    );
}

// === Script modal's own confirm ===

/// A `script_list` entry as the server sends it
fn script_info(name: &str, version: u32) -> Value {
    json!({
        "name": name, "description": null, "created_at": "2026-11-15T10:00:00Z",
        "version": version, "tags": [], "execution_count": 0, "last_run_at": null
    })
}

/// A `script_history` entry as the server sends it
fn script_version(name: &str, version: u32, code: &str) -> Value {
    json!({
        "script_name": name, "version": version, "code": code, "description": null,
        "tags": [], "dependencies": [], "created_at": "2026-11-15T10:00:00Z"
    })
}

#[tokio::test]
async fn test_script_delete_confirm_enter_does_not_confirm() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3)], "count": 1}),
    );
    server.respond(
        "script_delete",
        json!({"success": true, "deleted": "cleanup"}),
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('d')).await;
    assert_eq!(
        app.script_state_mut().unwrap().confirm_action,
        Some(ScriptConfirmAction::DeleteScript)
    );
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.script_state_mut().unwrap().confirm_action, None);
    assert_eq!(app.modal(), Some(Modal::Script));
    assert!(server.calls().is_empty());

    // Only `y` deletes
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("script_delete"),
        vec![json!({"name": "cleanup"})]
    );
}

#[tokio::test]
async fn test_script_discard_confirm_enter_does_not_confirm() {
    let server = two_collections();
    server.respond("script_list", json!({"scripts": []}));
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Char('n')).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::New);
    type_text(&mut app, "x").await;
    assert_eq!(app.script_state_mut().unwrap().name.value(), "x");
    assert!(app.script_state_mut().unwrap().dirty);

    press(&mut app, KeyCode::Esc).await;
    assert_eq!(
        app.script_state_mut().unwrap().confirm_action,
        Some(ScriptConfirmAction::DiscardChanges)
    );
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.script_state_mut().unwrap().confirm_action, None);
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::New);
    assert!(app.script_state_mut().unwrap().dirty);
    assert_eq!(app.script_state_mut().unwrap().name.value(), "x");

    // `y` discards
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::Browse);
    assert!(!app.script_state_mut().unwrap().dirty);
}

// === Script: tags, statistics, any version ===

/// `script_get` of `cleanup` v3 with the given tags
fn cleanup_script(tags: Value) -> Value {
    json!({
        "name": "cleanup", "code": "1 + 1", "description": "d",
        "created_at": "2026-11-15T10:00:00Z", "updated_at": "2026-11-15T10:00:00Z",
        "version": 3, "tags": tags, "dependencies": []
    })
}

/// The script window on `cleanup`, opened for editing
async fn script_app_editing(server: &std::sync::Arc<crate::testing::FakeServer>) -> App {
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3)], "count": 1}),
    );
    server.respond("script_get", cleanup_script(json!(["a", "b"])));
    let mut app = app_with_server(server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::Edit);
    server.clear_calls();
    app
}

/// A save that only changes the tags uses `script_tags_remove` /
/// `script_tags_add`: no new version; an unchanged script is not saved; a
/// code change is a `script_save` with the editor's tags
#[tokio::test]
async fn test_script_tag_only_change_keeps_the_version() {
    let server = two_collections();
    server.respond(
        "script_tags_remove",
        json!({"success": true, "name": "cleanup", "removed_tags": ["a"]}),
    );
    server.respond(
        "script_tags_add",
        json!({"success": true, "name": "cleanup", "added_tags": ["c"]}),
    );
    server.respond(
        "script_save",
        json!({"success": true, "name": "cleanup", "version": 4}),
    );
    let mut app = script_app_editing(&server).await;
    {
        let state = app.script_state_mut().unwrap();
        state.tags = vec!["b".to_string(), "c".to_string()];
        state.dirty = true;
    }

    app.save_script_async().await;
    assert!(server.calls_to("script_save").is_empty());
    assert_eq!(
        server.calls_to("script_tags_remove"),
        vec![json!({"name": "cleanup", "tags": ["a"]})]
    );
    assert_eq!(
        server.calls_to("script_tags_add"),
        vec![json!({"name": "cleanup", "tags": ["c"]})]
    );
    let state = app.script_state_mut().unwrap();
    assert_eq!(state.version, 3);
    assert!(!state.dirty);
    assert_eq!(
        state.message.as_deref(),
        Some(t().script_tags_saved(3).as_str())
    );

    // Only an addition: no removal call
    state.tags.push("d".to_string());
    server.clear_calls();
    app.save_script_async().await;
    assert!(server.calls_to("script_tags_remove").is_empty());
    assert_eq!(
        server.calls_to("script_tags_add"),
        vec![json!({"name": "cleanup", "tags": ["d"]})]
    );

    // Nothing changed: nothing is sent
    server.clear_calls();
    app.save_script_async().await;
    assert!(server.calls().is_empty());

    // A code change is a new version, with the editor's tags
    app.script_state_mut().unwrap().editor.set_text("2 + 2");
    app.save_script_async().await;
    assert!(server.calls_to("script_tags_add").is_empty());
    assert_eq!(
        server.calls_to("script_save"),
        vec![json!({
            "name": "cleanup", "code": "2 + 2", "description": "d",
            "tags": ["b", "c", "d"], "dependencies": []
        })]
    );
    assert_eq!(app.script_state_mut().unwrap().version, 4);
    // Saved: a second save sends nothing
    server.clear_calls();
    app.save_script_async().await;
    assert!(server.calls().is_empty());
}

/// A failed tag save shows the error and stays unsaved: the next save sends
/// the same change again
#[tokio::test]
async fn test_script_tag_save_failure_is_retried() {
    let server = two_collections();
    server.fail("script_tags_remove", "boom");
    server.respond(
        "script_tags_add",
        json!({"success": true, "name": "cleanup", "added_tags": ["c"]}),
    );
    let mut app = script_app_editing(&server).await;
    app.script_state_mut().unwrap().tags = vec!["b".to_string(), "c".to_string()];

    app.save_script_async().await;
    let state = app.script_state_mut().unwrap();
    assert!(state.error.as_deref().unwrap().contains("boom"));
    assert!(server.calls_to("script_tags_add").is_empty());
    // The list is reloaded: the server's tags are shown there
    assert_eq!(server.calls_to("script_list").len(), 1);

    server.respond(
        "script_tags_remove",
        json!({"success": true, "name": "cleanup", "removed_tags": ["a"]}),
    );
    server.clear_calls();
    app.save_script_async().await;
    assert_eq!(
        server.calls_to("script_tags_remove"),
        vec![json!({"name": "cleanup", "tags": ["a"]})]
    );
    assert_eq!(
        server.calls_to("script_tags_add"),
        vec![json!({"name": "cleanup", "tags": ["c"]})]
    );
    assert_eq!(app.script_state_mut().unwrap().error, None);
}

/// `s` in the list loads the selected script's statistics; they show only
/// while that script is selected
#[tokio::test]
async fn test_script_stats_of_the_selected_script() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3), script_info("other", 1)], "count": 2}),
    );
    server.respond(
        "script_stats",
        json!({
            "name": "cleanup", "execution_count": 4, "last_run_at": "2026-12-01T10:00:00Z",
            "last_run_success": false, "total_execution_time_ms": 10,
            "avg_execution_time_ms": 2.5
        }),
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('s')).await;
    assert_eq!(
        server.calls_to("script_stats"),
        vec![json!({"name": "cleanup"})]
    );
    let line = t().script_stats(4, Some(false), 2.5, 10);
    assert!(render_to_string(&app, 120, 36).contains(&line));
    press(&mut app, KeyCode::Char('j')).await;
    assert!(!render_to_string(&app, 120, 36).contains(&line));
    press(&mut app, KeyCode::Char('k')).await;
    assert!(render_to_string(&app, 120, 36).contains(&line));

    server.fail("script_stats", "nope");
    press(&mut app, KeyCode::Char('s')).await;
    let error = app.script_state_mut().unwrap().error.clone().unwrap();
    assert!(error.contains("nope"));
}

/// A version number typed in the history loads that version with
/// `script_version_get`; Backspace and Esc edit and clear the number
#[tokio::test]
async fn test_script_history_loads_a_typed_version() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3)], "count": 1}),
    );
    server.respond("script_get", cleanup_script(json!([])));
    server.respond(
        "script_history",
        json!({"history": [script_version("cleanup", 2, "b")], "count": 1}),
    );
    server.respond(
        "script_version_get",
        script_version("cleanup", 1, "old code"),
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Char('h')).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::History);
    // The current version is not in the history: it is shown above it
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(&t().history_version_input(3, 0)));
    server.clear_calls();

    press(&mut app, KeyCode::Char('1')).await;
    press(&mut app, KeyCode::Char('2')).await;
    assert_eq!(app.script_state_mut().unwrap().version_input, 12);
    assert!(render_to_string(&app, 120, 36).contains(&t().history_version_input(3, 12)));
    press(&mut app, KeyCode::Backspace).await;
    assert_eq!(app.script_state_mut().unwrap().version_input, 1);
    // Esc clears the number first, the history stays
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.script_state_mut().unwrap().version_input, 0);
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::History);
    assert!(server.calls().is_empty());

    press(&mut app, KeyCode::Char('1')).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("script_version_get"),
        vec![json!({"name": "cleanup", "version": 1})]
    );
    let state = app.script_state_mut().unwrap();
    assert_eq!(state.mode, ScriptMode::Edit);
    assert_eq!(state.editor.text(), "old code");
    assert_eq!(state.version_input, 0);
    assert!(state.dirty);
    assert_eq!(
        state.message.as_deref(),
        Some(t().version_loaded_readonly(1).as_str())
    );
}

/// A version the server does not have: the error shows, the history stays
#[tokio::test]
async fn test_script_history_typed_version_failure() {
    let server = two_collections();
    server.respond(
        "script_list",
        json!({"scripts": [script_info("cleanup", 3)], "count": 1}),
    );
    server.respond("script_get", cleanup_script(json!([])));
    server.respond("script_history", json!({"history": [], "count": 0}));
    server.fail(
        "script_version_get",
        "Version 9 of script 'cleanup' not found",
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Char('h')).await;

    press(&mut app, KeyCode::Char('9')).await;
    press(&mut app, KeyCode::Enter).await;
    let state = app.script_state_mut().unwrap();
    assert_eq!(state.mode, ScriptMode::History);
    assert_eq!(state.version_input, 9);
    assert!(state.error.as_deref().unwrap().contains("Version 9"));
}

// === Shift+P: collection ACL editor ===

#[tokio::test]
async fn test_shift_p_loads_stored_rules_into_editor() {
    let server = two_collections();
    server.respond(
        "acl_get",
        json!({
            "_id": 1,
            "collection": "users",
            "rules": [{
                "principal": {"type": "apikey", "value": "abc"},
                "permissions": {"read": true, "write": false, "admin": false}
            }]
        }),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    server.clear_calls();

    shift(&mut app, 'P').await;

    assert_eq!(app.modal(), Some(Modal::Acl));
    assert_eq!(
        server.calls_to("acl_get"),
        vec![json!({"collection": "users"})]
    );
    assert_eq!(app.acl_state_mut().unwrap().edit_collection, "users");
    assert_eq!(app.acl_state_mut().unwrap().edit_rules.len(), 1);
    let rule = &app.acl_state_mut().unwrap().edit_rules[0];
    assert_eq!(rule.principal_value, "abc");
    assert!(rule.read && !rule.write && !rule.admin);
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("abc"), "{}", screen);
}

#[tokio::test]
async fn test_shift_p_refuses_uneditable_rule() {
    let server = two_collections();
    server.respond(
        "acl_get",
        json!({
            "_id": 1,
            "collection": "users",
            // `acl_set` would store it as read+write
            "rules": [{
                "principal": {"type": "anyone"},
                "permissions": {"read": false, "write": true, "admin": false}
            }]
        }),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;

    shift(&mut app, 'P').await;

    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(
        error.contains("amelyet ez a szerkesztő még nem tud szerkeszteni"),
        "{}",
        error
    );
    assert!(error.contains("users"), "{}", error);
}

#[tokio::test]
async fn test_shift_p_reports_acl_get_error_and_does_not_open() {
    let server = two_collections();
    server.fail("acl_get", "permission denied");
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;

    shift(&mut app, 'P').await;

    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("Az ACL betöltése sikertelen"), "{}", error);
    assert!(error.contains("permission denied"), "{}", error);
}

#[tokio::test]
async fn test_shift_p_needs_localhost() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // Unknown (stdio) counts as localhost; a remote URL does not
    assert!(app.connection_type.is_localhost());
    app.connection_type = ConnectionType::External;
    server.clear_calls();

    shift(&mut app, 'P').await;

    assert_eq!(app.modal(), None);
    assert_eq!(
        app.error_message.as_deref(),
        Some("Az ACL szerkesztéséhez localhost-kapcsolat kell")
    );
    assert!(server.calls().is_empty());
}

// === Database switch (HTTP: db_open) ===

async fn open_database_modal_with_path(app: &mut App, path: &str) {
    press(app, KeyCode::Char('a')).await;
    press(app, KeyCode::Char('b')).await;
    assert_eq!(app.modal(), Some(Modal::Database));
    assert!(app.database_state_mut().unwrap().is_http_mode);
    // The path input may be prefilled with the current database
    while !app.database_state_mut().unwrap().path.is_empty() {
        press(app, KeyCode::End).await;
        press(app, KeyCode::Backspace).await;
    }
    type_text(app, path).await;
    assert_eq!(app.database_state_mut().unwrap().path.value(), path);
}

#[tokio::test]
async fn test_database_switch_reports_success() {
    let server = two_collections();
    server.respond(
        "db_open",
        json!({"success": true, "path": "/data/New.mlite", "message": "Database opened"}),
    );
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/New.mlite").await;
    server.clear_calls();

    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(app.modal(), None);
    assert_eq!(
        server.calls_to("db_open"),
        vec![json!({"path": "/data/New.mlite", "create": false})]
    );
    assert_eq!(app.error_message, None);
    assert_eq!(
        app.status_message.as_deref(),
        Some("Adatbázis megnyitva: /data/New.mlite")
    );
}

#[tokio::test]
async fn test_database_switch_keeps_collection_list_error_visible() {
    let server = two_collections();
    server.respond(
        "db_open",
        json!({"success": true, "path": "/data/new.mlite", "message": "Database opened"}),
    );
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/new.mlite").await;
    server.fail("collection_list", "list failed");

    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(app.modal(), None);
    assert_eq!(server.calls_to("db_open").len(), 1);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(
        error.contains("A kollekciók betöltése sikertelen"),
        "{}",
        error
    );
    assert!(error.contains("list failed"), "{}", error);
    // The success status must not replace the error
    assert_eq!(app.status_message, None);
    // The old database's collections are not shown as the new one's
    assert!(app.collections.is_empty());
    assert!(app.collection_indexes.is_empty());
    // The status bar shows the error (cut short by the key hints at this
    // width; `e` opens the full text)
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("Hiba: A kol"), "{}", screen);
    assert!(!screen.contains("Adatbázis megnyitva"), "{}", screen);
}

#[tokio::test]
async fn test_database_switch_over_http_asks_first() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/New.mlite").await;
    server.clear_calls();

    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert!(server.calls_to("db_open").is_empty());
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("/data/New.mlite"), "{}", screen);
    assert!(screen.contains("minden csatlakozott"), "{}", screen);
    assert!(screen.contains("127.0.0.1"), "{}", screen);

    // Enter on the default (Cancel) button does not switch either
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Database));
    assert!(server.calls_to("db_open").is_empty());
    assert_eq!(
        app.database_state_mut().unwrap().path.value(),
        "/data/New.mlite"
    );
}

#[tokio::test]
async fn test_database_switch_cancel_returns_to_the_database_modal() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/New.mlite").await;
    server.clear_calls();

    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Char('n')).await;

    assert_eq!(app.modal(), Some(Modal::Database));
    assert!(server.calls().is_empty());
}

#[tokio::test]
async fn test_failed_database_switch_shows_the_error_in_the_modal() {
    let server = two_collections();
    server.fail("db_open", "no such file");
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/Missing.mlite").await;

    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(app.modal(), Some(Modal::Database));
    assert_eq!(server.calls_to("db_open").len(), 1);
    let state = app.database_state_mut().unwrap();
    assert!(!state.loading);
    let error = state.error.clone().unwrap_or_default();
    assert!(error.contains("no such file"), "{}", error);
    // The old collections stay
    assert_eq!(app.collections.len(), 2);
}

// === Connection (HTTP: URL, API key) ===

/// Clear the focused connection field and type `text` into it
async fn replace_field(app: &mut App, text: &str) {
    press_with(app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    press(app, KeyCode::End).await;
    press_with(app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(app, text).await;
}

#[tokio::test]
async fn test_connect_modal_switches_to_another_server() {
    let old = two_collections();
    let mut app = app_with_server(&old).await;
    let new = FakeServer::new(vec![("orders", vec![json!({"_id": 1})])]);
    let front = serve_http(new.clone()).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('k')).await;
    assert_eq!(app.modal(), Some(Modal::Connect));
    let state = app.connect_state().unwrap();
    assert_eq!(state.url.value(), app.config.mcp_url);

    replace_field(&mut app, &front.url).await;
    press(&mut app, KeyCode::Tab).await;
    replace_field(&mut app, "sk-new-key").await;
    // The key is never drawn
    let screen = render_to_string(&app, 120, 36);
    assert!(!screen.contains("sk-new-key"), "{}", screen);
    assert!(screen.contains("••••••••••"), "{}", screen);

    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), None);
    assert_eq!(app.error_message, None);
    let names: Vec<_> = app.collections.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["orders"]);
    assert_eq!(app.config.mcp_url, front.url);
    assert_eq!(app.config.mcp_api_key.as_deref(), Some("sk-new-key"));
    assert_eq!(app.connection_type, ConnectionType::Localhost);
    assert_eq!(
        app.status_message.as_deref(),
        Some("Csatlakozva: 127.0.0.1")
    );
    let auth = front.auth.lock().unwrap().clone();
    assert!(!auth.is_empty());
    assert!(
        auth.iter()
            .all(|a| a.as_deref() == Some("Bearer sk-new-key")),
        "{:?}",
        auth
    );
    assert!(!new.calls_to("collection_list").is_empty());
}

#[tokio::test]
async fn test_failed_connect_keeps_the_old_connection() {
    let old = two_collections();
    let mut app = app_with_server(&old).await;
    let url_before = app.config.mcp_url.clone();
    let dead = dead_url().await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('k')).await;
    replace_field(&mut app, &dead).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), Some(Modal::Connect));
    let error = app
        .connect_state()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.starts_with("Csatlakozás sikertelen"), "{}", error);
    assert_eq!(app.config.mcp_url, url_before);
    assert_eq!(app.collections.len(), 2);

    // Esc leaves the old connection working
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), None);
    old.clear_calls();
    press(&mut app, KeyCode::Char('R')).await;
    assert!(!old.calls_to("collection_list").is_empty());
}

#[tokio::test]
async fn test_connect_requires_a_url() {
    let old = two_collections();
    let mut app = app_with_server(&old).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('k')).await;
    replace_field(&mut app, "  ").await;
    old.clear_calls();

    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), Some(Modal::Connect));
    assert_eq!(
        app.connect_state().unwrap().error.as_deref(),
        Some(t().url_required())
    );
    assert!(old.calls().is_empty());
}

/// A server that accepts `initialize` but rejects the tools (a wrong key:
/// the server checks it per tool call) is not switched to
#[tokio::test]
async fn test_connect_rejected_by_the_tools_keeps_the_old_connection() {
    let old = two_collections();
    let mut app = app_with_server(&old).await;
    let url_before = app.config.mcp_url.clone();
    let new = FakeServer::new(vec![]);
    new.fail("collection_list", "Access denied: invalid API key");
    let front = serve_http(new).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('k')).await;
    replace_field(&mut app, &front.url).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), Some(Modal::Connect));
    let error = app
        .connect_state()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.contains("invalid API key"), "{}", error);
    assert_eq!(app.config.mcp_url, url_before);
    assert_eq!(app.collections.len(), 2);
    old.clear_calls();
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('R')).await;
    assert!(!old.calls_to("collection_list").is_empty());
}

/// A key cleared on the connection screen stays cleared: the screen shows
/// the session's key, not `IRONBASE_API_KEY` behind it
#[tokio::test]
async fn test_connect_screen_shows_the_sessions_key_not_the_environment() {
    // Nothing in the library reads the variable (the CLI reads it into the
    // config), so setting it here affects no other test
    std::env::set_var("IRONBASE_API_KEY", "sk-env-3f9a1c");
    let mut app = App::new(Config {
        mcp_api_key: None,
        ..Config::default()
    });
    app.open_connect(None);
    let key = app.connect_state().unwrap().api_key.value().to_string();
    std::env::remove_var("IRONBASE_API_KEY");
    assert_eq!(key, "");
}

/// A failed startup connection opens the connection screen, prefilled,
/// with the error; correcting the URL there connects
#[tokio::test]
async fn test_failed_startup_connection_opens_the_connect_screen() {
    let dead = dead_url().await;
    let mut app = App::new(Config {
        mcp_url: dead.clone(),
        mcp_api_key: Some("sk-start".to_string()),
        ..Config::default()
    });

    app.open_http_connection_async().await;

    assert_eq!(app.modal(), Some(Modal::Connect));
    assert!(app.db.is_none());
    let state = app.connect_state().unwrap();
    assert_eq!(state.url.value(), dead);
    assert_eq!(state.api_key.value(), "sk-start");
    let error = state.error.clone().unwrap_or_default();
    assert!(error.starts_with("Csatlakozás sikertelen"), "{}", error);
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("Kapcsolat a szerverhez"), "{}", screen);
    assert!(!screen.contains("sk-start"), "{}", screen);
    assert_eq!(app.error_message.as_ref(), Some(&error));

    let server = two_collections();
    let front = serve_http(server).await;
    replace_field(&mut app, &front.url).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), None);
    assert_eq!(app.collections.len(), 2);
    // The startup error is gone with the connection
    assert_eq!(app.error_message, None);
}

// === Typing ===

#[tokio::test]
async fn test_j_and_k_go_into_fulltext_query() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.respond(
        "index_list",
        fulltext_index_list(&[("users_bio_fts", "bio")]),
    );

    shift(&mut app, 'F').await;
    assert_eq!(app.modal(), Some(Modal::Fulltext));
    type_text(&mut app, "jk").await;

    assert_eq!(app.fulltext_state_mut().unwrap().query.value(), "jk");
    assert_eq!(app.fulltext_state_mut().unwrap().selected_result, 0);
}

#[tokio::test]
async fn test_uppercase_j_and_c_go_into_export_path() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('o')).await;
    assert_eq!(app.modal(), Some(Modal::Export));
    assert_eq!(app.export_state().unwrap().file_path.value(), "users.json");

    type_text(&mut app, "JC").await;

    assert_eq!(
        app.export_state().unwrap().file_path.value(),
        "users.jsonJC"
    );
    assert_eq!(app.modal(), Some(Modal::Export));
}

// === Rendering smoke test ===

const ALL_MODALS: [Modal; 27] = [
    Modal::Fuzzy,
    Modal::Transaction,
    Modal::Bulk,
    Modal::Distinct,
    Modal::Search,
    Modal::Actions,
    Modal::Help,
    Modal::Confirm,
    Modal::Insert,
    Modal::Index,
    Modal::Query,
    Modal::Export,
    Modal::Filter,
    Modal::ErrorDetail,
    Modal::NewCollection,
    Modal::Script,
    Modal::ServerInfo,
    Modal::Update,
    Modal::Database,
    Modal::ApiKey,
    Modal::Fulltext,
    Modal::Acl,
    Modal::Listener,
    Modal::VectorSearch,
    Modal::Rag,
    Modal::Connect,
    Modal::Schema,
];

const SIZES: [(u16, u16); 3] = [(120, 36), (80, 24), (20, 6)];

/// The main screen and every modal draw without panic at normal, minimal
/// and absurdly small sizes; without a server and with loaded data
#[tokio::test]
async fn test_main_screen_and_every_modal_render_at_all_sizes() {
    let server = two_collections();
    let connected = app_with_server(&server).await;
    let offline = App::new(Config::default());

    for mut app in [offline, connected] {
        for (width, height) in SIZES {
            app.close_modal();
            let screen = render_to_string(&app, width, height);
            assert_eq!(screen.lines().count(), height as usize);

            for modal in ALL_MODALS {
                app.set_modal(modal);
                render_to_string(&app, width, height);
            }
        }
    }
}

/// A modal opened by kind closes with Esc (its key handler finds its state)
#[tokio::test]
async fn test_every_modal_opened_by_kind_closes_with_esc() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    for modal in ALL_MODALS {
        app.set_modal(modal);
        press(&mut app, KeyCode::Esc).await;
        assert_eq!(app.modal(), None, "{:?}", modal);
    }
}

/// Modals opened the way the user opens them (state initialised by the
/// real open path), at every size
#[tokio::test]
async fn test_modals_opened_by_keys_render_at_all_sizes() {
    let server = two_collections();
    // (keys that open the modal, the modal)
    let openers: Vec<(Vec<(KeyCode, KeyModifiers)>, Modal)> = vec![
        (
            vec![(KeyCode::Char('/'), KeyModifiers::NONE)],
            Modal::Search,
        ),
        (
            vec![(KeyCode::Char('a'), KeyModifiers::NONE)],
            Modal::Actions,
        ),
        (vec![(KeyCode::Char('?'), KeyModifiers::NONE)], Modal::Help),
        (
            vec![(KeyCode::Char('f'), KeyModifiers::NONE)],
            Modal::Filter,
        ),
        (
            vec![(KeyCode::Char('i'), KeyModifiers::NONE)],
            Modal::Insert,
        ),
        (
            vec![
                (KeyCode::Tab, KeyModifiers::NONE),
                (KeyCode::Char('e'), KeyModifiers::NONE),
            ],
            Modal::Insert,
        ),
        (
            vec![
                (KeyCode::Tab, KeyModifiers::NONE),
                (KeyCode::Char('d'), KeyModifiers::NONE),
            ],
            Modal::Confirm,
        ),
        (
            vec![(KeyCode::Char('D'), KeyModifiers::SHIFT)],
            Modal::Confirm,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('r'), KeyModifiers::NONE),
            ],
            Modal::Query,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('w'), KeyModifiers::NONE),
            ],
            Modal::Bulk,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('t'), KeyModifiers::NONE),
            ],
            Modal::Transaction,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('o'), KeyModifiers::NONE),
            ],
            Modal::Export,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('c'), KeyModifiers::NONE),
            ],
            Modal::NewCollection,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('x'), KeyModifiers::NONE),
            ],
            Modal::Index,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('s'), KeyModifiers::NONE),
            ],
            Modal::Script,
        ),
        (
            vec![
                (KeyCode::Char('a'), KeyModifiers::NONE),
                (KeyCode::Char('b'), KeyModifiers::NONE),
            ],
            Modal::Database,
        ),
        (
            vec![(KeyCode::Char('K'), KeyModifiers::SHIFT)],
            Modal::ApiKey,
        ),
        (vec![(KeyCode::Char('A'), KeyModifiers::SHIFT)], Modal::Acl),
        (
            vec![(KeyCode::Char('L'), KeyModifiers::SHIFT)],
            Modal::Listener,
        ),
        (
            vec![(KeyCode::Char('V'), KeyModifiers::SHIFT)],
            Modal::VectorSearch,
        ),
        (vec![(KeyCode::Char('E'), KeyModifiers::SHIFT)], Modal::Rag),
    ];

    for (keys, modal) in openers {
        let mut app = app_with_server(&server).await;
        for (code, modifiers) in &keys {
            press_with(&mut app, *code, *modifiers).await;
        }
        assert_eq!(app.modal(), Some(modal), "keys: {:?}", keys);
        for (width, height) in SIZES {
            render_to_string(&app, width, height);
        }
    }
}

// === Read-side responses: the server's real shapes (mcp-server/tests/golden/response_wire.txt) ===

/// `index_list` without `type`, as the server sends it (golden "all types")
const INDEX_LIST_ALL: &str = r#"{"btree_indexes":["users_age","users_bio_fts","users_city_age","users_email","users_id","users_name_fuzzy","users_vec_emb"],"fulltext_indexes":[{"name":"users_bio_fts","field":"bio","language":"hungarian","min_word_length":2,"accent_folding":true,"num_documents":3,"num_tokens":6}],"fuzzy_indexes":[{"name":"users_name_fuzzy","field":"name","algorithm":"jarowinkler","threshold":0.8,"num_entries":4}],"vector_indexes":[{"name":"users_vec_emb","field":"emb","dim":3,"metric":"dotproduct","max_vectors":100000,"vector_count":3,"cache_file":"users_vec_emb.hnsw","created_at":"2026-11-14T10:00:00Z","hnsw_params":{"m":16,"ef_construction":200,"ef_search":50}}],"summary":{"btree_count":7,"fulltext_count":1,"fuzzy_count":1,"vector_count":1,"total":10}}"#;

fn wire(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// The line of `screen` that contains `needle`
fn line_with<'a>(screen: &'a str, needle: &str) -> &'a str {
    screen
        .lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line with {needle:?} in:\n{screen}"))
}

#[tokio::test]
async fn test_explain_modal_shows_real_plan_fields() {
    let server = two_collections();
    server.respond(
        "explain",
        wire(
            r#"{"plan":{"chosenPlan":{"queryPlan":"IndexScan","indexUsed":"users_email","field":"email","stage":"FETCH_WITH_INDEX","indexType":"equality","searchKey":"String(\"bea@example.com\")","estimatedCost":"O(log n)"},"selectionReason":"Index users_email on field email (selectivity: 0.2500, method: uniform, est. rows: 1)","estimatedRows":33.333333333333336,"candidates":[],"candidateCount":1}}"#,
        ),
    );
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    assert_eq!(app.modal(), Some(Modal::Query));
    press_with(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL).await;

    assert_eq!(server.calls_to("explain").len(), 1);
    let screen = render_to_string(&app, 140, 45);
    assert!(
        line_with(&screen, &format!("{}:", t().label_plan())).contains("IndexScan"),
        "{screen}"
    );
    assert!(
        line_with(&screen, "Index:").contains("users_email"),
        "{screen}"
    );
    let rows_line = line_with(&screen, &format!("{}:", t().label_estimated_rows()));
    assert!(rows_line.contains("33"), "{screen}");
    assert!(!rows_line.contains("33.3"), "{screen}");
    assert!(
        line_with(&screen, &format!("{}:", t().label_stage())).contains("FETCH_WITH_INDEX"),
        "{screen}"
    );
    assert!(
        line_with(&screen, &format!("{}:", t().label_cost())).contains("O(log n)"),
        "{screen}"
    );
    assert!(!screen.contains("Unknown"), "{screen}");
}

/// A `db_stats` response as the server sends it
const DB_STATS: &str = r#"{"database":{"path":"/data/test.mlite","file_size_bytes":71483,"file_size":"69.81 KB"},"collections":[{"name":"users","document_count":4,"btree_index_count":7,"btree_indexes":["users_age","users_bio_fts","users_city_age","users_email","users_id","users_name_fuzzy","users_vec_emb"],"vector_index_count":1,"vector_indexes":[{"name":"users_vec_emb","field":"emb","dim":3,"metric":"dotproduct","vector_count":3}],"total_vectors":3}],"summary":{"collection_count":1,"total_documents":4,"total_btree_indexes":7,"total_vector_indexes":1,"total_vectors":3},"server":{"version":"1.0.0","protocol":"http","host":"127.0.0.1","port":8080,"require_api_key":true},"storage_wastage":{"file_size_bytes":71483,"file_size_mb":0,"estimated_live_bytes":0,"estimated_live_mb":0,"bloat_ratio":"infinity (never compacted)","total_writes":4,"total_live":4,"dead_writes":0}}"#;

#[tokio::test]
async fn test_server_info_shows_index_totals() {
    let server = two_collections();
    server.respond("db_stats", wire(DB_STATS));
    let mut app = app_with_server(&server).await;

    shift(&mut app, 'I').await;

    assert_eq!(app.modal(), Some(Modal::ServerInfo));
    let screen = render_to_string(&app, 140, 45);
    assert!(
        line_with(&screen, &format!("{}:", t().label_total_indexes())).contains('7'),
        "{screen}"
    );
    assert!(
        line_with(&screen, &format!("{}:", t().label_of_which_vector())).contains("1 (3 vektor)"),
        "{screen}"
    );
    assert!(
        line_with(&screen, &format!("{}:", t().label_server())).contains("http://127.0.0.1:8080"),
        "{screen}"
    );
}

#[tokio::test]
async fn test_index_list_shows_fuzzy_and_vector_indexes() {
    let server = two_collections();
    server.respond("index_list", wire(INDEX_LIST_ALL));
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('x')).await;

    assert_eq!(app.modal(), Some(Modal::Index));
    let screen = render_to_string(&app, 140, 45);
    let fuzzy = line_with(&screen, "users_name_fuzzy");
    assert!(fuzzy.contains("[FZ]"), "{fuzzy}");
    assert!(
        fuzzy.contains("name (jarowinkler, 0.8, 4 entries)"),
        "{fuzzy}"
    );
    let vector = line_with(&screen, "users_vec_emb");
    assert!(vector.contains("[VEC]"), "{vector}");
    assert!(vector.contains("emb (3d, dot_product, 3 vecs)"), "{vector}");
}

#[tokio::test]
async fn test_vector_index_list_shows_dim_and_metric() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // `index_list` with `type: vector`, as the server sends it (golden "vector")
    server.respond(
        "index_list",
        wire(
            r#"{"indexes":[{"name":"users_vec_emb","field":"emb","dim":3,"metric":"dotproduct","max_vectors":100000,"vector_count":3,"cache_file":"users_vec_emb.hnsw","created_at":"2026-11-14T10:00:00Z","hnsw_params":{"m":16,"ef_construction":200,"ef_search":50}}],"count":1}"#,
        ),
    );

    shift(&mut app, 'V').await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(
        app.vector_state_mut().unwrap().active_tab,
        VectorTab::ListIndexes
    );

    let screen = render_to_string(&app, 140, 45);
    let line = line_with(&screen, "users_vec_emb");
    assert!(
        line.contains("users_vec_emb | emb | dim:3 | dot_product | 3 vektor"),
        "{line}"
    );
}

// === Write-side responses: the server's real shapes (mcp-server/tests/golden/response_wire.txt) ===

/// Open the editor on the selected (first) document of "users", change nothing
async fn open_edit_of_first_user(app: &mut App) {
    if app.active_pane != Pane::Documents {
        press(app, KeyCode::Tab).await;
    }
    press(app, KeyCode::Char('e')).await;
    assert_eq!(app.modal(), Some(Modal::Insert));
    assert!(app.insert_state_mut().unwrap().is_edit_mode());
}

#[tokio::test]
async fn test_edit_reports_updated_unchanged_and_not_found() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    // A real change (built-in update_one)
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 100, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.status_message.as_deref(), Some("Dokumentum frissítve"));
    // Only the changed field is sent
    assert_eq!(
        server.calls_to("update_one"),
        vec![json!({"collection": "users", "filter": {"_id": 0},
                    "update": {"$set": {"n": 100}}, "upsert": false})]
    );

    // Saved without a change: nothing to send
    server.clear_calls();
    open_edit_of_first_user(&mut app).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.status_message.as_deref(),
        Some("Dokumentum változatlan (nincs módosítás)")
    );
    assert!(server.calls_to("update_one").is_empty());

    // Matched, not modified (golden "matched, not modified")
    server.respond(
        "update_one",
        wire(r#"{"matched_count":1,"modified_count":0}"#),
    );
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 7, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.status_message.as_deref(),
        Some("Dokumentum változatlan (nincs módosítás)")
    );

    // Deleted between the check and the update (golden "no match")
    server.respond(
        "update_one",
        wire(r#"{"matched_count":0,"modified_count":0}"#),
    );
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 8, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.status_message.as_deref(),
        Some("Dokumentum nem található")
    );
}

#[tokio::test]
async fn test_edit_unsets_removed_fields() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    // The first user is {"_id": 0, "n": 0, "even": true}: remove `even`
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 0}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("update_one"),
        vec![json!({"collection": "users", "filter": {"_id": 0},
                    "update": {"$unset": {"even": ""}},
                    "upsert": false})]
    );
}

#[tokio::test]
async fn test_edit_reports_a_failed_re_embed() {
    let server = two_collections();
    // golden "update_one / re-embedding fails": stored, vector stale
    server.respond(
        "update_one",
        wire(r#"{"matched_count":1,"modified_count":1,"auto_embed_error":"provider down"}"#),
    );
    let mut app = app_with_server(&server).await;
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 5, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let err = app.error_message.clone().unwrap_or_default();
    assert!(
        err.contains("újrabeágyazás") && err.contains("provider down"),
        "{err:?}"
    );
    assert_ne!(app.status_message.as_deref(), Some("Dokumentum frissítve"));
}

#[tokio::test]
async fn test_insert_reports_inserted_id_as_sent() {
    let server = two_collections();
    // golden "no _id": the server reports every `_id` as a string
    server.respond("insert_one", wire(r#"{"inserted_id":"31"}"#));
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('i')).await;
    assert_eq!(app.modal(), Some(Modal::Insert));
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;

    assert_eq!(server.calls_to("insert_one").len(), 1);
    assert_eq!(app.modal(), None);
    assert_eq!(
        app.status_message.as_deref(),
        Some("Dokumentum beszúrva, _id: 31")
    );
}

#[tokio::test]
async fn test_insert_into_fake_server_stores_the_document() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('i')).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": "k-1", "n": 7}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;

    assert_eq!(
        app.status_message.as_deref(),
        Some("Dokumentum beszúrva, _id: k-1")
    );
    assert_eq!(app.collections[0].doc_count, Some(31));
}

/// Actions -> x (index modal), then `n` (create form) with `field` typed in
async fn open_index_create_form(app: &mut App, field: &str) {
    press(app, KeyCode::Char('a')).await;
    press(app, KeyCode::Char('x')).await;
    assert_eq!(app.modal(), Some(Modal::Index));
    press(app, KeyCode::Char('n')).await;
    assert!(app.index_state_mut().unwrap().is_creating);
    type_text(app, field).await;
}

#[tokio::test]
async fn test_index_create_reports_the_server_index_name() {
    let server = two_collections();
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    // golden "btree single"
    server.respond(
        "index_create",
        wire(r#"{"index_name":"users_n","field":"n","unique":false,"sparse":false}"#),
    );
    let mut app = app_with_server(&server).await;

    open_index_create_form(&mut app, "n").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.index_state_mut().unwrap().error, None);
    assert_eq!(
        app.index_state_mut().unwrap().message.as_deref(),
        Some("Index: n létrehozva (users_n)")
    );
    assert_eq!(
        server.calls_to("index_create"),
        vec![json!({"type": "btree", "collection": "users", "field": "n",
                    "unique": false, "sparse": false})]
    );
}

/// Creating an index runs in the background (Enter again does not start a
/// second one), and afterwards the modal's list and the collection's index
/// count include the new index
#[tokio::test]
async fn test_index_create_runs_in_the_background_and_updates_the_list() {
    let server = two_collections();
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    server.respond(
        "index_create",
        wire(r#"{"index_name":"users_n","field":"n","unique":false,"sparse":false}"#),
    );
    let mut app = app_with_server(&server).await;
    open_index_create_form(&mut app, "n").await;
    server.respond(
        "index_list",
        index_list(vec!["users_id", "users_n"], vec![], vec![], vec![]),
    );

    let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, enter).await;
    assert!(app.tasks.is_busy());
    assert_eq!(
        app.index_state().unwrap().message.as_deref(),
        Some(t().creating_index())
    );
    crate::handlers::handle_key(&mut app, enter).await;
    app.settle().await;

    assert_eq!(server.calls_to("index_create").len(), 1);
    let state = app.index_state().unwrap();
    assert_eq!(state.error, None);
    assert_eq!(state.indexes, ["users_id", "users_n"]);
    let names: Vec<&str> = state
        .index_entries
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, ["users_id", "users_n"]);
    assert_eq!(app.collections[0].index_count, Some(2));
    assert_eq!(app.collection_indexes, ["users_id", "users_n"]);
}

/// Esc while an index is being created stops the request (its late answer
/// changes nothing) and keeps the form
#[tokio::test]
async fn test_index_create_is_stopped_by_esc() {
    let server = two_collections();
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_index_create_form(&mut app, "n").await;

    server.clear_calls();
    let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, enter).await;
    let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, esc).await;
    app.settle().await;
    // Stopped: the form stays, with nothing created
    assert!(!app.tasks.is_busy());
    let state = app.index_state().unwrap();
    assert!(state.is_creating);
    assert_eq!(state.message.as_deref(), Some(t().index_create_stopped()));
    // The list is reloaded from the server (the fake has no index)
    assert!(state.indexes.is_empty());
    assert_eq!(server.calls_to("index_list").len(), 1);
    // Without a request, Esc goes back as before
    press(&mut app, KeyCode::Esc).await;
    assert!(!app.index_state().unwrap().is_creating);
}

#[tokio::test]
async fn test_index_create_rejects_a_response_of_another_tool() {
    let server = two_collections();
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    // Not an `index_create` shape (an `index_drop` answer)
    server.respond(
        "index_create",
        wire(r#"{"success":true,"dropped":"users_n"}"#),
    );
    let mut app = app_with_server(&server).await;

    open_index_create_form(&mut app, "n").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.index_state_mut().unwrap().message, None);
    let error = app
        .index_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.contains("index_create"), "{error}");
}

#[tokio::test]
async fn test_vector_index_create_reports_name_or_rejects_bad_response() {
    use crate::state::vector::VectorTab;
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    shift(&mut app, 'V').await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(
        app.vector_state_mut().unwrap().active_tab,
        VectorTab::CreateIndex
    );
    type_text(&mut app, "emb").await;
    app.vector_state_mut().unwrap().dimension = 3;

    // A response without `index_name`: an error, not "Index '' created!"
    server.respond("index_create", wire(r#"{"success":true}"#));
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.vector_state_mut().unwrap().message, None);
    assert!(app.vector_state_mut().unwrap().error.is_some());

    // golden "vector defaults" shape, from the built-in answer
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'V').await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "emb").await;
    app.vector_state_mut().unwrap().dimension = 3;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.vector_state_mut().unwrap().error, None);
    assert_eq!(
        app.vector_state_mut().unwrap().message.as_deref(),
        Some("A(z) „users_vec_emb” index létrehozva")
    );
    assert_eq!(
        server.calls_to("index_create"),
        vec![
            json!({"type": "vector", "collection": "users", "field": "emb", "dim": 3,
                    "metric": "cosine", "max_vectors": 100000, "m": 16,
                    "ef_construction": 200, "ef_search": 50})
        ]
    );
}

#[tokio::test]
async fn test_index_analyze_and_collection_create_drop_use_built_ins() {
    let server = two_collections();
    server.respond(
        "index_stats",
        to_value(IndexStatsResponse::BTree(TypedIndexList::new(vec![]))).unwrap(),
    );
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('x')).await;
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(
        server.calls_to("index_stats_refresh"),
        vec![json!({"collection": "users"})]
    );
    assert_eq!(app.index_state_mut().unwrap().error, None);
    assert_eq!(
        app.index_state_mut().unwrap().message.as_deref(),
        Some(t().index_statistics_refreshed())
    );
    press(&mut app, KeyCode::Esc).await;

    app.open_new_collection();
    type_text(&mut app, "logs").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("collection_create"),
        vec![json!({"collection": "logs"})]
    );
    assert_eq!(
        app.status_message.as_deref(),
        Some("Kollekció létrehozva: logs")
    );
    assert_eq!(app.current_collection_name(), Some("logs"));
}

/// Renaming the selected collection (actions menu `n`): the entry keeps its
/// selection, filter and sort although its place in the sorted list changes
#[tokio::test]
async fn test_rename_collection_keeps_the_selection_and_filter() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    assert_eq!(app.current_collection_name(), Some("users"));
    app.active_filter = Some(json!({"n": {"$gte": 3}}));
    app.active_sort = Some(json!({"n": -1}));

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('n')).await;
    let Some(crate::app::OpenModal::NewCollection(state)) = app.open_modal() else {
        panic!("the rename dialog is not open");
    };
    assert_eq!(state.name.value(), "users");
    assert!(render_to_string(&app, 100, 30).contains("Kollekció átnevezése: users"));

    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "zusers").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("collection_rename"),
        vec![json!({"old_collection": "users", "new_collection": "zusers"})]
    );
    assert_eq!(app.modal(), None);
    assert_eq!(
        app.status_message.as_deref(),
        Some("Kollekció átnevezve: users → zusers")
    );
    // "visits" now sorts first: the selection followed the renamed entry
    let names: Vec<_> = app.collections.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["visits", "zusers"]);
    assert_eq!(app.current_collection_name(), Some("zusers"));
    assert_eq!(app.active_filter, Some(json!({"n": {"$gte": 3}})));
    assert_eq!(app.active_sort, Some(json!({"n": -1})));
}

/// A rename that cannot be done keeps the dialog open with the reason, and
/// the list as it was; the same name or an existing one is not sent
#[tokio::test]
async fn test_rename_collection_errors_stay_in_the_dialog() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    let rename_error = |app: &mut App| {
        let Some(crate::app::OpenModal::NewCollection(state)) = app.open_modal() else {
            panic!("the rename dialog is not open");
        };
        state.error.clone()
    };

    app.open_rename_collection();
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        rename_error(&mut app).as_deref(),
        Some(t().name_unchanged())
    );

    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "visits").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        rename_error(&mut app).as_deref(),
        Some(t().collection_exists())
    );
    assert!(server.calls_to("collection_rename").is_empty());

    server.fail(
        "collection_rename",
        "Cannot rename protected collection 'users'",
    );
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "people").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(server.calls_to("collection_rename").len(), 1);
    let error = rename_error(&mut app).unwrap();
    assert!(
        error.contains("Cannot rename protected collection"),
        "{error}"
    );
    assert!(error.starts_with("Átnevezés"), "{error}");
    assert_eq!(app.modal(), Some(Modal::NewCollection));
    assert_eq!(app.current_collection_name(), Some("users"));
}

/// A rename answered with an error that the server did carry out (a lost
/// answer, or a failed ACL/RAG move after it) is taken from the collection
/// list: the dialog closes on the renamed collection and the error is shown
#[tokio::test]
async fn test_rename_collection_error_after_a_done_rename_follows_the_server() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_rename_collection();
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "people").await;
    // The server renames, then answers with an error
    server.collections.lock().unwrap()[0].0 = "people".to_string();
    server.fail(
        "collection_rename",
        "Collection 'users' was renamed to 'people', but moving its ACL entries failed: x",
    );
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.modal(), None);
    assert_eq!(app.current_collection_name(), Some("people"));
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("moving its ACL entries failed"), "{error}");
}

/// The schema editor (actions menu `m`): opens with the collection's schema,
/// Ctrl+S saves it with `schema_set`, an empty text removes it
#[tokio::test]
async fn test_schema_editor_saves_and_removes_the_schema() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('m')).await;
    assert_eq!(app.modal(), Some(Modal::Schema));
    assert_eq!(app.schema_state_mut().unwrap().editor.text(), "");
    assert!(render_to_string(&app, 100, 30).contains("Séma: users"));

    crate::handlers::handle_paste(&mut app, r#"{"type": "object", "required": ["name"]}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let schema = json!({"type": "object", "required": ["name"]});
    assert_eq!(
        server.calls_to("schema_set"),
        vec![json!({"collection": "users", "schema": schema})]
    );
    assert_eq!(app.modal(), None);
    assert_eq!(app.status_message.as_deref(), Some("Séma mentve: users"));

    // Reopened: the stored schema, as pretty JSON
    app.open_schema_async().await;
    let text = app.schema_state_mut().unwrap().editor.text();
    assert_eq!(text, serde_json::to_string_pretty(&schema).unwrap());

    // An empty text removes it (no `schema` argument)
    app.schema_state_mut().unwrap().editor = crate::widgets::TextArea::new("");
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("schema_set"),
        vec![json!({"collection": "users"})]
    );
    assert_eq!(
        app.status_message.as_deref(),
        Some("Séma eltávolítva: users")
    );
    assert!(server.schemas.lock().unwrap().is_empty());
}

/// A schema another client changed since it was loaded is not overwritten
/// silently: the first save warns, the second overwrites; a collection
/// dropped meanwhile is not created again by the save
#[tokio::test]
async fn test_schema_editor_detects_a_concurrent_change() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_schema_async().await;
    crate::handlers::handle_paste(&mut app, r#"{"type": "object"}"#);

    server
        .schemas
        .lock()
        .unwrap()
        .insert("users".into(), json!({"type": "object", "required": ["x"]}));
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("schema_set").is_empty());
    assert_eq!(
        app.schema_state_mut().unwrap().notice.as_deref(),
        Some(t().schema_conflict())
    );
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("schema_set").len(), 1);
    assert_eq!(app.modal(), None);
    assert_eq!(
        server.schemas.lock().unwrap().get("users"),
        Some(&json!({"type": "object"}))
    );

    // Dropped while the editor was open: the save fails, nothing is sent
    app.open_schema_async().await;
    server.fail("schema_get", "Collection 'users' not found");
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("schema_set").is_empty());
    let error = app.schema_state_mut().unwrap().error.clone().unwrap();
    assert!(error.contains("not found"), "{error}");
}

/// Invalid JSON is not sent, a server refusal stays in the editor, unsaved
/// changes need a second Esc, and a failed load opens nothing
#[tokio::test]
async fn test_schema_editor_errors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_schema_async().await;

    crate::handlers::handle_paste(&mut app, "{");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let error = app.schema_state_mut().unwrap().error.clone().unwrap();
    assert!(error.starts_with("Hibás JSON"), "{error}");
    assert!(server.calls_to("schema_set").is_empty());

    app.schema_state_mut().unwrap().editor = crate::widgets::TextArea::new("\"x\"");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("schema_set").len(), 1);
    let error = app.schema_state_mut().unwrap().error.clone().unwrap();
    assert!(error.contains("Schema must be a JSON object"), "{error}");
    assert_eq!(app.modal(), Some(Modal::Schema));

    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), Some(Modal::Schema));
    assert_eq!(
        app.schema_state_mut().unwrap().notice.as_deref(),
        Some(t().unsaved_changes())
    );
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), None);

    server.fail("schema_get", "boom");
    app.open_schema_async().await;
    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("boom"), "{error}");
}

/// Ctrl+G turns the query builder into a pipeline editor: Ctrl+S runs
/// `aggregate`, Enter stays a newline, Ctrl+E (explain) is off, and each mode
/// keeps its own text
#[tokio::test]
async fn test_query_builder_runs_an_aggregate_pipeline() {
    let server = two_collections();
    // The server's shape (mcp-server/tests/golden/response_wire.txt)
    server.respond(
        "aggregate",
        wire(r#"{"results":[{"_id":null,"n":1},{"_id":"Győr","n":2}],"count":2}"#),
    );
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    let find_text = app.query_state_mut().unwrap().editor.text();

    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().aggregate_title()), "{screen}");
    assert!(!screen.contains("^E"), "{screen}");

    let pipeline = r#"[{"$group": {"_id": "$city", "n": {"$sum": 1}}}]"#;
    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new(pipeline);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("aggregate"),
        vec![
            json!({"collection": "users", "pipeline": [{"$group": {"_id": "$city", "n": {"$sum": 1}}}]})
        ]
    );
    let state = app.query_state_mut().unwrap();
    assert_eq!(state.total_count, 2);
    assert_eq!(state.results.as_ref().map(Vec::len), Some(2));
    assert_eq!(state.error, None);
    assert!(render_to_string(&app, 120, 36).contains("Győr"));

    // Enter edits the pipeline, it does not become the browser's filter
    server.clear_calls();
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Query));
    assert_eq!(
        app.query_state_mut().unwrap().editor.text().lines().count(),
        2
    );
    press_with(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("explain").is_empty());

    // Back to find: its text is still there, the pipeline waits
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    assert_eq!(app.query_state_mut().unwrap().editor.text(), find_text);
    assert!(render_to_string(&app, 120, 36).contains(t().query_title()));
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    assert!(app
        .query_state_mut()
        .unwrap()
        .editor
        .text()
        .contains("$group"));
}

/// A pipeline that is not JSON or not an array is not sent; a server refusal
/// stays in the modal
#[tokio::test]
async fn test_query_builder_aggregate_errors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;

    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new("[");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let error = app.query_state_mut().unwrap().error.clone().unwrap();
    assert!(error.starts_with("Hibás JSON"), "{error}");

    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new(r#"{"$match": {}}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.query_state_mut().unwrap().error.as_deref(),
        Some(t().pipeline_must_be_array())
    );
    assert!(server.calls_to("aggregate").is_empty());

    // A rerun that fails does not leave the previous results on screen
    server.respond("aggregate", wire(r#"{"results":[{"_id":1}],"count":1}"#));
    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new("[]");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.query_state_mut().unwrap().total_count, 1);
    server.fail("aggregate", "Unknown aggregation stage: $nope");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let state = app.query_state_mut().unwrap();
    assert_eq!((state.results.clone(), state.total_count), (None, 0));
    assert!(state.error.is_some());

    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new(r#"[{"$nope": 1}]"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("aggregate").len(), 3);
    assert_eq!(app.modal(), Some(Modal::Query));
    let error = app.query_state_mut().unwrap().error.clone().unwrap();
    assert!(error.contains("Unknown aggregation stage"), "{error}");
    assert_eq!(app.query_state_mut().unwrap().results, None);
}

/// A find rerun that fails does not leave the previous results on screen
#[tokio::test]
async fn test_failed_find_rerun_drops_the_old_results() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new("{}");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert!(app.query_state_mut().unwrap().total_count > 0);

    server.fail("find", "boom");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let state = app.query_state_mut().unwrap();
    assert_eq!((state.results.clone(), state.total_count), (None, 0));
    assert!(state.error.clone().unwrap().contains("boom"));
}

/// The template list follows the mode
#[tokio::test]
async fn test_query_templates_follow_the_mode() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(crate::state::QueryTemplate::GroupCount.name()),
        "{screen}"
    );
    press(&mut app, KeyCode::Esc).await;

    // A template replaces the pipeline, so the previous results go
    server.respond("aggregate", wire(r#"{"results":[{"_id":1}],"count":1}"#));
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.query_state_mut().unwrap().total_count, 1);
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Enter).await;
    let state = app.query_state_mut().unwrap();
    assert_eq!(state.editor.text(), crate::state::AGGREGATE_TEMPLATES[1].1);
    assert_eq!((state.results.clone(), state.total_count), (None, 0));
    assert!(state.parse_pipeline().is_ok());
}

/// Actions menu `u`: the distinct values of a field under the browser's
/// filter; one more than shown is asked for
#[tokio::test]
async fn test_distinct_values_follow_the_filter() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.active_filter = Some(json!({"even": true}));

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('u')).await;
    assert_eq!(app.modal(), Some(Modal::Distinct));
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("Egyedi értékek: users"), "{screen}");
    assert!(screen.contains(r#"Szűrő: {"even":true}"#), "{screen}");

    type_text(&mut app, "n").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("distinct"),
        vec![
            json!({"collection": "users", "field": "n", "query": {"even": true},
                    "limit": crate::state::DISTINCT_LIMIT + 1})
        ]
    );
    let state = app.distinct_state_mut().unwrap();
    let expected: Vec<_> = (0..30).step_by(2).map(|n| json!(n)).collect();
    assert_eq!(state.values, Some(expected));
    assert!(!state.more);
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("Találatok (15)"), "{screen}");
    assert!(screen.contains("28"), "{screen}");

    press(&mut app, KeyCode::Down).await;
    assert_eq!(app.distinct_state_mut().unwrap().selected, 1);

    // Another field drops the previous field's values
    press(&mut app, KeyCode::Backspace).await;
    assert_eq!(app.distinct_state_mut().unwrap().values, None);
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), None);

    // Without a filter: every document
    app.active_filter = None;
    app.open_distinct();
    assert!(render_to_string(&app, 100, 30).contains(t().distinct_no_filter()));
    type_text(&mut app, "n").await;
    server.clear_calls();
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(server.calls_to("distinct")[0]["query"], json!({}));
    assert_eq!(
        app.distinct_state_mut()
            .unwrap()
            .values
            .as_ref()
            .map(Vec::len),
        Some(30)
    );
}

/// An empty field is not sent; a server error replaces the previous values
#[tokio::test]
async fn test_distinct_errors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_distinct();

    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("distinct").is_empty());
    assert_eq!(
        app.distinct_state_mut().unwrap().error.as_deref(),
        Some(t().field_name_required())
    );

    type_text(&mut app, "  ").await;
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("distinct").is_empty());

    // Spaces around a name are part of it
    app.distinct_state_mut().unwrap().field = crate::widgets::TextInput::new(" n ");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(server.calls_to("distinct")[0]["field"], " n ");

    app.distinct_state_mut().unwrap().field = crate::widgets::TextInput::new("n");
    press(&mut app, KeyCode::Enter).await;
    assert!(app.distinct_state_mut().unwrap().values.is_some());
    server.fail("distinct", "Distinct values exceed the response limit");
    press(&mut app, KeyCode::Enter).await;
    let state = app.distinct_state_mut().unwrap();
    assert_eq!(state.values, None);
    assert!(state.error.clone().unwrap().contains("response limit"));
    assert_eq!(app.modal(), Some(Modal::Distinct));
}

// === Search tool group: the server's real shapes (mcp-server/tests/golden/response_wire.txt) ===

/// "docs": three documents with a `bio`, a `name`, a `title`, a `content` and
/// a 2-dimensional `emb`
fn search_docs() -> Arc<FakeServer> {
    FakeServer::new(vec![(
        "docs",
        vec![
            json!({"_id": 1, "name": "Anna", "bio": "Rust developer", "title": "Anna", "content": "Notes on Rust", "emb": [1.0, 0.0], "even": false}),
            json!({"_id": 2, "name": "Bela", "bio": "Python developer", "title": "Bela", "content": "Notes on Python", "emb": [0.6, 0.8], "even": true}),
            json!({"_id": 3, "name": "Cili", "bio": "Gardener", "title": "Cili", "content": "Tomatoes", "emb": [0.0, 1.0], "even": false}),
        ],
    )])
}

/// The fulltext modal open on "users" over the `bio` and `name` fields, as
/// the open path leaves it
fn open_fulltext_modal(app: &mut App) {
    app.open_modal = Some(crate::app::OpenModal::Fulltext(
        crate::app::FulltextState::new("users".into(), vec!["bio".into(), "name".into()]),
    ));
}

/// A `fulltext_search` answer with `count` hits, as the server sends it
fn fulltext_hits(count: usize) -> serde_json::Value {
    let results: Vec<String> = (0..count)
        .map(|i| {
            format!(
                r#"{{"_id":{i},"bio":"Rust developer {i}","_score":{}.5,"_matched_tokens":["rust"]}}"#,
                count - i
            )
        })
        .collect();
    wire(&format!(
        r#"{{"results":[{}],"count":{count},"match_scope":"chunk"}}"#,
        results.join(",")
    ))
}

#[tokio::test]
async fn test_fulltext_fields_come_from_the_index_field_not_its_name() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // A fulltext index whose name does not follow `{collection}_{field}_fts`
    server.respond(
        "index_list",
        fulltext_index_list(&[("legacy_body_index", "body"), ("users_bio_fts", "bio")]),
    );

    shift(&mut app, 'F').await;

    assert_eq!(
        app.modal(),
        Some(Modal::Fulltext),
        "{:?}",
        app.error_message
    );
    assert_eq!(
        app.fulltext_state_mut().unwrap().indexed_fields,
        ["body", "bio"]
    );
    assert_eq!(app.fulltext_state_mut().unwrap().field, "body");
    assert_eq!(
        server.calls_to("index_list").last().unwrap()["type"],
        "fulltext"
    );
}

/// A search runs in the background: the modal draws meanwhile, and a modal
/// closed before the answer came does not get it when reopened
#[tokio::test]
async fn test_a_search_of_a_closed_modal_is_dropped() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.respond(
        "index_list",
        fulltext_index_list(&[("users_bio_fts", "bio")]),
    );
    server.respond("fulltext_search", fulltext_hits(1));
    shift(&mut app, 'F').await;
    type_text(&mut app, "rust").await;

    // Enter without waiting: the search runs, the modal shows it loading
    let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, enter).await;
    assert!(app.fulltext_state().unwrap().loading);
    assert!(app.tasks.is_busy());

    // Closed and reopened before the answer: the new modal stays empty
    app.close_modal();
    shift(&mut app, 'F').await;
    app.settle().await;
    assert!(app.fulltext_state().unwrap().results.is_empty());
    assert!(!app.fulltext_state().unwrap().loading);

    // Waited for, the answer is shown
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.fulltext_state().unwrap().results.len(), 1);
}

#[tokio::test]
async fn test_fulltext_open_shows_why_the_index_listing_failed() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.fail("index_list", "connection reset by peer");

    shift(&mut app, 'F').await;

    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("connection reset by peer"), "{error}");
    assert!(!error.contains("Nincs fulltext index"), "{error}");

    // An empty listing is "no index"
    server.respond("index_list", fulltext_index_list(&[]));
    shift(&mut app, 'F').await;
    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("Nincs fulltext index"), "{error}");
}

#[tokio::test]
async fn test_fulltext_tab_drops_the_previous_fields_results() {
    let server = two_collections();
    server.respond("fulltext_search", fulltext_hits(2));
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.fulltext_state_mut().unwrap().results.len(), 2);
    press(&mut app, KeyCode::Down).await;

    press(&mut app, KeyCode::Tab).await;

    assert_eq!(app.fulltext_state_mut().unwrap().field, "name");
    assert!(app.fulltext_state_mut().unwrap().results.is_empty());
    assert_eq!(app.fulltext_state_mut().unwrap().selected_result, 0);
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(t().results_title(0, false).trim()),
        "{screen}"
    );
    assert!(!screen.contains("Rust developer"), "{screen}");
}

#[tokio::test]
async fn test_fulltext_tab_with_a_single_field_keeps_the_results() {
    let server = two_collections();
    server.respond("fulltext_search", fulltext_hits(2));
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Fulltext(
        crate::app::FulltextState::new("users".into(), vec!["bio".into()]),
    ));
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Down).await;

    // The field does not change: its hits still belong to it
    press(&mut app, KeyCode::Tab).await;

    assert_eq!(app.fulltext_state_mut().unwrap().field, "bio");
    assert_eq!(app.fulltext_state_mut().unwrap().results.len(), 2);
    assert_eq!(app.fulltext_state_mut().unwrap().selected_result, 1);
}

#[tokio::test]
async fn test_fulltext_search_keeps_a_documents_own_highlights_field() {
    let server = two_collections();
    // golden "fulltext_search / own _highlights, no highlight": the TUI
    // searches without highlight, the document's own `_highlights` is no snippet
    server.respond(
        "fulltext_search",
        wire(
            r#"{"results":[{"_highlights":5,"_id":1,"bio":"Rust developer","_score":1.3862943611198906,"_matched_tokens":["rust"]},{"_id":2,"bio":"Rust tester","_score":0.5,"_matched_tokens":["rust"]}],"count":2,"match_scope":"chunk"}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.fulltext_state_mut().unwrap().error, None);
    assert_eq!(app.fulltext_state_mut().unwrap().results.len(), 2);
    let hit = &app.fulltext_state_mut().unwrap().results[0];
    assert_eq!(hit.highlights, None);
    assert_eq!(hit.document["_highlights"], 5);
}

#[tokio::test]
async fn test_fulltext_full_page_says_more_may_exist() {
    let server = two_collections();
    server.respond("fulltext_search", fulltext_hits(50));
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(server.calls_to("fulltext_search")[0]["limit"], 50);
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(t().results_title(50, true).trim()),
        "{screen}"
    );

    // Fewer hits than the limit: every match is shown
    server.respond("fulltext_search", fulltext_hits(3));
    press(&mut app, KeyCode::Enter).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(t().results_title(3, false).trim()),
        "{screen}"
    );
    assert!(
        line_with(&screen, "Rust developer 0").contains("3.50"),
        "{screen}"
    );
}

#[tokio::test]
async fn test_fulltext_search_through_the_fake_server() {
    let server = search_docs();
    let mut app = app_with_server(&server).await;
    server.respond(
        "index_list",
        fulltext_index_list(&[("docs_bio_fts", "bio")]),
    );
    shift(&mut app, 'F').await;
    type_text(&mut app, "developer").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.fulltext_state_mut().unwrap().error, None);
    assert_eq!(app.fulltext_state_mut().unwrap().results.len(), 2);
    assert_eq!(
        app.fulltext_state_mut().unwrap().results[0].document["name"],
        "Anna"
    );
    let screen = render_to_string(&app, 120, 36);
    assert!(
        line_with(&screen, r#"name: "Anna", bio: "Rust developer""#).contains("1.00"),
        "{screen}"
    );
}

/// Open the RAG modal on the selected collection (search tab, query focused)
async fn open_rag_search(app: &mut App) {
    shift(app, 'E').await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert_eq!(app.rag_state_mut().unwrap().active_tab, RagTab::Search);
}

#[tokio::test]
async fn test_rag_search_has_no_dead_mode_or_rrf_k_controls() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;

    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains(" Korlát "), "{screen}");
    assert!(!screen.contains("RRF K"), "{screen}");
    assert!(!screen.contains(" Mód "), "{screen}");

    // Tab: query → limit → filter → query
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.rag_state_mut().unwrap().search_focus, 1);
    press(&mut app, KeyCode::Up).await;
    assert_eq!(app.rag_state_mut().unwrap().search_limit, 11);
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.rag_state_mut().unwrap().search_focus, 2);
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.rag_state_mut().unwrap().search_focus, 0);

    // The search sends only what `search` takes
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;
    let calls = server.calls_to("search");
    assert_eq!(
        calls,
        [
            json!({"collection": "users", "query": "rust", "limit": 11, "format": "structured", "debug": false})
        ]
    );
}

/// A `search` answer with one document that left documents and passages out
fn trimmed_search_response() -> serde_json::Value {
    wire(
        r#"{"verdict":"unknown","documents":[{"doc_id":"b00","title":"Needles","relevance":0.04920634920634921,"passages":[{"text":"needle filler filler"}]}],"count":1,"trimmed":true,"dropped_due_to_budget":2,"dropped_empty_documents":1}"#,
    )
}

#[tokio::test]
async fn test_rag_search_reports_trimmed_and_dropped_results() {
    let server = two_collections();
    server.respond("search", trimmed_search_response());
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;

    let message = app
        .rag_state_mut()
        .unwrap()
        .message
        .clone()
        .unwrap_or_default();
    assert_eq!(message, t().search_summary(1, 2, 1, true));
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains("Találatok (1, rövidítve)"), "{screen}");
    assert!(
        line_with(&screen, "[Needles] needle filler filler").contains("0.0492"),
        "{screen}"
    );
}

/// A `search` answer in the context-block shape (not asked for): a
/// translated error, no results
#[tokio::test]
async fn test_rag_search_context_block_answer_is_a_translated_error() {
    let server = two_collections();
    server.respond(
        "search",
        wire(r#"{"verdict":"unknown","context":"some context","count":0,"trimmed":false}"#),
    );
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        app.rag_state_mut().unwrap().error.as_deref(),
        Some(t().unexpected_search_response())
    );
    assert!(app.rag_state_mut().unwrap().search_results.is_empty());
}

#[tokio::test]
async fn test_rag_search_complete_results_through_the_fake_server() {
    let server = search_docs();
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "developer").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.rag_state_mut().unwrap().error, None);
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some(t().search_summary(2, 0, 0, false).as_str())
    );
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains("Találatok (2)"), "{screen}");
    assert!(
        line_with(&screen, "[Anna] Notes on Rust").contains("0.5000"),
        "{screen}"
    );
    assert!(
        line_with(&screen, "[Bela] Notes on Python").contains("0.3333"),
        "{screen}"
    );
}

#[tokio::test]
async fn test_rag_search_rejects_a_malformed_response() {
    let server = two_collections();
    server.respond("search", trimmed_search_response());
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "x").await;
    press(&mut app, KeyCode::Enter).await;
    // A successful, trimmed search first
    assert_eq!(app.rag_state_mut().unwrap().search_results.len(), 1);
    assert!(app.rag_state_mut().unwrap().search_incomplete());

    // `relevance` missing: never defaulted to 0
    server.respond(
        "search",
        wire(
            r#"{"verdict":"unknown","documents":[{"doc_id":"d1","passages":[{"text":"x"}]}],"count":1,"trimmed":false}"#,
        ),
    );
    press(&mut app, KeyCode::Enter).await;

    let error = app
        .rag_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.contains("relevance"), "{error}");
    // Nothing of the previous search is left next to the error
    assert!(app.rag_state_mut().unwrap().search_results.is_empty());
    assert!(!app.rag_state_mut().unwrap().search_trimmed);
    assert_eq!(app.rag_state_mut().unwrap().search_dropped_due_to_budget, 0);
    assert_eq!(app.rag_state_mut().unwrap().search_dropped_empty, 0);
    assert_eq!(app.rag_state_mut().unwrap().selected_result, 0);
    assert_eq!(app.rag_state_mut().unwrap().message, None);
    let screen = render_to_string(&app, 140, 45);
    assert!(!screen.contains("trimmed"), "{screen}");
    assert!(!screen.contains("Needles"), "{screen}");
}

/// The vector modal on "docs", the vector `[1.0, 0.0]` typed in
async fn open_vector_search(app: &mut App) {
    shift(app, 'V').await;
    assert_eq!(app.modal(), Some(Modal::VectorSearch));
    app.vector_state_mut().unwrap().search_field = "emb".into();
    type_text(app, "[1.0, 0.0]").await;
}

#[tokio::test]
async fn test_vector_search_shows_scores_in_order() {
    let server = search_docs();
    let mut app = app_with_server(&server).await;
    open_vector_search(&mut app).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.vector_state_mut().unwrap().error, None);
    assert_eq!(
        app.vector_state_mut().unwrap().message.as_deref(),
        Some("3 találat")
    );
    let scores: Vec<Option<f64>> = app
        .vector_state_mut()
        .unwrap()
        .results
        .iter()
        .map(|r| r.score)
        .collect();
    assert_eq!(scores, [Some(1.0), Some(0.6), Some(0.0)]);
    let screen = render_to_string(&app, 140, 45);
    assert!(line_with(&screen, "id:2").contains("0.6000"), "{screen}");
}

#[tokio::test]
async fn test_vector_search_parses_the_projected_score_first_shape() {
    let server = search_docs();
    // golden "vector_search / include projection": `_score` first
    server.respond(
        "vector_search",
        wire(
            r#"{"results":[{"_score":0.9999931454658508,"_id":5,"title":"Gardening"},{"_score":0.9999492168426514,"_id":1,"title":"Rust Handbook"}],"count":2}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_vector_search(&mut app).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.vector_state_mut().unwrap().results.len(), 2);
    assert_eq!(
        app.vector_state_mut().unwrap().results[0].score,
        Some(0.9999931454658508)
    );
    assert_eq!(
        app.vector_state_mut().unwrap().results[1].document["_id"],
        1
    );
}

#[tokio::test]
async fn test_vector_search_shows_an_unavailable_score() {
    let server = search_docs();
    // golden "vector_search / own _score, include projection": the document's
    // own `_score` wins; a NaN score is sent as `null`
    server.respond(
        "vector_search",
        wire(
            r#"{"results":[{"_score":"own","_id":2,"heading":"Clash Two"},{"_score":0.9778023958206177,"_id":3,"heading":"Other"},{"_id":1,"heading":"Clash","_score":null}],"count":3}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_vector_search(&mut app).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(app.vector_state_mut().unwrap().error, None);
    let scores: Vec<Option<f64>> = app
        .vector_state_mut()
        .unwrap()
        .results
        .iter()
        .map(|r| r.score)
        .collect();
    assert_eq!(scores, [None, Some(0.9778023958206177), None]);
    assert_eq!(
        app.vector_state_mut().unwrap().results[0].document["_score"],
        "own"
    );
    let screen = render_to_string(&app, 140, 45);
    assert!(line_with(&screen, "id:2").contains("n/a"), "{screen}");
    assert!(line_with(&screen, "id:3").contains("0.9778"), "{screen}");
    assert!(line_with(&screen, "id:1").contains("n/a"), "{screen}");
}

#[tokio::test]
async fn test_vector_search_filter_is_applied_to_typed_hits() {
    let server = search_docs();
    let mut app = app_with_server(&server).await;
    open_vector_search(&mut app).await;
    app.vector_state_mut().unwrap().k = 1;
    app.vector_state_mut().unwrap().filter_input = r#"{"even": false}"#.into();
    press(&mut app, KeyCode::Enter).await;

    // A wider pool is asked for, then filtered and cut to `k`
    assert_eq!(server.calls_to("vector_search")[0]["limit"], 5);
    let ids: Vec<_> = app
        .vector_state()
        .unwrap()
        .results
        .iter()
        .map(|r| r.document["_id"].clone())
        .collect();
    assert_eq!(ids, [json!(1)]);

    // An operator filter is refused, not silently ignored
    app.vector_state_mut().unwrap().filter_input = r#"{"emb": {"$exists": true}}"#.into();
    press(&mut app, KeyCode::Enter).await;
    let error = app
        .vector_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.contains("only equality matches"), "{error}");
}

/// Shift+E, then BackTab `n` times (Tab is text input on Search)
async fn open_rag_tab(app: &mut App, back_tabs: usize, tab: RagTab) {
    shift(app, 'E').await;
    for _ in 0..back_tabs {
        press_with(app, KeyCode::BackTab, KeyModifiers::SHIFT).await;
    }
    assert_eq!(app.rag_state_mut().unwrap().active_tab, tab);
}

/// `rag_collection_stats` of "users": 6 chunks of 4 documents, provider `length`
fn rag_stats() -> serde_json::Value {
    to_value(RagCollectionStatsResponse {
        collection: "users".to_string(),
        rag_enabled: true,
        config: Some(RagConfigView {
            embedding_field: "embedding".to_string(),
            text_field: "content".to_string(),
            text_fields: vec!["content".to_string()],
            provider: "length".to_string(),
            language: "none".to_string(),
            dimension: 2,
            created_at: "2026-11-14T10:00:00Z".to_string(),
        }),
        stats: RagStats {
            chunk_count: 6,
            source_document_count: 4,
            vector_indexes: vec![],
            fulltext_indexes: vec![],
        },
        provider_info: None,
    })
    .unwrap()
}

/// The counts are read from the nested `stats` and the provider from
/// `config` (before: from the top level, "0 chunks | ?" and "0 source docs")
#[tokio::test]
async fn test_rag_collections_tab_shows_the_nested_stats() {
    let server = two_collections();
    server.respond("rag_collection_stats", rag_stats());
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 3, RagTab::Collections).await;

    press(&mut app, KeyCode::Char('r')).await;
    assert_eq!(
        server.calls_to("rag_collection_stats"),
        vec![json!({"collection": "users"})]
    );
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("users | 6 darab | 4 dokumentum | length"),
        "{screen}"
    );

    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some("users: 6 darab, 4 forrásdokumentum")
    );
}

/// The import reports what the server stored, and a failed import does not
/// leave the previous result on screen
#[tokio::test]
async fn test_rag_import_reports_the_stored_chunks() {
    let server = two_collections();
    server.respond(
        "rag_document_import",
        to_value(RagDocumentImportResponse::Imported(RagImported {
            success: true,
            collection: "users".to_string(),
            doc_id: "d1".to_string(),
            chunks_created: 3,
            chunks_replaced: 1,
            dimension: 2,
            provider: "length".to_string(),
            language_ignored: false,
        }))
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 4, RagTab::Import).await;
    type_text(&mut app, "Hello").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("rag_document_import"),
        vec![
            json!({"collection": "users", "content": "Hello", "chunk_size": 1000,
            "overlap": 100, "mode": "auto", "if_exists": "replace", "language": "none"})
        ]
    );
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some("Importálva: „d1”, 3 darab létrehozva, 1 lecserélve")
    );
    assert!(app.rag_state_mut().unwrap().import_result.is_some());

    server.fail("rag_document_import", "Embedding failed");
    press(&mut app, KeyCode::Enter).await;
    assert!(app.rag_state_mut().unwrap().import_result.is_none());
    assert!(app
        .rag_state()
        .unwrap()
        .error
        .as_deref()
        .is_some_and(|e| e.contains("Embedding failed")));
}

/// appends, as chosen) and attaches metadata to every chunk
#[tokio::test]
async fn test_rag_import_sends_doc_id_if_exists_and_metadata() {
    let server = two_collections();
    server.respond(
        "rag_document_import",
        to_value(RagDocumentImportResponse::Imported(RagImported {
            success: true,
            collection: "users".to_string(),
            doc_id: "manual-7".to_string(),
            chunks_created: 1,
            chunks_replaced: 0,
            dimension: 2,
            provider: "length".to_string(),
            language_ignored: false,
        }))
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 4, RagTab::Import).await;
    type_text(&mut app, "Hello").await;
    for _ in 0..5 {
        press(&mut app, KeyCode::Tab).await;
    }
    type_text(&mut app, "manual-7").await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, r#"{"customer": "ACME"}"#).await;
    let screen = render_to_string(&app, 140, 45);
    assert!(
        screen.contains("skip") && screen.contains("manual-7"),
        "{screen}"
    );
    press(&mut app, KeyCode::Enter).await;
    app.settle().await;
    assert_eq!(
        server.calls_to("rag_document_import"),
        vec![json!({"collection": "users", "content": "Hello",
            "metadata": {"customer": "ACME"}, "doc_id": "manual-7",
            "chunk_size": 1000, "overlap": 100, "mode": "auto",
            "if_exists": "skip", "language": "none"})]
    );
}

/// The collection form sets the extra searched and context fields, and
/// offers the server's embedding providers
#[tokio::test]
async fn test_rag_collection_create_sends_text_and_context_fields() {
    let server = two_collections();
    server.respond(
        "embed_models_list",
        to_value(EmbedModelsListResponse {
            models: vec![model_info("length"), model_info("ollama")],
            count: 2,
            default_provider: "ollama".to_string(),
        })
        .unwrap(),
    );
    server.respond(
        "rag_collection_create",
        to_value(RagCollectionCreateResponse {
            success: true,
            collection: "kb".to_string(),
            config: RagCreatedConfig {
                embedding_field: "embedding".to_string(),
                text_field: "content".to_string(),
                text_fields: vec![
                    "content".to_string(),
                    "title".to_string(),
                    "customer".to_string(),
                ],
                context_fields: vec!["customer".to_string()],
                provider: "length".to_string(),
                language: "hungarian".to_string(),
                dimension: 2,
            },
            indexes: RagCreatedIndexes {
                collection_created: true,
                vector_created: true,
                fulltext_created: 3,
            },
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 3, RagTab::Collections).await;
    press(&mut app, KeyCode::Char('c')).await;
    type_text(&mut app, "kb").await;
    for _ in 0..3 {
        press(&mut app, KeyCode::Tab).await;
    }
    // ollama → the next of the server's providers (wraps to "length")
    press(&mut app, KeyCode::Char(' ')).await;
    assert_eq!(app.rag_state_mut().unwrap().create_provider, "length");
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "title, customer").await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "customer").await;
    press(&mut app, KeyCode::Enter).await;
    app.settle().await;
    assert_eq!(
        server.calls_to("rag_collection_create"),
        vec![json!({"collection": "kb", "embedding_field": "embedding",
            "text_field": "content", "text_fields": ["title", "customer"],
            "context_fields": ["customer"], "provider": "length",
            "language": "hungarian"})]
    );
}

/// While a modal's request runs, no confirm dialog opens over it (the
/// request's answer would find no modal, leaving it loading)
#[tokio::test]
async fn test_no_confirm_opens_over_a_running_request() {
    use crate::state::vector::VectorTab;
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.respond(
        "index_list",
        to_value(IndexListResponse::Vector(TypedIndexList::new(vec![
            vector_index("users_emb_vec", "emb", VectorMetric::Cosine),
        ])))
        .unwrap(),
    );
    shift(&mut app, 'V').await;
    assert_eq!(app.modal(), Some(Modal::VectorSearch));
    app.vector_state_mut().unwrap().active_tab = VectorTab::CreateIndex;
    type_text(&mut app, "emb2").await;
    app.vector_state_mut().unwrap().dimension = 3;
    let key = |code| crossterm::event::KeyEvent::new(code, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, key(KeyCode::Enter)).await;
    assert!(app.tasks.writing());

    // `d` on the index list while the creation runs: no dialog
    app.vector_state_mut().unwrap().active_tab = VectorTab::ListIndexes;
    crate::handlers::handle_key(&mut app, key(KeyCode::Char('d'))).await;
    assert_eq!(app.modal(), Some(Modal::VectorSearch));

    // The creation's answer reaches the modal
    app.settle().await;
    let state = app.vector_state().unwrap();
    assert!(!state.is_loading);
    assert_eq!(state.error, None);
    assert!(state.message.is_some());
    assert!(server.calls_to("index_drop").is_empty());
}

/// A RAG import runs in the background; Esc stops it and keeps the modal
#[tokio::test]
async fn test_rag_import_runs_in_the_background_and_esc_stops_it() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 4, RagTab::Import).await;
    type_text(&mut app, "Hello").await;

    let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, enter).await;
    assert!(app.tasks.is_busy());
    assert!(app.rag_state().unwrap().is_loading);

    let esc = crossterm::event::KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, esc).await;
    app.settle().await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    let state = app.rag_state().unwrap();
    assert!(!state.is_loading);
    assert!(state.import_result.is_none());
    assert_eq!(state.message.as_deref(), Some(t().request_stopped()));
}

/// A search started while an import runs does not stop the import, and a
/// write started while a search runs stops the search
#[test]
fn test_a_modal_write_is_not_replaced_by_a_read() {
    use crate::runtime::{Slot, Tasks};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut tasks = Tasks::default();
        tasks.spawn(Slot::Modal, std::future::pending());
        tasks.spawn_write(std::future::pending());
        assert!(!tasks.is_running(Slot::Modal));
        assert!(tasks.writing());
        assert!(tasks.modal_busy());
        tasks.cancel_modal();
        assert!(!tasks.modal_busy());
    });
}

/// In the RAG modal, a search while an import runs is not started
#[tokio::test]
async fn test_rag_search_does_not_stop_a_running_import() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 4, RagTab::Import).await;
    type_text(&mut app, "Hello").await;
    let enter = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::handlers::handle_key(&mut app, enter).await;
    assert!(app.tasks.writing());

    app.rag_state_mut().unwrap().active_tab = RagTab::Search;
    app.rag_state_mut()
        .unwrap()
        .search_query
        .set_value("q".to_string());
    crate::handlers::handle_key(&mut app, enter).await;
    app.settle().await;
    assert_eq!(server.calls_to("rag_document_import").len(), 1);
    assert!(server.calls_to("search").is_empty());
}

/// Creating a RAG collection says what already existed
#[tokio::test]
async fn test_rag_create_reports_existing_indexes() {
    let server = two_collections();
    server.respond(
        "rag_collection_create",
        to_value(RagCollectionCreateResponse {
            success: true,
            collection: "kb".to_string(),
            config: RagCreatedConfig {
                embedding_field: "embedding".to_string(),
                text_field: "content".to_string(),
                text_fields: vec!["content".to_string()],
                context_fields: vec![],
                provider: "ollama".to_string(),
                language: "hungarian".to_string(),
                dimension: 768,
            },
            indexes: RagCreatedIndexes {
                collection_created: true,
                vector_created: false,
                fulltext_created: 0,
            },
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 3, RagTab::Collections).await;
    press(&mut app, KeyCode::Char('c')).await;
    type_text(&mut app, "kb").await;
    press(&mut app, KeyCode::Enter).await;
    // The server offers only `length`: the untouched form sends that, not an
    // `ollama` it would refuse
    assert_eq!(
        server.calls_to("rag_collection_create"),
        vec![json!({"collection": "kb", "embedding_field": "embedding",
            "text_field": "content", "provider": "length", "language": "hungarian"})]
    );
    assert_eq!(
        app.rag_state_mut().unwrap().message.as_deref(),
        Some("A(z) „kb” RAG-kollekció kész: vektorindex már létezett, 0 fulltext index létrehozva (768 dimenzió, ollama)")
    );
}

/// The ACL list: a deleted ACL that did not exist is reported (the TUI read
/// `success`, always true, so "not found" never showed), and the list is
/// reloaded after a delete
#[tokio::test]
async fn test_acl_delete_reports_a_missing_acl() {
    let server = two_collections();
    server.respond(
        "acl_list",
        json!({"rules": [{"_id": 1, "collection": "users", "rules": [{
            "principal": {"type": "apikey", "value": "abc"},
            "permissions": {"read": true, "write": false, "admin": false}}]}],
            "count": 1, "note": "Built-in rules (_system.* protection) are not shown here"}),
    );
    server.respond(
        "acl_delete",
        json!({"success": true, "collection": "users", "deleted": false,
            "note": "No custom ACL found for this collection."}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'A').await;
    assert_eq!(app.modal(), Some(Modal::Acl));
    assert_eq!(app.acl_state_mut().unwrap().acls.len(), 1);

    server.clear_calls();
    app.acl_state_mut().unwrap().start_delete();
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        app.acl_state_mut().unwrap().error.as_deref(),
        Some("Az ACL nem található")
    );
    // The stale row is reloaded
    assert_eq!(server.calls_to("acl_list").len(), 1);
}

/// Shift+P on a collection without a custom ACL opens an empty editor
#[tokio::test]
async fn test_shift_p_without_a_stored_acl_opens_an_empty_editor() {
    let server = two_collections();
    server.respond(
        "acl_get",
        json!({"collection": "users", "rules": null,
            "note": "No custom ACL for this collection. Default rules apply."}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'P').await;
    assert_eq!(app.modal(), Some(Modal::Acl));
    assert_eq!(app.acl_state_mut().unwrap().edit_collection, "users");
    assert!(app.acl_state_mut().unwrap().edit_rules.is_empty());
}

/// The editor writes the server's whole rule model: an `anyone` principal
/// (no value field), a deny rule (no permission), and permission boxes that
/// follow the hierarchy (admin ticks write and read)
#[tokio::test]
async fn test_acl_editor_saves_anyone_deny_and_implied_permissions() {
    let server = two_collections();
    server.respond(
        "acl_list",
        json!({"rules": [], "count": 0, "note": "No custom ACL rules defined."}),
    );
    server.respond(
        "acl_set",
        json!({"success": true, "collection": "users", "rules_count": 2,
            "note": "ACL updated and live config reloaded."}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'A').await;
    app.acl_state_mut().unwrap().start_edit("users".to_string());

    // anyone, read switched off: a deny rule
    press(&mut app, KeyCode::Char('n')).await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(
        app.acl_state_mut().unwrap().edit_field,
        crate::modals::acl::EditField::PermRead
    );
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Enter).await;

    // interface:internal with admin only ticked
    press(&mut app, KeyCode::Char('n')).await;
    for _ in 0..4 {
        press(&mut app, KeyCode::Tab).await;
    }
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Enter).await;
    let screen = render_to_string(&app, 120, 40);
    assert!(screen.contains("anyone"), "{}", screen);

    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("acl_set"),
        vec![json!({"collection": "users", "rules": [
            {"principal": "anyone:", "permissions": "none"},
            {"principal": "interface:internal", "permissions": "read,write,admin"}
        ]})]
    );
}

/// A listener created over an existing one is reported as replaced, with the
/// server's note (a restart applies it); the list is reloaded
#[tokio::test]
async fn test_listener_create_reports_replace_and_restart() {
    let server = two_collections();
    let listeners = json!({"listeners": [{"_id": "web", "bind": "127.0.0.1:9090",
        "tls": false, "enabled": true}], "count": 1, "collection": "_system.listeners",
        "note": "Changes require server restart to take effect"});
    server.respond("listener_list", listeners);
    server.respond(
        "listener_create",
        json!({"success": true, "id": "web", "bind": "127.0.0.1:9091", "tls": false,
            "action": "updated", "note": "Restart server for changes to take effect"}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'L').await;
    assert_eq!(app.modal(), Some(Modal::Listener));
    assert_eq!(app.listener_state_mut().unwrap().listeners.len(), 1);
    assert_eq!(
        app.listener_state_mut().unwrap().listeners[0].bind,
        "127.0.0.1:9090"
    );

    app.listener_state_mut().unwrap().mode = crate::modals::listener::ListenerModalMode::Add;
    app.listener_state_mut().unwrap().add_id.set_value("web");
    app.listener_state_mut()
        .unwrap()
        .add_bind
        .set_value("127.0.0.1:9091");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("listener_create"),
        vec![json!({"id": "web", "bind": "127.0.0.1:9091", "tls": false})]
    );
    assert_eq!(
        app.listener_state_mut().unwrap().success.as_deref(),
        Some("A(z) „web” listener lecserélve. Restart server for changes to take effect")
    );
    assert_eq!(server.calls_to("listener_list").len(), 2);
}

/// A TLS listener is created with its certificate, key and description; a
/// TLS form without a certificate is refused before the server (which would
/// refuse it too)
#[tokio::test]
async fn test_listener_create_sends_tls_paths_and_description() {
    let server = two_collections();
    server.respond(
        "listener_list",
        json!({"listeners": [], "count": 0, "collection": "_system.listeners",
            "note": "Changes require server restart to take effect"}),
    );
    server.respond(
        "listener_create",
        json!({"success": true, "id": "secure", "bind": "0.0.0.0:8443", "tls": true,
            "action": "created", "note": "Restart server for changes to take effect"}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'L').await;
    press(&mut app, KeyCode::Char('n')).await;
    type_text(&mut app, "secure").await;
    press(&mut app, KeyCode::Tab).await;
    app.listener_state_mut()
        .unwrap()
        .add_bind
        .set_value("0.0.0.0:8443");
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;

    // TLS on, no certificate yet: refused here
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("listener_create").is_empty());
    assert_eq!(
        app.listener_state_mut().unwrap().error.as_deref(),
        Some(t().cert_path_required())
    );

    // The certificate and key fields follow the TLS switch
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "/etc/tls/cert.pem").await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "/etc/tls/key.pem").await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "LAN, TLS").await;
    let screen = render_to_string(&app, 120, 50);
    assert!(screen.contains(t().label_cert_path()), "{}", screen);
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("listener_create"),
        vec![json!({"id": "secure", "bind": "0.0.0.0:8443", "tls": true,
            "cert_path": "/etc/tls/cert.pem", "key_path": "/etc/tls/key.pem",
            "description": "LAN, TLS"})]
    );
    assert!(server.calls_to("listener_disable").is_empty());
}

/// Enter opens the selected listener with every stored field; saving a
/// disabled one keeps it disabled (`listener_create` stores it enabled)
#[tokio::test]
async fn test_listener_edit_keeps_fields_and_disabled_state() {
    let server = two_collections();
    server.respond(
        "listener_list",
        json!({"listeners": [{"_id": "secure", "bind": "0.0.0.0:8443", "tls": true,
            "cert_path": "/c.pem", "key_path": "/k.pem", "enabled": false,
            "description": "LAN"}],
            "count": 1, "collection": "_system.listeners",
            "note": "Changes require server restart to take effect"}),
    );
    server.respond(
        "listener_create",
        json!({"success": true, "id": "secure", "bind": "0.0.0.0:9443", "tls": true,
            "action": "updated", "note": "Restart server for changes to take effect"}),
    );
    server.respond(
        "listener_disable",
        json!({"success": true, "id": "secure", "disabled": true,
            "note": "Listener disabled. Restart server for changes to take effect."}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'L').await;
    let screen = render_to_string(&app, 120, 40);
    assert!(
        screen.contains("/c.pem") && screen.contains("LAN"),
        "{}",
        screen
    );

    press(&mut app, KeyCode::Enter).await;
    let state = app.listener_state_mut().unwrap();
    assert_eq!(state.add_id.value(), "secure");
    assert_eq!(state.add_key_path.value(), "/k.pem");
    assert_eq!(state.add_description.value(), "LAN");
    // The id is not a field of the edit form: it opens on the address
    assert_eq!(state.add_field, crate::modals::listener::AddField::Bind);
    for _ in 0.."4443".len() {
        press(&mut app, KeyCode::Backspace).await;
    }
    type_text(&mut app, "9443").await;
    assert_eq!(
        app.listener_state_mut().unwrap().add_bind.value(),
        "0.0.0.0:9443"
    );
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("listener_create"),
        vec![json!({"id": "secure", "bind": "0.0.0.0:9443", "tls": true,
            "cert_path": "/c.pem", "key_path": "/k.pem", "description": "LAN"})]
    );
    assert_eq!(
        server.calls_to("listener_disable"),
        vec![json!({"id": "secure"})]
    );
    let success = app.listener_state_mut().unwrap().success.clone();
    assert!(
        success
            .as_deref()
            .is_some_and(|s| s.ends_with(t().listener_kept_disabled())),
        "{:?}",
        success
    );
}

/// A failed reload after a listener change is reported, not ignored
#[tokio::test]
async fn test_listener_disable_reports_a_failed_reload() {
    let server = two_collections();
    server.respond(
        "listener_list",
        json!({"listeners": [{"_id": "web", "bind": "127.0.0.1:9090",
            "tls": false, "enabled": true}], "count": 1, "collection": "_system.listeners",
            "note": "Changes require server restart to take effect"}),
    );
    server.respond(
        "listener_disable",
        json!({"success": true, "id": "web", "disabled": true,
            "note": "Listener disabled. Restart server for changes to take effect."}),
    );
    let mut app = app_with_server(&server).await;
    app.connection_type = ConnectionType::Localhost;
    shift(&mut app, 'L').await;
    server.fail("listener_list", "gone");
    app.listener_state_mut().unwrap().mode = crate::modals::listener::ListenerModalMode::Confirm;
    app.listener_state_mut().unwrap().confirm_action =
        Some(crate::modals::listener::ListenerAction::Disable);
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("listener_disable"),
        vec![json!({"id": "web"})]
    );
    assert!(
        app.listener_state_mut()
            .unwrap()
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with("„web”: Listener disabled.")
                && e.contains("A lista újratöltése sikertelen")
                && e.contains("gone")),
        "{:?}",
        app.listener_state_mut().unwrap().error
    );
}

#[tokio::test]
async fn test_script_run_shows_the_servers_result_logs_and_time() {
    let server = two_collections();
    server.respond(
        "script_exec",
        json!({"success": true, "result": 10, "logs": ["hi"], "execution_time_ms": 4242}),
    );
    let mut app = app_with_server(&server).await;
    app.open_script_modal();
    app.script_state_mut()
        .unwrap()
        .editor
        .set_text("print(\"hi\"); 10");

    app.run_script_async().await;

    let result = app.script_state_mut().unwrap().result.clone().unwrap();
    assert!(result.success);
    assert_eq!(result.result, json!(10));
    assert_eq!(result.logs, vec!["hi".to_string()]);
    // The script's own run time on the server, not the round trip
    assert_eq!(result.execution_time_ms, 4242);
    assert_eq!(
        server.calls_to("script_exec"),
        vec![json!({"code": "print(\"hi\"); 10"})]
    );
}

#[tokio::test]
async fn test_script_list_with_a_malformed_entry_is_an_error_not_a_guess() {
    let server = two_collections();
    // No version: the list used to show it as v1
    server.respond(
        "script_list",
        json!({"scripts": [{"name": "cleanup"}], "count": 1}),
    );
    let mut app = app_with_server(&server).await;
    app.open_script_modal();

    app.load_scripts_async().await;

    assert!(app.script_state_mut().unwrap().scripts.is_empty());
    let error = app
        .script_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(
        error.contains(&t().failed(Op::LoadScripts, &"")),
        "{}",
        error
    );
}

#[tokio::test]
async fn test_api_key_revoke_reports_a_failed_list_reload() {
    use crate::modals::api_key::{ApiKeyInfo, ApiKeyModalMode, ConfirmAction};

    let server = two_collections();
    server.respond(
        "admin_apikey_revoke",
        json!({"success": true, "id": 7, "status": "revoked"}),
    );
    server.fail("admin_apikey_list", "list failed");
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::ApiKey(
        crate::modals::api_key::ApiKeyState::new(),
    ));
    app.api_key_state_mut().unwrap().admin_key = Some("adm".to_string());
    app.api_key_state_mut().unwrap().is_localhost = true;
    app.api_key_state_mut().unwrap().set_keys(vec![ApiKeyInfo {
        id: 7,
        name: "ci".to_string(),
        key_preview: "ib_abc...wxyz".to_string(),
        created_at: "2026-11-15T10:00:00Z".to_string(),
        enabled: true,
    }]);
    app.api_key_state_mut().unwrap().mode = ApiKeyModalMode::Confirm;
    app.api_key_state_mut().unwrap().confirm_action = Some(ConfirmAction::Revoke);

    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(
        server.calls_to("admin_apikey_revoke"),
        vec![json!({"id": 7, "admin_key": "adm"})]
    );
    // The revoke happened; the stale list is not silently kept as current
    let error = app
        .api_key_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap_or_default();
    assert!(error.contains("A(z) „ci” kulcs visszavonva"), "{}", error);
    assert!(error.contains("list failed"), "{}", error);
}

#[tokio::test]
async fn test_api_key_revoke_of_a_missing_key_says_so() {
    use crate::modals::api_key::{ApiKeyInfo, ApiKeyModalMode, ConfirmAction};

    let server = two_collections();
    server.respond(
        "admin_apikey_revoke",
        json!({"success": false, "id": 7, "error": "API key not found"}),
    );
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::ApiKey(
        crate::modals::api_key::ApiKeyState::new(),
    ));
    app.api_key_state_mut().unwrap().admin_key = Some("adm".to_string());
    app.api_key_state_mut().unwrap().is_localhost = true;
    app.api_key_state_mut().unwrap().set_keys(vec![ApiKeyInfo {
        id: 7,
        name: "ci".to_string(),
        key_preview: "***".to_string(),
        created_at: String::new(),
        enabled: true,
    }]);
    app.api_key_state_mut().unwrap().mode = ApiKeyModalMode::Confirm;
    app.api_key_state_mut().unwrap().confirm_action = Some(ConfirmAction::Revoke);

    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(
        app.api_key_state_mut().unwrap().error.as_deref(),
        Some("A kulcs nem található")
    );
    assert_eq!(app.api_key_state_mut().unwrap().mode, ApiKeyModalMode::List);
    assert!(server.calls_to("admin_apikey_list").is_empty());
}

// === Text inputs (shared TextInput widget) ===

/// Ctrl chords edit the field (readline) instead of typing their letter:
/// Ctrl+U used to type a "u" into the path
#[tokio::test]
async fn test_database_path_takes_readline_keys() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_database_modal_with_path(&mut app, "/data/old.mlite").await;

    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).await;
    assert_eq!(app.database_state_mut().unwrap().path.value(), "");
    type_text(&mut app, "/data/new.mlite").await;
    press_with(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Right).await;
    press_with(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL).await;
    assert_eq!(app.database_state_mut().unwrap().path.value(), "/");
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    assert_eq!(app.database_state_mut().unwrap().path.value(), "");
}

/// The field shows the text as typed, with the terminal's cursor at the
/// insertion point - no "|" drawn into the text
#[tokio::test]
async fn test_new_collection_name_uses_the_terminal_cursor() {
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;
    use ratatui::Terminal;

    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_new_collection();
    type_text(&mut app, "users2").await;
    press(&mut app, KeyCode::Left).await;

    let screen = render_to_string(&app, 100, 30);
    let line = screen
        .lines()
        .find(|l| l.contains(&format!("{}:", t().label_name())))
        .unwrap_or_default()
        .to_string();
    assert!(
        line.contains(&format!("{}: users2", t().label_name())),
        "{}",
        line
    );
    assert!(!line.contains('|'), "{}", line);

    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| crate::ui::render_ui(frame, &app))
        .unwrap();
    let y = screen
        .lines()
        .position(|l| l.contains(&format!("{}:", t().label_name())))
        .unwrap() as u16;
    // Columns, not bytes: the frame's border characters are multi-byte
    let x = line[..line.find("users2").unwrap()].chars().count() as u16 + 5;
    assert_eq!(terminal.get_cursor_position().unwrap(), Position::new(x, y));
}

/// The export path is edited where the cursor is: it used to take characters
/// only at its end, the arrows did nothing
#[tokio::test]
async fn test_export_path_is_edited_at_the_cursor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('o')).await;
    assert_eq!(app.modal(), Some(Modal::Export));

    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "out/").await;
    press(&mut app, KeyCode::End).await;
    for _ in 0..5 {
        press(&mut app, KeyCode::Left).await;
    }
    type_text(&mut app, "-2026").await;

    assert_eq!(
        app.export_state().unwrap().file_path.value(),
        "out/users-2026.json"
    );
    // The format switch still replaces the extension of the edited path
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(
        app.export_state().unwrap().file_path.value(),
        "out/users-2026.csv"
    );
}

/// The index field name is edited at the cursor and re-parsed on each change
#[tokio::test]
async fn test_index_fields_are_edited_at_the_cursor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Index(
        crate::state::index::IndexState::new("users".to_string(), vec![]),
    ));
    app.index_state_mut().unwrap().start_create();
    app.index_state_mut().unwrap().toggle_compound();

    type_text(&mut app, "city").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "country,").await;

    assert_eq!(
        app.index_state_mut().unwrap().field_input.value(),
        "country,city"
    );
    assert_eq!(
        app.index_state_mut().unwrap().get_fields(),
        vec!["country", "city"]
    );
    press_with(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL).await;
    assert_eq!(app.index_state_mut().unwrap().get_fields(), vec!["country"]);
    // Off the field (Tab), space toggles the checkboxes and types nothing
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    assert!(!app.index_state_mut().unwrap().is_compound);
    assert_eq!(
        app.index_state_mut().unwrap().field_input.value(),
        "country,"
    );
}

/// Ctrl+J / Ctrl+K stay the result keys of the fulltext modal (not the
/// input's Ctrl+K); Home moves in the query, which it used to ignore
#[tokio::test]
async fn test_fulltext_query_keeps_its_result_keys() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.respond(
        "index_list",
        fulltext_index_list(&[("users_bio_fts", "bio")]),
    );
    shift(&mut app, 'F').await;
    type_text(&mut app, "rust").await;

    press_with(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL).await;
    assert_eq!(app.fulltext_state_mut().unwrap().query.value(), "rust");
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "async ").await;
    assert_eq!(
        app.fulltext_state_mut().unwrap().query.value(),
        "async rust"
    );
}

/// The API key modal with admin key `adm`, one listed key, local or not
async fn api_key_modal(server: &std::sync::Arc<FakeServer>, local: bool) -> App {
    use crate::modals::api_key::ApiKeyInfo;
    let mut app = app_with_server(server).await;
    app.open_modal = Some(crate::app::OpenModal::ApiKey(
        crate::modals::api_key::ApiKeyState::new(),
    ));
    let state = app.api_key_state_mut().unwrap();
    state.admin_key = Some("adm".to_string());
    state.is_localhost = local;
    state.set_keys(vec![ApiKeyInfo {
        id: 7,
        name: "ci".to_string(),
        key_preview: "***".to_string(),
        created_at: String::new(),
        enabled: true,
    }]);
    server.clear_calls();
    app
}

/// Over a non-loopback connection the admin key is never sent: `n`, `r`
/// and `d` do nothing, and neither a create nor a revoke reaches the
/// server (they only checked that an admin key was set)
#[tokio::test]
async fn test_admin_key_is_not_sent_to_a_remote_server() {
    use crate::modals::api_key::{ApiKeyModalMode, ConfirmAction};

    let server = two_collections();
    let mut app = api_key_modal(&server, false).await;
    for key in ['n', 'r', 'd'] {
        press(&mut app, KeyCode::Char(key)).await;
        assert_eq!(
            app.api_key_state_mut().unwrap().mode,
            ApiKeyModalMode::List,
            "{key}"
        );
    }

    app.api_key_state_mut().unwrap().mode = ApiKeyModalMode::Create;
    type_text(&mut app, "ci").await;
    press(&mut app, KeyCode::Enter).await;
    app.api_key_state_mut().unwrap().mode = ApiKeyModalMode::Confirm;
    app.api_key_state_mut().unwrap().confirm_action = Some(ConfirmAction::Revoke);
    press(&mut app, KeyCode::Char('y')).await;

    assert!(
        server
            .calls()
            .iter()
            .all(|(_, args)| args.get("admin_key").is_none()),
        "{:?}",
        server.calls()
    );
}

/// Locally the new key is created with the admin key and shown once in
/// the modal; the message names no file (it was also written to
/// `new_key.txt`, where it outlived the session)
#[tokio::test]
async fn test_local_api_key_create_shows_the_key_without_a_file() {
    use crate::modals::api_key::ApiKeyModalMode;

    let server = two_collections();
    server.respond(
        "admin_apikey_create",
        json!({"success": true, "id": 8, "key": "sk-new-31f0", "name": "ci2",
               "created_at": "2026-12-20T10:00:00Z", "note": "Save this key now"}),
    );
    server.respond(
        "admin_apikey_list",
        json!({"success": true, "keys": [], "count": 0}),
    );
    let mut app = api_key_modal(&server, true).await;
    press(&mut app, KeyCode::Char('n')).await;
    assert_eq!(
        app.api_key_state_mut().unwrap().mode,
        ApiKeyModalMode::Create
    );
    type_text(&mut app, "ci2").await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("admin_apikey_create"),
        vec![json!({"name": "ci2", "admin_key": "adm"})]
    );
    let state = app.api_key_state_mut().unwrap();
    assert_eq!(state.new_key.as_deref(), Some("sk-new-31f0"));
    assert_eq!(
        state.success.as_deref(),
        Some("A(z) „ci2” API-kulcs létrehozva")
    );
}

/// The API key name is edited at the cursor (it took characters only at its end)
#[tokio::test]
async fn test_api_key_name_is_edited_at_the_cursor() {
    use crate::modals::api_key::ApiKeyModalMode;

    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::ApiKey(
        crate::modals::api_key::ApiKeyState::new(),
    ));
    app.api_key_state_mut().unwrap().mode = ApiKeyModalMode::Create;

    type_text(&mut app, "runner").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "ci-").await;

    assert_eq!(app.api_key_state_mut().unwrap().input.value(), "ci-runner");
}

/// The ACL principal value takes the readline keys; the rule follows it
#[tokio::test]
async fn test_acl_principal_value_takes_readline_keys() {
    use crate::modals::acl::{AclModalMode, EditField};

    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Acl(
        crate::modals::acl::AclState::new(),
    ));
    app.acl_state_mut().unwrap().mode = AclModalMode::Edit;
    app.acl_state_mut().unwrap().start_add_rule();
    app.acl_state_mut().unwrap().edit_field = EditField::PrincipalValue;
    assert_eq!(
        app.acl_state_mut().unwrap().principal_input.value(),
        "internal"
    );

    // Ctrl+U used to type a "u" after "internal"
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "localhost").await;

    assert_eq!(
        app.acl_state_mut().unwrap().current_rule.principal_value,
        "localhost"
    );
    // A new rule starts from the default value again
    app.acl_state_mut().unwrap().confirm_add_rule();
    app.acl_state_mut().unwrap().start_add_rule();
    assert_eq!(
        app.acl_state_mut().unwrap().principal_input.value(),
        "internal"
    );
}

/// The listener id is edited at the cursor
#[tokio::test]
async fn test_listener_id_is_edited_at_the_cursor() {
    use crate::modals::listener::{AddField, ListenerModalMode};

    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Listener(
        crate::modals::listener::ListenerState::new(),
    ));
    app.listener_state_mut().unwrap().mode = ListenerModalMode::Add;
    app.listener_state_mut().unwrap().add_field = AddField::Id;

    type_text(&mut app, "web").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "public-").await;

    assert_eq!(
        app.listener_state_mut().unwrap().add_id.value(),
        "public-web"
    );
}

/// The query vector is edited at the cursor: a long vector no longer has to
/// be retyped from its end
#[tokio::test]
async fn test_vector_input_is_edited_at_the_cursor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Vector(
        crate::state::vector::VectorSearchState::new("users".to_string()),
    ));

    type_text(&mut app, "[1,3]").await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Left).await;
    type_text(&mut app, "2,").await;

    assert_eq!(
        app.vector_state_mut().unwrap().vector_input.value(),
        "[1,2,3]"
    );
    assert_eq!(
        app.vector_state_mut().unwrap().parse_vector(),
        Ok(vec![1.0, 2.0, 3.0])
    );
}

/// The script name, tag and params fields edit at the cursor: Home and the
/// readline keys used to be ignored or typed as letters
#[tokio::test]
async fn test_script_fields_are_edited_at_the_cursor() {
    let server = two_collections();
    server.respond("script_list", json!({"scripts": [], "count": 0}));
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('s')).await;
    press(&mut app, KeyCode::Char('n')).await;
    assert_eq!(app.script_state_mut().unwrap().mode, ScriptMode::New);

    type_text(&mut app, "etl").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "daily-").await;
    assert_eq!(app.script_state_mut().unwrap().name.value(), "daily-etl");
    assert!(app.script_state_mut().unwrap().dirty);

    // Params: Ctrl+W deletes the word before the cursor
    app.script_state_mut().unwrap().focus = crate::app::ScriptFocus::Params;
    press(&mut app, KeyCode::End).await;
    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).await;
    assert_eq!(app.script_state_mut().unwrap().params_input.value(), "");
    type_text(&mut app, "{\"n\": 1}").await;
    assert_eq!(
        app.script_state_mut().unwrap().params_input.value(),
        "{\"n\": 1}"
    );
}

/// The filter's field and value inputs edit at the cursor; Left / Right still
/// pick the operator and the sort field
#[tokio::test]
async fn test_filter_inputs_are_edited_at_the_cursor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.filter_state.reset_inputs();
    app.set_modal(Modal::Filter);

    type_text(&mut app, "ge").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "a").await;
    assert_eq!(app.filter_state.field_input.value(), "age");
    press(&mut app, KeyCode::Delete).await;
    assert_eq!(app.filter_state.field_input.value(), "ae");
    press_with(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "ge").await;
    assert_eq!(app.filter_state.field_input.value(), "age");

    // Operator: Right picks the next one, it does not touch the inputs
    app.filter_state.focus = crate::app::FilterFocus::Operator;
    press(&mut app, KeyCode::Right).await;
    assert_eq!(app.filter_state.operator_idx, 1);
    assert_eq!(app.filter_state.field_input.value(), "age");

    app.filter_state.focus = crate::app::FilterFocus::Value;
    type_text(&mut app, "30").await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Left).await;
    type_text(&mut app, "1").await;
    assert_eq!(app.filter_state.value_input.value(), "130");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.filter_state.filters.len(), 1);
    assert_eq!(app.filter_state.filters[0].field, "age");
    assert_eq!(app.filter_state.filters[0].value, "130");
}

/// The RAG modal's single-line inputs edit at the cursor; an edit clears the
/// error
#[tokio::test]
async fn test_rag_inputs_are_edited_at_the_cursor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 0, RagTab::Search).await;

    type_text(&mut app, "kiraly").await;
    press(&mut app, KeyCode::Home).await;
    type_text(&mut app, "a ").await;
    press(&mut app, KeyCode::End).await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Delete).await;
    assert_eq!(app.rag_state_mut().unwrap().search_query.value(), "a kiral");

    // Create form: Ctrl+W clears the default field name, the error goes
    app.rag_state_mut().unwrap().active_tab = RagTab::Collections;
    press(&mut app, KeyCode::Char('c')).await;
    assert!(app.rag_state_mut().unwrap().creating);
    press(&mut app, KeyCode::Tab).await;
    app.rag_state_mut().unwrap().error = Some("old".to_string());
    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "vec").await;
    assert_eq!(
        app.rag_state_mut().unwrap().create_embedding_field.value(),
        "vec"
    );
    assert_eq!(app.rag_state_mut().unwrap().error, None);
    // Space still toggles the provider, it is not typed
    app.rag_state_mut()
        .unwrap()
        .set_models(vec![model_info("length"), model_info("ollama")], "length");
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    let provider = app.rag_state_mut().unwrap().create_provider.clone();
    press(&mut app, KeyCode::Char(' ')).await;
    assert_ne!(app.rag_state_mut().unwrap().create_provider, provider);
}

/// The multi-line editors share one widget: Delete, End and the readline
/// keys work in the document editor too, and an edit clears its error
#[tokio::test]
async fn test_document_editor_keys() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text("{\"a\": 1x}");
    app.insert_state_mut().unwrap().error = Some("JSON hiba".to_string());
    press(&mut app, KeyCode::End).await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Delete).await;
    assert_eq!(app.insert_state_mut().unwrap().editor.text(), "{\"a\": 1}");
    assert_eq!(app.insert_state_mut().unwrap().error, None);
    press(&mut app, KeyCode::Home).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        app.insert_state_mut().unwrap().editor.text(),
        "\n{\"a\": 1}"
    );
    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.insert_state_mut().unwrap().editor.text(),
        "\n{\"a\": 1}",
        "nothing before the cursor on its line"
    );
    press(&mut app, KeyCode::Backspace).await;
    assert_eq!(app.insert_state_mut().unwrap().editor.text(), "{\"a\": 1}");
    assert_eq!(app.modal(), Some(Modal::Insert));
}

/// A paste goes into the document editor in one piece: its line breaks are
/// lines, not Enter presses, and the cursor ends after it
#[tokio::test]
async fn test_paste_into_the_document_editor() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut().unwrap().editor.set_text("{}");
    app.insert_state_mut().unwrap().editor.move_to(0, 1);
    crate::handlers::handle_paste(&mut app, "\r\n  \"a\": 1,\r\n  \"b\": 2\r\n");
    assert_eq!(
        app.insert_state_mut().unwrap().editor.text(),
        "{\n  \"a\": 1,\n  \"b\": 2\n}"
    );
    assert_eq!(app.insert_state_mut().unwrap().editor.cursor(), (3, 0));
    assert_eq!(app.modal(), Some(Modal::Insert));
    assert!(server.calls_to("update_one").is_empty());
}

/// A single-line input takes a paste as one line: the RAG query is not run
/// by the pasted line break
#[tokio::test]
async fn test_paste_into_a_single_line_input_is_one_line() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 0, RagTab::Search).await;
    crate::handlers::handle_paste(&mut app, "first line\nsecond");
    assert_eq!(
        app.rag_state_mut().unwrap().search_query.value(),
        "first line second"
    );
    assert!(server.calls_to("search").is_empty());

    // The new collection name keeps only the characters it accepts
    app.close_modal();
    app.open_new_collection();
    crate::handlers::handle_paste(&mut app, "my coll/ection-1\n");
    let Some(crate::app::OpenModal::NewCollection(state)) = app.open_modal() else {
        panic!("the new collection modal is not open");
    };
    assert_eq!(state.name.value(), "mycollection-1");
}

/// Pasted text is never taken as commands: without a focused input (or
/// without a modal) it is dropped
#[tokio::test]
async fn test_paste_without_a_focused_input_is_dropped() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // No modal: "q" would quit, "d" would delete
    crate::handlers::handle_paste(&mut app, "qd");
    assert!(!app.should_quit);
    assert_eq!(app.modal(), None);

    // Filter modal, operator focus: nothing changes
    app.filter_state.reset_inputs();
    app.set_modal(Modal::Filter);
    app.filter_state.focus = crate::app::FilterFocus::Operator;
    crate::handlers::handle_paste(&mut app, "age");
    assert_eq!(app.filter_state.field_input.value(), "");
    assert_eq!(app.filter_state.value_input.value(), "");
    app.filter_state.focus = crate::app::FilterFocus::Field;
    crate::handlers::handle_paste(&mut app, "age");
    assert_eq!(app.filter_state.field_input.value(), "age");
}

/// A number field takes the digits of a paste
#[tokio::test]
async fn test_paste_into_a_number_field() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_tab(&mut app, 0, RagTab::Search).await;
    app.rag_state_mut().unwrap().active_tab = RagTab::Import;
    app.rag_state_mut().unwrap().import_form_field = 2;
    app.rag_state_mut().unwrap().import_chunk_size = 0;
    crate::handlers::handle_paste(&mut app, "1 500\n");
    assert_eq!(app.rag_state_mut().unwrap().import_chunk_size, 1500);
    // Typed digits use the same rule, and no longer overflow
    for _ in 0..30 {
        press(&mut app, KeyCode::Char('9')).await;
    }
    assert_eq!(app.rag_state_mut().unwrap().import_chunk_size, usize::MAX);
}

/// The API key, ACL and listener modals own their state: closing one drops
/// it, so a reopened modal starts from a fresh state (no stale error)
#[tokio::test]
async fn test_admin_modals_state_lives_with_the_open_modal() {
    let server = two_collections();
    server.fail("acl_list", "acl failed");
    server.fail("listener_list", "listener failed");
    let mut app = app_with_server(&server).await;

    crate::handlers::global::run_action(&mut app, crate::keymap::Action::AclRules).await;
    assert!(app.acl_state().unwrap().error.is_some());
    app.close_modal();
    assert!(app.acl_state().is_none());

    crate::handlers::global::run_action(&mut app, crate::keymap::Action::Listeners).await;
    assert!(app.listener_state().unwrap().error.is_some());
    assert!(app.acl_state().is_none());
    app.close_modal();
    assert!(app.listener_state().is_none());

    crate::handlers::global::run_action(&mut app, crate::keymap::Action::ApiKeys).await;
    assert!(app.api_key_state().unwrap().error.is_none());
    app.close_modal();
    assert!(app.api_key_state().is_none());
}

/// Books like on the screenshots: an accented key, a long title, short
/// columns beside it
fn books() -> Arc<FakeServer> {
    let book = |id: i64, cim: &str, ev: i64| {
        json!({"_id": id, "elérhető": true, "címkék": ["a", "b"],
               "szerző": {"név": "X", "ország": "Y"}, "év": ev, "cím": cim})
    };
    FakeServer::new(vec![(
        "könyvek",
        vec![
            book(1, "Az ember tragédiája", 1861),
            book(2, "Egri csillagok", 1899),
            book(3, "A Pál utcai fiúk", 1906),
        ],
    )])
}

/// The title column is not cut while the short columns leave room for it
/// (all columns had one width, and the spaces between them were not
/// counted, so the table squeezed every column further)
#[tokio::test]
async fn test_a_long_column_gets_the_room_the_short_ones_leave() {
    let server = books();
    let app = app_with_server(&server).await;
    // Narrow: the title takes what the short values leave (it got 5)
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("Egri csillag…"), "{screen}");
    assert!(screen.contains("1899"), "{screen}");
    // Wide enough: whole titles, and the headers widened with the room left
    let screen = render_to_string(&app, 160, 36);
    assert!(screen.contains("Egri csillagok"), "{screen}");
    assert!(screen.contains("Az ember tragédiája"), "{screen}");
    assert!(screen.contains("címkék"), "{screen}");
}

/// The detail pane keeps `: true,` as it is (it printed `:true ,`)
#[tokio::test]
async fn test_detail_pane_keeps_the_spacing_of_literals() {
    let server = books();
    let app = app_with_server(&server).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(r#""elérhető": true,"#), "{screen}");
}

/// A document of 60 short fields (`f00`..`f59`, 63 lines): taller than the
/// detail pane
fn long_document() -> Value {
    let mut doc = serde_json::Map::new();
    doc.insert("_id".into(), json!(1));
    for i in 0..60 {
        doc.insert(format!("f{i:02}"), json!(i));
    }
    Value::Object(doc)
}

/// The detail pane focused on the first document of `docs`, drawn once
/// (the scroll keys stop where the last draw ended)
async fn detail_app(docs: Vec<Value>) -> (App, Arc<FakeServer>) {
    let server = FakeServer::new(vec![("docs", docs)]);
    let mut app = app_with_server(&server).await;
    app.active_pane = Pane::Detail;
    render_to_string(&app, 120, 30);
    (app, server)
}

/// The detail pane's inner rows, without the borders and the other panes
fn detail_rows(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter_map(|line| {
            // The detail pane is the right 40%: 48 of 120 columns
            let cells: String = line.chars().skip(72).collect();
            let inner = cells.strip_prefix('│')?.trim_end().strip_suffix('│')?;
            Some(inner.trim_end().to_string())
        })
        .collect()
}

/// End shows the document's last page (it scrolled the whole document out
/// of the pane), and Down stops there: a step up after many Downs moves the
/// view at once
#[tokio::test]
async fn test_detail_scroll_stops_at_the_end() {
    let (mut app, _server) = detail_app(vec![long_document()]).await;

    press(&mut app, KeyCode::End).await;
    let end = render_to_string(&app, 120, 30);
    let rows = detail_rows(&end);
    assert_eq!(rows.last().map(|r| r.trim()), Some("}"), "{end}");
    assert!(end.contains(r#""f59": 59"#), "{end}");

    for _ in 0..20 {
        press(&mut app, KeyCode::Down).await;
    }
    assert_eq!(render_to_string(&app, 120, 30), end);
    press(&mut app, KeyCode::Up).await;
    let up = render_to_string(&app, 120, 30);
    assert!(!detail_rows(&up).iter().any(|r| r.trim() == "}"), "{up}");
    assert!(up.contains(r#""f59": 59"#), "{up}");

    // PageDown stops at the end too
    press(&mut app, KeyCode::Home).await;
    for _ in 0..20 {
        press(&mut app, KeyCode::PageDown).await;
    }
    assert_eq!(render_to_string(&app, 120, 30), end);
}

/// The pane shows which rows are on screen, and only when the document does
/// not fit
#[tokio::test]
async fn test_detail_pane_shows_the_scroll_position() {
    let (mut app, _server) = detail_app(vec![long_document()]).await;
    // 30 rows: header, command bar and two borders leave 26
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains(&t().detail_position(1, 26, 63)), "{screen}");
    press(&mut app, KeyCode::End).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(
        screen.contains(&t().detail_position(38, 63, 63)),
        "{screen}"
    );

    let (app, _server) = detail_app(vec![json!({"_id": 1, "a": 1})]).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(!screen.contains(&t().detail_position(1, 4, 4)), "{screen}");
}

/// A match below long, wrapped values is on screen after the search (the
/// scroll counted lines, the pane draws wrapped rows)
#[tokio::test]
async fn test_search_shows_a_match_below_wrapped_lines() {
    let mut doc = serde_json::Map::new();
    doc.insert("_id".into(), json!(1));
    for i in 0..10 {
        doc.insert(format!("t{i}"), json!("lorem ipsum dolor ".repeat(12)));
    }
    doc.insert("zz".into(), json!("needle"));
    let (mut app, _server) = detail_app(vec![Value::Object(doc)]).await;

    app.open_search();
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.active_pane, Pane::Detail);
    let screen = render_to_string(&app, 120, 30);
    assert!(
        detail_rows(&screen).iter().any(|r| r.contains("needle")),
        "{screen}"
    );
}

/// A match deep inside a long, wrapped value is on screen: the jump goes to
/// the row the match is on, not the first row of its line
#[tokio::test]
async fn test_search_shows_a_match_deep_in_a_wrapped_value() {
    let value = format!("{}needle", "lorem ipsum dolor ".repeat(120));
    let (mut app, _server) = detail_app(vec![json!({"_id": 1, "t": value})]).await;

    app.open_search();
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(
        detail_rows(&screen).iter().any(|r| r.contains("needle")),
        "{screen}"
    );
}

/// A search without matches in another document shows that document from
/// its top (it kept the scroll of the one before)
#[tokio::test]
async fn test_a_search_without_matches_starts_another_document_at_the_top() {
    let mut second = long_document();
    second["_id"] = json!(2);
    let (mut app, _server) = detail_app(vec![long_document(), second]).await;
    press(&mut app, KeyCode::End).await;

    app.active_pane = Pane::Documents;
    press(&mut app, KeyCode::Down).await;
    app.active_pane = Pane::Detail;
    app.open_search();
    type_text(&mut app, "nothing here").await;
    press(&mut app, KeyCode::Enter).await;
    app.close_modal();
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains(r#""_id": 2"#), "{screen}");
}

/// The same `_id` in another collection is another document: it starts at
/// its top, without the matches searched before
#[tokio::test]
async fn test_the_same_id_in_another_collection_starts_at_the_top() {
    let server = FakeServer::new(vec![
        ("a", vec![long_document()]),
        ("b", vec![long_document()]),
    ]);
    let mut app = app_with_server(&server).await;
    app.active_pane = Pane::Detail;
    render_to_string(&app, 120, 30);
    app.open_search();
    type_text(&mut app, "f59").await;
    press(&mut app, KeyCode::Enter).await;
    assert!(!app.doc_matches().is_empty());

    app.active_pane = Pane::Collections;
    press(&mut app, KeyCode::Down).await;
    assert_eq!(app.current_collection_name(), Some("b"));
    app.active_pane = Pane::Detail;
    assert!(app.doc_matches().is_empty());
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains(r#""_id": 1"#), "{screen}");
}

/// Another selected document starts at its top, without the matches of the
/// document searched before
#[tokio::test]
async fn test_another_document_starts_at_the_top_without_matches() {
    let mut second = long_document();
    second["_id"] = json!(2);
    let (mut app, _server) = detail_app(vec![long_document(), second]).await;

    app.open_search();
    type_text(&mut app, "f59").await;
    press(&mut app, KeyCode::Enter).await;
    assert!(!app.doc_matches().is_empty());

    app.active_pane = Pane::Documents;
    press(&mut app, KeyCode::Down).await;
    app.active_pane = Pane::Detail;
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains(r#""_id": 2"#), "{screen}");
    assert!(app.doc_matches().is_empty());
    assert!(!screen.contains("[1/1]"), "{screen}");
}

/// The delete confirmation shows the whole question and the document in
/// one wrapped line (the pretty preview was cut after a few lines, and the
/// question's end with it)
#[tokio::test]
async fn test_delete_confirm_shows_the_question_and_the_document() {
    let server = books();
    let mut app = app_with_server(&server).await;
    app.active_pane = Pane::Documents;
    app.open_delete_confirm();
    assert_eq!(app.modal(), Some(Modal::Confirm));
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("kollekcióból?"), "{screen}");
    assert!(screen.contains("tragédiája"), "{screen}");
}

/// Deleting the last tag selects the tag before it, not the `[+]` button
/// (so a second `x` deletes that one too)
#[tokio::test]
async fn test_deleting_the_last_tag_selects_the_previous_tag() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Script(
        crate::state::script::ScriptState::new(),
    ));
    let state = app.script_state_mut().unwrap();
    state.tags = vec!["a".into(), "b".into(), "c".into()];
    state.selected_tag = 2;
    let x = || KeyCode::Char('x');

    crate::handlers::script::handle_script_tags_key(&mut app, x(), KeyModifiers::NONE);
    assert_eq!(app.script_state().unwrap().tags, ["a", "b"]);
    assert_eq!(app.script_state().unwrap().selected_tag, 1);

    crate::handlers::script::handle_script_tags_key(&mut app, x(), KeyModifiers::NONE);
    crate::handlers::script::handle_script_tags_key(&mut app, x(), KeyModifiers::NONE);
    assert!(app.script_state().unwrap().tags.is_empty());
    assert_eq!(app.script_state().unwrap().selected_tag, 0);
}

/// An 80x24 terminal: the table shows the columns that fit (the year was
/// cut to `18…` and the `_id` column squeezed when all were drawn)
#[tokio::test]
async fn test_a_narrow_pane_shows_fewer_columns() {
    let server = books();
    let app = app_with_server(&server).await;
    let screen = render_to_string(&app, 80, 24);
    assert!(!screen.contains("18…"), "{screen}");
    assert!(!screen.contains("19…"), "{screen}");
    assert!(screen.contains("▶ 1 "), "{screen}");
}

/// On a small terminal the delete confirmation grows to show the preview
/// (a fixed 30% height showed a fraction of it)
#[tokio::test]
async fn test_delete_confirm_grows_for_its_preview() {
    let server = books();
    let mut app = app_with_server(&server).await;
    app.active_pane = Pane::Documents;
    app.open_delete_confirm();
    let screen = render_to_string(&app, 80, 24);
    assert!(screen.contains("1861"), "{screen}");
    assert!(screen.contains("tragédiája"), "{screen}");
}

// === Editing: changed fields only, server-managed fields, conflicts ===

/// "kb" with one document that has an auto-embedded vector, and the
/// server's auto-embedding configuration (golden shape) scripted
fn embedded_kb() -> Arc<FakeServer> {
    let server = FakeServer::new(vec![(
        "kb",
        vec![json!({"_id": 1, "content": "régi szöveg", "title": "A",
                    "embedding": [0.1, 0.2, 0.3], "embedding_source_hash": "abcd"})],
    )]);
    server.respond(
        "auto_embed_status",
        wire(
            r#"{"collection":"kb","enabled":true,"config":{"source_field":"content","target_field":"embedding","provider":"ollama","model":"m","dimension":3,"skip_if_exists":false,"chunking":null},"reembed_pending":false,"reembed_field":null}"#,
        ),
    );
    server
}

/// Editing the text of an auto-embedded document does not send the old
/// vector back: the server re-embeds only when the update leaves the vector
/// to it (a written vector is taken as the caller's), so the whole-document
/// `$set` kept a stale vector. The editor does not show the vector either.
#[tokio::test]
async fn test_edit_does_not_send_the_old_vector() {
    let server = embedded_kb();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char('e')).await;
    let state = app.insert_state().unwrap();
    assert!(
        !state.editor.text().contains("embedding"),
        "{}",
        state.editor.text()
    );
    assert_eq!(state.hidden_fields, ["embedding", "embedding_source_hash"]);
    assert!(render_to_string(&app, 120, 36).contains("Rejtett, a szerver kezeli: embedding"));

    let text = app
        .insert_state()
        .unwrap()
        .editor
        .text()
        .replace("régi szöveg", "új szöveg");
    app.insert_state_mut().unwrap().editor.set_text(&text);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("update_one"),
        vec![json!({"collection": "kb", "filter": {"_id": 1},
                    "update": {"$set": {"content": "új szöveg"}}, "upsert": false})]
    );
}

/// The editor opens on the document as the server has it now, not on the
/// list's older copy
#[tokio::test]
async fn test_edit_opens_the_current_document() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Tab).await;
    server.with_docs_mut("users", |docs| docs[0]["n"] = json!(42));
    press(&mut app, KeyCode::Char('e')).await;
    let text = app.insert_state().unwrap().editor.text();
    assert!(text.contains("\"n\": 42"), "{text}");
}

/// Another client changed the field being edited: the save warns and sends
/// nothing; a second save overwrites. A change to another field is kept
/// without a warning (only the edited fields are sent).
#[tokio::test]
async fn test_edit_conflicts_with_another_clients_change() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;

    open_edit_of_first_user(&mut app).await;
    server.with_docs_mut("users", |docs| docs[0]["n"] = json!(5));
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 100, "even": true}"#);
    // An Esc arms the discard, then the save finds the conflict
    press(&mut app, KeyCode::Esc).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.modal(), Some(Modal::Insert));
    let notice = app
        .insert_state()
        .unwrap()
        .notice
        .clone()
        .unwrap_or_default();
    assert!(notice.contains("n"), "{notice}");
    assert!(server.calls_to("update_one").is_empty());

    // The conflict replaced the discard warning: Esc warns again, it does
    // not silently discard the edit
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(
        app.modal(),
        Some(Modal::Insert),
        "one Esc discarded the edit"
    );
    assert_eq!(
        app.insert_state().unwrap().notice.as_deref(),
        Some(t().unsaved_changes())
    );

    // An arrow key changes nothing: the second save overwrites
    press(&mut app, KeyCode::Left).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("update_one").len(), 1);
    assert_eq!(app.modal(), None);

    // Another field changed meanwhile: no conflict, and it stays
    server.clear_calls();
    open_edit_of_first_user(&mut app).await;
    server.with_docs_mut("users", |docs| docs[0]["even"] = json!("másik kliens"));
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 200, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.modal(), None);
    assert_eq!(
        server.calls_to("update_one")[0]["update"],
        json!({"$set": {"n": 200}})
    );
}

/// The `_id` cannot be changed by editing it
#[tokio::test]
async fn test_edit_rejects_a_changed_id() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 99, "n": 0, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.insert_state().unwrap().error.as_deref(),
        Some(t().id_cannot_change())
    );
    assert!(server.calls_to("update_one").is_empty());
}

/// Esc with unsaved changes warns first; the second Esc discards. Without
/// changes one Esc closes.
#[tokio::test]
async fn test_esc_with_unsaved_changes_asks_first() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_edit_of_first_user(&mut app).await;
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), None);

    open_edit_of_first_user(&mut app).await;
    press(&mut app, KeyCode::Char('x')).await;
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), Some(Modal::Insert));
    assert_eq!(
        app.insert_state().unwrap().notice.as_deref(),
        Some(t().unsaved_changes())
    );
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), None);
}

// === Filter builder ===

/// Open the filter modal on "users" (field names from its documents)
async fn open_filter(app: &mut App) {
    press(app, KeyCode::Char('f')).await;
    assert_eq!(app.modal(), Some(Modal::Filter));
}

/// A sort alone applies (it reported "add a condition"): the list shows
/// every document in that order, and a filter that was active goes
#[tokio::test]
async fn test_a_sort_without_conditions_applies() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.active_filter = Some(json!({"even": true}));
    open_filter(&mut app).await;
    app.filter_state.filters.clear();
    app.filter_state.sort_field = Some("n".into());
    app.filter_state.sort_direction = crate::state::filter::SortDirection::Desc;
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;

    assert_eq!(app.modal(), None);
    assert_eq!(app.active_filter, None);
    assert_eq!(app.active_sort, Some(json!({"n": -1})));
    assert_eq!(app.documents[0]["n"], 29);
    let finds = server.calls_to("find");
    // `_id` breaks the ties of the chosen sort
    assert_eq!(finds[0]["sort"], json!({"n": -1, "_id": 1}));
    assert_eq!(finds[0]["query"], json!({}));
}

/// In the condition list `o` starts an OR group and `n` negates; Ctrl+T
/// changes how the value is read. The search sends the grouped query.
#[tokio::test]
async fn test_filter_keys_build_or_groups_negation_and_value_types() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_filter(&mut app).await;
    for (field, value) in [("n", "1"), ("n", "2"), ("even", "true")] {
        app.filter_state.field_input.set_value(field.to_string());
        app.filter_state.value_input.set_value(value.to_string());
        assert!(app.filter_state.add_filter());
    }
    // Ctrl+T twice: JSON; a list with a comma inside an item
    app.filter_state.focus = crate::app::FilterFocus::Value;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.filter_state.value_type,
        crate::state::filter::ValueType::Json
    );

    app.filter_state.focus = crate::app::FilterFocus::Filters;
    app.filter_state.selected_filter = 1;
    press(&mut app, KeyCode::Char('o')).await;
    app.filter_state.selected_filter = 2;
    press(&mut app, KeyCode::Char('n')).await;
    assert_eq!(
        app.filter_state.build_query().unwrap(),
        json!({"$or": [{"n": 1}, {"$and": [{"n": 2}, {"$nor": [{"even": true}]}]}]})
    );
    let screen = render_to_string(&app, 120, 40);
    assert!(screen.contains("── VAGY ──"), "{screen}");
    assert!(screen.contains("NEM even"), "{screen}");

    // The search sends the grouped query (one find, with the total)
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("find")[0]["include_total"], true);
    assert_eq!(
        server.calls_to("find")[0]["query"],
        json!({"$or": [{"n": 1}, {"$and": [{"n": 2}, {"$nor": [{"even": true}]}]}]})
    );

    // Typed into the field input, `o` and `n` are text, not commands (the
    // test server knows no `$or`: 0 matches, the modal stays open)
    assert_eq!(app.modal(), Some(Modal::Filter));
    app.filter_state.focus = crate::app::FilterFocus::Field;
    type_text(&mut app, "on").await;
    assert_eq!(app.filter_state.field_input.value(), "on");
}

/// Esc clears a sort applied without conditions (it was active only with
/// a filter, so the sort stayed)
#[tokio::test]
async fn test_esc_clears_a_sort_alone() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_filter(&mut app).await;
    app.filter_state.sort_field = Some("n".into());
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.status_message.as_deref(), Some(t().sort_applied()));
    assert!(app.active_sort.is_some());
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.active_sort, None);
}

/// Ctrl+S with a condition whose value does not fit keeps the modal open
/// with the error (and the typed text), searching nothing
#[tokio::test]
async fn test_search_with_an_invalid_condition_shows_the_error() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_filter(&mut app).await;
    app.filter_state.field_input.set_value("tags".to_string());
    app.filter_state.operator = crate::app::FilterOperator::Size;
    app.filter_state.value_input.set_value("sok".to_string());
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.modal(), Some(Modal::Filter));
    assert_eq!(
        app.filter_state.error.as_deref(),
        Some(t().filter_size_must_be_count())
    );
    assert!(server.calls_to("find").is_empty());
}

// === Document list paging and totals ===

/// A reload of a sorted list sends the sort with `_id` as the tie-break, so
/// skip/limit pages never repeat or drop documents with equal sort values
#[tokio::test]
async fn test_sorted_document_reload_breaks_ties_by_id() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.active_sort = Some(json!({"even": 1}));
    server.clear_calls();

    app.reload_documents();
    app.settle().await;

    let finds = server.calls_to("find");
    assert_eq!(finds.len(), 1);
    assert_eq!(finds[0]["sort"], json!({"even": 1, "_id": 1}));
}

/// A filtered reload takes the page and the total from one `find` with
/// `include_total`, so the count cannot disagree with the page
#[tokio::test]
async fn test_filtered_document_reload_counts_in_the_same_find() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    // More matches than one page: the total is the response's, not the page's
    app.active_filter = Some(json!({"n": {"$gt": 1}}));
    server.clear_calls();

    app.reload_documents();
    app.settle().await;

    let finds = server.calls_to("find");
    assert_eq!(finds.len(), 1);
    assert_eq!(finds[0]["include_total"], true);
    assert!(server.calls_to("count").is_empty());
    assert!(app.documents.len() < 28, "{}", app.documents.len());
    assert_eq!(app.total_docs, 28);
}

/// Without a filter the page and the collection's count come from one
/// `find` too
#[tokio::test]
async fn test_unfiltered_document_reload_counts_in_the_same_find() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.clear_calls();

    app.reload_documents();
    app.settle().await;

    let finds = server.calls_to("find");
    assert_eq!(finds.len(), 1);
    assert_eq!(finds[0]["include_total"], true);
    assert!(app.documents.len() < 30, "{}", app.documents.len());
    assert_eq!(app.total_docs, 30);
}

/// A load that failed counted nothing: the title does not show `1/0`
#[tokio::test]
async fn test_page_count_is_unknown_after_a_failed_load() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    *server.failing_find.lock().unwrap() = Some("visits".to_string());

    press(&mut app, KeyCode::Down).await;

    let screen = render_to_string(&app, 120, 36);
    let title = t().documents_title(1, None, false);
    assert!(screen.contains(title.trim()), "{screen}");
}

/// While the next collection loads, the title does not show the old
/// collection's page count and the empty list says it is loading
#[tokio::test]
async fn test_page_count_is_unknown_while_another_collection_loads() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    let known = render_to_string(&app, 120, 36);
    assert!(!known.contains("/?"), "{known}");

    crate::handlers::handle_key(
        &mut app,
        crossterm::event::KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
    )
    .await;
    assert!(app.documents_loading());
    let screen = render_to_string(&app, 120, 36);
    let title = t().documents_title(1, None, false);
    assert!(screen.contains(title.trim()), "{screen}");

    app.settle().await;
    // The new collection's own count: five documents, one page
    let screen = render_to_string(&app, 120, 36);
    let title = t().documents_title(1, Some(1), false);
    assert!(screen.contains(title.trim()), "{screen}");
}

/// An empty list that is loading says so instead of "no documents"
#[tokio::test]
async fn test_empty_document_list_shows_loading_while_reloading() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    *server.failing_find.lock().unwrap() = Some("visits".to_string());
    press(&mut app, KeyCode::Down).await;
    assert!(app.documents.is_empty());
    *server.failing_find.lock().unwrap() = None;

    app.reload_documents();
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().loading()), "{screen}");
    assert!(!screen.contains(t().no_documents()), "{screen}");

    app.settle().await;
    assert_eq!(app.documents.len(), 5);
}

/// The filter suggests the fields the collection's schema declares, also
/// the ones no document has yet, next to the fields of the documents
#[tokio::test]
async fn test_filter_suggests_the_fields_the_schema_declares() {
    let server = two_collections();
    server.respond(
        "schema_get",
        json!({"schema": {"type": "object", "properties": {
            "nickname": {"type": "string"},
            "address": {"type": "object", "properties": {"city": {"type": "string"}}}
        }}}),
    );
    let mut app = app_with_server(&server).await;
    open_filter(&mut app).await;

    assert_eq!(server.calls_to("schema_get")[0]["collection"], "users");
    assert_eq!(
        app.filter_state.all_fields,
        ["_id", "address", "address.city", "even", "n", "nickname"]
    );
    assert_eq!(app.filter_state.error, None);
}

/// A schema that cannot be read is shown; the documents' fields are still
/// suggested
#[tokio::test]
async fn test_filter_shows_a_failed_schema_and_keeps_the_sampled_fields() {
    let server = two_collections();
    server.fail("schema_get", "access denied");
    let mut app = app_with_server(&server).await;
    open_filter(&mut app).await;

    assert_eq!(app.filter_state.all_fields, ["_id", "even", "n"]);
    let error = app.filter_state.error.clone().unwrap_or_default();
    assert!(error.contains("access denied"), "{error}");
}

/// The find options: Ctrl+O walks query → projection → sort → hint, Tab and
/// Shift+Tab move between the option fields, Enter there runs the query;
/// the options are sent, and the header shows every match, not only the page
#[tokio::test]
async fn test_query_builder_find_options() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    server.clear_calls();
    app.query_state_mut().unwrap().editor = crate::widgets::TextArea::new(r#"{"even": true}"#);

    press_with(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL).await;
    type_text(&mut app, r#"{"n": 1}"#).await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, r#"{"n": -1}"#).await;
    press(&mut app, KeyCode::BackTab).await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.query_state_mut().unwrap().focus, QueryField::Hint);
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().label_projection()), "{screen}");
    assert!(screen.contains("^O"), "{screen}");
    // Back to the editor; there Tab indents
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.query_state_mut().unwrap().focus, QueryField::Editor);

    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("find"),
        vec![json!({"collection": "users", "query": {"even": true},
            "projection": {"n": 1}, "sort": {"n": -1}, "limit": 1000, "include_total": true})]
    );
    let state = app.query_state_mut().unwrap();
    assert_eq!(state.total_count, 15);
    let results = state.results.clone().unwrap();
    assert_eq!(results[0]["n"], 28);
    assert_eq!(results[0].get("even"), None);

    // More matches than the page: the header shows both
    server.respond(
        "find",
        wire(r#"{"documents":[{"_id":1}],"count":1,"total":5432}"#),
    );
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.query_state_mut().unwrap().total_count, 5432);
    assert!(render_to_string(&app, 120, 36).contains("1/5432"));

    // A hint runs `find_with_hint`; Enter in an option field runs too
    server.clear_calls();
    app.query_state_mut().unwrap().focus = QueryField::Hint;
    type_text(&mut app, " users_n ").await;
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("find").is_empty());
    assert_eq!(
        server.calls_to("find_with_hint"),
        vec![
            json!({"collection": "users", "query": {"even": true}, "hint": "users_n",
            "projection": {"n": 1}, "sort": {"n": -1}, "limit": 1000})
        ]
    );
    assert_eq!(app.modal(), Some(Modal::Query));
    assert_eq!(app.query_state_mut().unwrap().total_count, 15);
}

/// An option that is not a JSON object is not sent; the aggregate mode has
/// no options
#[tokio::test]
async fn test_query_builder_find_option_errors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('r')).await;
    server.clear_calls();

    app.query_state_mut().unwrap().projection = crate::widgets::TextInput::new("[1]");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.query_state_mut().unwrap().error,
        Some(t().option_must_be_object(t().label_projection()))
    );
    app.query_state_mut().unwrap().projection = crate::widgets::TextInput::new(" ");
    app.query_state_mut().unwrap().sort = crate::widgets::TextInput::new("{");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let error = app.query_state_mut().unwrap().error.clone().unwrap();
    assert!(error.starts_with(t().label_sort()), "{error}");
    assert!(server.calls_to("find").is_empty());

    // A refused hint stays in the modal
    app.query_state_mut().unwrap().sort = crate::widgets::TextInput::default();
    app.query_state_mut().unwrap().hint = crate::widgets::TextInput::new("users_nope");
    server.fail("find_with_hint", "Index 'users_nope' not found (hint)");
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let state = app.query_state_mut().unwrap();
    assert!(state.error.clone().unwrap().contains("users_nope"));
    assert_eq!(state.results, None);

    // Ctrl+O does nothing in the pipeline editor, and the options are hidden
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL).await;
    assert_eq!(app.query_state_mut().unwrap().focus, QueryField::Editor);
    let screen = render_to_string(&app, 120, 36);
    assert!(!screen.contains(t().label_projection()), "{screen}");
}

// === Bulk write ===

/// The documents of "users" matching `filter` (top-level equality)
fn users_matching(server: &FakeServer, filter: Value) -> usize {
    server
        .call("count", &json!({"collection": "users", "query": filter}))
        .unwrap()["count"]
        .as_u64()
        .unwrap() as usize
}

/// `a`, `w` opens the bulk write on the selected collection, its filter the
/// browser's active filter; Ctrl+S counts first and writes only after an
/// explicit yes (the dialog starts on Cancel)
#[tokio::test]
async fn test_bulk_update_is_previewed_and_confirmed() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.active_filter = Some(json!({"even": true}));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('w')).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(&t().bulk_title("users")), "{screen}");
    assert!(screen.contains(r#"{"even":true}"#), "{screen}");

    press_with(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL).await;
    app.bulk_state_mut().unwrap().update =
        crate::widgets::TextArea::new(r#"{"$set": {"tag": "x"}}"#);
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("count"),
        vec![json!({"collection": "users", "query": {"even": true}})]
    );
    assert_eq!(app.modal(), Some(Modal::Confirm));
    let message = app.confirm_state().unwrap().message.clone();
    assert!(
        message.contains("users") && message.contains("15"),
        "{message}"
    );

    // Enter on the default (Cancel) writes nothing and goes back
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    assert!(server.calls_to("update_many").is_empty());

    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("update_many"),
        vec![json!({"collection": "users", "filter": {"even": true},
            "update": {"$set": {"tag": "x"}}})]
    );
    assert_eq!(users_matching(&server, json!({"tag": "x"})), 15);
    assert_eq!(app.modal(), Some(Modal::Bulk));
    let state = app.bulk_state_mut().unwrap();
    assert_eq!(state.result, Some(t().bulk_updated(15, 15)));
    assert_eq!(state.error, None);
    // The browser reloads: the list shows the written documents
    assert!(!server.calls_to("collection_list").is_empty());
}

/// Nothing to delete is said without a dialog; a delete runs `delete_many`
/// with the filter; an empty filter is every document
#[tokio::test]
async fn test_bulk_delete() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('w')).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.bulk_state_mut().unwrap().op,
        crate::state::BulkOp::Delete
    );
    let screen = render_to_string(&app, 120, 36);
    let start: String = t().bulk_delete_hint().chars().take(15).collect();
    assert!(screen.contains(&start), "{screen}");

    type_text(&mut app, r#"{"n": 999}"#).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    assert_eq!(
        app.bulk_state_mut().unwrap().result.as_deref(),
        Some(t().bulk_nothing_matches())
    );

    app.bulk_state_mut().unwrap().filter = crate::widgets::TextInput::new(r#"{"even": false}"#);
    press(&mut app, KeyCode::Enter).await;
    let confirm = app.confirm_state().unwrap();
    assert_eq!(confirm.confirm_text, t().cmd_delete());
    assert!(confirm.message.contains("15"), "{}", confirm.message);
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("delete_many"),
        vec![json!({"collection": "users", "filter": {"even": false}})]
    );
    assert_eq!(users_matching(&server, json!({})), 15);
    assert_eq!(
        app.bulk_state_mut().unwrap().result,
        Some(t().bulk_deleted(15))
    );

    app.bulk_state_mut().unwrap().filter = crate::widgets::TextInput::default();
    press(&mut app, KeyCode::Enter).await;
    assert!(app.confirm_state().unwrap().message.contains("15"));
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(users_matching(&server, json!({})), 0);
}

/// Insert counts the given documents, and a successful insert empties the
/// editor (a second Ctrl+S does not insert them again)
#[tokio::test]
async fn test_bulk_insert() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('w')).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    let state = app.bulk_state_mut().unwrap();
    assert_eq!(state.focus, crate::state::BulkField::Editor);
    state.documents = crate::widgets::TextArea::new(r#"[{"n": 100}, {"n": 101}]"#);
    server.clear_calls();
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("count").is_empty());
    assert!(app.confirm_state().unwrap().message.contains('2'));
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("insert_many"),
        vec![json!({"collection": "users", "documents": [{"n": 100}, {"n": 101}]})]
    );
    assert_eq!(users_matching(&server, json!({})), 32);
    assert_eq!(
        app.bulk_state_mut().unwrap().result,
        Some(t().bulk_inserted(2))
    );
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    assert_eq!(
        app.bulk_state_mut().unwrap().error.as_deref(),
        Some(t().documents_must_be_array())
    );
    assert_eq!(server.calls_to("insert_many").len(), 1);
}

/// Upsert runs `update_one` with `upsert`; with no match the dialog says a
/// document will be inserted
#[tokio::test]
async fn test_bulk_upsert() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('w')).await;
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    assert!(render_to_string(&app, 120, 36).contains("[x] upsert"));
    let state = app.bulk_state_mut().unwrap();
    state.filter = crate::widgets::TextInput::new(r#"{"n": 500}"#);
    state.update = crate::widgets::TextArea::new(r#"{"$set": {"tag": "new"}}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    let message = app.confirm_state().unwrap().message.clone();
    assert!(message.contains("upsert"), "{message}");
    press(&mut app, KeyCode::Char('y')).await;
    assert!(server.calls_to("update_many").is_empty());
    assert_eq!(
        server.calls_to("update_one"),
        vec![json!({"collection": "users", "filter": {"n": 500},
            "update": {"$set": {"tag": "new"}}, "upsert": true})]
    );
    assert_eq!(users_matching(&server, json!({"n": 500, "tag": "new"})), 1);
    let result = app.bulk_state_mut().unwrap().result.clone().unwrap();
    assert_eq!(result, t().document_inserted(&"30"));
}

/// A field that is not a JSON object is not sent; a server refusal stays in
/// the modal
#[tokio::test]
async fn test_bulk_errors() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('w')).await;
    server.clear_calls();
    type_text(&mut app, "{").await;
    press(&mut app, KeyCode::Enter).await;
    let error = app.bulk_state_mut().unwrap().error.clone().unwrap();
    assert!(error.starts_with(t().label_filter()), "{error}");
    assert!(server.calls_to("count").is_empty());
    // An edit drops the error
    press(&mut app, KeyCode::Backspace).await;
    assert_eq!(app.bulk_state_mut().unwrap().error, None);

    server.fail("update_many", "Invalid update operator: $foo");
    app.bulk_state_mut().unwrap().update = crate::widgets::TextArea::new(r#"{"$foo": {}}"#);
    press(&mut app, KeyCode::Enter).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    let state = app.bulk_state_mut().unwrap();
    assert!(state.error.clone().unwrap().contains("$foo"));
    assert_eq!(state.result, None);

    server.fail("count", "count failed");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Bulk));
    assert!(app
        .bulk_state_mut()
        .unwrap()
        .error
        .clone()
        .unwrap()
        .contains("count failed"));
}

// === Maintenance (server info modal) ===

/// `p` runs `db_checkpoint` and shows its outcome; the storage wastage is
/// shown with the maintenance keys
#[tokio::test]
async fn test_server_info_checkpoint() {
    let server = two_collections();
    server.respond("db_stats", wire(DB_STATS));
    server.respond(
        "db_checkpoint",
        wire(
            r#"{"success":true,"indexes_flushed":1,"wal_size_before":"7.45 KB","wal_size_after":"0 B","wal_size_before_bytes":7625,"wal_size_after_bytes":0,"wal_ops_cleared":3,"duration_ms":12}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'I').await;
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains(t().maintenance_title()), "{screen}");
    assert!(
        screen.contains(
            t().storage_wastage(0, 0, "infinity (never compacted)", 0)
                .trim()
        ),
        "{screen}"
    );

    press(&mut app, KeyCode::Char('p')).await;
    assert_eq!(server.calls_to("db_checkpoint"), vec![json!({})]);
    let done = t().checkpoint_done(1, "7.45 KB", 3, 12);
    assert!(render_to_string(&app, 140, 45).contains(&done));

    server.fail("db_checkpoint", "disk full");
    press(&mut app, KeyCode::Char('p')).await;
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains("disk full"), "{screen}");
    assert!(!screen.contains(&done), "{screen}");
}

/// `c` asks first (Cancel by default); a confirmed compaction starts the job
/// and shows its state, `r` asks for it again
#[tokio::test]
async fn test_server_info_compact() {
    let server = two_collections();
    server.respond("db_stats", wire(DB_STATS));
    server.respond(
        "db_compact",
        wire(r#"{"status":"started","job_id":"job_7","message":"Compaction started in background. Use embed_job_status to check progress."}"#),
    );
    server.respond(
        "embed_job_status",
        to_value(EmbedJobStatusResponse::Found {
            found: Flag,
            job: JobInfo {
                id: "job_7".to_string(),
                job_type: JobType::Compact,
                ..job(3, running())
            },
        })
        .unwrap(),
    );
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'I').await;

    press(&mut app, KeyCode::Char('c')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(app.confirm_state().unwrap().message, t().confirm_compact());
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::ServerInfo));
    assert!(server.calls_to("db_compact").is_empty());

    press(&mut app, KeyCode::Char('c')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(server.calls_to("db_compact"), vec![json!({})]);
    assert_eq!(
        server.calls_to("embed_job_status"),
        vec![json!({"job_id": "job_7"})]
    );
    assert_eq!(app.modal(), Some(Modal::ServerInfo));
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains(&t().compact_started("job_7")), "{screen}");
    assert!(
        screen.contains("job_7") && screen.contains(t().job_compact()),
        "{screen}"
    );

    // The job finished and is gone: `r` reloads and says so
    server.respond(
        "embed_job_status",
        wire(r#"{"found":false,"message":"Job not found: job_7"}"#),
    );
    server.clear_calls();
    press(&mut app, KeyCode::Char('r')).await;
    assert_eq!(server.calls_to("db_stats").len(), 1);
    assert_eq!(server.calls_to("embed_job_status").len(), 1);
    let screen = render_to_string(&app, 140, 45);
    assert!(screen.contains(&t().compact_job_gone("job_7")), "{screen}");
}

/// Over a remote connection the maintenance tools are refused before any call
/// (the server allows them on loopback only)
#[tokio::test]
async fn test_server_info_maintenance_needs_localhost() {
    let server = two_collections();
    server.respond("db_stats", wire(DB_STATS));
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'I').await;
    app.connection_type = ConnectionType::Internal;
    press(&mut app, KeyCode::Char('p')).await;
    press(&mut app, KeyCode::Char('c')).await;
    assert_eq!(app.modal(), Some(Modal::ServerInfo));
    assert!(server.calls_to("db_checkpoint").is_empty());
    assert!(render_to_string(&app, 140, 45).contains(t().maintenance_needs_localhost()));
}

// === Transactions ===

/// `transaction_status` with the write lock free or held by `holder`
fn tx_status(holder: Option<&str>) -> serde_json::Value {
    json!({"has_active_write_transaction": holder.is_some(), "write_lock_holder": holder})
}

/// A server whose `transaction_*` tools answer as the real one (golden)
fn transaction_server() -> Arc<FakeServer> {
    let server = two_collections();
    server.respond(
        "transaction_begin",
        wire(r#"{"transaction_id":"7","message":"Transaction started. Use _tx operations with this ID. Only one write transaction can be active at a time."}"#),
    );
    server.respond("transaction_status", tx_status(None));
    server.respond("transaction_insert_one", wire(r#"{"inserted_id":"31"}"#));
    server.respond(
        "transaction_update_one",
        wire(r#"{"matched_count":1,"modified_count":1}"#),
    );
    server.respond("transaction_delete_one", wire(r#"{"deleted_count":1}"#));
    server.respond(
        "transaction_commit",
        wire(r#"{"success":true,"message":"Transaction committed successfully"}"#),
    );
    server.respond(
        "transaction_rollback",
        wire(r#"{"success":true,"message":"Transaction rolled back successfully"}"#),
    );
    server
}

/// Actions -> t (transaction modal), then `b` (begin)
async fn begin_transaction(app: &mut App) {
    press(app, KeyCode::Char('a')).await;
    press(app, KeyCode::Char('t')).await;
    assert_eq!(app.modal(), Some(Modal::Transaction));
    press(app, KeyCode::Char('b')).await;
    assert_eq!(app.transaction.as_ref().map(|tx| tx.id.as_str()), Some("7"));
}

/// While a transaction is open, inserting, editing and deleting a document go
/// into it (not through the auto-commit tools); the header and the modal show
/// it, and the commit ends it and reloads the browser
#[tokio::test]
async fn test_transaction_takes_the_document_writes() {
    let server = transaction_server();
    let mut app = app_with_server(&server).await;
    begin_transaction(&mut app).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(&t().transaction_begun("7")), "{screen}");
    assert!(screen.contains(t().write_lock_free()), "{screen}");
    press(&mut app, KeyCode::Esc).await;
    assert!(render_to_string(&app, 80, 24).contains(&t().header_transaction("7", 0)));
    server.clear_calls();

    press(&mut app, KeyCode::Char('i')).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"n": 30}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(app.modal(), None);
    assert_eq!(
        server.calls_to("transaction_insert_one"),
        vec![json!({"transaction_id": "7", "collection": "users", "document": {"n": 30}})]
    );
    assert_eq!(
        app.status_message.as_deref(),
        Some(t().written_in_transaction("7", 1).as_str())
    );

    open_edit_of_first_user(&mut app).await;
    app.insert_state_mut()
        .unwrap()
        .editor
        .set_text(r#"{"_id": 0, "n": 5, "even": true}"#);
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("transaction_update_one"),
        vec![
            json!({"transaction_id": "7", "collection": "users", "filter": {"_id": 0},
                    "update": {"$set": {"n": 5}}})
        ]
    );

    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::Char('d')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(
        server.calls_to("transaction_delete_one"),
        vec![json!({"transaction_id": "7", "collection": "users", "filter": {"_id": 1}})]
    );
    for tool in ["insert_one", "update_one", "delete_one"] {
        assert!(server.calls_to(tool).is_empty(), "{tool}");
    }
    assert!(render_to_string(&app, 80, 24).contains(&t().header_transaction("7", 3)));

    // The modal lists the writes, latest first, and holds the lock
    server.respond("transaction_status", tx_status(Some("7")));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('t')).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().write_lock_own()), "{screen}");
    let delete = screen.find("_id: 1").expect(&screen);
    let insert = screen.find("_id: 31").expect(&screen);
    assert!(delete < insert, "{screen}");

    server.clear_calls();
    server.respond("transaction_status", tx_status(None));
    press(&mut app, KeyCode::Char('c')).await;
    assert_eq!(
        server.calls_to("transaction_commit"),
        vec![json!({"transaction_id": "7"})]
    );
    assert!(app.transaction.is_none());
    assert_eq!(server.calls_to("collection_list").len(), 1, "reloaded");
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(&t().transaction_committed("7", 3)),
        "{screen}"
    );
    assert!(!screen.contains("[TX #7"), "{screen}");

    // Without a transaction the writes are auto-commits again
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('i')).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    assert_eq!(server.calls_to("insert_one").len(), 1);
}

/// A rollback with writes asks first (Cancel by default); one without writes
/// does not
#[tokio::test]
async fn test_transaction_rollback() {
    let server = transaction_server();
    let mut app = app_with_server(&server).await;
    begin_transaction(&mut app).await;
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(
        server.calls_to("transaction_rollback"),
        vec![json!({"transaction_id": "7"})]
    );
    assert!(app.transaction.is_none());
    assert!(render_to_string(&app, 120, 36).contains(&t().transaction_rolled_back("7", 0)));

    press(&mut app, KeyCode::Char('b')).await;
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('i')).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('t')).await;
    server.clear_calls();

    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(
        app.confirm_state().unwrap().message,
        t().confirm_rollback_transaction("7", 1)
    );
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.modal(), Some(Modal::Transaction));
    assert!(server.calls_to("transaction_rollback").is_empty());
    assert!(app.transaction.is_some());

    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert_eq!(app.modal(), Some(Modal::Transaction));
    assert_eq!(server.calls_to("transaction_rollback").len(), 1);
    assert!(app.transaction.is_none());
    assert!(render_to_string(&app, 120, 36).contains(&t().transaction_rolled_back("7", 1)));
}

/// A failed commit still ends the transaction (the server drops it either
/// way); another client's transaction holding the lock is shown
#[tokio::test]
async fn test_transaction_failures() {
    let server = transaction_server();
    server.respond("transaction_status", tx_status(Some("3")));
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('t')).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().no_open_transaction()), "{screen}");
    // (the line wraps: its start)
    let other = t().write_lock_other("3");
    assert!(
        screen.contains(&other[..other.find(')').unwrap() + 1]),
        "{screen}"
    );
    // Nothing to commit or roll back yet
    press(&mut app, KeyCode::Char('c')).await;
    press(&mut app, KeyCode::Char('a')).await;
    assert!(server.calls_to("transaction_commit").is_empty());
    assert!(server.calls_to("transaction_rollback").is_empty());

    press(&mut app, KeyCode::Char('b')).await;
    // A second begin keeps the open one
    press(&mut app, KeyCode::Char('b')).await;
    assert_eq!(server.calls_to("transaction_begin").len(), 1);
    assert!(render_to_string(&app, 120, 36).contains(&t().transaction_already_open("7")));

    server.fail(
        "transaction_commit",
        "Timeout waiting for write lock after 5s. Lock held by transaction 3.",
    );
    press(&mut app, KeyCode::Char('c')).await;
    assert!(app.transaction.is_none());
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("Timeout waiting for write lock"),
        "{screen}"
    );

    server.fail("transaction_begin", "boom");
    press(&mut app, KeyCode::Char('b')).await;
    assert!(app.transaction.is_none());
}

/// While a transaction is open, the writes that cannot go into it (bulk) and
/// the switches that would end its session (database, connection) are refused
#[tokio::test]
async fn test_transaction_refuses_bulk_and_switches() {
    let server = transaction_server();
    let mut app = app_with_server(&server).await;
    begin_transaction(&mut app).await;
    press(&mut app, KeyCode::Esc).await;
    for key in ['w', 'b', 'k'] {
        press(&mut app, KeyCode::Char('a')).await;
        press(&mut app, KeyCode::Char(key)).await;
        assert_eq!(app.modal(), None, "{key}");
        assert_eq!(
            app.error_message.as_deref(),
            Some(t().finish_transaction_first("7").as_str()),
            "{key}"
        );
        app.error_message = None;
    }
}

/// Quitting with uncommitted writes asks first; the exit rolls the open
/// transaction back
#[tokio::test]
async fn test_quit_with_a_transaction() {
    let server = transaction_server();
    let mut app = app_with_server(&server).await;
    begin_transaction(&mut app).await;
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('i')).await;
    press_with(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL).await;

    press(&mut app, KeyCode::Char('q')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    assert_eq!(
        app.confirm_state().unwrap().message,
        t().confirm_quit_transaction("7", 1)
    );
    press(&mut app, KeyCode::Enter).await;
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Char('q')).await;
    press(&mut app, KeyCode::Char('y')).await;
    assert!(app.should_quit);

    app.end_transaction_on_exit().await;
    assert_eq!(
        server.calls_to("transaction_rollback"),
        vec![json!({"transaction_id": "7"})]
    );
    assert!(app.transaction.is_none());

    // Without writes: no question
    let mut app = app_with_server(&server).await;
    begin_transaction(&mut app).await;
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Char('q')).await;
    assert!(app.should_quit);
}

/// The actions menu is as tall as its entries: the last one shows on a
/// 24-row terminal (it had 55% of the screen, and cut the list)
#[tokio::test]
async fn test_actions_menu_fits_its_entries() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    let screen = render_to_string(&app, 80, 24);
    let last = crate::keymap::ACTIONS_MENU.last().unwrap();
    assert!(screen.contains(&format!("[{}]", last.0)), "{screen}");
}

/// The search sends the server's defaults by leaving them out; the options
/// keys put `fields`, `mode`, `match_scope`, `highlight` and `min_score` in
#[tokio::test]
async fn test_fulltext_options_go_into_the_search() {
    let server = two_collections();
    server.respond("fulltext_search", fulltext_hits(1));
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;
    let plain = server.calls_to("fulltext_search").last().unwrap().clone();
    for absent in ["fields", "mode", "match_scope", "min_score"] {
        assert!(plain.get(absent).is_none(), "{absent}: {plain}");
    }
    assert_eq!(plain["highlight"], false);
    assert_eq!(plain["field"], "bio");

    // The scope is the AND search's: in OR mode ^G does nothing
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    assert!(!app.fulltext_state().unwrap().chunk_scope);
    for c in ['f', 'o', 'g', 't'] {
        press_with(&mut app, KeyCode::Char(c), KeyModifiers::CONTROL).await;
    }
    press_with(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "1.5").await;
    assert_eq!(app.fulltext_state().unwrap().query.value(), "rust");
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains(t().fulltext_mode_and()), "{screen}");
    assert!(screen.contains(t().fulltext_scope_chunk()), "{screen}");
    assert!(screen.contains("[x]"), "{screen}");
    assert!(
        screen.contains("[bio]") && screen.contains("[name]"),
        "{screen}"
    );
    press(&mut app, KeyCode::Enter).await;

    let call = server.calls_to("fulltext_search").last().unwrap().clone();
    assert_eq!(call["fields"], json!(["bio", "name"]));
    assert_eq!(call["mode"], "and");
    assert_eq!(call["match_scope"], "chunk");
    assert_eq!(call["highlight"], true);
    assert_eq!(call["min_score"], 1.5);
    assert_eq!(call["query"], "rust");

    // Back to OR: the scope is not sent with it
    press_with(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Enter).await;
    let call = server.calls_to("fulltext_search").last().unwrap().clone();
    assert!(call.get("mode").is_none(), "{call}");
    assert!(call.get("match_scope").is_none(), "{call}");
}

/// While every field is searched, Tab does not pick one
#[tokio::test]
async fn test_fulltext_tab_keeps_all_fields() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    press_with(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.fulltext_state().unwrap().field, "bio");
    assert_eq!(
        app.fulltext_state().unwrap().searched_fields(),
        ["bio", "name"]
    );
    press_with(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.fulltext_state().unwrap().searched_fields(), ["name"]);
}

/// A minimum score that is not a number is not sent: the modal says why
#[tokio::test]
async fn test_fulltext_invalid_min_score_is_not_searched() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    type_text(&mut app, "rust").await;
    press_with(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL).await;
    for bad in ["abc", "inf", "NaN"] {
        app.fulltext_state_mut().unwrap().min_score = crate::widgets::TextInput::new(bad);
        press(&mut app, KeyCode::Enter).await;
        assert!(server.calls_to("fulltext_search").is_empty());
        assert_eq!(
            app.fulltext_state().unwrap().error.as_deref(),
            Some(t().invalid_min_score(bad).as_str())
        );
    }
}

/// With highlighting, a hit shows its snippet (golden "fulltext_search /
/// highlight") in place of the document preview, and the status line the
/// scope the search ran with
#[tokio::test]
async fn test_fulltext_highlights_and_scope_are_shown() {
    let server = two_collections();
    server.respond(
        "fulltext_search",
        wire(
            r#"{"results":[{"_id":1,"chunk_index":0,"content":"Rust is a safe systems programming language","title":"Rust Handbook","_score":1.0114801671683427,"_matched_tokens":["rust"],"_highlights":[{"field":"content","snippets":["<mark>Rust</mark> is a safe systems\nprogramming language"]}]}],"count":1,"match_scope":"document","qualified_doc_ids":7}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Enter).await;

    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("content: Rust is a safe systems programming"),
        "{screen}"
    );
    assert!(!screen.contains("<mark>"), "{screen}");
    assert!(!screen.contains("Rust Handbook"), "{screen}");
    assert!(screen.contains(t().fulltext_scope_document()), "{screen}");
    assert!(screen.contains(&t().qualified_documents(7)), "{screen}");
}

/// ^R shows how the selected field's index tokenizes the query (golden
/// "fulltext_analyze / inherited from index"); the next search shows hits again
#[tokio::test]
async fn test_fulltext_analyze_shows_the_tokens() {
    let server = two_collections();
    server.respond(
        "fulltext_analyze",
        wire(
            r#"{"input":"Running Rust programs","language":"English","accent_folding":true,"min_word_length":2,"tokens":[{"original":"Running","normalized":"running","stemmed":"run","kept":true},{"original":"Rust","normalized":"rust","stemmed":"rust","kept":true},{"original":"programs","normalized":"programs","stemmed":"program","kept":true}],"stop_words_removed":[],"final_tokens":["run","rust","program"],"inherited_from_index":true}"#,
        ),
    );
    server.respond("fulltext_search", fulltext_hits(1));
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    // Nothing to analyze yet
    press_with(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("fulltext_analyze").is_empty());
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "Running Rust programs").await;
    press_with(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL).await;

    let call = server.calls_to("fulltext_analyze").last().unwrap().clone();
    assert_eq!(call["text"], "Running Rust programs");
    assert_eq!(call["collection"], "users");
    assert_eq!(call["field"], "name");
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("run rust program"), "{screen}");
    assert!(screen.contains("programs → program"), "{screen}");
    assert!(
        screen.contains(&t().analysis_settings("English", true, 2)),
        "{screen}"
    );

    press(&mut app, KeyCode::Enter).await;
    assert!(app.fulltext_state().unwrap().analysis.is_none());
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("Rust developer 0"), "{screen}");

    // A failed analysis is shown, the hits stay
    server.fail("fulltext_analyze", "no fulltext index on name");
    press_with(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL).await;
    let state = app.fulltext_state().unwrap();
    assert!(state
        .error
        .as_deref()
        .unwrap()
        .contains("no fulltext index on name"));
    assert_eq!(state.results.len(), 1);
    assert!(state.analysis.is_none());
}

/// Every key of the help shows at 80×24, Esc last
#[tokio::test]
async fn test_fulltext_help_fits_a_small_terminal() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_fulltext_modal(&mut app);
    let screen = render_to_string(&app, 80, 24);
    for key in ["^F", "^O", "^G", "^T", "^N", "^R", "Esc"] {
        assert!(screen.contains(key), "{key}: {screen}");
    }
}

/// The create form makes fulltext and fuzzy indexes too (Ctrl+T), with
/// their options (golden "fulltext full" / "fuzzy full" arguments)
#[tokio::test]
async fn test_index_create_fulltext_and_fuzzy() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_index_create_form(&mut app, "bio").await;

    // Fulltext: language english, min word length 3, no accent folding
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.index_state().unwrap().create_kind,
        crate::state::index::IndexKind::Fulltext
    );
    assert_eq!(app.index_state().unwrap().field_input.value(), "bio");
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Backspace).await;
    type_text(&mut app, "3x").await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("[fulltext]"), "{screen}");
    assert!(screen.contains("english"), "{screen}");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("index_create").last().unwrap(),
        &json!({"type": "fulltext", "collection": "users", "field": "bio",
                "language": "english", "min_word_length": 3, "accent_folding": false})
    );
    let state = app.index_state().unwrap();
    assert_eq!(state.error, None);
    let message = state.message.clone().unwrap();
    assert!(
        message.contains("users_bio_fts") && message.contains("english"),
        "{message}"
    );
    // The form is back to a B+ tree's defaults
    assert!(!state.is_creating);
    assert_eq!(state.create_kind, crate::state::index::IndexKind::BTree);

    // Fuzzy: levenshtein, threshold 0.65
    press(&mut app, KeyCode::Char('n')).await;
    type_text(&mut app, "name").await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.index_state().unwrap().create_kind,
        crate::state::index::IndexKind::Fuzzy
    );
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Tab).await;
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "0.65").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("index_create").last().unwrap(),
        &json!({"type": "fuzzy", "collection": "users", "field": "name",
                "algorithm": "levenshtein", "threshold": 0.65})
    );
    assert_eq!(app.index_state().unwrap().error, None);

    // Defaults: the server's (golden "fulltext defaults" / "fuzzy defaults")
    for (presses, expected) in [
        (
            1,
            json!({"type": "fulltext", "collection": "users", "field": "x",
                   "language": "none", "min_word_length": 2, "accent_folding": true}),
        ),
        (
            2,
            json!({"type": "fuzzy", "collection": "users", "field": "x",
                   "algorithm": "jaro_winkler", "threshold": 0.8}),
        ),
    ] {
        press(&mut app, KeyCode::Char('n')).await;
        type_text(&mut app, "x").await;
        for _ in 0..presses {
            press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
        }
        press(&mut app, KeyCode::Enter).await;
        assert_eq!(server.calls_to("index_create").last().unwrap(), &expected);
    }
}

/// A fuzzy threshold outside 0–1 is not sent
#[tokio::test]
async fn test_index_create_fuzzy_rejects_a_bad_threshold() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_index_create_form(&mut app, "name").await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    for bad in ["1.5", "-0.1", "x", ""] {
        app.index_state_mut().unwrap().threshold = crate::widgets::TextInput::new(bad);
        press(&mut app, KeyCode::Enter).await;
        assert!(server.calls_to("index_create").is_empty(), "{bad}");
        assert_eq!(
            app.index_state().unwrap().error.as_deref(),
            Some(t().invalid_threshold(bad).as_str())
        );
    }
}

/// The kind cycles B+ tree → fulltext → fuzzy → B+ tree; a compound list
/// is the B+ tree's, and Tab goes round the kind's own fields
#[tokio::test]
async fn test_index_create_kind_switch() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_index_create_form(&mut app, "a, b").await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    assert!(app.index_state().unwrap().is_compound);
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    let state = app.index_state().unwrap();
    assert!(!state.is_compound);
    assert_eq!(state.form_field, 0);
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    for _ in 0..3 {
        press(&mut app, KeyCode::Tab).await;
    }
    assert_eq!(app.index_state().unwrap().form_field, 0);
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    assert_eq!(
        app.index_state().unwrap().create_kind,
        crate::state::index::IndexKind::BTree
    );
    // Space on an option is not typed into the field name
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char(' ')).await;
    assert_eq!(app.index_state().unwrap().field_input.value(), "a, b");
}

/// The vector index form sends the dimension, the metric, `max_vectors` and
/// the HNSW parameters typed (or pasted) into it, and starts again from the
/// server's defaults. Its fields are reached with the arrows: Tab switched
/// the modal's tab before the form saw it, so only the name was reachable
#[tokio::test]
async fn test_vector_index_create_sends_the_hnsw_parameters() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    shift(&mut app, 'V').await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "emb").await;
    press(&mut app, KeyCode::Down).await;
    type_text(&mut app, "3").await;
    // The metric: Space cycles it, Up comes back to it
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Up).await;
    press(&mut app, KeyCode::Char(' ')).await;
    // Tab switches the tab, not the field
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::BackTab).await;
    assert_eq!(app.vector_state().unwrap().create_form_field, 2);
    // max_vectors: 100000 → 5000
    press(&mut app, KeyCode::Down).await;
    for _ in 0..6 {
        press(&mut app, KeyCode::Backspace).await;
    }
    type_text(&mut app, "5000").await;
    // m: 16 → 32
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Backspace).await;
    press(&mut app, KeyCode::Backspace).await;
    type_text(&mut app, "32").await;
    // ef_construction: 200 → 2000
    press(&mut app, KeyCode::Down).await;
    type_text(&mut app, "0").await;
    // ef_search: 50 → 5064 (a paste keeps its digits)
    press(&mut app, KeyCode::Down).await;
    crate::handlers::handle_paste(&mut app, "6x4");
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("[5064]"), "{screen}");
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("index_create"),
        vec![
            json!({"type": "vector", "collection": "users", "field": "emb", "dim": 3,
                    "metric": "euclidean", "max_vectors": 5000, "m": 32,
                    "ef_construction": 2000, "ef_search": 5064})
        ]
    );
    let state = app.vector_state().unwrap();
    assert_eq!(state.error, None);
    assert_eq!(
        (
            state.max_vectors,
            state.m,
            state.ef_construction,
            state.ef_search
        ),
        (100_000, 16, 200, 50)
    );
}

/// An `index_list` answer with `type: fuzzy`: one jaro-winkler index (0.8)
/// per field
fn fuzzy_index_list(fields: &[&str]) -> serde_json::Value {
    let indexes = fields
        .iter()
        .map(|field| FuzzyIndexInfo {
            name: format!("users_{field}_fuzzy"),
            field: field.to_string(),
            algorithm: "jarowinkler".into(),
            threshold: 0.8,
            num_entries: 3,
        })
        .collect();
    to_value(IndexListResponse::Fuzzy(TypedIndexList::new(indexes))).unwrap()
}

/// a → z opens the fuzzy search on the collection's fuzzy indexes; it
/// sends the index's own algorithm and threshold by leaving them out, and
/// the chosen ones otherwise (golden "fuzzy_search / levenshtein")
#[tokio::test]
async fn test_fuzzy_search_sends_the_options() {
    let server = two_collections();
    server.respond(
        "fuzzy_search",
        wire(
            r#"{"results":[{"_id":3,"heading":"Python Guide","title":"Python Guide","_score":0.9166666666666666,"_matched_value":"Python Guide"}],"count":1}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    server.respond("index_list", fuzzy_index_list(&["name", "city"]));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('z')).await;
    assert_eq!(app.modal(), Some(Modal::Fuzzy), "{:?}", app.error_message);
    assert_eq!(
        server.calls_to("index_list").last().unwrap()["type"],
        "fuzzy"
    );
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(&t().fuzzy_index_default("jarowinkler", 0.8)),
        "{screen}"
    );

    type_text(&mut app, "Pyton").await;
    press(&mut app, KeyCode::Enter).await;
    let call = server.calls_to("fuzzy_search").last().unwrap().clone();
    assert_eq!(call["field"], "name");
    assert_eq!(call["query"], "Pyton");
    assert!(call.get("algorithm").is_none(), "{call}");
    assert!(call.get("threshold").is_none(), "{call}");
    assert_eq!(call["highlight"], false);
    assert_eq!(call["limit"], crate::state::FUZZY_LIMIT);
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("0.92  Python Guide"), "{screen}");

    // levenshtein (^G twice), threshold 0.5, highlight, the second field
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "0.5").await;
    assert_eq!(app.fuzzy_state().unwrap().query.value(), "Pyton");
    press(&mut app, KeyCode::Tab).await;
    assert!(app.fuzzy_state().unwrap().results.is_empty());
    press(&mut app, KeyCode::Enter).await;
    let call = server.calls_to("fuzzy_search").last().unwrap().clone();
    assert_eq!(call["field"], "city");
    assert_eq!(call["algorithm"], "levenshtein");
    assert_eq!(call["threshold"], 0.5);
    assert_eq!(call["highlight"], true);

    // Round the algorithms back to the index's own
    for _ in 0..2 {
        press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    }
    assert_eq!(app.fuzzy_state().unwrap().algorithm, None);
}

/// A highlighted hit shows its matched value with the term marked (golden
/// "fuzzy_search / highlight")
#[tokio::test]
async fn test_fuzzy_search_shows_the_highlight() {
    let server = two_collections();
    server.respond(
        "fuzzy_search",
        wire(
            r#"{"results":[{"_id":5,"heading":"Gardening","_score":0.9777777777777777,"_matched_value":"Gardening","_highlight":"<mark>Gardening</mark>"}],"count":1}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    server.respond("index_list", fuzzy_index_list(&["heading"]));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('z')).await;
    press_with(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "Gardenin").await;
    press(&mut app, KeyCode::Enter).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("0.98  Gardening"), "{screen}");
    assert!(!screen.contains("<mark>"), "{screen}");
    let small = render_to_string(&app, 80, 24);
    assert!(small.contains("0.98  Gardening"), "{small}");
    assert!(small.contains("^G"), "{small}");
}

/// Opening without a fuzzy index, or with a failed listing, says why; a
/// bad threshold is not sent; a failed search is shown
#[tokio::test]
async fn test_fuzzy_search_failures() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.fail("index_list", "connection reset by peer");
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('z')).await;
    assert_eq!(app.modal(), None);
    let error = app.error_message.clone().unwrap_or_default();
    assert!(error.contains("connection reset by peer"), "{error}");

    server.respond("index_list", fuzzy_index_list(&[]));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('z')).await;
    assert_eq!(app.modal(), None);
    assert_eq!(app.error_message.as_deref(), Some(t().no_fuzzy_index()));

    server.respond("index_list", fuzzy_index_list(&["name"]));
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('z')).await;
    type_text(&mut app, "x").await;
    for bad in ["1.5", "abc", "-1"] {
        app.fuzzy_state_mut().unwrap().threshold = crate::widgets::TextInput::new(bad);
        press(&mut app, KeyCode::Enter).await;
        assert!(server.calls_to("fuzzy_search").is_empty());
        assert_eq!(
            app.fuzzy_state().unwrap().error.as_deref(),
            Some(t().invalid_threshold(bad).as_str())
        );
    }
    app.fuzzy_state_mut().unwrap().threshold = crate::widgets::TextInput::default();
    server.fail("fuzzy_search", "Fuzzy index not found");
    press(&mut app, KeyCode::Enter).await;
    let state = app.fuzzy_state().unwrap();
    assert!(state
        .error
        .as_deref()
        .unwrap()
        .contains("Fuzzy index not found"));
    assert!(!state.loading);
}

/// The search tab sends the metadata filter (typed or pasted), the context
/// block format and the diagnostics flag; a bad filter is not sent
#[tokio::test]
async fn test_rag_search_sends_filter_format_and_debug() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "rust").await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "{\"year\": ").await;
    crate::handlers::handle_paste(&mut app, "2026}");
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("search").last().unwrap(),
        &json!({"collection": "users", "query": "rust", "filter": {"year": 2026}, "limit": 10, "format": "structured", "debug": true})
    );

    // An unparsable filter: no call, the reason shown
    app.rag_state_mut().unwrap().search_filter = crate::widgets::TextInput::new("{year");
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(server.calls_to("search").len(), 1);
    let parse_error = serde_json::from_str::<serde_json::Value>("{year").unwrap_err();
    assert_eq!(
        app.rag_state_mut().unwrap().error,
        Some(t().invalid_filter(&parse_error))
    );

    // The context block (^B), no filter
    app.rag_state_mut().unwrap().search_filter = crate::widgets::TextInput::default();
    press_with(&mut app, KeyCode::Char('b'), KeyModifiers::CONTROL).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    server.respond(
        "search",
        wire(
            r#"{"verdict":"unknown","context":"[1] Rust is a language.\n\n[2] Cargo builds it.","count":2,"trimmed":false,"degraded":"no embedding provider"}"#,
        ),
    );
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("search").last().unwrap(),
        &json!({"collection": "users", "query": "rust", "limit": 10, "format": "context_block", "debug": false})
    );
    let state = app.rag_state_mut().unwrap();
    assert_eq!(state.error, None);
    assert_eq!(state.message, Some(t().search_summary(2, 0, 0, false)));
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("[1] Rust is a language."), "{screen}");
    assert!(screen.contains("[2] Cargo builds it."), "{screen}");
    assert!(
        screen.contains(t().context_block_title(2).trim()),
        "{screen}"
    );
    assert!(
        screen.contains(&t().search_degraded("no embedding provider")),
        "{screen}"
    );

    // Asked for the context block, got documents: an error, nothing stale
    server.respond("search", trimmed_search_response());
    press(&mut app, KeyCode::Enter).await;
    let state = app.rag_state_mut().unwrap();
    assert_eq!(
        state.error.as_deref(),
        Some(t().unexpected_search_response())
    );
    assert_eq!(state.search_context, None);
    assert!(state.search_results.is_empty());
}

/// `debug: true` shows the diagnostics block above the documents
#[tokio::test]
async fn test_rag_search_shows_the_diagnostics() {
    let server = two_collections();
    server.respond(
        "search",
        wire(
            r#"{"verdict":"unknown","documents":[{"doc_id":"b00","title":"Needles","relevance":0.05,"passages":[{"text":"needle"}]}],"count":1,"trimmed":false,"diagnostics":{"stage":"A","fusion":"rrf","calibration":"none","hyde":"off","total_chunks":3,"qualified_doc_ids":null}}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    press_with(&mut app, KeyCode::Char('g'), KeyModifiers::CONTROL).await;
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains(&t().search_diagnostics("A", "rrf", "none", "off", 3)),
        "{screen}"
    );
    assert!(screen.contains("[Needles] needle"), "{screen}");
    let small = render_to_string(&app, 80, 24);
    assert!(small.contains("^D"), "{small}");
    assert!(small.contains("[Needles] needle"), "{small}");
}

/// ^D loads every chunk of the selected document with the collection's
/// text field (`rag_chunks_load`, pure load) and shows them in order; Esc
/// goes back to the results
#[tokio::test]
async fn test_rag_search_loads_the_whole_document() {
    let server = two_collections();
    server.respond("search", trimmed_search_response());
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "needle").await;
    press(&mut app, KeyCode::Enter).await;

    server.respond(
        "rag_collection_stats",
        wire(
            r#"{"collection":"users","rag_enabled":true,"config":{"embedding_field":"embedding","text_field":"body","text_fields":["body"],"provider":"ollama","language":"english","dimension":768,"created_at":"2026-12-01T00:00:00Z"},"stats":{"chunk_count":3,"source_document_count":1,"vector_indexes":[],"fulltext_indexes":[]},"provider_info":null}"#,
        ),
    );
    server.respond(
        "rag_chunks_load",
        wire(
            r#"{"results":[{"_id":1,"doc_id":"b00","chunk_index":0,"body":"First part."},{"_id":2,"doc_id":"b00","chunk_index":1,"body":"Second part."}],"count":2,"chunks_merged":1,"scored":false}"#,
        ),
    );
    let ctrl_d = crossterm::event::KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL);
    crate::handlers::handle_key(&mut app, ctrl_d).await;
    assert!(app.rag_state().unwrap().is_loading);
    app.settle().await;
    assert!(!app.rag_state().unwrap().is_loading);
    assert_eq!(
        server.calls_to("rag_chunks_load").last().unwrap(),
        &json!({"collection": "users", "doc_ids": ["b00"], "text_field": "body", "merge_chunks": true})
    );
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("First part."), "{screen}");
    assert!(screen.contains("Second part."), "{screen}");
    assert!(
        screen.contains(t().document_chunks_title("b00", 2, 1).trim()),
        "{screen}"
    );
    press(&mut app, KeyCode::Down).await;
    assert_eq!(
        app.rag_state_mut().unwrap().chunks.as_ref().unwrap().scroll,
        1
    );
    press(&mut app, KeyCode::Up).await;
    press(&mut app, KeyCode::Up).await;
    assert_eq!(
        app.rag_state_mut().unwrap().chunks.as_ref().unwrap().scroll,
        0
    );

    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert!(app.rag_state_mut().unwrap().chunks.is_none());
    let screen = render_to_string(&app, 120, 36);
    assert!(screen.contains("[Needles]"), "{screen}");

    // Without a RAG configuration the default text field; a failure is shown
    server.respond(
        "rag_collection_stats",
        wire(
            r#"{"collection":"users","rag_enabled":false,"config":null,"stats":{"chunk_count":3,"source_document_count":1,"vector_indexes":[],"fulltext_indexes":[]},"provider_info":null}"#,
        ),
    );
    server.fail("rag_chunks_load", "Collection not found");
    press_with(&mut app, KeyCode::Char('d'), KeyModifiers::CONTROL).await;
    assert_eq!(
        server.calls_to("rag_chunks_load").last().unwrap()["text_field"],
        "content"
    );
    let state = app.rag_state_mut().unwrap();
    assert!(state.chunks.is_none());
    assert!(!state.is_loading);
    let error = state.error.clone().unwrap_or_default();
    assert!(error.contains("Collection not found"), "{error}");
}

/// A document whose `doc_id` is not a string cannot be loaded: said, no call
#[tokio::test]
async fn test_rag_search_whole_document_needs_a_string_doc_id() {
    let server = two_collections();
    server.respond(
        "search",
        wire(
            r#"{"verdict":"unknown","documents":[{"doc_id":7,"relevance":0.05,"passages":[{"text":"seven"}]}],"count":1,"trimmed":false}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_rag_search(&mut app).await;
    type_text(&mut app, "seven").await;
    press(&mut app, KeyCode::Enter).await;
    press_with(&mut app, KeyCode::Char('d'), KeyModifiers::CONTROL).await;
    assert!(server.calls_to("rag_chunks_load").is_empty());
    assert_eq!(
        app.rag_state_mut().unwrap().error.as_deref(),
        Some(t().no_string_doc_id())
    );
}

/// The auto-embedding form (Models tab, `e`) starts from the collection's
/// configuration and sends the chosen fields, dimension, skip flag and
/// chunking with the selected provider; the model is the provider's, never
/// sent. Esc closes the form, not the modal; Tab moves in it.
#[tokio::test]
async fn test_rag_auto_embed_form_sends_the_options() {
    let server = two_collections();
    server.respond(
        "auto_embed_status",
        wire(
            r#"{"collection":"users","enabled":true,"config":{"source_field":"bio","target_field":"bio_vec","provider":"ollama","model":"m","dimension":3,"skip_if_exists":true,"chunking":{"mode":"markdown","chunk_size":800,"overlap":80}},"reembed_pending":false,"reembed_field":null}"#,
        ),
    );
    let mut app = app_with_server(&server).await;
    open_rag_models_tab(&mut app).await;
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("m, 3 dim, darabolás: markdown 800/80, meglévő vektort megtart"),
        "{screen}"
    );

    press(&mut app, KeyCode::Char('e')).await;
    assert!(server.calls_to("auto_embed_enable").is_empty());
    let form = app.rag_state().unwrap().auto_embed_form.clone().unwrap();
    assert_eq!(form.source.value(), "bio");
    assert_eq!(form.target.value(), "bio_vec");
    assert!(form.skip_if_exists);
    assert_eq!(form.chunking, Some(1));
    assert_eq!((form.chunk_size, form.overlap), (800, 80));

    // Back out and in: the form is gone, the modal stays
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.modal(), Some(Modal::Rag));
    assert!(app.rag_state().unwrap().auto_embed_form.is_none());
    press(&mut app, KeyCode::Char('e')).await;

    // Source "body"; Tab moves to the target, stays on the Models tab
    app.rag_state_mut()
        .unwrap()
        .auto_embed_form
        .as_mut()
        .unwrap()
        .source = crate::widgets::TextInput::default();
    type_text(&mut app, "body").await;
    press(&mut app, KeyCode::Tab).await;
    assert_eq!(app.rag_state().unwrap().active_tab, RagTab::Models);
    press(&mut app, KeyCode::Tab).await;
    // Dimension: typed 7, pasted 68
    press(&mut app, KeyCode::Char('7')).await;
    crate::handlers::handle_paste(&mut app, "6x8");
    press(&mut app, KeyCode::Down).await;
    // Skip flag off, chunking text → none → auto
    press(&mut app, KeyCode::Char(' ')).await;
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Char(' ')).await;
    assert_eq!(
        app.rag_state()
            .unwrap()
            .auto_embed_form
            .as_ref()
            .unwrap()
            .chunking,
        Some(2)
    );
    press(&mut app, KeyCode::Char(' ')).await;
    assert_eq!(
        app.rag_state()
            .unwrap()
            .auto_embed_form
            .as_ref()
            .unwrap()
            .chunking,
        None
    );
    press(&mut app, KeyCode::Char(' ')).await;
    // Chunk size 800 → 80 → 8 → 0 → 500
    press(&mut app, KeyCode::Down).await;
    for _ in 0..3 {
        press(&mut app, KeyCode::Backspace).await;
    }
    type_text(&mut app, "500").await;
    // Up goes back a field at a time
    press(&mut app, KeyCode::Up).await;
    press(&mut app, KeyCode::Up).await;
    assert_eq!(
        app.rag_state()
            .unwrap()
            .auto_embed_form
            .as_ref()
            .unwrap()
            .field,
        crate::state::rag::AutoEmbedField::SkipIfExists
    );
    let screen = render_to_string(&app, 80, 24);
    assert!(screen.contains(t().label_skip_if_exists()), "{screen}");
    assert!(
        screen.contains(&format!("[Esc] {}", t().key_cancel())),
        "{screen}"
    );

    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("auto_embed_enable"),
        vec![json!({"collection": "users", "source_field": "body",
            "target_field": "bio_vec", "provider": "length", "dimension": 768,
            "skip_if_exists": false,
            "chunking": {"mode": "auto", "chunk_size": 500, "overlap": 80}})]
    );
}

/// A refused enable keeps the form and shows the server's reason; an
/// accepted one closes it and reloads the status. Without a configuration
/// the form starts at the server's defaults (one text, no dimension).
#[tokio::test]
async fn test_rag_auto_embed_form_outcomes() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    server.respond(
        "auto_embed_status",
        wire(r#"{"collection":"users","enabled":false,"config":null}"#),
    );
    open_rag_models_tab(&mut app).await;
    press(&mut app, KeyCode::Char('e')).await;
    let form = app.rag_state().unwrap().auto_embed_form.clone().unwrap();
    assert_eq!(
        (form.source.value(), form.target.value()),
        ("content", "embedding")
    );
    assert_eq!(
        (form.dimension, form.chunking, form.skip_if_exists),
        (0, None, false)
    );

    server.fail("auto_embed_enable", "overlap must be less than chunk_size");
    press(&mut app, KeyCode::Enter).await;
    let state = app.rag_state().unwrap();
    assert!(state.auto_embed_form.is_some());
    assert!(!state.is_loading);
    let error = state.error.clone().unwrap_or_default();
    assert!(
        error.contains("overlap must be less than chunk_size"),
        "{error}"
    );
    let call = server.calls_to("auto_embed_enable").last().unwrap().clone();
    assert!(call.get("dimension").is_none(), "{call}");
    assert!(call.get("chunking").is_none(), "{call}");
    assert!(call.get("model").is_none(), "{call}");

    server.respond(
        "auto_embed_enable",
        wire(
            r#"{"success":true,"collection":"users","config":{"enabled":true,"source_field":"content","target_field":"embedding","provider":"ollama","model":"m","dimension":3,"skip_if_exists":false,"chunking":null},"existing_documents":2,"reembed":false,"backfill_job_id":"job_7","message":"Embedding 2 documents"}"#,
        ),
    );
    server.respond(
        "auto_embed_status",
        wire(
            r#"{"collection":"users","enabled":true,"config":{"source_field":"content","target_field":"embedding","provider":"ollama","model":"m","dimension":3,"skip_if_exists":false,"chunking":null},"reembed_pending":true,"reembed_field":"embedding__next"}"#,
        ),
    );
    press(&mut app, KeyCode::Enter).await;
    let state = app.rag_state().unwrap();
    assert!(state.auto_embed_form.is_none());
    assert_eq!(state.error, None);
    assert!(state
        .message
        .as_deref()
        .unwrap()
        .starts_with("Embedding 2 documents"));
    let screen = render_to_string(&app, 120, 36);
    assert!(
        screen.contains("Újrabeágyazás ide: embedding__next"),
        "{screen}"
    );
}

/// The collection admin modal open with `access`, on a server whose
/// `admin_collection_list` lists `users` (hidden), `visits` and a system
/// collection, with their flags
async fn admin_collections_app(
    server: &Arc<FakeServer>,
    access: crate::state::admin::AdminAccess,
) -> App {
    server.respond(
        "admin_collection_list",
        json!({
            "collections": ["visits", "users", "_system.acl"],
            "count": 3,
            "flags": {
                "_system.acl": {"is_system": true, "protected": true, "hidden": true},
                "users": {"is_system": false, "protected": false, "hidden": true},
                "visits": {"is_system": false, "protected": false, "hidden": false},
            }
        }),
    );
    let mut app = app_with_server(server).await;
    app.open_modal = Some(crate::app::OpenModal::AdminCollections(
        crate::state::admin::AdminCollectionsState::new(access),
    ));
    press(&mut app, KeyCode::Char('r')).await;
    app
}

fn local_admin() -> crate::state::admin::AdminAccess {
    crate::state::admin::AdminAccess::new(Some("adm"), true)
}

#[tokio::test]
async fn test_admin_collections_show_every_collection_with_its_flags() {
    let server = two_collections();
    let app = admin_collections_app(&server, local_admin()).await;

    assert_eq!(
        server.calls_to("admin_collection_list"),
        vec![json!({"admin_key": "adm"})]
    );
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("Kollekciók adminisztrálása"), "{screen}");
    // Sorted by name, the flags as words; the hidden `users` too
    let lines: Vec<&str> = screen.lines().collect();
    let row = |text: &str| {
        lines
            .iter()
            .position(|line| line.contains(text))
            .unwrap_or_else(|| panic!("{text}: {screen}"))
    };
    let acl = row("▶ _system.acl");
    assert!(lines[acl].contains("rendszer, védett, rejtett"), "{screen}");
    assert!(lines[acl + 1].contains("  users ") && lines[acl + 1].contains("rejtett"));
    assert!(lines[acl + 2].contains("  visits "), "{screen}");
    assert!(screen.contains("[h] rejtett"), "{screen}");
}

#[tokio::test]
async fn test_admin_collections_fit_a_small_terminal() {
    let server = two_collections();
    let app = admin_collections_app(&server, local_admin()).await;
    let screen = render_to_string(&app, 80, 24);
    assert!(screen.contains("rendszer, védett, rejtett"), "{screen}");
    // The help wraps instead of being cut: its last key is shown
    assert!(screen.contains("[Esc] Bezárás"), "{screen}");
}

#[tokio::test]
async fn test_admin_collection_flag_toggle_sends_only_that_flag() {
    let server = two_collections();
    server.respond(
        "admin_collection_set_flags",
        json!({"success": true, "collection": "users",
            "flags": {"is_system": null, "protected": null, "hidden": false}}),
    );
    let mut app = admin_collections_app(&server, local_admin()).await;
    press(&mut app, KeyCode::Char('j')).await;
    assert_eq!(
        app.admin_collections_state().unwrap().selected_name(),
        Some("users")
    );
    server.clear_calls();

    press(&mut app, KeyCode::Char('h')).await;

    // `users` is hidden: shown now, the other flags left as they are
    assert_eq!(
        server.calls_to("admin_collection_set_flags"),
        vec![json!({"collection": "users", "hidden": false, "admin_key": "adm"})]
    );
    let state = app.admin_collections_state().unwrap();
    assert_eq!(
        state.success.as_deref(),
        Some("„users”: rejtett – kikapcsolva")
    );
    // This list and the main one are reloaded (a shown collection joins it)
    assert_eq!(server.calls_to("admin_collection_list").len(), 1);
    assert_eq!(server.calls_to("collection_list").len(), 1);

    // The other flags, each the opposite of its value
    server.clear_calls();
    press(&mut app, KeyCode::Char('p')).await;
    press(&mut app, KeyCode::Char('s')).await;
    assert_eq!(
        server.calls_to("admin_collection_set_flags"),
        vec![
            json!({"collection": "users", "protected": true, "admin_key": "adm"}),
            json!({"collection": "users", "is_system": true, "admin_key": "adm"}),
        ]
    );
}

#[tokio::test]
async fn test_admin_collection_flag_failure_is_shown() {
    let server = two_collections();
    server.fail("admin_collection_set_flags", "Collection 'users' not found");
    let mut app = admin_collections_app(&server, local_admin()).await;
    press(&mut app, KeyCode::Char('j')).await;

    press(&mut app, KeyCode::Char('h')).await;

    let state = app.admin_collections_state().unwrap();
    assert!(state.success.is_none());
    let error = state.error.clone().unwrap_or_default();
    assert!(
        error.starts_with("A jelző beállítása sikertelen"),
        "{error}"
    );
    assert!(error.contains("not found"), "{error}");
}

#[tokio::test]
async fn test_admin_collection_flags_of_an_older_server_are_not_toggled() {
    let server = two_collections();
    server.respond(
        "admin_collection_list",
        json!({"collections": ["users"], "count": 1}),
    );
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::AdminCollections(
        crate::state::admin::AdminCollectionsState::new(local_admin()),
    ));
    press(&mut app, KeyCode::Char('r')).await;
    // In the row, before any message
    let screen = render_to_string(&app, 100, 30);
    let row = screen
        .lines()
        .find(|line| line.contains("a jelzők ismeretlenek"));
    assert!(row.is_some_and(|row| row.contains("▶ users")), "{screen}");

    press(&mut app, KeyCode::Char('h')).await;

    assert!(server.calls_to("admin_collection_set_flags").is_empty());
    let state = app.admin_collections_state().unwrap();
    assert_eq!(state.error.as_deref(), Some(t().flags_unknown()));
}

#[tokio::test]
async fn test_admin_system_collection_is_created_and_selected() {
    let server = two_collections();
    server.respond(
        "admin_collection_create_system",
        json!({"success": true, "collection": "_system.audit",
            "flags": {"is_system": true, "protected": true, "hidden": false}}),
    );
    let mut app = admin_collections_app(&server, local_admin()).await;
    press(&mut app, KeyCode::Char('n')).await;
    // An empty name is not sent
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("admin_collection_create_system").is_empty());
    assert_eq!(
        app.admin_collections_state().unwrap().error.as_deref(),
        Some(t().name_required())
    );

    type_text(&mut app, "_system.audit").await;
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("Az új rendszerkollekció neve"), "{screen}");
    server.respond(
        "admin_collection_list",
        json!({"collections": ["visits", "_system.audit", "users", "_system.acl"], "count": 4}),
    );
    server.clear_calls();
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("admin_collection_create_system"),
        vec![json!({"collection": "_system.audit", "admin_key": "adm"})]
    );
    let state = app.admin_collections_state().unwrap();
    assert_eq!(state.mode, crate::state::admin::AdminCollectionsMode::List);
    assert_eq!(
        state.success.as_deref(),
        Some("Rendszerkollekció létrehozva: _system.audit")
    );
    // The new collection is selected, not the one selected before (`_system.acl`)
    assert_eq!(state.selected_name(), Some("_system.audit"));
    assert_eq!(server.calls_to("admin_collection_list").len(), 1);
    assert_eq!(server.calls_to("collection_list").len(), 1);
}

#[tokio::test]
async fn test_admin_drop_needs_the_typed_name() {
    let server = two_collections();
    server.respond(
        "admin_collection_drop_protected",
        json!({"success": true, "dropped": "users"}),
    );
    let mut app = admin_collections_app(&server, local_admin()).await;
    press(&mut app, KeyCode::Char('j')).await;
    press_with(&mut app, KeyCode::Char('D'), KeyModifiers::SHIFT).await;
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("írd be: users"), "{screen}");

    // Another name: nothing is dropped
    type_text(&mut app, "visits").await;
    press(&mut app, KeyCode::Enter).await;
    assert!(server
        .calls_to("admin_collection_drop_protected")
        .is_empty());
    assert_eq!(
        app.admin_collections_state().unwrap().error.as_deref(),
        Some(t().drop_name_mismatch())
    );

    // Esc: back to the list, nothing dropped
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(
        app.admin_collections_state().unwrap().mode,
        crate::state::admin::AdminCollectionsMode::List
    );
    assert!(server
        .calls_to("admin_collection_drop_protected")
        .is_empty());

    press_with(&mut app, KeyCode::Char('D'), KeyModifiers::SHIFT).await;
    type_text(&mut app, "users").await;
    server.clear_calls();
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("admin_collection_drop_protected"),
        vec![json!({"collection": "users", "admin_key": "adm"})]
    );
    let state = app.admin_collections_state().unwrap();
    assert_eq!(state.mode, crate::state::admin::AdminCollectionsMode::List);
    assert_eq!(
        state.success.as_deref(),
        Some(t().collection_dropped("users").as_str())
    );
    assert_eq!(server.calls_to("collection_list").len(), 1);
}

#[tokio::test]
async fn test_admin_collections_send_no_key_to_a_remote_server() {
    let server = two_collections();
    let remote = crate::state::admin::AdminAccess::new(Some("adm"), false);
    let mut app = admin_collections_app(&server, remote).await;
    // A listed collection (as if loaded before): still no key goes out
    app.admin_collections_state_mut().unwrap().set_collections(
        crate::state::admin::AdminCollectionListResponse {
            collections: vec!["users".to_string()],
            count: 1,
            flags: Default::default(),
        },
    );
    for key in ['n', 's', 'p', 'h', 'D', 'r'] {
        press(&mut app, KeyCode::Char(key)).await;
    }

    assert!(server
        .calls()
        .iter()
        .all(|(tool, _)| !tool.starts_with("admin_")));
    let state = app.admin_collections_state().unwrap();
    assert_eq!(state.mode, crate::state::admin::AdminCollectionsMode::List);
    let screen = render_to_string(&app, 200, 30);
    assert!(screen.contains(t().admin_needs_localhost()), "{screen}");

    // Local, without a key: says what is missing
    let mut app =
        admin_collections_app(&server, crate::state::admin::AdminAccess::new(None, true)).await;
    press(&mut app, KeyCode::Char('n')).await;
    assert_eq!(
        app.admin_collections_state().unwrap().mode,
        crate::state::admin::AdminCollectionsMode::List
    );
    let screen = render_to_string(&app, 200, 30);
    assert!(screen.contains(t().admin_needs_key()), "{screen}");
}

#[tokio::test]
async fn test_admin_collections_from_the_actions_menu() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    let screen = render_to_string(&app, 100, 40);
    assert!(screen.contains("Kollekciók adminisztrálása"), "{screen}");
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.modal(), Some(Modal::AdminCollections));
}

#[tokio::test]
async fn test_acl_cleanup_is_confirmed_and_reports_the_orphans() {
    let server = two_collections();
    server.respond(
        "acl_cleanup",
        json!({"success": true, "orphans_found": 2, "orphans_deleted": 2,
            "collections": ["old", "temp"]}),
    );
    server.respond("acl_list", json!({"rules": [], "count": 0, "note": ""}));
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Acl(
        crate::modals::acl::AclState::new(),
    ));
    app.acl_state_mut().unwrap().is_localhost = true;
    let screen = render_to_string(&app, 200, 30);
    assert!(screen.contains("[c] árva szabályok törlése"), "{screen}");

    // The dialog starts on Cancel: Enter deletes nothing
    press(&mut app, KeyCode::Char('c')).await;
    assert_eq!(app.modal(), Some(Modal::Confirm));
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("Árva ACL-szabályok törlése"), "{screen}");
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("acl_cleanup").is_empty());
    assert_eq!(app.modal(), Some(Modal::Acl));

    press(&mut app, KeyCode::Char('c')).await;
    press(&mut app, KeyCode::Char('y')).await;

    assert_eq!(server.calls_to("acl_cleanup"), vec![json!({})]);
    assert_eq!(app.modal(), Some(Modal::Acl));
    let state = app.acl_state_mut().unwrap();
    assert_eq!(
        state.success.as_deref(),
        Some("2 árva ACL-szabály törölve: old, temp")
    );
    assert_eq!(server.calls_to("acl_list").len(), 1);
}

#[tokio::test]
async fn test_acl_cleanup_needs_a_local_server() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    app.open_modal = Some(crate::app::OpenModal::Acl(
        crate::modals::acl::AclState::new(),
    ));
    app.acl_state_mut().unwrap().is_localhost = false;
    press(&mut app, KeyCode::Char('c')).await;
    assert_eq!(app.modal(), Some(Modal::Acl));
    let screen = render_to_string(&app, 100, 30);
    assert!(!screen.contains("árva szabályok"), "{screen}");
}

#[tokio::test]
async fn test_admin_drop_failure_is_shown() {
    let server = two_collections();
    server.fail(
        "admin_collection_drop_protected",
        "Collection 'users' not found",
    );
    let mut app = admin_collections_app(&server, local_admin()).await;
    press(&mut app, KeyCode::Char('j')).await;
    press_with(&mut app, KeyCode::Char('D'), KeyModifiers::SHIFT).await;
    type_text(&mut app, "users").await;
    press(&mut app, KeyCode::Enter).await;

    let state = app.admin_collections_state().unwrap();
    assert_eq!(state.mode, crate::state::admin::AdminCollectionsMode::List);
    assert!(state.success.is_none());
    let error = state.error.clone().unwrap_or_default();
    assert!(error.starts_with("Törlés sikertelen"), "{error}");
    assert!(error.contains("not found"), "{error}");
}

/// The MCP browser over scripted lists: two resources, a prompt without
/// arguments and one with a required and an optional argument
async fn mcp_browser_app(server: &Arc<FakeServer>) -> App {
    server.respond(
        "resources/list",
        json!({"resources": [
            {"uri": "ironbase://stats", "name": "Database Statistics",
                "description": "Overall database statistics and metrics",
                "mimeType": "application/json"},
            {"uri": "ironbase://collections/users", "name": "users",
                "description": "Collection: users", "mimeType": "application/json"},
        ]}),
    );
    server.respond(
        "prompts/list",
        json!({"prompts": [
            {"name": "best-practices", "description": "Guidelines for safe operations",
                "arguments": []},
            {"name": "discover-schema", "description": "Analyze a collection's structure",
                "arguments": [
                    {"name": "collection", "description": "The collection name", "required": true},
                    {"name": "sample_size", "description": "Documents to sample", "required": false},
                ]},
        ]}),
    );
    let mut app = app_with_server(server).await;
    crate::handlers::open_mcp_browser(&mut app).await;
    app
}

fn prompt_result(text: &str) -> Value {
    json!({"messages": [{"role": "user", "content": {"type": "text", "text": text}}]})
}

#[tokio::test]
async fn test_mcp_browser_lists_the_resources_and_the_prompts() {
    let server = two_collections();
    let mut app = mcp_browser_app(&server).await;

    assert_eq!(app.modal(), Some(Modal::McpBrowser));
    assert_eq!(server.calls_to("resources/list").len(), 1);
    assert_eq!(server.calls_to("prompts/list").len(), 1);
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("Erőforrások (2)"), "{screen}");
    assert!(screen.contains("Promptok (2)"), "{screen}");
    assert!(
        line_with(&screen, "▶ Database Statistics").contains("ironbase://stats"),
        "{screen}"
    );
    // (the main pane behind lists `users` too)
    assert!(
        line_with(&screen, "ironbase://collections/users").contains("  users "),
        "{screen}"
    );

    press(&mut app, KeyCode::Tab).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(
        line_with(&screen, "▶ best-practices").contains("Guidelines for safe operations"),
        "{screen}"
    );
    press(&mut app, KeyCode::Char('j')).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("▶ discover-schema"), "{screen}");
}

#[tokio::test]
async fn test_mcp_browser_reads_the_selected_resource() {
    let server = two_collections();
    server.respond(
        "resources/read",
        json!({"contents": [{"uri": "ironbase://collections/users",
            "mimeType": "application/json", "text": "{\n  \"documentCount\": 4\n}"}]}),
    );
    let mut app = mcp_browser_app(&server).await;

    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("resources/read"),
        vec![json!({"uri": "ironbase://collections/users"})]
    );
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("ironbase://collections/users"), "{screen}");
    assert!(screen.contains("\"documentCount\": 4"), "{screen}");
    assert!(screen.contains("[y] "), "{screen}");

    // Esc goes back to the list, the selection kept
    press(&mut app, KeyCode::Esc).await;
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("▶ users"), "{screen}");
    assert_eq!(app.modal(), Some(Modal::McpBrowser));
}

#[tokio::test]
async fn test_mcp_browser_gets_a_prompt_without_arguments_at_once() {
    let server = two_collections();
    server.respond(
        "prompts/get",
        prompt_result("# Best practices\nCount first."),
    );
    let mut app = mcp_browser_app(&server).await;

    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Enter).await;

    assert_eq!(
        server.calls_to("prompts/get"),
        vec![json!({"name": "best-practices", "arguments": {}})]
    );
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("[user]"), "{screen}");
    assert!(screen.contains("Count first."), "{screen}");
}

#[tokio::test]
async fn test_mcp_browser_asks_for_the_prompt_arguments() {
    let server = two_collections();
    server.respond(
        "prompts/get",
        prompt_result("Analyze the schema of 'users'"),
    );
    let mut app = mcp_browser_app(&server).await;

    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::Enter).await;

    let screen = render_to_string(&app, 120, 30);
    assert!(
        screen.contains("„discover-schema” argumentumai"),
        "{screen}"
    );
    assert!(
        line_with(&screen, "collection*:").contains("The collection name"),
        "{screen}"
    );
    assert!(line_with(&screen, "sample_size:").contains("Documents to sample"));

    // The required argument is empty: nothing is sent
    press(&mut app, KeyCode::Enter).await;
    assert!(server.calls_to("prompts/get").is_empty());
    let screen = render_to_string(&app, 120, 30);
    assert!(
        screen.contains("Kötelező argumentum: collection"),
        "{screen}"
    );

    // `j` is typed into the field, not a navigation key; the optional
    // argument is left out while empty
    type_text(&mut app, "jobs").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("prompts/get"),
        vec![json!({"name": "discover-schema", "arguments": {"collection": "jobs"}})]
    );
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("Analyze the schema of 'users'"), "{screen}");

    // Back on the list, again with both: each as a string
    press(&mut app, KeyCode::Esc).await;
    press(&mut app, KeyCode::Enter).await;
    type_text(&mut app, "users").await;
    press(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "5").await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(
        server.calls_to("prompts/get")[1],
        json!({"name": "discover-schema",
            "arguments": {"collection": "users", "sample_size": "5"}})
    );
}

#[tokio::test]
async fn test_mcp_browser_failures_are_shown() {
    let server = two_collections();
    server.fail("resources/read", "Unknown resource type in URI");
    let mut app = mcp_browser_app(&server).await;

    press(&mut app, KeyCode::Enter).await;

    let state = app.mcp_browser_state().unwrap();
    assert_eq!(state.view, crate::state::mcp::McpView::List);
    let error = state.error.clone().unwrap_or_default();
    assert!(error.starts_with("Az olvasás sikertelen"), "{error}");
    assert!(error.contains("Unknown resource type"), "{error}");

    server.fail("prompts/list", "boom");
    press(&mut app, KeyCode::Char('r')).await;
    let error = app.mcp_browser_state().unwrap().error.clone();
    assert!(
        error
            .as_deref()
            .unwrap_or_default()
            .starts_with("prompts/list:"),
        "{error:?}"
    );
}

#[tokio::test]
async fn test_mcp_browser_content_scrolls_within_its_lines() {
    let server = two_collections();
    let text: Vec<String> = (1..=60).map(|i| format!("line {i}")).collect();
    server.respond("prompts/get", prompt_result(&text.join("\n")));
    let mut app = mcp_browser_app(&server).await;
    press(&mut app, KeyCode::Tab).await;
    press(&mut app, KeyCode::Enter).await;

    press(&mut app, KeyCode::Char('j')).await;
    press(&mut app, KeyCode::PageDown).await;
    assert_eq!(app.mcp_browser_state().unwrap().scroll, 11);
    press(&mut app, KeyCode::Char('G')).await;
    // "[user]" + 60 lines: the last line on top at most
    assert_eq!(app.mcp_browser_state().unwrap().scroll, 60);
    let screen = render_to_string(&app, 120, 30);
    assert!(screen.contains("line 60"), "{screen}");
    press(&mut app, KeyCode::Char('g')).await;
    assert_eq!(app.mcp_browser_state().unwrap().scroll, 0);
}

#[tokio::test]
async fn test_mcp_browser_fits_a_small_terminal() {
    let server = two_collections();
    let app = mcp_browser_app(&server).await;
    let screen = render_to_string(&app, 80, 24);
    assert!(screen.contains("Erőforrások (2)"), "{screen}");
    assert!(screen.contains("▶ Database Statistics"), "{screen}");
    assert!(screen.contains("[Esc]"), "{screen}");
}

#[tokio::test]
async fn test_mcp_browser_from_the_actions_menu_and_the_server_info() {
    let server = two_collections();
    let mut app = app_with_server(&server).await;
    press(&mut app, KeyCode::Char('a')).await;
    let screen = render_to_string(&app, 100, 40);
    assert!(screen.contains("MCP-erőforrások és promptok"), "{screen}");
    press(&mut app, KeyCode::Char('p')).await;
    assert_eq!(app.modal(), Some(Modal::McpBrowser));

    press(&mut app, KeyCode::Esc).await;
    server.respond("db_stats", wire(DB_STATS));
    shift(&mut app, 'I').await;
    let screen = render_to_string(&app, 140, 45);
    assert!(
        screen.contains("[m] MCP-erőforrások és promptok"),
        "{screen}"
    );
    press(&mut app, KeyCode::Char('m')).await;
    assert_eq!(app.modal(), Some(Modal::McpBrowser));
}

#[tokio::test]
async fn test_server_info_shows_the_ping_and_the_prompts() {
    let server = two_collections();
    server.respond("db_stats", wire(DB_STATS));
    server.respond(
        "prompts/list",
        json!({"prompts": [{"name": "acl-guide", "description": "ACL rules", "arguments": []}]}),
    );
    let mut app = app_with_server(&server).await;
    let discovered = server.calls_to("server/discover").len();

    shift(&mut app, 'I').await;

    // The round trip of a `server/discover` (2026-07-28 has no `ping`)
    assert_eq!(server.calls_to("server/discover").len(), discovered + 1);
    let screen = render_to_string(&app, 140, 60);
    assert!(
        line_with(&screen, &format!("{}:", t().label_ping())).contains(" ms"),
        "{screen}"
    );
    assert!(
        line_with(&screen, "acl-guide").contains("ACL rules"),
        "{screen}"
    );

    // A failed ping is shown in its row; the rest of the modal stays
    server.fail("server/discover", "no answer");
    press(&mut app, KeyCode::Char('r')).await;
    let screen = render_to_string(&app, 140, 60);
    assert!(
        line_with(&screen, &format!("{}:", t().label_ping())).contains("no answer"),
        "{screen}"
    );
    assert!(screen.contains("acl-guide"), "{screen}");
}
