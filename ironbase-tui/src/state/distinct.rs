//! Distinct values state (`distinct`)

use crate::widgets::{Input, InputOutcome, TextInput};
use serde_json::Value;

/// Values shown per run; one more is asked for (`distinct` `limit`) to tell
/// whether there are more
pub const DISTINCT_LIMIT: usize = 1000;

/// The distinct values of a field, under the browser's filter
#[derive(Debug, Clone, Default)]
pub struct DistinctState {
    pub collection: String,
    /// The browser's active filter (`None`: every document)
    pub filter: Option<Value>,
    pub field: TextInput,
    /// The values of the last run (`None`: not run yet)
    pub values: Option<Vec<Value>>,
    /// The last run had more than [`DISTINCT_LIMIT`] values
    pub more: bool,
    pub selected: usize,
    pub error: Option<String>,
}

impl DistinctState {
    pub fn new(collection: String, filter: Option<Value>) -> Self {
        Self {
            collection,
            filter,
            ..Default::default()
        }
    }

    /// An editing key for the field; a change drops the previous field's
    /// values and the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = self.field.apply(input);
        if outcome == InputOutcome::Changed {
            self.clear_values();
            self.error = None;
        }
        outcome
    }

    pub fn clear_values(&mut self) {
        self.values = None;
        self.more = false;
        self.selected = 0;
    }

    /// Store a run's values: at most [`DISTINCT_LIMIT`], `more` when the
    /// server had one more
    pub fn set_values(&mut self, mut values: Vec<Value>) {
        self.more = values.len() > DISTINCT_LIMIT;
        values.truncate(DISTINCT_LIMIT);
        self.values = Some(values);
        self.selected = 0;
        self.error = None;
    }

    pub fn select_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn select_down(&mut self) {
        let len = self.values.as_ref().map_or(0, Vec::len);
        if self.selected + 1 < len {
            self.selected += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One value past the limit means "more", and is not shown
    #[test]
    fn test_values_past_the_limit() {
        let mut state = DistinctState::new("c".into(), None);
        state.set_values((0..=DISTINCT_LIMIT).map(|i| json!(i)).collect());
        assert!(state.more);
        assert_eq!(state.values.as_ref().map(Vec::len), Some(DISTINCT_LIMIT));
        state.set_values(vec![json!(1), json!(2)]);
        assert!(!state.more);
        state.select_down();
        state.select_down();
        assert_eq!(state.selected, 1);
        state.select_up();
        state.select_up();
        assert_eq!(state.selected, 0);
    }
}
