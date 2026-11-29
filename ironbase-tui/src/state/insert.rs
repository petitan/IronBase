//! Insert/Edit document state

use super::types::EditorMode;
use crate::widgets::{Input, InputOutcome, TextArea};
use serde_json::Value;

/// Document editor state - multi-line JSON editor for insert/edit
#[derive(Debug, Clone)]
pub struct InsertState {
    pub editor: TextArea,
    pub collection: String,
    pub error: Option<String>,
    pub mode: EditorMode,
    pub original_doc_id: Option<Value>,
    /// The document as it was opened for editing (without the hidden,
    /// server-managed fields): a save sends only what differs from it, and
    /// a field another client changed since then is a conflict
    pub original: Option<Value>,
    /// Server-managed fields left out of the editor (the auto-embedding's
    /// vector and source hash): never sent, so never overwritten or removed
    pub hidden_fields: Vec<String>,
    /// The editor's text as opened: different now = unsaved changes
    pub base_text: String,
    /// A warning that is not an error: unsaved changes on Esc, a conflict
    pub notice: Option<String>,
    /// Esc was pressed once with unsaved changes: the next Esc discards them
    pub discard_armed: bool,
    /// A conflict was shown: the next save overwrites the other change
    pub overwrite_armed: bool,
}

/// What a save changes: the top-level fields to `$set` and to `$unset`
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditDiff {
    pub set: serde_json::Map<String, Value>,
    pub unset: serde_json::Map<String, Value>,
}

impl EditDiff {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty() && self.unset.is_empty()
    }

    /// The changed field names
    pub fn fields(&self) -> impl Iterator<Item = &String> {
        self.set.keys().chain(self.unset.keys())
    }

    /// The `update_one` update (only the operators that have fields)
    pub fn to_update(&self) -> Value {
        let mut update = serde_json::Map::new();
        if !self.set.is_empty() {
            update.insert("$set".into(), Value::Object(self.set.clone()));
        }
        if !self.unset.is_empty() {
            update.insert("$unset".into(), Value::Object(self.unset.clone()));
        }
        Value::Object(update)
    }
}

impl Default for InsertState {
    fn default() -> Self {
        Self {
            editor: TextArea::with_cursor("{\n  \n}", 1, 2),
            base_text: "{\n  \n}".to_string(),
            collection: String::new(),
            error: None,
            mode: EditorMode::Insert,
            original_doc_id: None,
            original: None,
            hidden_fields: Vec::new(),
            notice: None,
            discard_armed: false,
            overwrite_armed: false,
        }
    }
}

impl InsertState {
    /// Create insert state with template (from existing document or default)
    pub fn with_template(collection: String, template: Option<Value>) -> Self {
        let text = match template {
            Some(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string()),
            // Default template for empty collection
            None => "{\n  \"name\": \"\",\n  \"value\": \"\"\n}".to_string(),
        };

        Self {
            editor: TextArea::with_cursor(&text, 1, 2),
            base_text: text,
            collection,
            error: None,
            mode: EditorMode::Insert,
            original_doc_id: None,
            original: None,
            hidden_fields: Vec::new(),
            notice: None,
            discard_armed: false,
            overwrite_armed: false,
        }
    }

    /// Create editor state for editing an existing document. The
    /// `managed` fields (written by the server, see [`managed_fields`]) are
    /// left out of the text.
    pub fn edit(collection: String, doc: &Value, managed: &[String]) -> Self {
        let mut shown = doc.clone();
        let mut hidden_fields = Vec::new();
        for field in managed {
            if remove_path(&mut shown, field).is_some() {
                hidden_fields.push(field.clone());
            }
        }
        let json_str = serde_json::to_string_pretty(&shown).unwrap_or_else(|_| "{}".to_string());

        Self {
            editor: TextArea::with_cursor(&json_str, 1, 0),
            base_text: json_str,
            collection,
            error: None,
            mode: EditorMode::Edit,
            original_doc_id: doc.get("_id").cloned(),
            original: Some(shown),
            hidden_fields,
            notice: None,
            discard_armed: false,
            overwrite_armed: false,
        }
    }

    /// What saving `doc` changes against the document as opened: the
    /// top-level fields whose value differs (`$set`) and the ones removed
    /// (`$unset`). Unchanged fields are not sent: a changed text with its
    /// old vector would keep the stale vector (the server takes a written
    /// vector as the caller's), and another client's change to another field
    /// is kept. The `_id` cannot change.
    pub fn edit_diff(&self, doc: &Value) -> Result<EditDiff, String> {
        let empty = serde_json::Map::new();
        let original = self
            .original
            .as_ref()
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let edited = doc.as_object().unwrap_or(&empty);
        if edited.get("_id") != original.get("_id") {
            return Err(crate::i18n::t().id_cannot_change().to_string());
        }
        let mut diff = EditDiff::default();
        diff_objects("", original, edited, &self.hidden_fields, &mut diff);
        Ok(diff)
    }

    /// The fields of `diff` that `current` (the document now) has changed
    /// since it was opened: saving would overwrite another client's change
    pub fn conflicts(&self, diff: &EditDiff, current: &Value) -> Vec<String> {
        let original = self.original.as_ref();
        diff.fields()
            .filter(|field| original.and_then(|o| get_path(o, field)) != get_path(current, field))
            .cloned()
            .collect()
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

    pub fn is_edit_mode(&self) -> bool {
        self.mode == EditorMode::Edit
    }

    /// Edit the text; an edit clears the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = self.editor.apply(input);
        if outcome == InputOutcome::Changed {
            self.error = None;
            // A warning was about the text as it was
            self.notice = None;
            self.discard_armed = false;
            self.overwrite_armed = false;
        }
        outcome
    }

    /// Get the full JSON text
    pub fn get_json_text(&self) -> String {
        self.editor.text()
    }

    /// Validate and parse JSON
    pub fn parse_json(&self) -> Result<serde_json::Value, String> {
        let text = self.get_json_text();
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }
}

/// The fields the server writes for a collection's auto-embedding (the
/// vector, its source hash, the shadow pair of a re-embed): not the user's
/// to edit
pub fn managed_fields(
    status: &ironbase_mcp_types::responses::AutoEmbedStatusResponse,
) -> Vec<String> {
    use ironbase_mcp_types::responses::AutoEmbedStatusResponse;
    match status {
        AutoEmbedStatusResponse::Configured { config, .. } => {
            ironbase_mcp_types::fields::managed_fields(&config.target_field).to_vec()
        }
        AutoEmbedStatusResponse::NotConfigured { .. } => Vec::new(),
    }
}

/// The value at the dotted `path` of `doc` (a literal key with dots first,
/// as the server may store one)
fn get_path<'a>(doc: &'a Value, path: &str) -> Option<&'a Value> {
    if let Some(value) = doc.get(path) {
        return Some(value);
    }
    path.split('.').try_fold(doc, |value, key| value.get(key))
}

/// Remove the value at the dotted `path` of `doc` (a literal key with dots
/// first, then the nested field)
fn remove_path(doc: &mut Value, path: &str) -> Option<Value> {
    let obj = doc.as_object_mut()?;
    if let Some(value) = obj.remove(path) {
        return Some(value);
    }
    let (parent, last) = path.rsplit_once('.')?;
    let parent = parent
        .split('.')
        .try_fold(doc, |value, key| value.get_mut(key))?;
    parent.as_object_mut()?.remove(last)
}

/// Add to `diff` what changes from `original` to `edited` (objects at
/// `prefix`): a changed or new field is `$set`, a removed one `$unset`. An
/// object that holds a hidden field is compared field by field (dotted
/// paths): `$set` of the whole object would write the hidden field too, or
/// remove it, since the editor does not show it.
fn diff_objects(
    prefix: &str,
    original: &serde_json::Map<String, Value>,
    edited: &serde_json::Map<String, Value>,
    hidden: &[String],
    diff: &mut EditDiff,
) {
    for (key, value) in edited {
        let path = format!("{prefix}{key}");
        let holds_hidden = hidden.iter().any(|h| h.starts_with(&format!("{path}.")));
        match (original.get(key), value) {
            (Some(Value::Object(before)), Value::Object(after)) if holds_hidden => {
                diff_objects(&format!("{path}."), before, after, hidden, diff);
            }
            (before, _) if before != Some(value) => {
                diff.set.insert(path, value.clone());
            }
            _ => {}
        }
    }
    for key in original.keys() {
        if !edited.contains_key(key) {
            diff.unset
                .insert(format!("{prefix}{key}"), Value::String(String::new()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A vector inside an object (`meta.emb`) is hidden, and an edit of
    /// that object sends its changed fields by path: `$set` of the whole
    /// object would write the old vector back (the server then keeps it) or
    /// remove it
    #[test]
    fn test_a_nested_managed_field_is_hidden_and_not_sent() {
        let doc = json!({"_id": 1, "content": "x",
                         "meta": {"emb": [0.1], "emb_source_hash": "h", "tag": "a"}});
        let managed: Vec<String> = ironbase_mcp_types::fields::managed_fields("meta.emb").to_vec();
        let state = InsertState::edit("kb".into(), &doc, &managed);
        assert_eq!(state.hidden_fields, ["meta.emb", "meta.emb_source_hash"]);
        assert!(
            !state.editor.text().contains("emb"),
            "{}",
            state.editor.text()
        );

        let edited = json!({"_id": 1, "content": "y", "meta": {"tag": "b"}});
        let diff = state.edit_diff(&edited).unwrap();
        assert_eq!(
            diff.to_update(),
            json!({"$set": {"content": "y", "meta.tag": "b"}})
        );
        // Removing the object's own field is a path too
        let edited = json!({"_id": 1, "content": "x", "meta": {}});
        assert_eq!(
            state.edit_diff(&edited).unwrap().to_update(),
            json!({"$unset": {"meta.tag": ""}})
        );
        // A conflict on a path is found
        let current = json!({"_id": 1, "content": "x",
                             "meta": {"emb": [0.2], "emb_source_hash": "i", "tag": "z"}});
        let diff = state
            .edit_diff(&json!({"_id": 1, "content": "x", "meta": {"tag": "b"}}))
            .unwrap();
        assert_eq!(state.conflicts(&diff, &current), ["meta.tag"]);
    }
}
