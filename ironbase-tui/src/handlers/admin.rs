//! Key handlers: collection administration (`admin_collection_*`)

use crate::app::App;
use crate::db::DbWrapper;
use crate::i18n::{t, Op};
use crate::state::admin::{
    AdminAccess, AdminCollectionListResponse, AdminCollectionsMode, AdminCollectionsState,
    CollectionFlag,
};
use crate::state::{open_state, OpenModal};
use crate::widgets::Input;
use crossterm::event::{KeyCode, KeyModifiers};
use ironbase_mcp_types::params::{AdminCollectionParams, AdminFlagsParams, AdminKeyParams};
use ironbase_mcp_types::tools::{
    AdminCollectionCreateSystem, AdminCollectionDropProtected, AdminCollectionList,
    AdminCollectionSetFlags,
};

/// Every collection with its flags (`admin_collection_list`)
async fn load_admin_collections(
    db: &DbWrapper,
    admin_key: &str,
) -> anyhow::Result<AdminCollectionListResponse> {
    let args = AdminKeyParams {
        admin_key: Some(admin_key.to_string()),
    };
    db.call::<AdminCollectionList>(&args).await
}

/// Open the modal and, with a usable admin key, load the list
pub(crate) async fn open_admin_collections(app: &mut App) {
    let access = AdminAccess::from_env(app.connection_type.is_localhost());
    app.open_modal = Some(OpenModal::AdminCollections(AdminCollectionsState::new(
        access,
    )));
    refresh(app).await;
}

/// Reload the list; a failed reload is reported next to the outcome of the
/// change before it (which it does not hide)
async fn refresh(app: &mut App) {
    let Some(admin_key) = open_state!(app, AdminCollections).access.usable() else {
        return;
    };
    let Some(ref db) = app.db else { return };
    match load_admin_collections(db, &admin_key).await {
        Ok(response) => open_state!(app, AdminCollections).set_collections(response),
        Err(e) => {
            let state = open_state!(app, AdminCollections);
            let reload = t().failed(Op::LoadCollections, &e);
            let outcome = state.success.take().or(state.error.take());
            state.set_error(match outcome {
                Some(outcome) => format!("{outcome} ({reload})"),
                None => reload,
            });
        }
    }
}

/// After a change: this list, and the main collection list (a hidden,
/// shown or dropped collection changes it)
async fn after_change(app: &mut App) {
    refresh(app).await;
    app.reload_collections_async().await;
}

async fn create_system_collection(app: &mut App) {
    let state = open_state!(app, AdminCollections);
    let name = state.input.value().trim().to_string();
    if name.is_empty() {
        state.set_error(t().name_required().to_string());
        return;
    }
    let Some(admin_key) = state.access.usable() else {
        return;
    };
    let Some(ref db) = app.db else { return };
    let args = AdminCollectionParams {
        collection: name,
        admin_key: Some(admin_key),
    };
    match db.call::<AdminCollectionCreateSystem>(&args).await {
        Ok(created) => {
            let state = open_state!(app, AdminCollections);
            state.set_success(t().system_collection_created(&created.collection));
            state.back_to_list();
            after_change(app).await;
            // The new collection is selected
            let state = open_state!(app, AdminCollections);
            if let Some(i) = state
                .collections
                .iter()
                .position(|c| c.name == created.collection)
            {
                state.selected = i;
            }
        }
        Err(e) => open_state!(app, AdminCollections).set_error(t().failed(Op::Create, &e)),
    }
}

async fn toggle_flag(app: &mut App, flag: CollectionFlag) {
    let state = open_state!(app, AdminCollections);
    let Some(admin_key) = state.access.usable() else {
        return;
    };
    if state.selected().is_some_and(|c| c.flags.is_none()) {
        state.set_error(t().flags_unknown().to_string());
        return;
    }
    let Some((collection, value)) = state.toggled(flag) else {
        return;
    };
    let Some(ref db) = app.db else { return };
    // Only the switched flag: the others stay as the server has them
    let args = AdminFlagsParams {
        collection: collection.clone(),
        is_system: (flag == CollectionFlag::System).then_some(value),
        protected: (flag == CollectionFlag::Protected).then_some(value),
        hidden: (flag == CollectionFlag::Hidden).then_some(value),
        admin_key: Some(admin_key),
    };
    match db.call::<AdminCollectionSetFlags>(&args).await {
        Ok(_) => {
            open_state!(app, AdminCollections).set_success(t().collection_flag_set(
                &collection,
                flag,
                value,
            ));
            after_change(app).await;
        }
        Err(e) => open_state!(app, AdminCollections).set_error(t().failed(Op::SetFlags, &e)),
    }
}

async fn force_drop(app: &mut App) {
    let state = open_state!(app, AdminCollections);
    let Some(collection) = state.drop_target() else {
        state.set_error(t().drop_name_mismatch().to_string());
        return;
    };
    let Some(admin_key) = state.access.usable() else {
        return;
    };
    let Some(ref db) = app.db else { return };
    let args = AdminCollectionParams {
        collection,
        admin_key: Some(admin_key),
    };
    match db.call::<AdminCollectionDropProtected>(&args).await {
        Ok(dropped) => {
            let state = open_state!(app, AdminCollections);
            state.set_success(t().collection_dropped(&dropped.dropped));
            state.back_to_list();
            after_change(app).await;
        }
        Err(e) => {
            let state = open_state!(app, AdminCollections);
            state.set_error(t().failed(Op::Delete, &e));
            state.back_to_list();
        }
    }
}

/// Collection administration modal key handler
pub(crate) async fn handle_admin_collections_key_async(
    app: &mut App,
    key: KeyCode,
    modifiers: KeyModifiers,
) {
    let state = open_state!(app, AdminCollections);
    let can_admin = state.access.can_admin();
    match state.mode {
        AdminCollectionsMode::List => match key {
            KeyCode::Esc => app.close_modal(),
            KeyCode::Down | KeyCode::Char('j') => state.select_next(),
            KeyCode::Up | KeyCode::Char('k') => state.select_prev(),
            KeyCode::Char('n') if can_admin => state.start_create(),
            KeyCode::Char('D') if can_admin => state.start_drop(),
            KeyCode::Char('r') if can_admin => {
                state.success = None;
                state.error = None;
                refresh(app).await;
            }
            KeyCode::Char('s') if can_admin => toggle_flag(app, CollectionFlag::System).await,
            KeyCode::Char('p') if can_admin => toggle_flag(app, CollectionFlag::Protected).await,
            KeyCode::Char('h') if can_admin => toggle_flag(app, CollectionFlag::Hidden).await,
            _ => {}
        },
        AdminCollectionsMode::Create => match key {
            KeyCode::Esc => state.back_to_list(),
            KeyCode::Enter => create_system_collection(app).await,
            _ => {
                state.handle_input(Input::Key(key, modifiers));
            }
        },
        AdminCollectionsMode::ConfirmDrop => match key {
            KeyCode::Esc => state.back_to_list(),
            KeyCode::Enter => force_drop(app).await,
            _ => {
                state.handle_input(Input::Key(key, modifiers));
            }
        },
    }
}
