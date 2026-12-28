//! Key handlers: schema editor

use crate::app::App;
use crate::state::open_state;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Async schema editor key handler
pub(crate) async fn handle_schema_key_async(app: &mut App, key: KeyCode, modifiers: KeyModifiers) {
    match (key, modifiers) {
        // Unsaved changes: the first Esc warns, the second discards
        (KeyCode::Esc, _) => {
            if open_state!(app, Schema).request_close() {
                app.close_modal();
            }
        }
        (KeyCode::Char('s'), KeyModifiers::CONTROL) => app.save_schema_async().await,
        // The editor takes the rest
        _ => {
            open_state!(app, Schema).handle_input(Input::Key(key, modifiers));
        }
    }
}
