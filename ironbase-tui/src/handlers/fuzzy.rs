//! Key handlers: fuzzy search

use crate::app::{App, OpenModal};
use crate::i18n::{t, Op};
use crate::runtime::{Slot, Update};
use crate::state::open_state;
use crate::state::FuzzyState;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};
use ironbase_mcp_types::tools::FuzzySearch;

/// Open the fuzzy search modal on the selected collection's fuzzy indexes
pub(crate) async fn handle_fuzzy_open(app: &mut App) {
    let Some(collection) = app.current_collection_name().map(String::from) else {
        app.set_error(t().select_collection_first());
        return;
    };
    let Some(ref db) = app.db else {
        app.set_error(t().no_database());
        return;
    };
    let indexes = match db.fuzzy_indexes(&collection).await {
        Ok(indexes) => indexes,
        // A failed listing is not "no index": show why it failed
        Err(e) => {
            app.set_error(t().failed(Op::LoadFuzzyIndexes, &e));
            return;
        }
    };
    if indexes.is_empty() {
        app.set_error(t().no_fuzzy_index());
        return;
    }
    app.open_modal = Some(OpenModal::Fuzzy(FuzzyState::new(collection, indexes)));
}

/// Fuzzy search key handler
pub(crate) async fn handle_fuzzy_key_async(app: &mut App, key: KeyCode, modifiers: KeyModifiers) {
    let ctrl = modifiers == KeyModifiers::CONTROL;
    match key {
        KeyCode::Esc => app.close_modal(),
        KeyCode::Tab => open_state!(app, Fuzzy).next_index(),
        // Plain j/k belong to the inputs; results: arrows or Ctrl+j/k
        KeyCode::Up => open_state!(app, Fuzzy).select_up(),
        KeyCode::Down => open_state!(app, Fuzzy).select_down(),
        KeyCode::Char('k') if ctrl => open_state!(app, Fuzzy).select_up(),
        KeyCode::Char('j') if ctrl => open_state!(app, Fuzzy).select_down(),
        KeyCode::Char('g') if ctrl => open_state!(app, Fuzzy).next_algorithm(),
        KeyCode::Char('t') if ctrl => open_state!(app, Fuzzy).toggle_highlight(),
        KeyCode::Char('n') if ctrl => open_state!(app, Fuzzy).switch_focus(),
        KeyCode::Enter => search(app),
        _ => {
            open_state!(app, Fuzzy).handle_input(Input::Key(key, modifiers));
        }
    }
}

/// Run the query with the options (in the background: the screen keeps drawing)
fn search(app: &mut App) {
    let state = open_state!(app, Fuzzy);
    if state.query.is_empty() {
        return;
    }
    let args = match state.search_params() {
        Ok(args) => args,
        Err(text) => {
            state.error = Some(t().invalid_threshold(&text));
            return;
        }
    };
    let Some(db) = app.db.clone() else {
        return;
    };
    state.loading = true;
    app.tasks.spawn(Slot::Modal, async move {
        let result = db.call::<FuzzySearch>(&args).await;
        Box::new(move |app: &mut App| {
            let Some(state) = app.fuzzy_state_mut() else {
                return;
            };
            state.loading = false;
            match result {
                Ok(response) => {
                    state.results = response.results;
                    state.selected_result = 0;
                    state.error = None;
                }
                Err(e) => {
                    state.error = Some(format!("{}", e));
                    state.results.clear();
                }
            }
        }) as Update
    });
}
