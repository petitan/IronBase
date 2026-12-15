//! Search state for collections and document search

use super::types::SearchMode;
use crate::widgets::{Input, InputOutcome, TextInput};

/// Search result - collection match
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub name: String,
    pub doc_count: usize,
}

/// Document search match: its line, and its first byte in the line
#[derive(Debug, Clone)]
pub struct DocSearchMatch {
    pub line: usize,
    pub start: usize,
}

/// Search state
#[derive(Debug, Default)]
pub struct SearchState {
    pub query_input: TextInput,
    pub input_active: bool,
    pub mode: SearchMode,
    // Collection search results
    pub results: Vec<SearchResult>,
    pub selected_result: usize,
    pub result_offset: usize,
    pub last_search: String,
    // Document search results
    pub doc_matches: Vec<DocSearchMatch>,
    pub current_match: usize,
}

impl SearchState {
    /// Edit the query (in the collection search only while the input, not
    /// the result list, has the focus)
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        if self.mode == SearchMode::Collections && !self.input_active {
            return InputOutcome::Ignored;
        }
        self.query_input.apply(input)
    }

    pub fn new() -> Self {
        Self {
            input_active: true,
            ..Default::default()
        }
    }

    /// Navigate to next match
    pub fn next_match(&mut self) {
        if !self.doc_matches.is_empty() {
            self.current_match = (self.current_match + 1) % self.doc_matches.len();
        }
    }

    /// Navigate to previous match
    pub fn prev_match(&mut self) {
        if !self.doc_matches.is_empty() {
            self.current_match = if self.current_match == 0 {
                self.doc_matches.len() - 1
            } else {
                self.current_match - 1
            };
        }
    }

    /// Get current match line number and its first byte (for scrolling)
    pub fn current_match_position(&self) -> Option<(usize, usize)> {
        self.doc_matches
            .get(self.current_match)
            .map(|m| (m.line, m.start))
    }
}
