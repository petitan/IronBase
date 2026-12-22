//! Collection administration state (`admin_collection_*`): every collection,
//! the hidden ones too, with its flags

use crate::widgets::{Input, InputOutcome, TextInput};
pub use ironbase_mcp_types::responses::{AdminCollectionListResponse, CollectionFlags};

/// The admin key (`IRONBASE_ADMIN_KEY`) and whether the TUI may send it:
/// only to a local server, never over a non-loopback connection
#[derive(Debug, Clone, Default)]
pub struct AdminAccess {
    key: Option<String>,
    is_localhost: bool,
}

/// `IRONBASE_ADMIN_KEY`, if set; masked in the log from here on, even if the
/// server echoes it in an error text
pub fn admin_key_from_env() -> Option<String> {
    let key = std::env::var("IRONBASE_ADMIN_KEY").ok();
    if let Some(key) = &key {
        crate::logging::register_secret(key);
    }
    key
}

impl AdminAccess {
    /// The environment's admin key, for a server that is local or not
    pub fn from_env(is_localhost: bool) -> Self {
        Self {
            key: admin_key_from_env(),
            is_localhost,
        }
    }

    #[cfg(test)]
    pub fn new(key: Option<&str>, is_localhost: bool) -> Self {
        Self {
            key: key.map(str::to_string),
            is_localhost,
        }
    }

    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    pub fn is_localhost(&self) -> bool {
        self.is_localhost
    }

    /// Admin operations are possible: a key and a local server
    pub fn can_admin(&self) -> bool {
        self.usable().is_some()
    }

    /// The admin key to send, only to a local server
    pub fn usable(&self) -> Option<String> {
        self.key.clone().filter(|_| self.is_localhost)
    }
}

/// A collection flag `admin_collection_set_flags` switches
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionFlag {
    System,
    Protected,
    Hidden,
}

impl CollectionFlag {
    pub fn of(self, flags: &CollectionFlags) -> bool {
        match self {
            CollectionFlag::System => flags.is_system,
            CollectionFlag::Protected => flags.protected,
            CollectionFlag::Hidden => flags.hidden,
        }
    }
}

/// A listed collection; `flags` is `None` from a server that does not send
/// them (before 1.0.716)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCollection {
    pub name: String,
    pub flags: Option<CollectionFlags>,
}

/// What the modal shows
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdminCollectionsMode {
    #[default]
    List,
    /// Typing the name of a new system collection
    Create,
    /// Typing the selected collection's name to drop it for good
    ConfirmDrop,
}

/// The collection administration modal's state
#[derive(Debug, Clone, Default)]
pub struct AdminCollectionsState {
    pub access: AdminAccess,
    pub mode: AdminCollectionsMode,
    /// Sorted by name
    pub collections: Vec<AdminCollection>,
    pub selected: usize,
    /// The new collection's name, or the name typed to confirm a drop
    pub input: TextInput,
    pub error: Option<String>,
    pub success: Option<String>,
    /// The list was loaded at least once
    pub loaded: bool,
}

impl AdminCollectionsState {
    pub fn new(access: AdminAccess) -> Self {
        Self {
            access,
            ..Self::default()
        }
    }

    /// Show a fresh list, sorted by name; the selection stays on the same
    /// collection while it is listed
    pub fn set_collections(&mut self, response: AdminCollectionListResponse) {
        let selected = self.selected_name().map(str::to_string);
        let mut collections: Vec<AdminCollection> = response
            .collections
            .into_iter()
            .map(|name| AdminCollection {
                flags: response.flags.get(&name).copied(),
                name,
            })
            .collect();
        collections.sort_by(|a, b| a.name.cmp(&b.name));
        self.collections = collections;
        self.selected = selected
            .and_then(|name| self.collections.iter().position(|c| c.name == name))
            .unwrap_or(0)
            .min(self.collections.len().saturating_sub(1));
        self.loaded = true;
    }

    pub fn selected(&self) -> Option<&AdminCollection> {
        self.collections.get(self.selected)
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.selected().map(|c| c.name.as_str())
    }

    pub fn select_next(&mut self) {
        if !self.collections.is_empty() {
            self.selected = (self.selected + 1) % self.collections.len();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.collections.is_empty() {
            self.selected = self
                .selected
                .checked_sub(1)
                .unwrap_or(self.collections.len() - 1);
        }
    }

    /// The selected collection and `flag`'s new value: the opposite of its
    /// current one (`None` without a selection or without known flags)
    pub fn toggled(&self, flag: CollectionFlag) -> Option<(String, bool)> {
        let collection = self.selected()?;
        let flags = collection.flags.as_ref()?;
        Some((collection.name.clone(), !flag.of(flags)))
    }

    pub fn start_create(&mut self) {
        self.mode = AdminCollectionsMode::Create;
        self.input.clear();
        self.clear_messages();
    }

    pub fn start_drop(&mut self) {
        if self.selected().is_some() {
            self.mode = AdminCollectionsMode::ConfirmDrop;
            self.input.clear();
            self.clear_messages();
        }
    }

    /// Back to the list (the message of what happened stays)
    pub fn back_to_list(&mut self) {
        self.mode = AdminCollectionsMode::List;
        self.input.clear();
    }

    /// The collection to drop: the selected one, if its name was typed exactly
    pub fn drop_target(&self) -> Option<String> {
        self.selected_name()
            .filter(|name| *name == self.input.value())
            .map(str::to_string)
    }

    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        match self.mode {
            AdminCollectionsMode::Create | AdminCollectionsMode::ConfirmDrop => {
                let outcome = self.input.apply(input);
                if outcome == InputOutcome::Changed {
                    self.error = None;
                }
                outcome
            }
            AdminCollectionsMode::List => InputOutcome::Ignored,
        }
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.success = None;
    }

    pub fn set_success(&mut self, message: String) {
        self.success = Some(message);
        self.error = None;
    }

    fn clear_messages(&mut self) {
        self.error = None;
        self.success = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn flags(is_system: bool, protected: bool, hidden: bool) -> CollectionFlags {
        CollectionFlags {
            is_system,
            protected,
            hidden,
        }
    }

    fn response(names: &[&str], with_flags: bool) -> AdminCollectionListResponse {
        AdminCollectionListResponse {
            collections: names.iter().map(|n| n.to_string()).collect(),
            count: names.len(),
            flags: if with_flags {
                names
                    .iter()
                    .map(|n| (n.to_string(), flags(n.starts_with('_'), false, false)))
                    .collect()
            } else {
                BTreeMap::new()
            },
        }
    }

    #[test]
    fn test_admin_key_only_for_a_local_server() {
        assert_eq!(
            AdminAccess::new(Some("k"), true).usable().as_deref(),
            Some("k")
        );
        assert!(AdminAccess::new(Some("k"), false).usable().is_none());
        assert!(!AdminAccess::new(None, true).can_admin());
    }

    #[test]
    fn test_list_is_sorted_and_keeps_the_selection_by_name() {
        let mut state = AdminCollectionsState::new(AdminAccess::default());
        state.set_collections(response(&["users", "_system.acl", "logs"], true));
        let names: Vec<&str> = state.collections.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["_system.acl", "logs", "users"]);
        state.select_next();
        state.select_next();
        assert_eq!(state.selected_name(), Some("users"));

        // A new collection sorts before it: the selection follows the name
        state.set_collections(response(&["users", "_system.acl", "logs", "a"], true));
        assert_eq!(state.selected_name(), Some("users"));
        // Gone: back within the list
        state.set_collections(response(&["a"], true));
        assert_eq!(state.selected_name(), Some("a"));
        state.set_collections(response(&[], true));
        assert_eq!(state.selected, 0);
        assert!(state.selected().is_none());
    }

    #[test]
    fn test_toggle_needs_known_flags() {
        let mut state = AdminCollectionsState::new(AdminAccess::default());
        state.set_collections(response(&["_system.audit"], true));
        assert_eq!(
            state.toggled(CollectionFlag::System),
            Some(("_system.audit".to_string(), false))
        );
        assert_eq!(
            state.toggled(CollectionFlag::Hidden),
            Some(("_system.audit".to_string(), true))
        );

        // An older server: no flags, no toggle
        state.set_collections(response(&["_system.audit"], false));
        assert_eq!(state.toggled(CollectionFlag::System), None);
    }

    #[test]
    fn test_drop_needs_the_exact_name() {
        let mut state = AdminCollectionsState::new(AdminAccess::default());
        state.set_collections(response(&["users"], true));
        state.start_drop();
        assert_eq!(state.mode, AdminCollectionsMode::ConfirmDrop);
        state.handle_input(Input::Paste("user"));
        assert_eq!(state.drop_target(), None);
        state.handle_input(Input::Paste("s "));
        assert_eq!(state.drop_target(), None);
        state.input.clear();
        state.handle_input(Input::Paste("users"));
        assert_eq!(state.drop_target().as_deref(), Some("users"));
    }
}
