//! Filter state for visual query building

use crate::widgets::{Input, InputOutcome, TextInput};
use serde_json::Value;

/// Filter operator for visual search: every field-level query operator of
/// the server (`$and` / `$or` / `$nor` come from the conditions' grouping
/// and negation; `$expr` and `$**` are whole-query forms, written in the
/// query editor)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterOperator {
    #[default]
    Equals, // $eq
    NotEquals,   // $ne
    GreaterThan, // $gt
    LessThan,    // $lt
    GreaterOrEq, // $gte
    LessOrEq,    // $lte
    Contains,    // $regex, the text escaped
    StartsWith,  // $regex ^, the text escaped
    EndsWith,    // $regex $, the text escaped
    Exists,      // $exists
    In,          // $in (comma separated, or a JSON array)
    NotIn,       // $nin
    Type,        // $type (a type name)
    Size,        // $size (an array's length)
    All,         // $all (the array holds every value)
    ElemMatch,   // $elemMatch (a JSON condition on the elements)
    Regex,       // $regex (the pattern as written)
    Fuzzy,       // $fuzzy (similar text)
    Text,        // $text (words, stemmed)
}

/// How a condition's value text becomes a value
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValueType {
    /// A JSON literal (number, `true`, `false`, `null`, a quoted string) as
    /// that value, anything else as text
    #[default]
    Auto,
    /// Always the text itself (`true`, `5` as text)
    Text,
    /// Any JSON value, arrays and objects too (must parse)
    Json,
}

impl ValueType {
    /// The next type (Ctrl+T)
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Text,
            Self::Text => Self::Json,
            Self::Json => Self::Auto,
        }
    }

    /// The type as the UI shows it (in the UI language)
    pub fn label(self) -> &'static str {
        crate::i18n::t().value_type(self)
    }

    /// `text` as a value of this type
    fn value(self, text: &str) -> Result<Value, String> {
        match self {
            Self::Auto => Ok(filter_value(text)),
            Self::Text => Ok(Value::String(text.to_string())),
            Self::Json => serde_json::from_str(text).map_err(|e| crate::i18n::t().invalid_json(&e)),
        }
    }

    /// `text` as a list: a JSON array as typed, otherwise comma separated
    /// items (trimmed, empty ones skipped), each a value of this type
    fn list(self, text: &str) -> Result<Vec<Value>, String> {
        if self == Self::Json {
            return match self.value(text)? {
                Value::Array(items) => Ok(items),
                _ => Err(crate::i18n::t().filter_list_must_be_array().to_string()),
            };
        }
        text.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| self.value(item))
            .collect()
    }
}

impl FilterOperator {
    pub fn all() -> &'static [FilterOperator] {
        &[
            Self::Equals,
            Self::NotEquals,
            Self::Contains,
            Self::StartsWith,
            Self::EndsWith,
            Self::GreaterThan,
            Self::GreaterOrEq,
            Self::LessThan,
            Self::LessOrEq,
            Self::In,
            Self::NotIn,
            Self::Exists,
            Self::Type,
            Self::Size,
            Self::All,
            Self::ElemMatch,
            Self::Regex,
            Self::Fuzzy,
            Self::Text,
        ]
    }

    /// The operator as the UI shows it (in the UI language)
    pub fn label(&self) -> &'static str {
        crate::i18n::t().filter_operator(*self)
    }

    /// Whether the value type (Ctrl+T) matters: the operators whose value is
    /// a value (or a list of them); the others read the text their own way
    pub fn uses_value_type(&self) -> bool {
        matches!(
            self,
            Self::Equals
                | Self::NotEquals
                | Self::GreaterThan
                | Self::LessThan
                | Self::GreaterOrEq
                | Self::LessOrEq
                | Self::In
                | Self::NotIn
                | Self::All
                | Self::Type
        )
    }

    /// Whether the operator takes no value (`$exists` defaults to true)
    pub fn value_optional(&self) -> bool {
        *self == Self::Exists
    }

    /// The condition `field <operator> value`, the value read as `value_type`
    /// (an error when the text is not a value the operator takes)
    #[allow(clippy::wrong_self_convention)]
    pub fn to_query(
        &self,
        field: &str,
        value: &str,
        value_type: ValueType,
    ) -> Result<Value, String> {
        use serde_json::json;
        let typed = || value_type.value(value);
        let op = |name: &str, v: Value| json!({ (field): { name: v } });
        Ok(match self {
            Self::Equals => json!({ (field): typed()? }),
            Self::NotEquals => op("$ne", typed()?),
            Self::GreaterThan => op("$gt", typed()?),
            Self::LessThan => op("$lt", typed()?),
            Self::GreaterOrEq => op("$gte", typed()?),
            Self::LessOrEq => op("$lte", typed()?),
            // The text literally: its regex characters are escaped
            Self::Contains => op("$regex", json!(escape_regex(value))),
            Self::StartsWith => op("$regex", json!(format!("^{}", escape_regex(value)))),
            Self::EndsWith => op("$regex", json!(format!("{}$", escape_regex(value)))),
            Self::Regex => op("$regex", json!(value)),
            Self::Exists => op("$exists", json!(value != "false" && value != "0")),
            Self::In => op("$in", Value::Array(value_type.list(value)?)),
            Self::NotIn => op("$nin", Value::Array(value_type.list(value)?)),
            Self::All => op("$all", Value::Array(value_type.list(value)?)),
            // A type name, or a BSON type number (as the value type reads it)
            Self::Type => op("$type", value_type.value(value.trim())?),
            Self::Size => {
                let size: u64 = value
                    .trim()
                    .parse()
                    .map_err(|_| crate::i18n::t().filter_size_must_be_count().to_string())?;
                op("$size", json!(size))
            }
            Self::ElemMatch => {
                let condition = ValueType::Json.value(value)?;
                if !condition.is_object() {
                    return Err(crate::i18n::t()
                        .filter_elem_match_must_be_object()
                        .to_string());
                }
                op("$elemMatch", condition)
            }
            Self::Fuzzy => op("$fuzzy", json!(value)),
            Self::Text => op("$text", json!(value)),
        })
    }
}

/// A typed value: a JSON literal (number, `true`, `false`, `null`, a quoted
/// string) as that value, anything else as the text itself. Rust's own
/// number parsing took `007` and `+7` as 7 and `nan` / `inf` as numbers JSON
/// cannot hold (sent as `null`); JSON's grammar has none of these.
fn filter_value(text: &str) -> Value {
    // Surrounding spaces are part of a string value (JSON would skip them)
    if text.trim() == text {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            if !value.is_array() && !value.is_object() {
                return value;
            }
        }
    }
    Value::String(text.to_string())
}

/// `text` as a regex that matches it literally: the characters special in
/// the server's regex syntax outside a class are escaped, and only those
/// (`-`, `#`, `&`, `~` are literal there; escaped, the server's query planner
/// would not use an index for a "starts with" prefix such as `2024-01`)
fn escape_regex(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// A single filter condition
#[derive(Debug, Clone, Default)]
pub struct FilterCondition {
    pub field: String,
    pub operator: FilterOperator,
    pub value: String,
    pub value_type: ValueType,
    /// Matches the documents the condition does not match (`$nor`)
    pub negated: bool,
    /// Starts a new OR group: the conditions before it are one alternative
    pub or_before: bool,
}

impl FilterCondition {
    /// The condition's query (an error when its value does not fit the operator)
    pub fn to_query(&self) -> Result<Value, String> {
        let query = self
            .operator
            .to_query(&self.field, &self.value, self.value_type)?;
        Ok(if self.negated {
            serde_json::json!({ "$nor": [query] })
        } else {
            query
        })
    }

    pub fn display(&self) -> String {
        let not = if self.negated {
            format!("{} ", crate::i18n::t().filter_not())
        } else {
            String::new()
        };
        if self.operator == FilterOperator::Exists {
            return format!("{not}{} {}", self.field, self.operator.label());
        }
        let value_type = if self.operator.uses_value_type() {
            self.value_type
        } else {
            ValueType::Auto
        };
        let value = match value_type {
            ValueType::Auto => format!("\"{}\"", self.value),
            ValueType::Text => format!("\"{}\" ({})", self.value, self.value_type.label()),
            ValueType::Json => format!("{} ({})", self.value, self.value_type.label()),
        };
        format!("{not}{} {} {}", self.field, self.operator.label(), value)
    }
}

/// Focus state for filter modal
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterFocus {
    #[default]
    Field,
    Operator,
    Value,
    Filters,
    SortField,
}

/// Sort direction
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

impl SortDirection {
    pub fn toggle(&self) -> Self {
        match self {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        }
    }

    /// The direction as the UI shows it (in the UI language)
    pub fn label(&self) -> &'static str {
        crate::i18n::t().sort_direction(*self)
    }

    #[allow(clippy::wrong_self_convention)]
    pub fn to_value(&self) -> i32 {
        match self {
            SortDirection::Asc => 1,
            SortDirection::Desc => -1,
        }
    }
}

/// Visual filter state
#[derive(Debug, Clone, Default)]
pub struct FilterState {
    pub field_input: TextInput,
    pub operator: FilterOperator,
    pub operator_idx: usize,
    pub value_input: TextInput,
    /// How the value being typed is read (Ctrl+T)
    pub value_type: ValueType,
    pub focus: FilterFocus,
    pub filters: Vec<FilterCondition>,
    pub selected_filter: usize,
    /// The condition loaded into the inputs for editing: it stays in its
    /// place (and its group and negation) and the next add replaces it
    pub editing: Option<usize>,
    /// All available field names from collection schema
    pub all_fields: Vec<String>,
    /// Filtered suggestions based on current input
    pub filtered_suggestions: Vec<String>,
    pub suggestion_idx: usize,
    pub show_suggestions: bool,
    pub results: Option<Vec<Value>>,
    pub result_count: usize,
    pub error: Option<String>,
    // === Sort ===
    pub sort_field: Option<String>,
    pub sort_direction: SortDirection,
    pub sort_field_idx: usize,
}

impl FilterState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reset input fields only, preserving existing filters and sort
    pub fn reset_inputs(&mut self) {
        self.field_input.clear();
        self.value_input.clear();
        self.operator = FilterOperator::default();
        self.operator_idx = 0;
        self.value_type = ValueType::default();
        self.editing = None;
        self.focus = FilterFocus::Field;
        // Preserve: filters, selected_filter, all_fields, sort_field, sort_direction
        self.filtered_suggestions.clear();
        self.suggestion_idx = 0;
        self.show_suggestions = false;
        // Preserve results for context, clear error
        self.error = None;
        // Update suggestions based on schema
        self.update_suggestions();
    }

    /// Build sort object for query
    pub fn build_sort(&self) -> Option<Value> {
        self.sort_field
            .as_ref()
            .map(|field| serde_json::json!({ field: self.sort_direction.to_value() }))
    }

    /// Select next sort field from available fields
    pub fn next_sort_field(&mut self) {
        if self.all_fields.is_empty() {
            return;
        }
        // The schema is reloaded on every open: clamp a stale index
        let current = self.sort_field_idx.min(self.all_fields.len());
        self.sort_field_idx = (current + 1) % (self.all_fields.len() + 1);
        self.sort_field = if self.sort_field_idx == 0 {
            None // First option = no sort
        } else {
            Some(self.all_fields[self.sort_field_idx - 1].clone())
        };
    }

    /// Select previous sort field
    pub fn prev_sort_field(&mut self) {
        if self.all_fields.is_empty() {
            return;
        }
        let total = self.all_fields.len() + 1;
        // The schema is reloaded on every open: clamp a stale index
        let current = self.sort_field_idx.min(self.all_fields.len());
        self.sort_field_idx = if current == 0 { total - 1 } else { current - 1 };
        self.sort_field = if self.sort_field_idx == 0 {
            None
        } else {
            Some(self.all_fields[self.sort_field_idx - 1].clone())
        };
    }

    /// Toggle sort direction
    pub fn toggle_sort_direction(&mut self) {
        self.sort_direction = self.sort_direction.toggle();
    }

    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            FilterFocus::Field => {
                self.show_suggestions = false;
                FilterFocus::Operator
            }
            FilterFocus::Operator => FilterFocus::Value,
            FilterFocus::Value => {
                if self.filters.is_empty() {
                    FilterFocus::SortField
                } else {
                    FilterFocus::Filters
                }
            }
            FilterFocus::Filters => FilterFocus::SortField,
            FilterFocus::SortField => {
                self.update_suggestions();
                FilterFocus::Field
            }
        };
    }

    pub fn prev_focus(&mut self) {
        self.focus = match self.focus {
            FilterFocus::Field => {
                self.show_suggestions = false;
                FilterFocus::SortField
            }
            FilterFocus::Operator => {
                self.update_suggestions();
                FilterFocus::Field
            }
            FilterFocus::Value => FilterFocus::Operator,
            FilterFocus::Filters => FilterFocus::Value,
            FilterFocus::SortField => {
                if self.filters.is_empty() {
                    FilterFocus::Value
                } else {
                    FilterFocus::Filters
                }
            }
        };
    }

    pub fn next_operator(&mut self) {
        let ops = FilterOperator::all();
        self.operator_idx = (self.operator_idx + 1) % ops.len();
        self.operator = ops[self.operator_idx];
    }

    pub fn prev_operator(&mut self) {
        let ops = FilterOperator::all();
        if self.operator_idx == 0 {
            self.operator_idx = ops.len() - 1;
        } else {
            self.operator_idx -= 1;
        }
        self.operator = ops[self.operator_idx];
    }

    /// Add the condition being typed (when its value fits the operator;
    /// otherwise the error is shown and the inputs stay). Returns whether a
    /// condition was added.
    pub fn add_filter(&mut self) -> bool {
        if self.field_input.is_empty() {
            return false;
        }
        let condition = FilterCondition {
            field: self.field_input.value().to_string(),
            operator: self.operator,
            value: self.value_input.value().to_string(),
            value_type: self.value_type,
            ..FilterCondition::default()
        };
        if let Err(e) = condition.to_query() {
            self.error = Some(e);
            self.focus = FilterFocus::Value;
            return false;
        }
        match self.editing.take().filter(|&i| i < self.filters.len()) {
            // In its place, with its negation and its group
            Some(i) => {
                let old = &self.filters[i];
                self.filters[i] = FilterCondition {
                    negated: old.negated,
                    or_before: old.or_before,
                    ..condition
                };
            }
            None => self.filters.push(condition),
        }
        self.error = None;
        self.field_input.clear();
        self.value_input.clear();
        self.operator = FilterOperator::default();
        self.operator_idx = 0;
        self.value_type = ValueType::default();
        self.focus = FilterFocus::Field;
        // The suggestions follow the (now empty) field input
        self.update_suggestions();
        true
    }

    /// The selected condition starts a new OR group, or joins the one before
    /// (the first condition always starts the first group)
    pub fn toggle_or_before(&mut self) {
        if self.selected_filter > 0 {
            if let Some(condition) = self.filters.get_mut(self.selected_filter) {
                condition.or_before = !condition.or_before;
            }
        }
    }

    /// Negate the selected condition, or take the negation back
    pub fn toggle_negated(&mut self) {
        if let Some(condition) = self.filters.get_mut(self.selected_filter) {
            condition.negated = !condition.negated;
        }
    }

    pub fn remove_selected_filter(&mut self) {
        if !self.filters.is_empty() {
            let removed = self.selected_filter;
            self.filters.remove(removed);
            // The first condition starts the first group: no boundary flag
            if let Some(first) = self.filters.first_mut() {
                first.or_before = false;
            }
            self.editing = match self.editing {
                Some(e) if e == removed => None,
                Some(e) if e > removed => Some(e - 1),
                other => other,
            };
            if self.selected_filter >= self.filters.len() && !self.filters.is_empty() {
                self.selected_filter = self.filters.len() - 1;
            }
            if self.filters.is_empty() {
                self.focus = FilterFocus::Field;
            }
        }
    }

    /// Load the selected condition into the inputs for editing: it stays in
    /// the list, in its place, until the edit is added (it was removed and
    /// added back at the end, without its negation and group, so a plain
    /// Enter on `a` of `a OR (b AND c)` gave `b AND c AND a`)
    pub fn edit_selected_filter(&mut self) {
        if let Some(filter) = self.filters.get(self.selected_filter).cloned() {
            self.field_input.set_value(filter.field);
            self.value_input.set_value(filter.value);
            self.value_type = filter.value_type;
            self.operator = filter.operator;
            self.operator_idx = FilterOperator::all()
                .iter()
                .position(|&op| op == filter.operator)
                .unwrap_or(0);
            self.editing = Some(self.selected_filter);

            // Move focus to field for editing
            self.focus = FilterFocus::Field;
            self.show_suggestions = false;
        }
    }

    /// Move selected filter up in the list
    pub fn move_filter_up(&mut self) {
        if self.selected_filter > 0 && !self.filters.is_empty() {
            self.swap_filters(self.selected_filter, self.selected_filter - 1);
            self.selected_filter -= 1;
        }
    }

    /// Move selected filter down in the list
    pub fn move_filter_down(&mut self) {
        if self.selected_filter + 1 < self.filters.len() {
            self.swap_filters(self.selected_filter, self.selected_filter + 1);
            self.selected_filter += 1;
        }
    }

    /// Swap two conditions. The OR group boundaries stay where they are: a
    /// condition moved past one changes group, and the groups keep their
    /// sizes (with the flag on the condition, moving the second one first
    /// hid its boundary, turning `a OR b` into `b AND a`).
    fn swap_filters(&mut self, i: usize, j: usize) {
        let (bi, bj) = (self.filters[i].or_before, self.filters[j].or_before);
        self.filters.swap(i, j);
        self.filters[i].or_before = bi;
        self.filters[j].or_before = bj;
        self.editing = self.editing.map(|e| {
            if e == i {
                j
            } else if e == j {
                i
            } else {
                e
            }
        });
    }

    /// The query of the conditions: those of one group all hold (`$and`),
    /// and one of the groups holds (`$or`)
    pub fn build_query(&self) -> Result<Value, String> {
        use serde_json::json;
        let mut groups: Vec<Vec<Value>> = Vec::new();
        for (i, condition) in self.filters.iter().enumerate() {
            if i == 0 || condition.or_before {
                groups.push(Vec::new());
            }
            if let Some(group) = groups.last_mut() {
                group.push(condition.to_query()?);
            }
        }
        let mut groups: Vec<Value> = groups
            .into_iter()
            .map(|mut group| {
                if group.len() == 1 {
                    group.remove(0)
                } else {
                    json!({ "$and": group })
                }
            })
            .collect();
        Ok(match groups.len() {
            0 => json!({}),
            1 => groups.remove(0),
            _ => json!({ "$or": groups }),
        })
    }

    /// The next value type (Ctrl+T)
    pub fn next_value_type(&mut self) {
        self.value_type = self.value_type.next();
        self.error = None;
    }

    /// Edit the focused text input (field name or value); the suggestions
    /// follow the field name
    pub fn handle_field_input(&mut self, input: Input) -> InputOutcome {
        match self.focus {
            FilterFocus::Field => {
                let outcome = self.field_input.apply(input);
                if outcome == InputOutcome::Changed {
                    self.update_suggestions();
                }
                outcome
            }
            FilterFocus::Value => self.value_input.apply(input),
            _ => InputOutcome::Ignored,
        }
    }

    /// Set available fields from collection schema
    pub fn set_fields(&mut self, fields: Vec<String>) {
        self.all_fields = fields;
        // Show suggestions immediately when fields are loaded
        self.update_suggestions();
        self.show_suggestions = true;
    }

    /// Update filtered suggestions based on current input
    pub fn update_suggestions(&mut self) {
        let typed = self.field_input.value();
        let input = typed.to_lowercase();
        if input.is_empty() {
            // Show all fields when input is empty
            self.filtered_suggestions = self.all_fields.clone();
        } else {
            // Filter fields that contain the input; the field named exactly
            // as typed first (Enter took the first match, so `name` became
            // `first_name`)
            self.filtered_suggestions = self
                .all_fields
                .iter()
                .filter(|f| f.to_lowercase().contains(&input))
                .cloned()
                .collect();
            if let Some(exact) = self.filtered_suggestions.iter().position(|f| f == typed) {
                let field = self.filtered_suggestions.remove(exact);
                self.filtered_suggestions.insert(0, field);
            }
        }
        // The list changed: its first entry is selected
        self.suggestion_idx = 0;
        // Show suggestions when there are matches
        self.show_suggestions = !self.filtered_suggestions.is_empty();
    }

    /// Select next suggestion (down arrow)
    pub fn suggestion_down(&mut self) {
        if !self.filtered_suggestions.is_empty() {
            self.suggestion_idx = (self.suggestion_idx + 1) % self.filtered_suggestions.len();
        }
    }

    /// Select previous suggestion (up arrow)
    pub fn suggestion_up(&mut self) {
        if !self.filtered_suggestions.is_empty() {
            if self.suggestion_idx == 0 {
                self.suggestion_idx = self.filtered_suggestions.len() - 1;
            } else {
                self.suggestion_idx -= 1;
            }
        }
    }

    /// Apply selected suggestion to field input
    pub fn apply_suggestion(&mut self) {
        if let Some(suggestion) = self.filtered_suggestions.get(self.suggestion_idx) {
            self.field_input.set_value(suggestion.clone());
            self.show_suggestions = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};
    use serde_json::json;

    fn key(state: &mut FilterState, code: KeyCode) -> InputOutcome {
        state.handle_field_input(Input::Key(code, KeyModifiers::NONE))
    }

    fn type_into(state: &mut FilterState, text: &str) {
        for c in text.chars() {
            key(state, KeyCode::Char(c));
        }
    }

    fn condition(field: &str, operator: FilterOperator, value: &str) -> FilterCondition {
        FilterCondition {
            field: field.to_string(),
            operator,
            value: value.to_string(),
            ..FilterCondition::default()
        }
    }

    #[test]
    fn test_query_per_operator() {
        use FilterOperator::*;
        let q = |op: FilterOperator, value: &str| op.to_query("f", value, ValueType::Auto).unwrap();

        assert_eq!(q(Equals, "x"), json!({"f": "x"}));
        assert_eq!(q(NotEquals, "x"), json!({"f": {"$ne": "x"}}));
        assert_eq!(q(GreaterThan, "5"), json!({"f": {"$gt": 5}}));
        assert_eq!(q(LessThan, "5"), json!({"f": {"$lt": 5}}));
        assert_eq!(q(GreaterOrEq, "5"), json!({"f": {"$gte": 5}}));
        assert_eq!(q(LessOrEq, "5"), json!({"f": {"$lte": 5}}));
        // Contains / starts with: the text literally (regex characters escaped)
        assert_eq!(q(Contains, "a.b"), json!({"f": {"$regex": "a\\.b"}}));
        assert_eq!(q(StartsWith, "12"), json!({"f": {"$regex": "^12"}}));
        // `-` is literal outside a class: kept as is (the planner's prefix)
        assert_eq!(
            q(StartsWith, "2024-01"),
            json!({"f": {"$regex": "^2024-01"}})
        );
        assert_eq!(
            q(StartsWith, "(1+1)*"),
            json!({"f": {"$regex": "^\\(1\\+1\\)\\*"}})
        );
        // Exists: anything but "false" / "0" means true (also empty)
        assert_eq!(q(Exists, ""), json!({"f": {"$exists": true}}));
        assert_eq!(q(Exists, "true"), json!({"f": {"$exists": true}}));
        assert_eq!(q(Exists, "false"), json!({"f": {"$exists": false}}));
        assert_eq!(q(Exists, "0"), json!({"f": {"$exists": false}}));
        // In: comma separated, trimmed, empty items skipped, each value guessed
        assert_eq!(
            q(In, "a, 2 ,,true, 1.5"),
            json!({"f": {"$in": ["a", 2, true, 1.5]}})
        );
        assert_eq!(q(In, " , "), json!({"f": {"$in": []}}));
    }

    /// A value that is a JSON literal (number, `true`, `false`, `null`, a
    /// quoted string) is that value, anything else is the text as a string:
    /// `007`, `+7`, `nan`, `inf` are not JSON numbers (they became 7, 7, and
    /// NaN / infinity, which JSON writes as `null`)
    #[test]
    fn test_value_type_guessing() {
        let q = |value: &str| {
            FilterOperator::Equals
                .to_query("f", value, ValueType::Auto)
                .unwrap()["f"]
                .clone()
        };

        assert_eq!(q("42"), json!(42));
        assert_eq!(q("-7"), json!(-7));
        assert_eq!(q("+7"), json!("+7"));
        assert_eq!(q("007"), json!("007"));
        assert_eq!(q("nan"), json!("nan"));
        assert_eq!(q("NaN"), json!("NaN"));
        assert_eq!(q("inf"), json!("inf"));
        assert_eq!(q("-infinity"), json!("-infinity"));
        assert_eq!(q("1."), json!("1."));
        assert_eq!(q("\"5\""), json!("5"));
        assert_eq!(q("[1]"), json!("[1]"));
        assert_eq!(q("1.5"), json!(1.5));
        assert_eq!(q("1e3"), json!(1000.0));
        assert_eq!(q("true"), json!(true));
        assert_eq!(q("false"), json!(false));
        assert_eq!(q("null"), json!(null));
        assert_eq!(q("True"), json!("True"));
        assert_eq!(q("abc"), json!("abc"));
        assert_eq!(q(""), json!(""));
        assert_eq!(q(" 5"), json!(" 5"));
        assert_eq!(q("árvíz"), json!("árvíz"));
    }

    /// The query of every field-level operator the builder offers (the
    /// forms were run against the engine once by hand when added: each
    /// parses and matches)
    #[test]
    fn test_query_of_the_new_operators() {
        use FilterOperator::*;
        let q = |op: FilterOperator, value: &str| op.to_query("f", value, ValueType::Auto);
        assert_eq!(q(EndsWith, ".hu"), Ok(json!({"f": {"$regex": "\\.hu$"}})));
        assert_eq!(q(NotIn, "a, 2"), Ok(json!({"f": {"$nin": ["a", 2]}})));
        assert_eq!(q(Type, " array "), Ok(json!({"f": {"$type": "array"}})));
        assert_eq!(q(Size, "2"), Ok(json!({"f": {"$size": 2}})));
        assert!(q(Size, "-1").is_err());
        assert!(q(Size, "két").is_err());
        assert_eq!(q(All, "a,b"), Ok(json!({"f": {"$all": ["a", "b"]}})));
        assert_eq!(
            q(ElemMatch, r#"{"p": {"$gt": 5}}"#),
            Ok(json!({"f": {"$elemMatch": {"p": {"$gt": 5}}}}))
        );
        assert!(q(ElemMatch, "[1]").is_err(), "not an object");
        assert!(q(ElemMatch, "{p:").is_err(), "not JSON");
        // The regex as written (not escaped)
        assert_eq!(q(Regex, "^a.c$"), Ok(json!({"f": {"$regex": "^a.c$"}})));
        assert_eq!(q(Fuzzy, "jon"), Ok(json!({"f": {"$fuzzy": "jon"}})));
        assert_eq!(q(Text, "király"), Ok(json!({"f": {"$text": "király"}})));
    }

    /// The value type: text keeps `true` / `5` as text; JSON takes arrays
    /// and objects (a list with a comma inside an item, exact list items)
    #[test]
    fn test_value_types() {
        use FilterOperator::*;
        let q = |op: FilterOperator, value: &str, ty| op.to_query("f", value, ty);
        assert_eq!(q(Equals, "true", ValueType::Text), Ok(json!({"f": "true"})));
        assert_eq!(q(Equals, "5", ValueType::Text), Ok(json!({"f": "5"})));
        assert_eq!(
            q(Equals, r#"{"a": [1]}"#, ValueType::Json),
            Ok(json!({"f": {"a": [1]}}))
        );
        assert!(q(Equals, "abc", ValueType::Json).is_err());
        assert_eq!(
            q(In, r#"["a,b", " 5", 5]"#, ValueType::Json),
            Ok(json!({"f": {"$in": ["a,b", " 5", 5]}}))
        );
        assert!(
            q(In, "5", ValueType::Json).is_err(),
            "a list must be an array"
        );
        assert_eq!(
            q(In, "1, true", ValueType::Text),
            Ok(json!({"f": {"$in": ["1", "true"]}}))
        );
        assert_eq!(ValueType::Auto.next().next().next(), ValueType::Auto);
    }

    /// OR groups: the conditions of a group all hold, one group holds;
    /// a negated condition is `$nor`
    #[test]
    fn test_or_groups_and_negation() {
        let mut state = FilterState::new();
        state
            .filters
            .push(condition("a", FilterOperator::Equals, "1"));
        state
            .filters
            .push(condition("b", FilterOperator::Equals, "2"));
        state
            .filters
            .push(condition("c", FilterOperator::Equals, "3"));
        state.selected_filter = 1;
        state.toggle_or_before();
        assert_eq!(
            state.build_query().unwrap(),
            json!({"$or": [{"a": 1}, {"$and": [{"b": 2}, {"c": 3}]}]})
        );
        state.selected_filter = 2;
        state.toggle_negated();
        assert_eq!(
            state.build_query().unwrap(),
            json!({"$or": [{"a": 1}, {"$and": [{"b": 2}, {"$nor": [{"c": 3}]}]}]})
        );
        // The first condition always starts the first group
        state.selected_filter = 0;
        state.toggle_or_before();
        assert!(!state.filters[0].or_before);
        assert!(state.filters[2]
            .display()
            .starts_with(crate::i18n::t().filter_not()));
    }

    /// A value that does not fit the operator is not added: the error shows
    /// and the inputs stay for fixing
    #[test]
    fn test_an_invalid_condition_is_not_added() {
        let mut state = FilterState::new();
        state.field_input.set_value("n");
        state.operator = FilterOperator::Size;
        state.value_input.set_value("sok");
        assert!(!state.add_filter());
        assert!(state.filters.is_empty());
        assert!(state.error.is_some());
        assert_eq!(state.value_input.value(), "sok");
        assert_eq!(state.focus, FilterFocus::Value);
    }

    /// The field named exactly as typed is offered first (Enter took the
    /// first match: `name` became `first_name`)
    #[test]
    fn test_the_exact_field_is_suggested_first() {
        let mut state = FilterState::new();
        state.set_fields(vec!["first_name".into(), "name".into(), "nickname".into()]);
        type_into(&mut state, "name");
        assert_eq!(state.filtered_suggestions[0], "name");
        state.apply_suggestion();
        assert_eq!(state.field_input.value(), "name");
    }

    #[test]
    fn test_build_query_combines_conditions_with_and() {
        let mut state = FilterState::new();
        assert_eq!(state.build_query().unwrap(), json!({}));

        state
            .filters
            .push(condition("age", FilterOperator::GreaterThan, "30"));
        assert_eq!(state.build_query().unwrap(), json!({"age": {"$gt": 30}}));

        state
            .filters
            .push(condition("city", FilterOperator::Equals, "Győr"));
        assert_eq!(
            state.build_query().unwrap(),
            json!({"$and": [{"age": {"$gt": 30}}, {"city": "Győr"}]})
        );
    }

    #[test]
    fn test_condition_display() {
        assert_eq!(
            condition("age", FilterOperator::GreaterOrEq, "30").display(),
            "age >= \"30\""
        );
        assert_eq!(
            condition("email", FilterOperator::Exists, "").display(),
            "email létezik"
        );
    }

    #[test]
    fn test_sort_spec() {
        let mut state = FilterState::new();
        assert_eq!(state.build_sort(), None);
        // No schema: nothing to choose from
        state.next_sort_field();
        assert_eq!(state.build_sort(), None);

        state.set_fields(vec!["age".into(), "name".into()]);
        state.next_sort_field();
        assert_eq!(state.build_sort(), Some(json!({"age": 1})));
        state.toggle_sort_direction();
        assert_eq!(state.build_sort(), Some(json!({"age": -1})));
        state.next_sort_field();
        assert_eq!(state.build_sort(), Some(json!({"name": -1})));
        // After the last field: "no sort", the direction is kept
        state.next_sort_field();
        assert_eq!(state.build_sort(), None);
        assert_eq!(state.sort_direction, SortDirection::Desc);
        state.prev_sort_field();
        assert_eq!(state.build_sort(), Some(json!({"name": -1})));
    }

    #[test]
    fn test_add_filter_takes_inputs_and_resets_the_form() {
        let mut state = FilterState::new();
        // Empty field: nothing is added
        state.value_input.set_value("x");
        state.add_filter();
        assert!(state.filters.is_empty());
        assert_eq!(state.value_input.value(), "x");

        state.field_input.set_value("age");
        state.value_input.set_value("30");
        // =, ≠, contains, starts with, ends with, then >
        for _ in 0..5 {
            state.next_operator();
        }
        assert_eq!(state.operator, FilterOperator::GreaterThan);
        state.focus = FilterFocus::Value;

        state.add_filter();

        assert_eq!(state.filters.len(), 1);
        assert_eq!(state.build_query().unwrap(), json!({"age": {"$gt": 30}}));
        assert_eq!(state.field_input.value(), "");
        assert_eq!(state.value_input.value(), "");
        assert_eq!(
            (state.field_input.cursor(), state.value_input.cursor()),
            (0, 0)
        );
        assert_eq!(state.operator, FilterOperator::Equals);
        assert_eq!(state.operator_idx, 0);
        assert_eq!(state.focus, FilterFocus::Field);
    }

    /// The next condition starts from the full suggestion list, not the
    /// previous field's matches
    #[test]
    fn test_add_filter_refreshes_the_suggestions() {
        let mut state = FilterState::new();
        state.set_fields(vec!["name".into(), "Age".into(), "address.city".into()]);
        type_into(&mut state, "aG");
        assert_eq!(state.filtered_suggestions, vec!["Age"]);
        state.focus = FilterFocus::Value;
        type_into(&mut state, "30");
        state.add_filter();
        assert_eq!(state.filtered_suggestions.len(), 3);
        state.apply_suggestion();
        assert_eq!(state.field_input.value(), "name");
    }

    #[test]
    fn test_operator_cycle_follows_the_displayed_order() {
        let mut state = FilterState::new();
        state.prev_operator();
        assert_eq!(state.operator, FilterOperator::Text);
        state.next_operator();
        assert_eq!(state.operator, FilterOperator::Equals);
        let mut seen = Vec::new();
        for _ in 0..FilterOperator::all().len() {
            seen.push(state.operator);
            state.next_operator();
        }
        assert_eq!(seen, FilterOperator::all());
        assert_eq!(state.operator, FilterOperator::Equals);
    }

    #[test]
    fn test_remove_selected_filter() {
        let mut state = FilterState::new();
        // Nothing to remove
        state.remove_selected_filter();
        for field in ["a", "b", "c"] {
            state
                .filters
                .push(condition(field, FilterOperator::Equals, "1"));
        }
        state.selected_filter = 2;
        state.focus = FilterFocus::Filters;

        state.remove_selected_filter();
        assert_eq!(state.filters.len(), 2);
        assert_eq!(state.selected_filter, 1);
        assert_eq!(state.focus, FilterFocus::Filters);

        state.selected_filter = 0;
        state.remove_selected_filter();
        assert_eq!(state.filters[0].field, "b");
        assert_eq!(state.selected_filter, 0);

        // Last one removed: focus returns to the field input
        state.remove_selected_filter();
        assert!(state.filters.is_empty());
        assert_eq!(state.focus, FilterFocus::Field);
    }

    /// Editing moves the condition out of the list into the form
    #[test]
    fn test_edit_selected_filter_loads_it_into_the_form() {
        let mut state = FilterState::new();
        state
            .filters
            .push(condition("a", FilterOperator::Equals, "1"));
        state
            .filters
            .push(condition("város", FilterOperator::StartsWith, "Győ"));
        state.selected_filter = 1;
        state.focus = FilterFocus::Filters;

        state.edit_selected_filter();

        // It stays in the list while edited
        assert_eq!(state.filters.len(), 2);
        assert_eq!(state.editing, Some(1));
        assert_eq!(state.field_input.value(), "város");
        assert_eq!(state.value_input.value(), "Győ");
        // Cursors are character positions
        assert_eq!(
            (state.field_input.cursor(), state.value_input.cursor()),
            (5, 3)
        );
        assert_eq!(state.operator, FilterOperator::StartsWith);
        assert_eq!(FilterOperator::all()[state.operator_idx], state.operator);
        assert_eq!(state.focus, FilterFocus::Field);

        // Adding the edit replaces it in its place
        state.value_input.set_value("Pé");
        state.add_filter();
        assert_eq!(state.filters.len(), 2);
        assert_eq!(state.filters[1].value, "Pé");
        assert_eq!(state.editing, None);
    }

    /// Editing a condition keeps its place, its negation and its group: a
    /// plain Enter on `a` of `a OR (b AND c)` gave `b AND c AND a`
    #[test]
    fn test_editing_keeps_the_conditions_group_and_negation() {
        let mut state = FilterState::new();
        for field in ["a", "b", "c"] {
            state
                .filters
                .push(condition(field, FilterOperator::Equals, "1"));
        }
        state.filters[1].or_before = true;
        state.filters[0].negated = true;
        let before = state.build_query().unwrap();

        state.selected_filter = 0;
        state.edit_selected_filter();
        assert!(state.add_filter());
        assert_eq!(state.build_query().unwrap(), before);

        // An edit of another condition while the list changes follows it
        state.selected_filter = 2;
        state.edit_selected_filter();
        state.selected_filter = 0;
        state.remove_selected_filter();
        assert_eq!(state.editing, Some(1));
        state.value_input.set_value("9");
        state.add_filter();
        assert_eq!(state.filters[1].field, "c");
        assert_eq!(state.filters[1].value, "9");
    }

    /// The OR boundaries stay in place when conditions move: moving the
    /// second of `a OR b` up gives `b OR a` (the flag went with `b` and was
    /// hidden on the first condition: `b AND a`)
    #[test]
    fn test_moving_conditions_keeps_the_or_groups() {
        let mut state = FilterState::new();
        for field in ["a", "b"] {
            state
                .filters
                .push(condition(field, FilterOperator::Equals, "1"));
        }
        state.filters[1].or_before = true;
        state.selected_filter = 1;
        state.move_filter_up();
        assert_eq!(
            state.build_query().unwrap(),
            json!({"$or": [{"b": 1}, {"a": 1}]})
        );
        assert!(!state.filters[0].or_before);

        // Removing the first condition leaves no hidden flag on the new first
        state.selected_filter = 0;
        state.remove_selected_filter();
        assert!(!state.filters[0].or_before);
    }

    /// `$type` takes a name or a BSON type number
    #[test]
    fn test_type_takes_a_name_or_a_number() {
        let q = |v| FilterOperator::Type.to_query("f", v, ValueType::Auto);
        assert_eq!(q("string"), Ok(json!({"f": {"$type": "string"}})));
        assert_eq!(q("2"), Ok(json!({"f": {"$type": 2}})));
    }

    #[test]
    fn test_move_filter_up_and_down() {
        let mut state = FilterState::new();
        for field in ["a", "b", "c"] {
            state
                .filters
                .push(condition(field, FilterOperator::Equals, "1"));
        }
        let order = |s: &FilterState| -> Vec<String> {
            s.filters.iter().map(|f| f.field.clone()).collect()
        };

        state.move_filter_up();
        assert_eq!(order(&state), ["a", "b", "c"]);
        state.move_filter_down();
        assert_eq!(order(&state), ["b", "a", "c"]);
        assert_eq!(state.selected_filter, 1);
        state.move_filter_down();
        state.move_filter_down();
        assert_eq!(order(&state), ["b", "c", "a"]);
        assert_eq!(state.selected_filter, 2);
        state.move_filter_up();
        assert_eq!(order(&state), ["b", "a", "c"]);
    }

    #[test]
    fn test_input_editing_with_multibyte() {
        let mut state = FilterState::new();
        type_into(&mut state, "név");
        assert_eq!(
            (state.field_input.value(), state.field_input.cursor()),
            ("név", 3)
        );
        key(&mut state, KeyCode::Left);
        key(&mut state, KeyCode::Backspace);
        assert_eq!(
            (state.field_input.value(), state.field_input.cursor()),
            ("nv", 1)
        );
        key(&mut state, KeyCode::Home);
        key(&mut state, KeyCode::Backspace);
        assert_eq!(state.field_input.value(), "nv");
        key(&mut state, KeyCode::Char('ű'));
        assert_eq!(state.field_input.value(), "űnv");
        // Delete removes the character under the cursor
        key(&mut state, KeyCode::Delete);
        assert_eq!(state.field_input.value(), "űv");
        key(&mut state, KeyCode::End);
        key(&mut state, KeyCode::Right);
        assert_eq!(state.field_input.cursor(), 2);

        // Operator focus: typing goes nowhere
        state.focus = FilterFocus::Operator;
        assert_eq!(key(&mut state, KeyCode::Char('x')), InputOutcome::Ignored);
        assert_eq!(key(&mut state, KeyCode::Backspace), InputOutcome::Ignored);
        assert_eq!(state.field_input.value(), "űv");

        state.focus = FilterFocus::Value;
        type_into(&mut state, "Győr");
        key(&mut state, KeyCode::Left);
        key(&mut state, KeyCode::Left);
        key(&mut state, KeyCode::Backspace);
        assert_eq!(
            (state.value_input.value(), state.value_input.cursor()),
            ("Gőr", 1)
        );
        // Ctrl+U clears to the start
        state.handle_field_input(Input::Key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(
            (state.value_input.value(), state.value_input.cursor()),
            ("őr", 0)
        );
    }

    #[test]
    fn test_suggestions_follow_the_field_input() {
        let mut state = FilterState::new();
        state.set_fields(vec!["name".into(), "Age".into(), "address.city".into()]);
        assert!(state.show_suggestions);
        assert_eq!(state.filtered_suggestions.len(), 3);

        // Case-insensitive substring match
        type_into(&mut state, "aG");
        assert_eq!(state.filtered_suggestions, vec!["Age"]);
        state.apply_suggestion();
        assert_eq!(
            (state.field_input.value(), state.field_input.cursor()),
            ("Age", 3)
        );
        assert!(!state.show_suggestions);

        // No match: the list is hidden
        key(&mut state, KeyCode::Char('z'));
        assert!(state.filtered_suggestions.is_empty());
        assert!(!state.show_suggestions);

        // Any edit refreshes them, not only typing at the end
        state.handle_field_input(Input::Key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.filtered_suggestions.len(), 3);

        // Selection wraps
        state.update_suggestions();
        state.suggestion_up();
        assert_eq!(state.suggestion_idx, 2);
        state.suggestion_down();
        assert_eq!(state.suggestion_idx, 0);
    }

    #[test]
    fn test_focus_cycle_skips_the_empty_filter_list() {
        let mut state = FilterState::new();
        let mut seen = Vec::new();
        for _ in 0..4 {
            state.next_focus();
            seen.push(state.focus);
        }
        assert_eq!(
            seen,
            vec![
                FilterFocus::Operator,
                FilterFocus::Value,
                FilterFocus::SortField,
                FilterFocus::Field
            ]
        );
        state.prev_focus();
        assert_eq!(state.focus, FilterFocus::SortField);
        state.prev_focus();
        assert_eq!(state.focus, FilterFocus::Value);

        state
            .filters
            .push(condition("a", FilterOperator::Equals, "1"));
        state.next_focus();
        assert_eq!(state.focus, FilterFocus::Filters);
        state.next_focus();
        assert_eq!(state.focus, FilterFocus::SortField);
        state.prev_focus();
        assert_eq!(state.focus, FilterFocus::Filters);
    }

    /// Reopening the modal keeps the conditions and the sort
    #[test]
    fn test_reset_inputs_keeps_filters_and_sort() {
        let mut state = FilterState::new();
        state.set_fields(vec!["a".into()]);
        state
            .filters
            .push(condition("a", FilterOperator::Equals, "1"));
        state.next_sort_field();
        state.field_input.set_value("x");
        state.value_input.set_value("y");
        state.next_operator();
        state.focus = FilterFocus::Value;
        state.error = Some("hiba".to_string());

        state.reset_inputs();

        assert_eq!(state.field_input.value(), "");
        assert_eq!(state.value_input.value(), "");
        assert_eq!(state.operator, FilterOperator::Equals);
        assert_eq!(state.focus, FilterFocus::Field);
        assert_eq!(state.error, None);
        assert_eq!(state.filters.len(), 1);
        assert_eq!(state.sort_field.as_deref(), Some("a"));
    }

    /// The schema is reloaded on every open; a sort index kept from a wider
    /// schema used to index `all_fields` out of bounds
    #[test]
    fn test_stale_sort_field_idx_is_clamped() {
        let mut state = FilterState::new();
        state.set_fields(vec!["a".into(), "b".into(), "c".into(), "d".into()]);
        state.prev_sort_field();
        assert_eq!(state.sort_field.as_deref(), Some("d"));
        assert_eq!(state.sort_field_idx, 4);

        state.set_fields(vec!["a".into()]);
        state.prev_sort_field();
        assert_eq!(state.sort_field, None);

        // Stale index 4 counts as the last option (1): next wraps to "no sort"
        state.sort_field_idx = 4;
        state.next_sort_field();
        assert_eq!(state.sort_field, None);
        state.next_sort_field();
        assert_eq!(state.sort_field.as_deref(), Some("a"));
    }
}
