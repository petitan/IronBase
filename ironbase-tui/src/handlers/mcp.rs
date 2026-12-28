//! Key handlers: the MCP resources and prompts browser

use crate::app::App;
use crate::i18n::{t, Op};
use crate::state::mcp::{McpBrowserState, McpTab, McpView};
use crate::state::{open_state, OpenModal};
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};

/// Open the browser and load both lists
pub(crate) async fn open_mcp_browser(app: &mut App) {
    app.open_modal = Some(OpenModal::McpBrowser(McpBrowserState::new()));
    refresh(app).await;
}

/// Reload both lists (`resources/list`, `prompts/list`)
async fn refresh(app: &mut App) {
    let Some(ref db) = app.db else {
        open_state!(app, McpBrowser).set_error(t().no_connection().to_string());
        return;
    };
    let (resources, prompts) = tokio::join!(db.resources_list(), db.prompts_list());
    let state = open_state!(app, McpBrowser);
    match (resources, prompts) {
        (Ok(resources), Ok(prompts)) => state.set_lists(resources, prompts),
        (Err(e), _) => state.set_error(format!("resources/list: {}", t().error(&e.to_string()))),
        (_, Err(e)) => state.set_error(format!("prompts/list: {}", t().error(&e.to_string()))),
    }
}

/// Read the selected resource (`resources/read`)
async fn read_resource(app: &mut App) {
    let Some(uri) = open_state!(app, McpBrowser)
        .selected_resource()
        .map(|r| r.uri.clone())
    else {
        return;
    };
    let Some(ref db) = app.db else { return };
    match db.resources_read(&uri).await {
        Ok(response) => open_state!(app, McpBrowser).show_resource(&uri, response),
        Err(e) => open_state!(app, McpBrowser).set_error(t().failed(Op::Read, &e)),
    }
}

/// Get the selected prompt (`prompts/get`) with the typed arguments
async fn get_prompt(app: &mut App) {
    let state = open_state!(app, McpBrowser);
    let Some(name) = state.selected_prompt().map(|p| p.name.clone()) else {
        return;
    };
    let arguments = match state.argument_values() {
        Ok(arguments) => arguments,
        Err(missing) => {
            state.set_error(t().argument_required(&missing));
            return;
        }
    };
    let Some(ref db) = app.db else { return };
    match db.prompts_get(&name, &arguments).await {
        Ok(response) => open_state!(app, McpBrowser).show_prompt(&name, response),
        Err(e) => open_state!(app, McpBrowser).set_error(t().failed(Op::Read, &e)),
    }
}

/// Enter on the list: read the resource, or get the prompt (asking for its
/// arguments first, if it takes any)
async fn open_selected(app: &mut App) {
    let state = open_state!(app, McpBrowser);
    match state.tab {
        McpTab::Resources => read_resource(app).await,
        McpTab::Prompts => match state.selected_prompt() {
            Some(prompt) if !prompt.arguments.is_empty() => state.start_arguments(),
            Some(_) => get_prompt(app).await,
            None => {}
        },
    }
}

/// Copy the shown text to the clipboard
fn copy_content(state: &mut McpBrowserState) {
    match arboard::Clipboard::new() {
        Ok(mut clipboard) => match clipboard.set_text(&state.content) {
            Ok(()) => {
                let preview: String = state.content.chars().take(50).collect();
                state.set_success(t().copied(&preview));
            }
            Err(e) => state.set_error(t().failed(Op::Copy, &e)),
        },
        Err(e) => state.set_error(t().clipboard_unavailable(&e)),
    }
}

/// MCP browser modal key handler
pub(crate) async fn handle_mcp_browser_key_async(
    app: &mut App,
    key: KeyCode,
    modifiers: KeyModifiers,
) {
    let state = open_state!(app, McpBrowser);
    match state.view {
        McpView::List => match key {
            KeyCode::Esc => app.close_modal(),
            KeyCode::Tab | KeyCode::BackTab => state.switch_tab(),
            KeyCode::Down | KeyCode::Char('j') => state.select_next(),
            KeyCode::Up | KeyCode::Char('k') => state.select_prev(),
            KeyCode::Enter => open_selected(app).await,
            KeyCode::Char('r') => {
                state.error = None;
                state.success = None;
                refresh(app).await;
            }
            _ => {}
        },
        McpView::Arguments => match key {
            KeyCode::Esc => state.back_to_list(),
            KeyCode::Enter => get_prompt(app).await,
            KeyCode::Tab | KeyCode::Down => state.focus_next_argument(),
            KeyCode::BackTab | KeyCode::Up => state.focus_prev_argument(),
            _ => {
                state.handle_input(Input::Key(key, modifiers));
            }
        },
        McpView::Content => match key {
            KeyCode::Esc | KeyCode::Char('q') => state.back_to_list(),
            KeyCode::Down | KeyCode::Char('j') => state.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => state.scroll_by(-1),
            KeyCode::PageDown => state.scroll_by(10),
            KeyCode::PageUp => state.scroll_by(-10),
            KeyCode::Home | KeyCode::Char('g') => state.scroll = 0,
            KeyCode::End | KeyCode::Char('G') => state.scroll_to_end(),
            KeyCode::Char('y') => copy_content(state),
            _ => {}
        },
    }
}
