//! Key handlers: transaction

use crate::app::App;
use crossterm::event::KeyCode;

/// Transaction modal: begin, commit, roll back, refresh the server's status
pub(crate) async fn handle_transaction_key_async(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Esc | KeyCode::Char('q') => app.close_modal(),
        KeyCode::Char('b') => app.begin_transaction_async().await,
        KeyCode::Char('c') => app.commit_transaction_async().await,
        KeyCode::Char('a') => app.rollback_transaction_async().await,
        KeyCode::Char('r') => app.refresh_transaction_status_async().await,
        _ => {}
    }
}
