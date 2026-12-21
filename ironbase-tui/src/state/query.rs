//! Query builder state

use crate::widgets::{Input, InputOutcome, TextArea, TextInput};
use ironbase_mcp_types::responses::QueryPlanSummary;
use serde_json::Value;

/// A query template (its name comes from the language layer)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryTemplate {
    All,
    ById,
    Equals,
    GreaterThan,
    LessThan,
    In,
    Exists,
    Regex,
    And,
    Or,
    // Aggregation pipelines
    MatchGroup,
    GroupCount,
    SortLimit,
    Project,
}

/// What the query builder runs: a `find` filter or an `aggregate` pipeline
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueryMode {
    #[default]
    Find,
    Aggregate,
}

/// The focused field of the query builder; the option fields are `find` only
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueryField {
    #[default]
    Editor,
    Projection,
    Sort,
    Hint,
}

impl QueryField {
    const ORDER: [QueryField; 4] = [
        QueryField::Editor,
        QueryField::Projection,
        QueryField::Sort,
        QueryField::Hint,
    ];

    fn step(self, forward: bool) -> Self {
        let n = Self::ORDER.len();
        let i = Self::ORDER.iter().position(|f| *f == self).unwrap_or(0);
        Self::ORDER[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }]
    }
}

/// The `find` options of the query builder, parsed
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FindOptionsInput {
    pub projection: Option<Value>,
    pub sort: Option<Value>,
    /// An index name: the query runs with `find_with_hint`
    pub hint: Option<String>,
}

/// The pipeline a new aggregation starts with
const NEW_PIPELINE: &str = "[\n  {\"$match\": {}}\n]";

/// Aggregation pipeline templates
pub const AGGREGATE_TEMPLATES: &[(QueryTemplate, &str)] = &[
    (
        QueryTemplate::MatchGroup,
        "[{\"$match\": {\"field\": \"value\"}}, {\"$group\": {\"_id\": \"$field\", \"count\": {\"$sum\": 1}}}]",
    ),
    (
        QueryTemplate::GroupCount,
        "[{\"$group\": {\"_id\": \"$field\", \"count\": {\"$sum\": 1}}}, {\"$sort\": {\"count\": -1}}]",
    ),
    (
        QueryTemplate::SortLimit,
        "[{\"$sort\": {\"field\": -1}}, {\"$limit\": 10}]",
    ),
    (
        QueryTemplate::Project,
        "[{\"$project\": {\"field\": 1, \"_id\": 0}}]",
    ),
];

impl QueryTemplate {
    pub fn name(self) -> &'static str {
        crate::i18n::t().query_template(self)
    }
}

/// Query templates
pub const QUERY_TEMPLATES: &[(QueryTemplate, &str)] = &[
    (QueryTemplate::All, "{}"),
    (QueryTemplate::ById, "{\"_id\": \"\"}"),
    (QueryTemplate::Equals, "{\"field\": \"value\"}"),
    (QueryTemplate::GreaterThan, "{\"field\": {\"$gt\": 0}}"),
    (QueryTemplate::LessThan, "{\"field\": {\"$lt\": 100}}"),
    (QueryTemplate::In, "{\"field\": {\"$in\": [\"a\", \"b\"]}}"),
    (QueryTemplate::Exists, "{\"field\": {\"$exists\": true}}"),
    (
        QueryTemplate::Regex,
        "{\"field\": {\"$regex\": \"pattern\"}}",
    ),
    (QueryTemplate::And, "{\"$and\": [{\"a\": 1}, {\"b\": 2}]}"),
    (QueryTemplate::Or, "{\"$or\": [{\"a\": 1}, {\"b\": 2}]}"),
];

/// Query builder state
#[derive(Debug, Clone)]
pub struct QueryState {
    pub collection: String,
    pub editor: TextArea,
    pub error: Option<String>,
    pub results: Option<Vec<Value>>,
    /// Show template selector
    pub show_templates: bool,
    /// Selected template index
    pub template_index: usize,
    /// Selected result index for navigation
    pub result_index: usize,
    /// Total result count (may be > results.len() if truncated)
    pub total_count: usize,
    /// Query explain result (plan details)
    pub explain_result: Option<QueryPlanSummary>,
    /// Show explain panel instead of results
    pub show_explain: bool,
    /// A `find` filter or an `aggregate` pipeline
    pub mode: QueryMode,
    /// The other mode's text, kept while this one is edited
    pub other_editor: TextArea,
    /// `find` projection, a JSON object (empty: whole documents)
    pub projection: TextInput,
    /// `find` sort, a JSON object (empty: no sort)
    pub sort: TextInput,
    /// Index name to force (empty: the planner chooses)
    pub hint: TextInput,
    pub focus: QueryField,
}

impl Default for QueryState {
    fn default() -> Self {
        Self {
            collection: String::new(),
            editor: TextArea::with_cursor("{}", 0, 1),
            error: None,
            results: None,
            show_templates: false,
            template_index: 0,
            result_index: 0,
            total_count: 0,
            explain_result: None,
            show_explain: false,
            mode: QueryMode::Find,
            other_editor: TextArea::with_cursor(NEW_PIPELINE, 1, 2),
            projection: TextInput::default(),
            sort: TextInput::default(),
            hint: TextInput::default(),
            focus: QueryField::Editor,
        }
    }
}

impl QueryState {
    pub fn new(collection: String) -> Self {
        Self {
            collection,
            editor: TextArea::with_cursor("{\n  \n}", 1, 2),
            error: None,
            results: None,
            show_templates: false,
            template_index: 0,
            result_index: 0,
            total_count: 0,
            explain_result: None,
            show_explain: false,
            mode: QueryMode::Find,
            other_editor: TextArea::with_cursor(NEW_PIPELINE, 1, 2),
            projection: TextInput::default(),
            sort: TextInput::default(),
            hint: TextInput::default(),
            focus: QueryField::Editor,
        }
    }

    /// Check if we have results to navigate
    pub fn has_results(&self) -> bool {
        self.results
            .as_ref()
            .map(|r| !r.is_empty())
            .unwrap_or(false)
    }

    /// Navigate to next result
    pub fn result_down(&mut self) {
        if let Some(ref results) = self.results {
            if self.result_index + 1 < results.len() {
                self.result_index += 1;
            }
        }
    }

    /// Navigate to previous result
    pub fn result_up(&mut self) {
        if self.result_index > 0 {
            self.result_index -= 1;
        }
    }

    /// Clear results (when user edits query)
    pub fn clear_results(&mut self) {
        self.results = None;
        self.result_index = 0;
        self.total_count = 0;
        self.explain_result = None;
        self.show_explain = false;
    }

    /// Toggle between results and explain view
    pub fn toggle_explain_view(&mut self) {
        if self.explain_result.is_some() || self.results.is_some() {
            self.show_explain = !self.show_explain;
        }
    }

    /// Switch between the `find` filter and the `aggregate` pipeline; each
    /// keeps its own text
    pub fn toggle_mode(&mut self) {
        std::mem::swap(&mut self.editor, &mut self.other_editor);
        self.mode = match self.mode {
            QueryMode::Find => QueryMode::Aggregate,
            QueryMode::Aggregate => QueryMode::Find,
        };
        self.clear_results();
        self.error = None;
        self.show_templates = false;
        self.focus = QueryField::Editor;
    }

    /// Move the focus to the next (or previous) field; the aggregate
    /// pipeline has no options
    pub fn step_focus(&mut self, forward: bool) {
        if self.mode == QueryMode::Find {
            self.focus = self.focus.step(forward);
        }
    }

    /// The templates of the current mode
    pub fn templates(&self) -> &'static [(QueryTemplate, &'static str)] {
        match self.mode {
            QueryMode::Find => QUERY_TEMPLATES,
            QueryMode::Aggregate => AGGREGATE_TEMPLATES,
        }
    }

    /// Toggle template selector
    pub fn toggle_templates(&mut self) {
        self.show_templates = !self.show_templates;
        self.template_index = 0;
    }

    /// Select next template
    pub fn template_down(&mut self) {
        if self.template_index + 1 < self.templates().len() {
            self.template_index += 1;
        }
    }

    /// Select previous template
    pub fn template_up(&mut self) {
        if self.template_index > 0 {
            self.template_index -= 1;
        }
    }

    /// Apply selected template
    pub fn apply_template(&mut self) {
        if let Some((_, template)) = self.templates().get(self.template_index) {
            self.editor = TextArea::with_cursor(template, 0, usize::MAX);
            self.show_templates = false;
            // A new text, like an edit, drops the previous run's results
            self.clear_results();
            self.error = None;
        }
    }

    /// Edit the query; an edit drops the previous run's results and the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        // The template list is over the editor
        if self.show_templates {
            return InputOutcome::Ignored;
        }
        let outcome = match self.focus {
            QueryField::Editor => self.editor.apply(input),
            QueryField::Projection => self.projection.apply(input),
            QueryField::Sort => self.sort.apply(input),
            QueryField::Hint => self.hint.apply(input),
        };
        if outcome == InputOutcome::Changed {
            self.clear_results();
            self.error = None;
        }
        outcome
    }

    pub fn get_query_text(&self) -> String {
        self.editor.text()
    }

    pub fn parse_query(&self) -> Result<Value, String> {
        let text = self.get_query_text();
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    /// The projection, sort and hint of the `find` mode; an empty field is
    /// not sent. The error is the message to show.
    pub fn parse_options(&self) -> Result<FindOptionsInput, String> {
        let t = crate::i18n::t();
        let object = |input: &TextInput, label: &str| -> Result<Option<Value>, String> {
            let text = input.value().trim();
            if text.is_empty() {
                return Ok(None);
            }
            match serde_json::from_str(text) {
                Ok(value @ Value::Object(_)) => Ok(Some(value)),
                Ok(_) => Err(t.option_must_be_object(label)),
                Err(e) => Err(format!("{label}: {}", t.invalid_json(&e.to_string()))),
            }
        };
        let hint = self.hint.value().trim();
        Ok(FindOptionsInput {
            projection: object(&self.projection, t.label_projection())?,
            sort: object(&self.sort, t.label_sort())?,
            hint: (!hint.is_empty()).then(|| hint.to_string()),
        })
    }

    /// The pipeline of the aggregate mode: a JSON array of stages.
    /// The error is the message to show.
    pub fn parse_pipeline(&self) -> Result<Vec<Value>, String> {
        let t = crate::i18n::t();
        match self.parse_query().map_err(|e| t.invalid_json(&e))? {
            Value::Array(stages) => Ok(stages),
            _ => Err(t.pipeline_must_be_array().to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};
    use serde_json::json;

    /// The two modes keep their own text; the pipeline must be an array
    #[test]
    fn test_mode_switch_keeps_each_text() {
        let mut state = QueryState::new("users".to_string());
        state.handle_input(Input::Paste("\"a\": 1"));
        state.results = Some(vec![json!({"_id": 1})]);
        state.toggle_mode();
        assert_eq!(state.mode, QueryMode::Aggregate);
        assert_eq!(state.results, None);
        assert_eq!(state.parse_pipeline(), Ok(vec![json!({"$match": {}})]));
        assert_eq!(state.templates(), AGGREGATE_TEMPLATES);
        state.editor = TextArea::new("{}");
        assert!(state.parse_pipeline().is_err());
        state.toggle_mode();
        assert_eq!(state.parse_query(), Ok(json!({"a": 1})));
        for (_, template) in AGGREGATE_TEMPLATES {
            let parsed: Value = serde_json::from_str(template).unwrap();
            assert!(parsed.is_array(), "{template}");
        }
    }

    #[test]
    fn test_new_query_is_an_empty_object_with_cursor_inside() {
        let state = QueryState::new("users".to_string());
        assert_eq!(state.editor.text(), "{\n  \n}");
        assert_eq!(state.editor.cursor(), (1, 2));
        assert_eq!(state.parse_query(), Ok(json!({})));
    }

    #[test]
    fn test_typed_query_parses() {
        let mut state = QueryState::new("users".to_string());
        for c in "\"név\": \"Éva\"".chars() {
            state.handle_input(Input::Key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        assert_eq!(state.parse_query(), Ok(json!({"név": "Éva"})));
    }

    /// Editing drops the results of the previous run and the error
    #[test]
    fn test_editing_clears_results_and_error() {
        let mut state = QueryState::new("users".to_string());
        state.results = Some(vec![json!({"_id": 1}), json!({"_id": 2})]);
        state.total_count = 2;
        state.explain_result = Some(
            serde_json::from_value(json!({"chosenPlan": {"queryPlan": "CollectionScan"}})).unwrap(),
        );
        state.show_explain = true;
        state.error = Some("hiba".to_string());
        state.result_down();
        assert_eq!(state.result_index, 1);
        state.result_down();
        assert_eq!(state.result_index, 1);

        // A cursor move keeps them
        state.handle_input(Input::Key(KeyCode::Left, KeyModifiers::NONE));
        assert!(state.has_results());
        assert_eq!(
            state.handle_input(Input::Key(KeyCode::Char('x'), KeyModifiers::NONE)),
            InputOutcome::Changed
        );

        assert_eq!(state.results, None);
        assert_eq!((state.result_index, state.total_count), (0, 0));
        assert_eq!(state.explain_result, None);
        assert!(!state.show_explain);
        assert_eq!(state.error, None);
        assert!(!state.has_results());
    }

    #[test]
    fn test_templates() {
        let mut state = QueryState::new("users".to_string());
        state.toggle_templates();
        assert!(state.show_templates);
        state.template_up();
        assert_eq!(state.template_index, 0);
        for _ in 0..QUERY_TEMPLATES.len() + 3 {
            state.template_down();
        }
        assert_eq!(state.template_index, QUERY_TEMPLATES.len() - 1);
        state.template_index = 3;
        state.apply_template();
        assert!(!state.show_templates);
        assert_eq!(state.editor.text(), "{\"field\": {\"$gt\": 0}}");
        assert_eq!(state.editor.cursor(), (0, 21));
        assert_eq!(state.parse_query(), Ok(json!({"field": {"$gt": 0}})));

        // Every template is valid JSON
        for (index, (name, _)) in QUERY_TEMPLATES.iter().enumerate() {
            state.template_index = index;
            state.apply_template();
            assert!(state.parse_query().is_ok(), "{:?}", name);
        }
    }

    #[test]
    fn test_explain_view_toggles_only_with_something_to_show() {
        let mut state = QueryState::new("users".to_string());
        state.toggle_explain_view();
        assert!(!state.show_explain);
        state.results = Some(vec![]);
        state.toggle_explain_view();
        assert!(state.show_explain);
        state.toggle_explain_view();
        assert!(!state.show_explain);
    }

    #[test]
    fn test_invalid_query_is_an_error() {
        let state = QueryState {
            editor: TextArea::new("{\"a\": }"),
            ..QueryState::default()
        };
        assert!(state.parse_query().is_err());
    }
}
