//! Key handlers: distinct values

use crate::app::App;
use crate::state::open_state;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Async distinct values key handler
pub(crate) async fn handle_distinct_key_async(
    app: &mut App,
    key: KeyCode,
    modifiers: KeyModifiers,
) {
    match (key, modifiers) {
        (KeyCode::Esc, _) => app.close_modal(),
        (KeyCode::Enter, _) => app.run_distinct_async().await,
        // Plain j/k belong to the field input; values: arrows or Ctrl+j/k
        (KeyCode::Up, _) | (KeyCode::Char('k'), KeyModifiers::CONTROL) => {
            open_state!(app, Distinct).select_up()
        }
        (KeyCode::Down, _) | (KeyCode::Char('j'), KeyModifiers::CONTROL) => {
            open_state!(app, Distinct).select_down()
        }
        _ => {
            open_state!(app, Distinct).handle_input(Input::Key(key, modifiers));
        }
    }
}
