//! Bulk write state (`update_many`, `delete_many`, `insert_many`, upsert)

use crate::widgets::{Input, InputOutcome, TextArea, TextInput};
use serde_json::Value;

/// The write the bulk modal prepares
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BulkOp {
    #[default]
    Update,
    Delete,
    Insert,
}

impl BulkOp {
    /// The next operation (Ctrl+G)
    fn next(self) -> Self {
        match self {
            BulkOp::Update => BulkOp::Delete,
            BulkOp::Delete => BulkOp::Insert,
            BulkOp::Insert => BulkOp::Update,
        }
    }
}

/// The focused field of the bulk modal
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BulkField {
    #[default]
    Filter,
    Editor,
}

/// A checked write, ready to preview and run
#[derive(Debug, Clone, PartialEq)]
pub enum BulkWrite {
    UpdateMany {
        filter: Value,
        update: Value,
    },
    /// `update_one` with `upsert`: the first match changes, or a new
    /// document is inserted when nothing matches
    Upsert {
        filter: Value,
        update: Value,
    },
    DeleteMany {
        filter: Value,
    },
    InsertMany {
        documents: Vec<Value>,
    },
}

impl BulkWrite {
    /// The filter whose matches the write changes (`None`: insert)
    pub fn filter(&self) -> Option<&Value> {
        match self {
            BulkWrite::UpdateMany { filter, .. }
            | BulkWrite::Upsert { filter, .. }
            | BulkWrite::DeleteMany { filter } => Some(filter),
            BulkWrite::InsertMany { .. } => None,
        }
    }
}

/// What a new insert starts with
const NEW_DOCUMENTS: &str = "[\n  \n]";
/// What a new update starts with
const NEW_UPDATE: &str = "{\"$set\": {}}";

/// Bulk write modal state
#[derive(Debug, Clone)]
pub struct BulkState {
    pub collection: String,
    pub op: BulkOp,
    /// Filter of update and delete, a JSON object (empty: every document)
    pub filter: TextInput,
    /// Update document of the update operation
    pub update: TextArea,
    /// Documents of the insert operation, a JSON array
    pub documents: TextArea,
    /// The update inserts a document when nothing matches (`update_one`)
    pub upsert: bool,
    pub focus: BulkField,
    pub error: Option<String>,
    /// The last write's outcome
    pub result: Option<String>,
}

impl Default for BulkState {
    fn default() -> Self {
        Self::new(String::new(), None)
    }
}

impl BulkState {
    /// A new bulk write on `collection`; the filter starts as the browser's
    /// active filter
    pub fn new(collection: String, filter: Option<&Value>) -> Self {
        Self {
            collection,
            op: BulkOp::Update,
            filter: TextInput::new(filter.map(Value::to_string).unwrap_or_default()),
            update: TextArea::with_cursor(NEW_UPDATE, 0, 9),
            documents: TextArea::with_cursor(NEW_DOCUMENTS, 1, 2),
            upsert: false,
            focus: BulkField::Filter,
            error: None,
            result: None,
        }
    }

    /// The fields the operation has: delete has no editor, insert no filter
    fn has(&self, field: BulkField) -> bool {
        !matches!(
            (self.op, field),
            (BulkOp::Delete, BulkField::Editor) | (BulkOp::Insert, BulkField::Filter)
        )
    }

    fn fix_focus(&mut self) {
        if !self.has(self.focus) {
            self.focus = match self.focus {
                BulkField::Filter => BulkField::Editor,
                BulkField::Editor => BulkField::Filter,
            };
        }
    }

    fn clear_messages(&mut self) {
        self.error = None;
        self.result = None;
    }

    /// The next operation; each keeps its own text
    pub fn next_op(&mut self) {
        self.op = self.op.next();
        self.fix_focus();
        self.clear_messages();
    }

    /// The other field, if the operation has two
    pub fn switch_focus(&mut self) {
        self.focus = match self.focus {
            BulkField::Filter => BulkField::Editor,
            BulkField::Editor => BulkField::Filter,
        };
        self.fix_focus();
    }

    /// Upsert on or off (update only)
    pub fn toggle_upsert(&mut self) {
        if self.op == BulkOp::Update {
            self.upsert = !self.upsert;
            self.clear_messages();
        }
    }

    /// An editing key for the focused field; a change drops the messages
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = match (self.focus, self.op) {
            (BulkField::Filter, _) => self.filter.apply(input),
            (BulkField::Editor, BulkOp::Insert) => self.documents.apply(input),
            (BulkField::Editor, _) => self.update.apply(input),
        };
        if outcome == InputOutcome::Changed {
            self.clear_messages();
        }
        outcome
    }

    /// A successful insert: the inserted text goes, so a second Ctrl+S does
    /// not insert the same documents again
    pub fn inserted(&mut self) {
        self.documents = TextArea::with_cursor(NEW_DOCUMENTS, 1, 2);
    }

    /// Check the fields of the operation. The error is the message to show.
    pub fn prepare(&self) -> Result<BulkWrite, String> {
        let t = crate::i18n::t();
        let object = |text: &str, label: &str, empty: Option<Value>| -> Result<Value, String> {
            let text = text.trim();
            if text.is_empty() {
                if let Some(empty) = empty {
                    return Ok(empty);
                }
            }
            match serde_json::from_str(text) {
                Ok(value @ Value::Object(_)) => Ok(value),
                Ok(_) => Err(t.option_must_be_object(label)),
                Err(e) => Err(format!("{label}: {}", t.invalid_json(&e.to_string()))),
            }
        };
        let filter = || {
            object(
                self.filter.value(),
                t.label_filter(),
                Some(serde_json::json!({})),
            )
        };
        match self.op {
            BulkOp::Update => {
                let filter = filter()?;
                let update = object(&self.update.text(), t.label_update(), None)?;
                Ok(if self.upsert {
                    BulkWrite::Upsert { filter, update }
                } else {
                    BulkWrite::UpdateMany { filter, update }
                })
            }
            BulkOp::Delete => Ok(BulkWrite::DeleteMany { filter: filter()? }),
            BulkOp::Insert => {
                let documents = match serde_json::from_str(&self.documents.text()) {
                    Ok(Value::Array(documents)) => documents,
                    Ok(_) => return Err(t.documents_must_be_array().to_string()),
                    Err(e) => return Err(t.invalid_json(&e.to_string())),
                };
                if documents.is_empty() {
                    return Err(t.documents_must_be_array().to_string());
                }
                if let Some(index) = documents.iter().position(|doc| !doc.is_object()) {
                    return Err(t.array_item_must_be_object(index + 1));
                }
                Ok(BulkWrite::InsertMany { documents })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Each operation has its own fields and text; the focus stays on a
    /// field the operation has
    #[test]
    fn test_operations_keep_their_text_and_fields() {
        let mut state = BulkState::new("users".into(), Some(&json!({"even": true})));
        assert_eq!(state.filter.value(), r#"{"even":true}"#);
        assert_eq!(
            state.prepare(),
            Ok(BulkWrite::UpdateMany {
                filter: json!({"even": true}),
                update: json!({"$set": {}})
            })
        );
        state.toggle_upsert();
        assert!(matches!(state.prepare(), Ok(BulkWrite::Upsert { .. })));

        state.switch_focus();
        assert_eq!(state.focus, BulkField::Editor);
        state.next_op();
        assert_eq!((state.op, state.focus), (BulkOp::Delete, BulkField::Filter));
        state.switch_focus();
        assert_eq!(state.focus, BulkField::Filter);
        // The upsert is the update's: delete ignores it
        state.toggle_upsert();
        assert!(state.upsert);
        assert_eq!(
            state.prepare(),
            Ok(BulkWrite::DeleteMany {
                filter: json!({"even": true})
            })
        );

        state.next_op();
        assert_eq!((state.op, state.focus), (BulkOp::Insert, BulkField::Editor));
        state.handle_input(Input::Paste(r#"{"a": 1}, {"b": 2}"#));
        assert_eq!(
            state.prepare(),
            Ok(BulkWrite::InsertMany {
                documents: vec![json!({"a": 1}), json!({"b": 2})]
            })
        );
        assert_eq!(state.prepare().unwrap().filter(), None);
        state.inserted();
        assert!(state.prepare().is_err());

        state.next_op();
        assert_eq!(state.op, BulkOp::Update);
        assert_eq!(state.update.text(), NEW_UPDATE);
    }

    /// An empty filter is every document; the rest must be JSON objects,
    /// and an insert a non-empty array of objects
    #[test]
    fn test_prepare_checks_the_fields() {
        let t = crate::i18n::t();
        let mut state = BulkState::new("users".into(), None);
        state.filter = TextInput::new("  ");
        assert_eq!(
            state.prepare().unwrap().filter(),
            Some(&json!({})),
            "empty filter"
        );
        state.filter = TextInput::new("[1]");
        assert_eq!(
            state.prepare(),
            Err(t.option_must_be_object(t.label_filter()))
        );
        state.filter = TextInput::default();
        state.update = TextArea::new("");
        assert!(state.prepare().unwrap_err().starts_with(t.label_update()));

        state.op = BulkOp::Insert;
        for (text, error) in [
            ("[]", t.documents_must_be_array().to_string()),
            ("{}", t.documents_must_be_array().to_string()),
            ("[{}, 3]", t.array_item_must_be_object(2)),
        ] {
            state.documents = TextArea::new(text);
            assert_eq!(state.prepare(), Err(error), "{text}");
        }
    }
}
