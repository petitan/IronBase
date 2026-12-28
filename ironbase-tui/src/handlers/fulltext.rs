//! Key handlers: fulltext

use crate::app::{App, FulltextState, OpenModal};
use crate::i18n::{t, Op};
use crate::runtime::{Slot, Update};
use crate::state::fulltext::FulltextScope;
use crate::state::open_state;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};
use ironbase_mcp_types::tools::{FulltextAnalyze, FulltextSearch};

/// Open fulltext search modal
pub(crate) async fn handle_fulltext_open(app: &mut App) {
    // Need to have a selected collection
    if app.collections.is_empty() {
        app.set_error(t().select_collection_first());
        return;
    }

    let collection = app.current_collection_name().unwrap_or_default();
    if collection.is_empty() {
        app.set_error(t().select_collection_first());
        return;
    }

    // The fields of the collection's fulltext indexes, as the server reports them
    let indexed_fields: Vec<String> = if let Some(ref db) = app.db {
        match db.fulltext_indexes(collection).await {
            Ok(indexes) => indexes.into_iter().map(|idx| idx.field).collect(),
            // A failed listing is not "no index": show why it failed
            Err(e) => {
                app.set_error(t().failed(Op::LoadFulltextIndexes, &e));
                return;
            }
        }
    } else {
        Vec::new()
    };

    if indexed_fields.is_empty() {
        app.set_error(t().no_fulltext_index());
        return;
    }

    app.open_modal = Some(OpenModal::Fulltext(FulltextState::new(
        collection.to_string(),
        indexed_fields,
    )));
}

/// Async fulltext key handler
pub(crate) async fn handle_fulltext_key_async(
    app: &mut App,
    key: KeyCode,
    modifiers: KeyModifiers,
) {
    match key {
        KeyCode::Esc => app.close_modal(),
        KeyCode::Tab => open_state!(app, Fulltext).next_field(),
        // Plain j/k belong to the query input; results: arrows or Ctrl+j/k
        KeyCode::Up => open_state!(app, Fulltext).select_up(),
        KeyCode::Down => open_state!(app, Fulltext).select_down(),
        KeyCode::Char('k') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).select_up()
        }
        KeyCode::Char('j') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).select_down()
        }
        KeyCode::Char('f') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).toggle_all_fields()
        }
        KeyCode::Char('o') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).toggle_and_mode()
        }
        KeyCode::Char('g') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).toggle_chunk_scope()
        }
        KeyCode::Char('t') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).toggle_highlight()
        }
        KeyCode::Char('n') if modifiers == KeyModifiers::CONTROL => {
            open_state!(app, Fulltext).switch_focus()
        }
        KeyCode::Char('r') if modifiers == KeyModifiers::CONTROL => analyze_query(app),
        KeyCode::Enter => search(app),
        _ => {
            open_state!(app, Fulltext).handle_input(Input::Key(key, modifiers));
        }
    }
}

/// Run the query with the options (in the background: the screen keeps drawing)
fn search(app: &mut App) {
    let state = open_state!(app, Fulltext);
    if state.query.is_empty() {
        return;
    }
    let args = match state.search_params() {
        Ok(args) => args,
        Err(text) => {
            state.error = Some(t().invalid_min_score(&text));
            return;
        }
    };
    let Some(db) = app.db.clone() else {
        return;
    };
    state.loading = true;
    app.tasks.spawn(Slot::Modal, async move {
        let result = db.call::<FulltextSearch>(&args).await;
        Box::new(move |app: &mut App| {
            let Some(state) = app.fulltext_state_mut() else {
                return;
            };
            state.loading = false;
            state.analysis = None;
            match result {
                Ok(response) => {
                    state.results = response.results;
                    state.selected_result = 0;
                    state.scope = Some(FulltextScope {
                        match_scope: response.match_scope,
                        qualified: response.qualified_doc_ids,
                    });
                    state.error = None;
                }
                Err(e) => {
                    state.error = Some(format!("{}", e));
                    state.results.clear();
                    state.scope = None;
                }
            }
        }) as Update
    });
}

/// Show how the selected field's index tokenizes the query
fn analyze_query(app: &mut App) {
    let state = open_state!(app, Fulltext);
    if state.query.is_empty() {
        return;
    }
    let args = state.analyze_params();
    let Some(db) = app.db.clone() else {
        return;
    };
    state.loading = true;
    app.tasks.spawn(Slot::Modal, async move {
        let result = db.call::<FulltextAnalyze>(&args).await;
        Box::new(move |app: &mut App| {
            let Some(state) = app.fulltext_state_mut() else {
                return;
            };
            state.loading = false;
            match result {
                Ok(analysis) => {
                    state.analysis = Some(analysis);
                    state.error = None;
                }
                Err(e) => state.error = Some(format!("{}", e)),
            }
        }) as Update
    });
}
