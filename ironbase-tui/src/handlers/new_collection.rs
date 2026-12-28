//! Key handlers: new_collection

use crate::app::{App, OpenModal};
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Async new collection key handler
pub(crate) async fn handle_new_collection_key_async(
    app: &mut App,
    key: KeyCode,
    modifiers: KeyModifiers,
) {
    match key {
        KeyCode::Esc => app.close_modal(),
        KeyCode::Enter => {
            let renaming = matches!(
                app.open_modal(),
                Some(OpenModal::NewCollection(state)) if state.rename_from.is_some()
            );
            if renaming {
                app.rename_collection_async().await;
            } else {
                app.create_collection_async().await;
            }
        }
        _ => {
            if let Some(OpenModal::NewCollection(state)) = app.open_modal_mut() {
                state.handle_input(Input::Key(key, modifiers));
            }
        }
    }
}
