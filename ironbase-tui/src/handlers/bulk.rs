//! Key handlers: bulk write

use crate::app::App;
use crate::state::{open_state, BulkField};
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Async bulk write key handler
pub(crate) async fn handle_bulk_key_async(app: &mut App, key: KeyCode, modifiers: KeyModifiers) {
    match (key, modifiers) {
        (KeyCode::Esc, _) => app.close_modal(),
        // Ctrl+S = preview: the number of documents, then a confirm dialog
        (KeyCode::Char('s'), KeyModifiers::CONTROL) => app.preview_bulk_write_async().await,
        // Ctrl+G = next operation: update, delete, insert
        (KeyCode::Char('g'), KeyModifiers::CONTROL) => open_state!(app, Bulk).next_op(),
        // Ctrl+O = the other field
        (KeyCode::Char('o'), KeyModifiers::CONTROL) => open_state!(app, Bulk).switch_focus(),
        // Ctrl+U = upsert on or off (update only)
        (KeyCode::Char('u'), KeyModifiers::CONTROL) => open_state!(app, Bulk).toggle_upsert(),
        // In the one-line filter Tab moves on and Enter previews; in the
        // editor Tab indents and Enter is a new line
        (KeyCode::Tab, KeyModifiers::NONE) | (KeyCode::BackTab, _)
            if open_state!(app, Bulk).focus == BulkField::Filter =>
        {
            open_state!(app, Bulk).switch_focus()
        }
        (KeyCode::Enter, KeyModifiers::NONE)
            if open_state!(app, Bulk).focus == BulkField::Filter =>
        {
            app.preview_bulk_write_async().await
        }
        _ => {
            open_state!(app, Bulk).handle_input(Input::Key(key, modifiers));
        }
    }
}
