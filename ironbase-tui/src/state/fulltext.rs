//! Full-text search state

use crate::widgets::{Input, InputOutcome, TextInput};
use ironbase_mcp_types::params::{FulltextAnalyzeParams, FulltextSearchParams};
use ironbase_mcp_types::responses::{FulltextAnalyzeResponse, FulltextHit, MatchScope};

/// Hits asked for per search (`fulltext_search` `limit`)
pub const FULLTEXT_LIMIT: usize = 50;

/// The input that takes the typed keys
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FulltextFocus {
    #[default]
    Query,
    MinScore,
}

/// How the last search ran, as the server reports it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FulltextScope {
    pub match_scope: MatchScope,
    /// Documents a document-scope AND qualified
    pub qualified: Option<usize>,
}

/// Full-text search state
#[derive(Debug, Clone, Default)]
pub struct FulltextState {
    pub collection: String,
    pub field: String,
    pub query: TextInput,
    /// Hits of the last search on `field`
    pub results: Vec<FulltextHit>,
    pub selected_result: usize,
    pub error: Option<String>,
    pub loading: bool,
    /// Available fulltext-indexed fields
    pub indexed_fields: Vec<String>,
    pub selected_field_idx: usize,
    /// Search every indexed field (`fields`), not only `field`
    pub all_fields: bool,
    /// `mode: and`: every word must match (the server's default is `or`)
    pub and_mode: bool,
    /// `match_scope: chunk` for an AND search: every word in one chunk (the
    /// server's default is `document`); no effect in OR mode
    pub chunk_scope: bool,
    /// Ask for snippets (`highlight`) and show them in place of the preview
    pub highlight: bool,
    /// `min_score`; empty = none
    pub min_score: TextInput,
    pub focus: FulltextFocus,
    /// How the shown hits were searched
    pub scope: Option<FulltextScope>,
    /// The last `fulltext_analyze` of the query; shown in place of the hits
    /// until the next search
    pub analysis: Option<FulltextAnalyzeResponse>,
}

impl FulltextState {
    pub fn new(collection: String, indexed_fields: Vec<String>) -> Self {
        let field = indexed_fields.first().cloned().unwrap_or_default();
        Self {
            collection,
            field,
            query: TextInput::default(),
            results: Vec::new(),
            selected_result: 0,
            error: None,
            loading: false,
            indexed_fields,
            selected_field_idx: 0,
            ..Default::default()
        }
    }

    /// An editing key for the focused input; a change clears the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = match self.focus {
            FulltextFocus::Query => self.query.apply(input),
            FulltextFocus::MinScore => self.min_score.apply(input),
        };
        if outcome == InputOutcome::Changed {
            self.error = None;
        }
        outcome
    }

    /// Switch to the next indexed field; when the field changes, the hits of
    /// the previous field's search are dropped (they do not belong to the new
    /// field). With a single indexed field, or while every field is searched,
    /// nothing changes.
    pub fn next_field(&mut self) {
        if !self.indexed_fields.is_empty() && !self.all_fields {
            self.selected_field_idx = (self.selected_field_idx + 1) % self.indexed_fields.len();
            let field = &self.indexed_fields[self.selected_field_idx];
            if *field != self.field {
                self.field = field.clone();
                self.results.clear();
                self.selected_result = 0;
                self.scope = None;
                self.analysis = None;
                self.error = None;
            }
        }
    }

    /// The fields a search covers
    pub fn searched_fields(&self) -> Vec<String> {
        if self.all_fields {
            self.indexed_fields.clone()
        } else {
            vec![self.field.clone()]
        }
    }

    pub fn toggle_all_fields(&mut self) {
        self.all_fields = !self.all_fields;
    }

    pub fn toggle_and_mode(&mut self) {
        self.and_mode = !self.and_mode;
    }

    /// The scope is the AND search's: in OR mode nothing changes
    pub fn toggle_chunk_scope(&mut self) {
        if self.and_mode {
            self.chunk_scope = !self.chunk_scope;
        }
    }

    pub fn toggle_highlight(&mut self) {
        self.highlight = !self.highlight;
    }

    pub fn switch_focus(&mut self) {
        self.focus = match self.focus {
            FulltextFocus::Query => FulltextFocus::MinScore,
            FulltextFocus::MinScore => FulltextFocus::Query,
        };
    }

    /// `min_score`: empty is none; otherwise a finite number, or `Err` with
    /// the text that is not one
    pub fn parsed_min_score(&self) -> Result<Option<f64>, String> {
        let text = self.min_score.value().trim();
        if text.is_empty() {
            return Ok(None);
        }
        match text.parse::<f64>() {
            Ok(score) if score.is_finite() => Ok(Some(score)),
            _ => Err(text.to_string()),
        }
    }

    /// The `fulltext_search` arguments of the query and the options; `Err`
    /// with an unparsable `min_score`
    pub fn search_params(&self) -> Result<FulltextSearchParams, String> {
        let min_score = self.parsed_min_score()?;
        Ok(FulltextSearchParams {
            collection: self.collection.clone(),
            field: self.field.clone(),
            fields: self.all_fields.then(|| self.indexed_fields.clone()),
            query: self.query.value().to_string(),
            limit: Some(FULLTEXT_LIMIT),
            skip: None,
            min_score,
            projection: None,
            // The server's defaults (`or`, `document`) are left unsent
            mode: self.and_mode.then(|| "and".to_string()),
            match_scope: (self.and_mode && self.chunk_scope).then(|| "chunk".to_string()),
            filter: None,
            highlight: self.highlight,
            highlight_context: None,
            highlight_max_snippets: None,
        })
    }

    /// The `fulltext_analyze` arguments: the query, tokenized as the selected
    /// field's index does it
    pub fn analyze_params(&self) -> FulltextAnalyzeParams {
        FulltextAnalyzeParams {
            text: self.query.value().to_string(),
            // Overridden by the index's own settings
            language: "none".to_string(),
            accent_folding: true,
            min_word_length: None,
            collection: Some(self.collection.clone()),
            field: Some(self.field.clone()),
        }
    }

    /// The last search returned a full page ([`FULLTEXT_LIMIT`] hits): more
    /// documents may match
    pub fn may_have_more(&self) -> bool {
        self.results.len() >= FULLTEXT_LIMIT
    }

    pub fn select_up(&mut self) {
        if self.selected_result > 0 {
            self.selected_result -= 1;
        }
    }

    pub fn select_down(&mut self) {
        if self.selected_result + 1 < self.results.len() {
            self.selected_result += 1;
        }
    }
}
