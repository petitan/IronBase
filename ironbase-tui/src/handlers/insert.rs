//! Key handlers: insert

use crate::app::App;
use crate::state::open_state;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Async insert key handler
pub(crate) async fn handle_insert_key_async(app: &mut App, key: KeyCode, modifiers: KeyModifiers) {
    match (key, modifiers) {
        // Unsaved changes: the first Esc warns, the second discards
        (KeyCode::Esc, _) => {
            if open_state!(app, Insert).request_close() {
                app.close_modal();
            }
        }
        (KeyCode::Char('s'), KeyModifiers::CONTROL) => {
            app.execute_insert_async().await;
        }
        // The editor takes the rest
        _ => {
            open_state!(app, Insert).handle_input(Input::Key(key, modifiers));
        }
    }
}
