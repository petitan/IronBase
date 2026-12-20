//! Collection schema editor state (`schema_get` / `schema_set`)

use crate::widgets::{Input, InputOutcome, TextArea};
use serde_json::Value;

/// The JSON Schema of a collection, as editable text
#[derive(Debug, Clone, Default)]
pub struct SchemaState {
    pub collection: String,
    pub editor: TextArea,
    /// The text as opened: different now = unsaved changes
    pub base_text: String,
    pub error: Option<String>,
    /// A warning that is not an error: unsaved changes on Esc
    pub notice: Option<String>,
    /// Esc was pressed once with unsaved changes: the next Esc discards them
    pub discard_armed: bool,
    /// The schema as loaded: a save first checks that the server still has it
    pub original: Option<Value>,
    /// A conflict was shown: the next save overwrites the other change
    pub overwrite_armed: bool,
}

impl SchemaState {
    /// The editor for `collection`'s `schema` (empty text: it has none)
    pub fn new(collection: String, schema: Option<&Value>) -> Self {
        let text = schema
            .and_then(|s| serde_json::to_string_pretty(s).ok())
            .unwrap_or_default();
        Self {
            editor: TextArea::with_cursor(&text, 0, 0),
            base_text: text,
            collection,
            original: schema.cloned(),
            ..Self::default()
        }
    }

    /// Whether the text differs from what was opened
    pub fn is_dirty(&self) -> bool {
        self.editor.text() != self.base_text
    }

    /// Esc: closes unless there are unsaved changes; then the first Esc warns
    /// and the second discards. Returns whether the editor may close.
    pub fn request_close(&mut self) -> bool {
        if !self.is_dirty() || self.discard_armed {
            return true;
        }
        self.discard_armed = true;
        self.notice = Some(crate::i18n::t().unsaved_changes().to_string());
        false
    }

    /// Edit the text; an edit clears the error and the warning
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = self.editor.apply(input);
        if outcome == InputOutcome::Changed {
            self.error = None;
            self.notice = None;
            self.discard_armed = false;
            self.overwrite_armed = false;
        }
        outcome
    }

    /// The schema to save: `None` removes it (an empty text or `null`).
    /// The server checks the schema itself (an object, of a known type).
    pub fn schema_to_save(&self) -> Result<Option<Value>, serde_json::Error> {
        let text = self.editor.text();
        if text.trim().is_empty() {
            return Ok(None);
        }
        let value: Value = serde_json::from_str(&text)?;
        Ok((!value.is_null()).then_some(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_schema_text_round_trips_and_empty_or_null_removes() {
        let schema = json!({"type": "object", "required": ["name"]});
        let state = SchemaState::new("users".into(), Some(&schema));
        assert_eq!(state.schema_to_save().unwrap(), Some(schema));
        assert!(!state.is_dirty());

        let mut state = SchemaState::new("users".into(), None);
        assert_eq!(state.editor.text(), "");
        assert_eq!(state.schema_to_save().unwrap(), None);
        state.handle_input(Input::Paste(" null "));
        assert_eq!(state.schema_to_save().unwrap(), None);
        state.handle_input(Input::Paste("{"));
        assert!(state.schema_to_save().is_err());
    }
}
