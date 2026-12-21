//! Key handlers: connection (server URL, API key, TLS check)

use crate::app::App;
use crate::i18n::{t, Op};
use crate::state::open_state;
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Connection modal keys: Tab / Shift+Tab move between the fields, Space
/// toggles the TLS check, Enter connects, Esc closes (the connection, if
/// any, stays as it was)
pub(crate) async fn handle_connect_key_async(app: &mut App, key: KeyCode, modifiers: KeyModifiers) {
    match key {
        KeyCode::Esc => app.close_modal(),
        KeyCode::Tab if !modifiers.contains(KeyModifiers::SHIFT) => {
            open_state!(app, Connect).next_field()
        }
        KeyCode::BackTab | KeyCode::Tab => open_state!(app, Connect).prev_field(),
        KeyCode::Enter => {
            let state = open_state!(app, Connect);
            let url = state.url.value().trim().to_string();
            if url.is_empty() {
                state.error = Some(t().url_required().to_string());
                return;
            }
            let (api_key, insecure) = (state.api_key_value(), state.insecure);
            match app.connect_http_async(&url, api_key, insecure).await {
                Ok(()) => app.close_modal(),
                Err(e) => {
                    open_state!(app, Connect).error = Some(t().failed(Op::Connect, &e));
                }
            }
        }
        _ => {
            open_state!(app, Connect).handle_input(Input::Key(key, modifiers));
        }
    }
}
