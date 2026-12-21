//! Fuzzy search state (`fuzzy_search`)

use crate::state::index::FUZZY_ALGORITHMS;
use crate::widgets::{Input, InputOutcome, TextInput};
use ironbase_mcp_types::params::FuzzySearchParams;
use ironbase_mcp_types::responses::{FuzzyHit, FuzzyIndexInfo};

/// Hits asked for per search (`fuzzy_search` `limit`)
pub const FUZZY_LIMIT: usize = 50;

/// The input that takes the typed keys
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FuzzyFocus {
    #[default]
    Query,
    Threshold,
}

/// Fuzzy search state
#[derive(Debug, Clone, Default)]
pub struct FuzzyState {
    pub collection: String,
    /// The collection's fuzzy indexes (one per field)
    pub indexes: Vec<FuzzyIndexInfo>,
    pub selected_index: usize,
    pub query: TextInput,
    /// `threshold`; empty = the index's own
    pub threshold: TextInput,
    /// `algorithm`: an index into [`FUZZY_ALGORITHMS`]; `None` = the index's own
    pub algorithm: Option<usize>,
    /// Ask for the matched value marked (`highlight`)
    pub highlight: bool,
    pub focus: FuzzyFocus,
    /// Hits of the last search on the selected index's field
    pub results: Vec<FuzzyHit>,
    pub selected_result: usize,
    pub error: Option<String>,
    pub loading: bool,
}

impl FuzzyState {
    pub fn new(collection: String, indexes: Vec<FuzzyIndexInfo>) -> Self {
        Self {
            collection,
            indexes,
            ..Default::default()
        }
    }

    /// The selected index
    pub fn index(&self) -> Option<&FuzzyIndexInfo> {
        self.indexes.get(self.selected_index)
    }

    /// An editing key for the focused input; a change clears the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = match self.focus {
            FuzzyFocus::Query => self.query.apply(input),
            FuzzyFocus::Threshold => self.threshold.apply(input),
        };
        if outcome == InputOutcome::Changed {
            self.error = None;
        }
        outcome
    }

    /// Switch to the next index (field); the hits of the previous field's
    /// search are dropped. With a single index nothing changes.
    pub fn next_index(&mut self) {
        if self.indexes.len() > 1 {
            self.selected_index = (self.selected_index + 1) % self.indexes.len();
            self.results.clear();
            self.selected_result = 0;
            self.error = None;
        }
    }

    /// The index's own algorithm, then each of [`FUZZY_ALGORITHMS`], then
    /// the index's own again
    pub fn next_algorithm(&mut self) {
        self.algorithm = match self.algorithm {
            None => Some(0),
            Some(i) if i + 1 < FUZZY_ALGORITHMS.len() => Some(i + 1),
            Some(_) => None,
        };
    }

    pub fn toggle_highlight(&mut self) {
        self.highlight = !self.highlight;
    }

    pub fn switch_focus(&mut self) {
        self.focus = match self.focus {
            FuzzyFocus::Query => FuzzyFocus::Threshold,
            FuzzyFocus::Threshold => FuzzyFocus::Query,
        };
    }

    /// `threshold`: empty is the index's own; otherwise a number from 0 to
    /// 1, or `Err` with the text that is not one
    pub fn parsed_threshold(&self) -> Result<Option<f64>, String> {
        let text = self.threshold.value().trim();
        if text.is_empty() {
            return Ok(None);
        }
        match text.parse::<f64>() {
            Ok(threshold) if (0.0..=1.0).contains(&threshold) => Ok(Some(threshold)),
            _ => Err(text.to_string()),
        }
    }

    /// The `fuzzy_search` arguments; `Err` with an invalid threshold. The
    /// index's own algorithm and threshold are left unsent: the engine uses them.
    pub fn search_params(&self) -> Result<FuzzySearchParams, String> {
        let threshold = self.parsed_threshold()?;
        Ok(FuzzySearchParams {
            collection: self.collection.clone(),
            field: self.index().map(|i| i.field.clone()).unwrap_or_default(),
            query: self.query.value().to_string(),
            threshold,
            algorithm: self.algorithm.map(|i| FUZZY_ALGORITHMS[i].to_string()),
            limit: Some(FUZZY_LIMIT),
            skip: None,
            projection: None,
            filter: None,
            highlight: self.highlight,
        })
    }

    /// The last search returned a full page: more documents may match
    pub fn may_have_more(&self) -> bool {
        self.results.len() >= FUZZY_LIMIT
    }

    pub fn select_up(&mut self) {
        self.selected_result = self.selected_result.saturating_sub(1);
    }

    pub fn select_down(&mut self) {
        if self.selected_result + 1 < self.results.len() {
            self.selected_result += 1;
        }
    }
}
