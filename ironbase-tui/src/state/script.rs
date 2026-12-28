//! IronRhai Script Editor State

use crate::widgets::{Input, InputOutcome, TextArea, TextInput};
use serde_json::Value;

/// Script mode - browse, edit, new, history, inline
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptMode {
    #[default]
    Browse,
    Edit,
    New,
    History,
    Inline,
}

/// Pending confirmation action for script modal
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptConfirmAction {
    /// Discard unsaved changes and go back
    DiscardChanges,
    /// Delete the selected script
    DeleteScript,
}

/// Script editor focus area
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptFocus {
    #[default]
    List,
    Name,
    Description,
    Tags,
    /// The scripts run before this one (`script_run`), comma-separated
    Dependencies,
    Editor,
    Params,
    History,
}

// The browse list entries and the history versions: the server's own types
pub use ironbase_mcp_types::responses::{ScriptInfo, ScriptStats, ScriptVersion};

/// Script execution result
#[derive(Debug, Clone)]
pub struct ScriptResult {
    pub success: bool,
    pub result: Value,
    pub logs: Vec<String>,
    pub error: Option<String>,
    pub execution_time_ms: u64,
}

/// IronRhai script editor state
#[derive(Debug, Clone)]
pub struct ScriptState {
    // Editor
    pub editor: TextArea,

    // Metadata
    pub name: TextInput,
    pub description: TextInput,
    pub tags: Vec<String>,
    pub selected_tag: usize,
    pub tag_input: TextInput,
    pub tag_input_active: bool,
    /// The scripts this one depends on, comma-separated: saved with it, and
    /// `script_run` runs them first
    pub dependencies: TextInput,
    pub version: u32,

    // Execution
    pub params_input: TextInput,
    pub result: Option<ScriptResult>,

    // UI state
    pub focus: ScriptFocus,
    pub mode: ScriptMode,
    pub error: Option<String>,
    pub message: Option<String>,
    pub dirty: bool,
    pub loading: bool,
    pub confirm_action: Option<ScriptConfirmAction>,

    // Browse mode
    pub scripts: Vec<ScriptInfo>,
    pub selected_script: usize,

    /// Run statistics of a listed script (`s`), shown while it is selected
    pub stats: Option<ScriptStats>,

    // History mode
    pub versions: Vec<ScriptVersion>,
    pub selected_version: usize,
    /// A version number typed in the history (0: none), loaded with Enter
    pub version_input: usize,

    /// The script as the server has it (loaded or last saved): a save that
    /// only changes its tags needs no new version
    pub saved: Option<SavedScript>,
}

/// A stored script's name, code, description, tags and dependencies
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedScript {
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
}

/// What a save of the editor's script has to send
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptChange {
    /// Nothing differs from the stored script
    None,
    /// Only the tags differ: removed, added (no new version)
    Tags {
        removed: Vec<String>,
        added: Vec<String>,
    },
    /// The code, description, dependencies or name differs, or the script
    /// is new: `script_save`
    Save,
}

impl Default for ScriptState {
    fn default() -> Self {
        Self {
            editor: TextArea::with_cursor("// IronRhai script\n", 1, 0),
            name: TextInput::default(),
            description: TextInput::default(),
            tags: Vec::new(),
            selected_tag: 0,
            tag_input: TextInput::default(),
            tag_input_active: false,
            dependencies: TextInput::default(),
            version: 0,
            params_input: TextInput::new("{}"),
            result: None,
            focus: ScriptFocus::List,
            mode: ScriptMode::Browse,
            error: None,
            message: None,
            dirty: false,
            loading: false,
            confirm_action: None,
            scripts: Vec::new(),
            selected_script: 0,
            stats: None,
            versions: Vec::new(),
            selected_version: 0,
            version_input: 0,
            saved: None,
        }
    }
}

impl ScriptState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reset to browse mode
    pub fn reset_to_browse(&mut self) {
        self.saved = None;
        self.mode = ScriptMode::Browse;
        self.focus = ScriptFocus::List;
        self.error = None;
        self.message = None;
        self.dirty = false;
        self.confirm_action = None;
        self.stop_tag_typing();
    }

    /// Leave the tag being typed (a mode change must not carry it over)
    fn stop_tag_typing(&mut self) {
        self.tag_input.clear();
        self.tag_input_active = false;
    }

    /// Start new script
    pub fn start_new(&mut self) {
        self.saved = None;
        self.mode = ScriptMode::New;
        self.focus = ScriptFocus::Name;
        self.editor = TextArea::with_cursor("// IronRhai script\n", 1, 0);
        self.name.clear();
        self.description.clear();
        self.tags.clear();
        self.selected_tag = 0;
        self.stop_tag_typing();
        self.dependencies.clear();
        self.version = 0;
        self.params_input.set_value("{}");
        self.result = None;
        self.error = None;
        self.message = None;
        self.dirty = false;
    }

    /// Load script for editing
    pub fn load_script(
        &mut self,
        name: String,
        code: String,
        desc: Option<String>,
        tags: Vec<String>,
        dependencies: Vec<String>,
        version: u32,
    ) {
        self.mode = ScriptMode::Edit;
        self.focus = ScriptFocus::Editor;
        self.editor = TextArea::new(&code);
        self.saved = Some(SavedScript {
            name: name.clone(),
            code,
            description: desc.clone(),
            tags: tags.clone(),
            dependencies: dependencies.clone(),
        });
        self.name.set_value(name);
        self.description.set_value(desc.unwrap_or_default());
        self.tags = tags;
        self.selected_tag = 0;
        self.stop_tag_typing();
        self.dependencies.set_value(dependencies.join(", "));
        self.version = version;
        self.result = None;
        self.error = None;
        self.message = None;
        self.dirty = false;
    }

    /// Switch to history mode
    pub fn enter_history(&mut self) {
        self.mode = ScriptMode::History;
        self.focus = ScriptFocus::History;
        self.selected_version = 0;
    }

    /// Switch to inline mode (ad-hoc execution)
    pub fn enter_inline(&mut self) {
        self.saved = None;
        self.mode = ScriptMode::Inline;
        self.focus = ScriptFocus::Editor;
        self.editor = TextArea::with_cursor("// Ad-hoc script\n", 1, 0);
        self.name.set_value("[inline]");
        self.description.clear();
        self.tags.clear();
        self.selected_tag = 0;
        self.stop_tag_typing();
        self.dependencies.clear();
        self.version = 0;
        self.result = None;
        self.error = None;
        self.dirty = false;
    }

    // === Editor operations ===

    /// A key for the focused one-line field (name, description, the tag
    /// being typed, the dependencies, params); a change clears the error, and a change of the
    /// name or description makes the script dirty
    pub fn handle_field_input(&mut self, input: Input) -> InputOutcome {
        let outcome = match self.focus {
            ScriptFocus::Name => self.name.apply(input),
            ScriptFocus::Description => self.description.apply(input),
            ScriptFocus::Tags if self.tag_input_active => self.tag_input.apply(input),
            ScriptFocus::Dependencies => self.dependencies.apply(input),
            ScriptFocus::Params => self.params_input.apply(input),
            _ => InputOutcome::Ignored,
        };
        if outcome == InputOutcome::Changed {
            if matches!(
                self.focus,
                ScriptFocus::Name | ScriptFocus::Description | ScriptFocus::Dependencies
            ) {
                self.dirty = true;
            }
            self.error = None;
        }
        outcome
    }

    /// Edit the focused field or the code; nothing while a confirmation is
    /// shown
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        if self.confirm_action.is_some() {
            return InputOutcome::Ignored;
        }
        match self.focus {
            ScriptFocus::Editor => self.handle_editor_input(input),
            _ => self.handle_field_input(input),
        }
    }

    /// A key for the code editor; an edit marks the script changed
    pub fn handle_editor_input(&mut self, input: Input) -> InputOutcome {
        let outcome = self.editor.apply(input);
        if outcome == InputOutcome::Changed {
            self.dirty = true;
            self.error = None;
        }
        outcome
    }

    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            ScriptFocus::Name => ScriptFocus::Description,
            ScriptFocus::Description => ScriptFocus::Tags,
            ScriptFocus::Tags => ScriptFocus::Dependencies,
            ScriptFocus::Dependencies => ScriptFocus::Editor,
            ScriptFocus::Editor => ScriptFocus::Params,
            ScriptFocus::Params => ScriptFocus::Name,
            other => other,
        };
        self.stop_tag_typing();
    }

    pub fn prev_focus(&mut self) {
        self.focus = match self.focus {
            ScriptFocus::Name => ScriptFocus::Params,
            ScriptFocus::Description => ScriptFocus::Name,
            ScriptFocus::Tags => ScriptFocus::Description,
            ScriptFocus::Dependencies => ScriptFocus::Tags,
            ScriptFocus::Editor => ScriptFocus::Dependencies,
            ScriptFocus::Params => ScriptFocus::Editor,
            other => other,
        };
        self.stop_tag_typing();
    }

    /// The dependency names, as `script_save` takes them
    pub fn dependency_list(&self) -> Vec<String> {
        self.dependencies
            .value()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(String::from)
            .collect()
    }

    /// Whether what runs is the stored script: same name, code and
    /// dependencies (a changed description or tag does not change the run).
    /// Then it runs as that script (`script_run`: its dependencies first,
    /// counted in its stats); anything else runs as typed (`script_exec`)
    pub fn runs_saved_script(&self) -> bool {
        matches!(self.mode, ScriptMode::Edit | ScriptMode::New)
            && self.saved.as_ref().is_some_and(|saved| {
                saved.name == self.name.value()
                    && saved.code == self.editor.text()
                    && saved.dependencies == self.dependency_list()
            })
    }

    /// The description as a save sends it (empty: none)
    pub fn description_value(&self) -> Option<String> {
        Some(self.description.value().to_string()).filter(|d| !d.is_empty())
    }

    /// What differs from the stored script (see [`ScriptChange`])
    pub fn change(&self) -> ScriptChange {
        let Some(ref saved) = self.saved else {
            return ScriptChange::Save;
        };
        if saved.name != self.name.value()
            || saved.code != self.editor.text()
            || saved.description != self.description_value()
            || saved.dependencies != self.dependency_list()
        {
            return ScriptChange::Save;
        }
        let removed: Vec<String> = saved
            .tags
            .iter()
            .filter(|tag| !self.tags.contains(tag))
            .cloned()
            .collect();
        let added: Vec<String> = self
            .tags
            .iter()
            .filter(|tag| !saved.tags.contains(tag))
            .cloned()
            .collect();
        if removed.is_empty() && added.is_empty() {
            ScriptChange::None
        } else {
            ScriptChange::Tags { removed, added }
        }
    }

    /// The editor's script is now the stored one
    pub fn mark_saved(&mut self) {
        self.saved = Some(SavedScript {
            name: self.name.value().to_string(),
            code: self.editor.text(),
            description: self.description_value(),
            tags: self.tags.clone(),
            dependencies: self.dependency_list(),
        });
        self.dirty = false;
    }

    /// Open a stored version in the editor, read-only: saving it makes a
    /// new version (the history's Enter and a typed version number)
    pub fn show_version(&mut self, version: &ScriptVersion) {
        self.editor = TextArea::new(&version.code);
        self.mode = ScriptMode::Edit;
        self.focus = ScriptFocus::Editor;
        self.version_input = 0;
        self.error = None;
        self.message = Some(crate::i18n::t().version_loaded_readonly(version.version));
        // Marked dirty so the user knows it's not the current version
        self.dirty = true;
    }

    /// The selected script's statistics, if loaded for it
    pub fn selected_stats(&self) -> Option<&ScriptStats> {
        let selected = self.scripts.get(self.selected_script)?;
        self.stats
            .as_ref()
            .filter(|stats| stats.name == selected.name)
    }

    // === Tag operations ===

    pub fn add_tag(&mut self) {
        if !self.tag_input.is_empty() {
            let tag = self.tag_input.value().trim().to_string();
            if !self.tags.contains(&tag) {
                self.tags.push(tag);
                self.dirty = true;
            }
            self.tag_input.clear();
            self.tag_input_active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    /// Only a tag difference is a tag change; the code, the description,
    /// the dependencies or the name make it a new version; a new or inline script, or one
    /// after going back to the list, is never compared to an earlier one
    #[test]
    fn test_change_compares_with_the_stored_script() {
        let tags = |list: &[&str]| list.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let mut state = ScriptState::new();
        let load = |state: &mut ScriptState| {
            state.load_script(
                "s".into(),
                "c".into(),
                Some("d".into()),
                tags(&["a"]),
                tags(&["lib"]),
                2,
            );
        };
        load(&mut state);
        assert_eq!(state.change(), ScriptChange::None);
        state.tags = tags(&["b"]);
        assert_eq!(
            state.change(),
            ScriptChange::Tags {
                removed: tags(&["a"]),
                added: tags(&["b"])
            }
        );
        load(&mut state);
        state.description.set_value("other");
        assert_eq!(state.change(), ScriptChange::Save);
        load(&mut state);
        state.description.clear();
        assert_eq!(state.change(), ScriptChange::Save);
        load(&mut state);
        state.name.set_value("t");
        assert_eq!(state.change(), ScriptChange::Save);
        // `script_save` replaces the dependencies: a change needs a save
        load(&mut state);
        state.dependencies.set_value("lib, other");
        assert_eq!(state.change(), ScriptChange::Save);

        // The same name, code, description and tags typed again
        let retype = |state: &mut ScriptState| {
            state.name.set_value("s");
            state.editor.set_text("c");
            state.description.set_value("d");
            state.tags = tags(&["a"]);
        };
        for open_other in [
            ScriptState::start_new as fn(&mut ScriptState),
            ScriptState::enter_inline,
            ScriptState::reset_to_browse,
        ] {
            load(&mut state);
            open_other(&mut state);
            retype(&mut state);
            assert_eq!(state.change(), ScriptChange::Save);
        }
    }

    /// Editing the code marks the script changed; a cursor move does not
    #[test]
    fn test_editor_edit_marks_the_script_changed() {
        let mut state = ScriptState::new();
        state.load_script(
            "s".to_string(),
            "ab\ncd".to_string(),
            None,
            vec![],
            vec![],
            1,
        );
        assert_eq!(
            state.handle_editor_input(Input::Key(KeyCode::Down, KeyModifiers::NONE)),
            InputOutcome::Moved
        );
        assert!(!state.dirty);
        state.error = Some("hiba".to_string());
        state.handle_editor_input(Input::Key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.editor.text(), "abcd");
        assert!(state.dirty);
        assert_eq!(state.error, None);
    }

    fn key(state: &mut ScriptState, code: KeyCode) -> InputOutcome {
        state.handle_field_input(Input::Key(code, KeyModifiers::NONE))
    }

    fn type_into(state: &mut ScriptState, text: &str) {
        for c in text.chars() {
            key(state, KeyCode::Char(c));
        }
    }

    #[test]
    fn test_name_and_description_editing_with_multibyte() {
        let mut state = ScriptState::new();
        state.start_new();
        assert_eq!(state.focus, ScriptFocus::Name);
        type_into(&mut state, "név");
        assert_eq!((state.name.value(), state.name.cursor()), ("név", 3));
        key(&mut state, KeyCode::Left);
        key(&mut state, KeyCode::Backspace);
        assert_eq!((state.name.value(), state.name.cursor()), ("nv", 1));
        key(&mut state, KeyCode::Home);
        assert_eq!(key(&mut state, KeyCode::Backspace), InputOutcome::Moved);
        assert_eq!(state.name.value(), "nv");
        assert!(state.dirty);

        state.next_focus();
        assert_eq!(state.focus, ScriptFocus::Description);
        type_into(&mut state, "ék");
        key(&mut state, KeyCode::Home);
        type_into(&mut state, "ű");
        assert_eq!(
            (state.description.value(), state.description.cursor()),
            ("űék", 1)
        );
    }

    /// Params start as "{}" with the cursor after it; editing them does not
    /// mark the script dirty
    #[test]
    fn test_params_editing() {
        let mut state = ScriptState::new();
        state.start_new();
        state.focus = ScriptFocus::Params;
        assert_eq!(
            (state.params_input.value(), state.params_input.cursor()),
            ("{}", 2)
        );
        key(&mut state, KeyCode::Left);
        type_into(&mut state, "é");
        assert_eq!(state.params_input.value(), "{é}");
        key(&mut state, KeyCode::Backspace);
        assert_eq!(
            (state.params_input.value(), state.params_input.cursor()),
            ("{}", 1)
        );
        assert!(!state.dirty);
    }

    #[test]
    fn test_mode_change_leaves_the_tag_being_typed() {
        for leave in [ScriptState::reset_to_browse, ScriptState::enter_inline] {
            let mut state = ScriptState::new();
            state.start_new();
            state.focus = ScriptFocus::Tags;
            state.tag_input_active = true;
            type_into(&mut state, "ab");
            leave(&mut state);
            assert!(!state.tag_input_active);
            assert_eq!(state.tag_input.value(), "");
        }
    }

    #[test]
    fn test_tags_and_focus_cycle() {
        let mut state = ScriptState::new();
        state.start_new();
        state.focus = ScriptFocus::Tags;

        // Typing only reaches the tag input while it is active
        assert_eq!(key(&mut state, KeyCode::Char('x')), InputOutcome::Ignored);
        assert_eq!(state.tag_input.value(), "");
        state.tag_input_active = true;
        type_into(&mut state, " etl ");
        key(&mut state, KeyCode::Backspace);
        assert_eq!(state.tag_input.value(), " etl");
        state.add_tag();
        assert_eq!(state.tags, vec!["etl"]);
        assert!(!state.tag_input_active);
        assert!(state.dirty);

        // A duplicate is dropped, the input is cleared all the same
        state.tag_input.set_value("etl");
        state.add_tag();
        assert_eq!(state.tags, vec!["etl"]);
        assert_eq!(state.tag_input.value(), "");

        // Name -> Description -> Tags -> Editor -> Params -> Name
        state.focus = ScriptFocus::Name;
        let mut seen = Vec::new();
        for _ in 0..6 {
            state.next_focus();
            seen.push(state.focus);
        }
        assert_eq!(
            seen,
            vec![
                ScriptFocus::Description,
                ScriptFocus::Tags,
                ScriptFocus::Dependencies,
                ScriptFocus::Editor,
                ScriptFocus::Params,
                ScriptFocus::Name
            ]
        );
        state.prev_focus();
        assert_eq!(state.focus, ScriptFocus::Params);
        // Browse/History focus is not part of the cycle
        state.focus = ScriptFocus::List;
        state.next_focus();
        assert_eq!(state.focus, ScriptFocus::List);
    }

    #[test]
    fn test_mode_transitions_reset_the_editor() {
        let mut state = ScriptState::new();
        state.load_script(
            "cleanup".to_string(),
            "let a = 1;\nlet b = 2;".to_string(),
            Some("leírás".to_string()),
            vec!["etl".to_string()],
            vec!["helpers".to_string(), "lib".to_string()],
            3,
        );
        assert_eq!(state.mode, ScriptMode::Edit);
        assert_eq!(state.dependencies.value(), "helpers, lib");
        assert_eq!(state.dependency_list(), vec!["helpers", "lib"]);
        assert_eq!(state.focus, ScriptFocus::Editor);
        assert_eq!(state.editor.text(), "let a = 1;\nlet b = 2;");
        assert_eq!((state.name.cursor(), state.description.cursor()), (7, 6));
        assert_eq!(state.version, 3);
        assert!(!state.dirty);

        // Empty code still has one line to type into
        state.load_script("empty".to_string(), String::new(), None, vec![], vec![], 1);
        assert_eq!(state.editor.line_count(), 1);
        assert!(state.editor.is_empty());

        state.enter_inline();
        assert_eq!(state.mode, ScriptMode::Inline);
        assert_eq!(state.name.value(), "[inline]");
        assert!(state.dependency_list().is_empty());
        assert_eq!(state.editor.cursor(), (1, 0));

        state.handle_editor_input(Input::Key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(state.dirty);
        state.reset_to_browse();
        assert_eq!(state.mode, ScriptMode::Browse);
        assert_eq!(state.focus, ScriptFocus::List);
        assert!(!state.dirty);
    }
}
