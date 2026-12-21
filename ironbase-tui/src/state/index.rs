//! Index management state

use crate::state::vector::DistanceMetric;
use crate::widgets::{push_digits, Input, InputOutcome, TextInput};
use crossterm::event::{KeyCode, KeyModifiers};
use ironbase_mcp_types::responses::{BTreeIndexStats, IndexListAll};

/// Index statistics for a single index
#[derive(Debug, Clone, Default)]
pub struct IndexStatistics {
    /// Index name
    pub name: String,
    /// Primary field name
    pub field: String,
    /// Total number of keys in the index
    pub num_keys: u64,
    /// Distinct value count
    pub distinct_count: u64,
    /// Whether histogram data is available (for range queries)
    pub has_histogram: bool,
    /// Whether MCV data is available (for equality queries on skewed data)
    pub has_mcv: bool,
}

impl From<BTreeIndexStats> for IndexStatistics {
    fn from(s: BTreeIndexStats) -> Self {
        Self {
            name: s.name,
            field: s.field,
            num_keys: s.num_keys,
            distinct_count: s.distinct_count,
            has_histogram: s.has_histogram,
            has_mcv: s.has_mcv,
        }
    }
}

impl IndexStatistics {
    /// Calculate staleness indicator (rough estimate)
    /// Returns a color hint: "green" (good), "yellow" (stale), "red" (very stale)
    pub fn staleness_hint(&self) -> &'static str {
        // If we have both histogram and MCV, the index is well-analyzed
        if self.has_histogram && self.has_mcv {
            "green"
        } else if self.has_histogram || self.has_mcv {
            "yellow"
        } else if self.num_keys > 0 {
            // Has keys but no statistics
            "red"
        } else {
            // Empty index, no statistics needed
            "green"
        }
    }
}

/// Index entry with type information
#[derive(Debug, Clone)]
pub struct IndexEntry {
    pub name: String,
    pub kind: IndexKind,
    /// Extra info (e.g. field, language, dim, metric)
    pub detail: String,
}

impl IndexEntry {
    /// Entries of an `index_list` without `type`: the B+ tree names, with each
    /// fulltext, fuzzy and vector index (which the engine also lists among the
    /// B+ tree names) moved to the end under its own kind
    pub fn from_index_list(list: IndexListAll) -> Vec<Self> {
        let mut entries: Vec<Self> = list
            .btree_indexes
            .into_iter()
            .map(|name| Self {
                name,
                kind: IndexKind::BTree,
                detail: String::new(),
            })
            .collect();
        let typed = list
            .fulltext_indexes
            .into_iter()
            .map(|idx| Self {
                detail: format!(
                    "{} ({}, {} docs)",
                    idx.field, idx.language, idx.num_documents
                ),
                name: idx.name,
                kind: IndexKind::Fulltext,
            })
            .chain(list.fuzzy_indexes.into_iter().map(|idx| Self {
                detail: format!(
                    "{} ({}, {}, {} entries)",
                    idx.field, idx.algorithm, idx.threshold, idx.num_entries
                ),
                name: idx.name,
                kind: IndexKind::Fuzzy,
            }))
            .chain(list.vector_indexes.into_iter().map(|idx| Self {
                detail: format!(
                    "{} ({}d, {}, {} vecs)",
                    idx.field,
                    idx.dim,
                    DistanceMetric::from(idx.metric).as_str(),
                    idx.vector_count
                ),
                name: idx.name,
                kind: IndexKind::Vector,
            }));
        for entry in typed {
            entries.retain(|e| e.name != entry.name);
            entries.push(entry);
        }
        entries
    }
}

/// Index type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndexKind {
    #[default]
    BTree,
    Fulltext,
    Fuzzy,
    Vector,
}

/// `fulltext` index languages, as `index_create` takes them; the first is the
/// server's default
pub const FULLTEXT_LANGUAGES: [&str; 4] = ["none", "hungarian", "english", "german"];

/// `fuzzy` index algorithms, as `index_create` takes them; the first is the
/// server's default
pub const FUZZY_ALGORITHMS: [&str; 3] = ["jaro_winkler", "levenshtein", "damerau_levenshtein"];

/// The server's default `min_word_length` of a fulltext index
pub const DEFAULT_MIN_WORD_LENGTH: usize = 2;

/// The server's default `threshold` of a fuzzy index
pub const DEFAULT_FUZZY_THRESHOLD: &str = "0.8";

impl IndexKind {
    /// The kind the create form offers after this one (a vector index is
    /// created in the vector modal)
    pub fn next_creatable(&self) -> Self {
        match self {
            IndexKind::BTree => IndexKind::Fulltext,
            IndexKind::Fulltext => IndexKind::Fuzzy,
            IndexKind::Fuzzy | IndexKind::Vector => IndexKind::BTree,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            IndexKind::BTree => "B+",
            IndexKind::Fulltext => "FT",
            IndexKind::Fuzzy => "FZ",
            IndexKind::Vector => "VEC",
        }
    }
}

/// Index management state
#[derive(Debug, Clone, Default)]
pub struct IndexState {
    pub collection: String,
    pub indexes: Vec<String>,
    /// Structured index entries with type info
    pub index_entries: Vec<IndexEntry>,
    pub selected_index: usize,
    pub is_creating: bool,
    /// The kind the create form makes (B+ tree, fulltext or fuzzy)
    pub create_kind: IndexKind,
    /// The focused form field: 0 = field name, then per kind
    /// B+ tree: 1 = compound, 2 = unique, 3 = sparse;
    /// fulltext: 1 = language, 2 = minimum word length, 3 = accent folding;
    /// fuzzy: 1 = algorithm, 2 = threshold
    pub form_field: usize,
    pub field_input: TextInput,
    /// Multiple fields for compound index (comma-separated in input, parsed here)
    pub compound_fields: Vec<String>,
    /// If true, create compound index; if false, single field
    pub is_compound: bool,
    pub unique: bool,
    /// Sparse index: only indexes documents where the field exists
    pub sparse: bool,
    /// Fulltext: index into [`FULLTEXT_LANGUAGES`]
    pub language_idx: usize,
    pub min_word_length: usize,
    pub accent_folding: bool,
    /// Fuzzy: index into [`FUZZY_ALGORITHMS`]
    pub algorithm_idx: usize,
    pub threshold: TextInput,
    pub error: Option<String>,
    pub message: Option<String>,
    /// Detailed statistics for each index
    pub statistics: Vec<IndexStatistics>,
    /// Whether we're currently analyzing (refreshing stats)
    pub is_analyzing: bool,
}

impl IndexState {
    /// The primary `_id` index (`<collection>_id`) must not be dropped
    pub fn is_primary_index(&self, index_name: &str) -> bool {
        index_name == format!("{}_id", self.collection)
    }

    pub fn new(collection: String, indexes: Vec<String>) -> Self {
        Self {
            collection,
            indexes,
            index_entries: Vec::new(),
            selected_index: 0,
            is_creating: false,
            create_kind: IndexKind::BTree,
            form_field: 0,
            field_input: TextInput::default(),
            compound_fields: Vec::new(),
            is_compound: false,
            unique: false,
            sparse: false,
            language_idx: 0,
            min_word_length: DEFAULT_MIN_WORD_LENGTH,
            accent_folding: true,
            algorithm_idx: 0,
            threshold: TextInput::new(DEFAULT_FUZZY_THRESHOLD),
            error: None,
            message: None,
            statistics: Vec::new(),
            is_analyzing: false,
        }
    }

    /// Update statistics from the `index_stats` response
    pub fn update_statistics(&mut self, stats: Vec<BTreeIndexStats>) {
        self.statistics = stats.into_iter().map(IndexStatistics::from).collect();
        self.is_analyzing = false;
    }

    /// Get statistics for the currently selected index
    pub fn selected_statistics(&self) -> Option<&IndexStatistics> {
        let selected_name = self.indexes.get(self.selected_index)?;
        self.statistics.iter().find(|s| &s.name == selected_name)
    }

    /// Count stale indexes
    pub fn stale_index_count(&self) -> usize {
        self.statistics
            .iter()
            .filter(|s| s.staleness_hint() == "red")
            .count()
    }

    pub fn select_up(&mut self) {
        if self.selected_index > 0 {
            self.selected_index -= 1;
        }
    }

    pub fn select_down(&mut self) {
        if self.selected_index + 1 < self.indexes.len() {
            self.selected_index += 1;
        }
    }

    pub fn start_create(&mut self) {
        self.reset_form();
        self.is_creating = true;
    }

    pub fn cancel_create(&mut self) {
        self.reset_form();
        self.is_creating = false;
    }

    /// The form's values back to their defaults (a B+ tree index)
    fn reset_form(&mut self) {
        self.create_kind = IndexKind::BTree;
        self.form_field = 0;
        self.field_input.clear();
        self.compound_fields.clear();
        self.is_compound = false;
        self.unique = false;
        self.sparse = false;
        self.language_idx = 0;
        self.min_word_length = DEFAULT_MIN_WORD_LENGTH;
        self.accent_folding = true;
        self.algorithm_idx = 0;
        self.threshold = TextInput::new(DEFAULT_FUZZY_THRESHOLD);
        self.error = None;
    }

    /// The fields of the form for the kind being created
    pub fn form_field_count(&self) -> usize {
        match self.create_kind {
            IndexKind::Fuzzy => 3,
            _ => 4,
        }
    }

    pub fn next_form_field(&mut self) {
        self.form_field = (self.form_field + 1) % self.form_field_count();
    }

    /// Switch the kind to create; the field name stays, a compound list
    /// is the B+ tree's (the other kinds index one field)
    pub fn next_create_kind(&mut self) {
        self.create_kind = self.create_kind.next_creatable();
        if self.create_kind != IndexKind::BTree {
            self.is_compound = false;
        }
        self.form_field = 0;
        self.error = None;
    }

    /// Space on the focused field: toggles or cycles its value
    pub fn toggle_focused(&mut self) {
        match (self.create_kind, self.form_field) {
            (IndexKind::BTree, 1) => self.toggle_compound(),
            (IndexKind::BTree, 2) => self.toggle_unique(),
            (IndexKind::BTree, 3) => self.toggle_sparse(),
            (IndexKind::Fulltext, 1) => {
                self.language_idx = (self.language_idx + 1) % FULLTEXT_LANGUAGES.len()
            }
            (IndexKind::Fulltext, 3) => self.accent_folding = !self.accent_folding,
            (IndexKind::Fuzzy, 1) => {
                self.algorithm_idx = (self.algorithm_idx + 1) % FUZZY_ALGORITHMS.len()
            }
            _ => {}
        }
    }

    pub fn language(&self) -> &'static str {
        FULLTEXT_LANGUAGES[self.language_idx]
    }

    pub fn algorithm(&self) -> &'static str {
        FUZZY_ALGORITHMS[self.algorithm_idx]
    }

    /// The fuzzy threshold: a number from 0 to 1, or `Err` with the text
    /// that is not one
    pub fn parsed_threshold(&self) -> Result<f64, String> {
        let text = self.threshold.value().trim();
        match text.parse::<f64>() {
            Ok(threshold) if (0.0..=1.0).contains(&threshold) => Ok(threshold),
            _ => Err(text.to_string()),
        }
    }

    pub fn toggle_unique(&mut self) {
        self.unique = !self.unique;
    }

    pub fn toggle_compound(&mut self) {
        self.is_compound = !self.is_compound;
    }

    pub fn toggle_sparse(&mut self) {
        self.sparse = !self.sparse;
    }

    /// An editing key for the field name(s); a change re-parses the fields
    /// and clears the error
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        if !self.is_creating {
            return InputOutcome::Ignored;
        }
        let outcome = match (self.create_kind, self.form_field) {
            // The field input is the create form's first field
            (_, 0) => {
                let outcome = self.field_input.apply(input);
                if outcome == InputOutcome::Changed {
                    self.parse_fields();
                }
                outcome
            }
            (IndexKind::Fulltext, 2) => self.edit_min_word_length(input),
            (IndexKind::Fuzzy, 2) => self.threshold.apply(input),
            _ => InputOutcome::Ignored,
        };
        if outcome == InputOutcome::Changed {
            self.error = None;
        }
        outcome
    }

    /// Digits (typed or pasted) and Backspace edit the minimum word length
    fn edit_min_word_length(&mut self, input: Input) -> InputOutcome {
        match input {
            Input::Paste(text) => self.min_word_length = push_digits(self.min_word_length, text),
            Input::Key(KeyCode::Char(c), modifiers)
                if c.is_ascii_digit() && !modifiers.contains(KeyModifiers::CONTROL) =>
            {
                self.min_word_length = push_digits(self.min_word_length, &c.to_string())
            }
            Input::Key(KeyCode::Backspace, _) => self.min_word_length /= 10,
            Input::Key(..) => return InputOutcome::Ignored,
        }
        InputOutcome::Changed
    }

    /// Parse comma-separated field input into compound_fields
    fn parse_fields(&mut self) {
        self.compound_fields = self
            .field_input
            .value()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }

    /// Get fields for index creation
    pub fn get_fields(&self) -> Vec<String> {
        if self.is_compound {
            self.compound_fields.clone()
        } else {
            // Single field mode - take first field only
            self.compound_fields.first().cloned().into_iter().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_primary_index() {
        let state = IndexState::new("users".to_string(), vec![]);
        assert!(state.is_primary_index("users_id"));
        assert!(!state.is_primary_index("users_age"));
        assert!(!state.is_primary_index("orders_id"));
    }
}
