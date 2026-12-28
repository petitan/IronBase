//! English texts

use super::{Messages, Op, ToolCategory};
use crate::keymap::{Action, Section};
use crate::state::admin::CollectionFlag;
use crate::state::filter::{FilterOperator, SortDirection, ValueType};
use crate::state::query::QueryTemplate;
use std::fmt::Display;

pub struct En;

impl Messages for En {
    fn header_db(&self, version: &str, db: &str, collections: usize, docs: usize) -> String {
        format!(" IronBase v{version} | {db} ({collections} coll, {docs} docs) ")
    }
    fn pane_collections(&self) -> &'static str {
        "Collections"
    }
    fn pane_documents(&self) -> &'static str {
        "Documents"
    }
    fn pane_detail(&self) -> &'static str {
        "Details"
    }

    fn cmd_panel(&self) -> &'static str {
        "Panel"
    }
    fn cmd_navigate(&self) -> &'static str {
        "Navigate"
    }
    fn cmd_select(&self) -> &'static str {
        "Select"
    }
    fn cmd_page(&self) -> &'static str {
        "Page"
    }
    fn cmd_scroll(&self) -> &'static str {
        "Scroll"
    }
    fn cmd_refresh(&self) -> &'static str {
        "Refresh"
    }
    fn cmd_filter(&self) -> &'static str {
        "Filter"
    }
    fn cmd_search(&self) -> &'static str {
        "Search"
    }
    fn cmd_actions(&self) -> &'static str {
        "Actions"
    }
    fn cmd_edit(&self) -> &'static str {
        "Edit"
    }
    fn cmd_delete(&self) -> &'static str {
        "Delete"
    }
    fn cmd_copy(&self) -> &'static str {
        "Copy"
    }
    fn cmd_help(&self) -> &'static str {
        "Help"
    }
    fn cmd_quit(&self) -> &'static str {
        "Quit"
    }
    fn bar_error(&self, error: &str) -> String {
        format!(" Error: {error}")
    }
    fn bar_error_details(&self) -> &'static str {
        " Details"
    }

    fn collections_title(&self) -> &'static str {
        " Collections "
    }
    fn no_collections(&self) -> &'static str {
        "No collections"
    }
    fn indexes_title(&self) -> &'static str {
        " Indexes "
    }
    fn no_indexes(&self) -> &'static str {
        "No indexes"
    }
    fn documents_title(&self, page: usize, pages: Option<usize>, filtered: bool) -> String {
        let filter = if filtered {
            " [FILTERED – Esc: clear filter]"
        } else {
            ""
        };
        let pages = pages.map_or("?".to_string(), |p| p.to_string());
        format!(" Documents (page {page}/{pages}){filter} ")
    }
    fn no_documents(&self) -> &'static str {
        "No documents"
    }
    fn select_collection(&self) -> &'static str {
        "Select a collection"
    }
    fn detail_title(&self, matches: Option<(usize, usize)>) -> String {
        match matches {
            Some((current, total)) => format!(" Details [{current}/{total}] "),
            None => " Details ".to_string(),
        }
    }
    fn detail_position(&self, first: usize, last: usize, total: usize) -> String {
        format!(" rows {first}–{last} of {total} ")
    }
    fn select_document(&self) -> &'static str {
        "Select a document"
    }

    fn no_database(&self) -> &'static str {
        "No database is open"
    }
    fn no_collection_selected(&self) -> &'static str {
        "No collection selected"
    }
    fn no_document_selected(&self) -> &'static str {
        "No document selected"
    }
    fn no_script_selected(&self) -> &'static str {
        "No script selected"
    }
    fn no_version_selected(&self) -> &'static str {
        "No version selected"
    }
    fn failed(&self, op: Op, error: &dyn Display) -> String {
        let op = match op {
            Op::Search => "Search",
            Op::Refresh => "Refresh",
            Op::LoadDocuments => "Loading the documents",
            Op::LoadSchema => "Loading the schema",
            Op::LoadScripts => "Loading the script list",
            Op::LoadScript => "Loading the script",
            Op::LoadHistory => "Loading the history",
            Op::LoadScriptVersion => "Loading the script version",
            Op::LoadJobs => "Loading the jobs",
            Op::LoadStatistics => "Loading the statistics",
            Op::LoadIndexes => "Loading the indexes",
            Op::Save => "Saving",
            Op::Delete => "Deleting",
            Op::Create => "Creating",
            Op::Rollback => "Rollback",
            Op::Insert => "Insert",
            Op::Update => "Update",
            Op::Query => "Query",
            Op::Explain => "Query plan",
            Op::Count => "Count",
            Op::Filter => "Filter",
            Op::Analyze => "Index analysis",
            Op::Copy => "Copying to the clipboard",
            Op::File => "File operation",
            Op::Write => "Writing",
            Op::Flush => "Flushing to disk",
            Op::LoadApiKeys => "Loading the API keys",
            Op::LoadAcl => "Loading the ACL",
            Op::LoadListeners => "Loading the listeners",
            Op::LoadModels => "Loading the models",
            Op::LoadAutoEmbedStatus => "Loading the auto-embed status",
            Op::LoadFulltextIndexes => "Loading the full-text indexes",
            Op::LoadFuzzyIndexes => "Loading the fuzzy indexes",
            Op::LoadDocumentChunks => "Loading the document's chunks",
            Op::LoadCollections => "Loading the collections",
            Op::ReloadList => "Reloading the list",
            Op::Connect => "Connecting",
            Op::CheckUpdate => "Checking for updates",
            Op::Rename => "Renaming",
            Op::Begin => "Beginning the transaction",
            Op::Commit => "The commit",
            Op::Read => "Reading",
            Op::SetFlags => "Setting the flag",
        };
        format!("{op} failed: {error}")
    }
    fn error(&self, error: &dyn Display) -> String {
        format!("Error: {error}")
    }
    fn clipboard_unavailable(&self, error: &dyn Display) -> String {
        format!("The clipboard is not available: {error}")
    }
    fn invalid_json(&self, error: &dyn Display) -> String {
        format!("Invalid JSON: {error}")
    }
    fn invalid_json_params(&self, error: &dyn Display) -> String {
        format!("Invalid JSON parameters: {error}")
    }
    fn name_required(&self) -> &'static str {
        "A name is required"
    }
    fn field_name_required(&self) -> &'static str {
        "A field name is required"
    }
    fn file_path_required(&self) -> &'static str {
        "A file path is required"
    }
    fn invalid_path(&self, path: &str) -> String {
        format!("Invalid path: {path}")
    }
    fn theme_changed(&self, theme: &str) -> String {
        format!("Theme: {theme}")
    }
    fn copied(&self, preview: &str) -> String {
        format!("Copied to the clipboard: {preview}...")
    }

    fn no_matches(&self) -> &'static str {
        "No matches"
    }
    fn match_count(&self, count: usize) -> String {
        match count {
            1 => "1 match".to_string(),
            _ => format!("{count} matches"),
        }
    }
    fn match_count_with_hint(&self, count: usize) -> String {
        format!("{} (n/N: next/previous)", self.match_count(count))
    }
    fn match_position(&self, current: usize, total: usize) -> String {
        format!("Match {current}/{total}")
    }
    fn filter_no_matches(&self, query: &str) -> String {
        format!("0 matches. Query: {query}")
    }

    fn collection_exists(&self) -> &'static str {
        "This collection already exists"
    }
    fn collection_created(&self, name: &str) -> String {
        format!("Collection created: {name}")
    }
    fn collection_renamed(&self, from: &str, to: &str) -> String {
        format!("Collection renamed: {from} → {to}")
    }
    fn name_unchanged(&self) -> &'static str {
        "The new name is the same as the old one"
    }
    fn collection_dropped(&self, name: &str) -> String {
        format!("Collection dropped: {name}")
    }
    fn document_deleted(&self) -> &'static str {
        "Document deleted"
    }
    fn document_not_found(&self) -> &'static str {
        "Document not found"
    }
    fn document_unchanged(&self) -> &'static str {
        "Document unchanged (nothing to modify)"
    }
    fn document_updated(&self) -> &'static str {
        "Document updated"
    }
    fn document_updated_vector_stale(&self, error: &dyn Display) -> String {
        format!("Document updated, but re-embedding it failed (the vector is stale): {error}")
    }
    fn document_inserted(&self, id: &dyn Display) -> String {
        format!("Document inserted, _id: {id}")
    }
    fn document_must_be_object(&self) -> &'static str {
        "The document must be an object"
    }
    fn document_id_missing(&self) -> &'static str {
        "The original document's _id is missing"
    }
    fn query_found(&self, count: usize, limit: Option<usize>) -> String {
        match limit {
            Some(limit) => format!("{count}+ documents (limit: {limit})"),
            None if count == 1 => "1 document found".to_string(),
            None => format!("{count} documents found"),
        }
    }
    fn query_plan_loaded(&self) -> &'static str {
        "Query plan loaded"
    }
    fn exported(&self, count: usize, filtered: bool, path: &str) -> String {
        let filtered = if filtered { " (filtered)" } else { "" };
        let documents = if count == 1 { "document" } else { "documents" };
        format!("{count} {documents} exported{filtered}: {path}")
    }
    fn nothing_to_export(&self) -> &'static str {
        "No documents to export"
    }

    fn primary_index_not_droppable(&self, index: &str) -> String {
        format!("The primary _id index cannot be dropped: {index}")
    }
    fn index_created(&self, fields: &str, compound: bool, flags: &str, name: &str) -> String {
        let kind = if compound { "Compound index" } else { "Index" };
        format!("{kind}: {fields}{flags} created ({name})")
    }
    fn index_dropped(&self, name: &str) -> String {
        format!("Index dropped: {name}")
    }
    fn analyzing_indexes(&self) -> &'static str {
        "Analyzing indexes..."
    }
    fn index_statistics_refreshed(&self) -> &'static str {
        "Index statistics refreshed"
    }
    fn vector_input_empty(&self) -> &'static str {
        "No vector given"
    }
    fn vector_empty(&self) -> &'static str {
        "The vector is empty"
    }
    fn invalid_vector(&self, error: &dyn Display) -> String {
        format!("Invalid vector JSON: {error}")
    }
    fn invalid_filter(&self, error: &dyn Display) -> String {
        format!("Invalid filter JSON: {error}")
    }

    fn auto_embed_disabled(&self) -> &'static str {
        "Auto-embed disabled"
    }
    fn search_summary(
        &self,
        found: usize,
        over_budget: usize,
        without_body: usize,
        trimmed: bool,
    ) -> String {
        let found = match found {
            1 => "Found 1 result".to_string(),
            _ => format!("Found {found} results"),
        };
        let mut left_out = Vec::new();
        if over_budget > 0 {
            left_out.push(format!("{over_budget} more over the context budget"));
        }
        if without_body > 0 {
            left_out.push(format!("{without_body} without body text"));
        }
        if left_out.is_empty() && trimmed {
            left_out.push("passages shortened".to_string());
        }
        if left_out.is_empty() {
            found
        } else {
            format!("{found} (trimmed: {})", left_out.join(", "))
        }
    }

    fn script_name_required(&self) -> &'static str {
        "A script name is required"
    }
    fn script_saved(&self, version: u32) -> String {
        format!("Script saved (v{version})")
    }
    fn script_tags_saved(&self, version: u32) -> String {
        format!("Tags saved (still v{version}, no new version)")
    }
    fn script_deleted(&self, name: &str) -> String {
        format!("Script deleted: {name}")
    }
    fn script_rolled_back(&self, version: u32) -> String {
        format!("Rolled back, new version: v{version}")
    }
    fn unexpected_search_response(&self) -> &'static str {
        "The search did not answer in the requested form (a document list)"
    }

    fn key_save(&self) -> &'static str {
        "Save"
    }
    fn key_cancel(&self) -> &'static str {
        "Cancel"
    }
    fn key_close(&self) -> &'static str {
        "Close"
    }
    fn key_create(&self) -> &'static str {
        "Create"
    }
    fn key_rename(&self) -> &'static str {
        "Rename"
    }
    fn key_search(&self) -> &'static str {
        "Search"
    }
    fn key_search_or_jump(&self) -> &'static str {
        "Search/jump"
    }
    fn key_format(&self) -> &'static str {
        "Format"
    }
    fn key_export(&self) -> &'static str {
        "Export"
    }
    fn key_switch_mode(&self) -> &'static str {
        "Switch mode"
    }
    fn key_switch_field(&self) -> &'static str {
        "Switch field"
    }
    fn key_navigate(&self) -> &'static str {
        "Navigate"
    }
    fn key_indent(&self) -> &'static str {
        "2 spaces"
    }
    fn label_error(&self) -> &'static str {
        "Error"
    }
    fn label_name(&self) -> &'static str {
        "Name"
    }
    fn label_file(&self) -> &'static str {
        "File"
    }
    fn label_format(&self) -> &'static str {
        "Format"
    }
    fn label_path(&self) -> &'static str {
        "Path"
    }
    fn label_mode(&self) -> &'static str {
        "Mode"
    }
    fn label_field(&self) -> &'static str {
        "Field"
    }
    fn collection_label(&self, name: &str) -> String {
        format!("Collection: {name}")
    }
    fn error_details_title(&self) -> &'static str {
        "Error details"
    }
    fn error_scroll_hint(&self, current: usize, total: usize) -> String {
        format!("({current}/{total}) – ↑/↓: scroll, Esc: close")
    }
    fn esc_to_close(&self) -> &'static str {
        "Esc: close"
    }
    fn new_collection_title(&self) -> &'static str {
        "New collection"
    }
    fn rename_collection_title(&self, name: &str) -> String {
        format!("Rename collection: {name}")
    }
    fn distinct_title(&self, collection: &str) -> String {
        format!("Distinct values: {collection}")
    }
    fn distinct_filter(&self, filter: &str) -> String {
        format!("Filter: {filter}")
    }
    fn distinct_no_filter(&self) -> &'static str {
        "No filter: every document"
    }
    fn distinct_hint(&self) -> &'static str {
        "A dotted field name works too (address.city)"
    }
    fn bulk_title(&self, collection: &str) -> String {
        format!("Bulk write: {collection}")
    }
    fn bulk_op(&self, op: crate::state::BulkOp) -> &'static str {
        match op {
            crate::state::BulkOp::Update => "Update (update_many)",
            crate::state::BulkOp::Delete => "Delete (delete_many)",
            crate::state::BulkOp::Insert => "Insert (insert_many)",
        }
    }
    fn bulk_hint(&self) -> &'static str {
        "^S first counts the documents it changes, and writes only after you confirm"
    }
    fn bulk_delete_hint(&self) -> &'static str {
        "Every document that matches the filter is deleted. An empty filter: every document of the collection."
    }
    fn bulk_every_document(&self) -> &'static str {
        "(empty: every document)"
    }
    fn bulk_nothing_matches(&self) -> &'static str {
        "No document matches the filter – nothing to write"
    }
    fn bulk_updated(&self, matched: u64, modified: u64) -> String {
        format!("{matched} matched, {modified} modified")
    }
    fn bulk_deleted(&self, count: u64) -> String {
        match count {
            1 => "1 document deleted".to_string(),
            n => format!("{n} documents deleted"),
        }
    }
    fn bulk_inserted(&self, count: usize) -> String {
        match count {
            1 => "1 document inserted".to_string(),
            n => format!("{n} documents inserted"),
        }
    }
    fn bulk_vector_stale(&self, error: &dyn Display) -> String {
        format!("Written, but re-embedding failed (the vectors are stale): {error}")
    }
    fn confirm_bulk_title(&self) -> &'static str {
        "Confirm bulk write"
    }
    fn confirm_bulk_write(
        &self,
        collection: &str,
        write: &crate::state::BulkWrite,
        count: u64,
    ) -> String {
        use crate::state::BulkWrite;
        let documents = |n: u64| match n {
            1 => "1 document".to_string(),
            n => format!("{n} documents"),
        };
        match write {
            BulkWrite::UpdateMany { .. } => {
                format!("{collection}: {} will be updated (update_many).", documents(count))
            }
            BulkWrite::Upsert { .. } if count == 0 => format!(
                "{collection}: no document matches the filter, a new document will be inserted (upsert)."
            ),
            BulkWrite::Upsert { .. } => format!(
                "{collection}: of {} matching, only the first will be updated (update_one, upsert).",
                documents(count)
            ),
            BulkWrite::DeleteMany { .. } => format!(
                "{collection}: {} will be deleted (delete_many). This cannot be undone!",
                documents(count)
            ),
            BulkWrite::InsertMany { .. } => {
                format!("{collection}: {} will be inserted (insert_many).", documents(count))
            }
        }
    }
    fn key_preview(&self) -> &'static str {
        "Preview"
    }
    fn key_operation(&self) -> &'static str {
        "Operation"
    }
    fn label_operation(&self) -> &'static str {
        "Operation"
    }
    fn label_filter(&self) -> &'static str {
        "Filter"
    }
    fn label_update(&self) -> &'static str {
        "Update"
    }
    fn label_documents(&self) -> &'static str {
        "Documents (JSON array)"
    }
    fn documents_must_be_array(&self) -> &'static str {
        "The documents must be a non-empty JSON array: [{...}, {...}]"
    }
    fn array_item_must_be_object(&self, position: usize) -> String {
        format!("Item {position} is not a JSON object")
    }
    fn schema_title(&self, collection: &str) -> String {
        format!("Schema: {collection}")
    }
    fn schema_hint(&self) -> &'static str {
        "Empty text or null: remove the schema"
    }
    fn schema_conflict(&self) -> &'static str {
        "The schema was changed meanwhile by another client – Ctrl+S again: overwrite"
    }
    fn schema_saved(&self, collection: &str) -> String {
        format!("Schema saved: {collection}")
    }
    fn schema_removed(&self, collection: &str) -> String {
        format!("Schema removed: {collection}")
    }
    fn collection_name_hint(&self) -> &'static str {
        "Enter a name (a-z, 0-9, _, -)"
    }
    fn edit_document_title(&self) -> &'static str {
        "Edit document"
    }
    fn new_document_title(&self) -> &'static str {
        "New document"
    }
    fn cursor_position(&self, line: usize, column: usize) -> String {
        format!("Line: {line} Column: {column}")
    }
    fn update_check_title(&self) -> &'static str {
        "Update check [Esc: close]"
    }
    fn checking_for_updates(&self) -> &'static str {
        "Checking for updates..."
    }
    fn current_version(&self) -> &'static str {
        "Current version"
    }
    fn latest_version(&self) -> &'static str {
        "Latest version"
    }
    fn update_available(&self) -> &'static str {
        "A new version is available!"
    }
    fn update_instructions(&self) -> &'static str {
        "To update, run in PowerShell:"
    }
    fn whats_new(&self) -> &'static str {
        "What's new:"
    }
    fn up_to_date(&self) -> &'static str {
        "You are running the latest version!"
    }
    fn export_title(&self) -> &'static str {
        "Export"
    }
    fn export_collection_info(&self, collection: &str, count: usize, filtered: bool) -> String {
        {
            let filtered = if filtered { ", filtered" } else { "" };
            let documents = if count == 1 { "document" } else { "documents" };
            format!("Collection: {collection} ({count} {documents}{filtered})")
        }
    }
    fn press_enter_to_export(&self) -> &'static str {
        "Press Enter to export"
    }
    fn search_collections_title(&self) -> &'static str {
        "Search collections"
    }
    fn search_document_title(&self) -> &'static str {
        "Search in the document"
    }
    fn type_collection_name(&self) -> &'static str {
        "Type a collection name..."
    }
    fn type_search_text(&self) -> &'static str {
        "Type the text to search for..."
    }
    fn collection_with_count(&self, name: &str, documents: usize) -> String {
        {
            let label = if documents == 1 {
                "document"
            } else {
                "documents"
            };
            format!("{name} ({documents} {label})")
        }
    }
    fn start_typing_to_search(&self) -> &'static str {
        "Start typing to search"
    }
    fn document_match_help(&self, current: usize, total: usize) -> String {
        format!("Match: {current}/{total}\n\n[n] Next  [N] Previous\n[Esc] Close (the matches stay highlighted)")
    }
    fn open_database_title(&self) -> &'static str {
        "Open a database"
    }
    fn create_database_title(&self) -> &'static str {
        "Create a new database"
    }
    fn mode_open(&self) -> &'static str {
        "Open"
    }
    fn mode_create(&self) -> &'static str {
        "Create"
    }
    fn open_database_info(&self) -> &'static str {
        "Enter the path of an existing database file."
    }
    fn create_database_info(&self) -> &'static str {
        "Enter the path of the new database file.\nThe file must not exist yet!"
    }
    fn connecting(&self) -> &'static str {
        "Connecting..."
    }
    fn open_database_tip(&self) -> &'static str {
        "Tip: use an absolute path (e.g. /home/user/data.mlite)"
    }
    fn create_database_tip(&self) -> &'static str {
        "Tip: the .mlite extension is recommended"
    }
    fn fulltext_title(&self) -> &'static str {
        "Full-text search"
    }
    fn no_fulltext_index(&self) -> &'static str {
        "No full-text index – create one first."
    }
    fn results_title(&self, count: usize, more: bool) -> String {
        {
            let more = if more { "+" } else { "" };
            format!(" Results ({count}{more}) ")
        }
    }
    fn searching(&self) -> &'static str {
        "Searching..."
    }
    fn fulltext_all_fields(&self) -> &'static str {
        "All fields"
    }
    fn fulltext_mode_or(&self) -> &'static str {
        "any word (OR)"
    }
    fn fulltext_mode_and(&self) -> &'static str {
        "every word (AND)"
    }
    fn fulltext_scope_document(&self) -> &'static str {
        "within the document"
    }
    fn fulltext_scope_chunk(&self) -> &'static str {
        "within one chunk"
    }
    fn key_match_mode(&self) -> &'static str {
        "Mode"
    }
    fn key_match_scope(&self) -> &'static str {
        "Scope"
    }
    fn key_highlight(&self) -> &'static str {
        "Highlight"
    }
    fn key_min_score(&self) -> &'static str {
        "Min score"
    }
    fn label_min_score(&self) -> &'static str {
        "Min score"
    }
    fn label_tokens(&self) -> &'static str {
        "Tokens"
    }
    fn label_stop_words_removed(&self) -> &'static str {
        "Stop words removed"
    }
    fn no_min_score(&self) -> &'static str {
        "none"
    }
    fn invalid_min_score(&self, text: &str) -> String {
        format!("The minimum score is not a number: {text}")
    }
    fn analysis_title(&self, field: &str) -> String {
        format!(" Analysis (as the {field} index tokenizes) ")
    }
    fn analysis_settings(
        &self,
        language: &str,
        accent_folding: bool,
        min_word_length: usize,
    ) -> String {
        let folding = if accent_folding { "yes" } else { "no" };
        format!(
            "Language: {language} · accent folding: {folding} · min word length: {min_word_length}"
        )
    }
    fn label_language(&self) -> &'static str {
        "Language"
    }
    fn label_min_word_length(&self) -> &'static str {
        "Min word length"
    }
    fn label_accent_folding(&self) -> &'static str {
        "Accent folding"
    }
    fn label_algorithm(&self) -> &'static str {
        "Algorithm"
    }
    fn label_threshold(&self) -> &'static str {
        "Threshold (0–1)"
    }
    fn invalid_threshold(&self, text: &str) -> String {
        format!("The threshold must be a number from 0 to 1: {text}")
    }
    fn max_vectors_hint(&self) -> &'static str {
        "100000 = derived from the RAM"
    }
    fn key_context_block(&self) -> &'static str {
        "context block"
    }
    fn key_diagnostics(&self) -> &'static str {
        "diagnostics"
    }
    fn key_whole_document(&self) -> &'static str {
        "whole document"
    }
    fn no_string_doc_id(&self) -> &'static str {
        "The selected document's doc_id is not a string: its chunks cannot be loaded"
    }
    fn document_chunks_title(&self, doc_id: &str, count: usize, merged: usize) -> String {
        format!(" {doc_id}: {count} chunks ({merged} merged) ")
    }
    fn context_block_title(&self, documents: usize) -> String {
        format!(" Context block ({documents} documents) ")
    }
    fn search_diagnostics(
        &self,
        stage: &str,
        fusion: &str,
        calibration: &str,
        hyde: &str,
        total_chunks: usize,
    ) -> String {
        format!(
            "Diagnostics: stage {stage}, fusion {fusion}, calibration {calibration}, \
             HyDE {hyde}, {total_chunks} chunks"
        )
    }
    fn search_degraded(&self, reason: &str) -> String {
        format!("Degraded search (BM25 only): {reason}")
    }
    fn fuzzy_title(&self) -> &'static str {
        "Fuzzy (similarity) search"
    }
    fn no_fuzzy_index(&self) -> &'static str {
        "No fuzzy index on this collection (index modal: a → x, Ctrl+T)"
    }
    fn fuzzy_index_default(&self, algorithm: &str, threshold: f64) -> String {
        format!("the index's ({algorithm}, {threshold})")
    }
    fn qualified_documents(&self, count: usize) -> String {
        if count == 1 {
            "1 document qualified".to_string()
        } else {
            format!("{count} documents qualified")
        }
    }
    fn confirm_title(&self) -> &'static str {
        "Confirmation"
    }
    fn confirm_message(&self) -> &'static str {
        "Are you sure you want to continue?"
    }
    fn yes(&self) -> &'static str {
        "Yes"
    }
    fn confirm_delete_document_title(&self) -> &'static str {
        "Delete document"
    }
    fn confirm_delete_document(&self, collection: &str, preview: &str) -> String {
        format!("Delete the document from the \"{collection}\" collection?\n\n{preview}")
    }
    fn confirm_drop_collection_title(&self) -> &'static str {
        "Drop collection"
    }
    fn confirm_drop_collection(&self, name: &str, documents: usize) -> String {
        {
            let will_be = if documents == 1 {
                "document will be"
            } else {
                "documents will be"
            };
            format!("Drop the \"{name}\" collection?\n\n{documents} {will_be} deleted!")
        }
    }
    fn confirm_drop_index_title(&self) -> &'static str {
        "Drop index"
    }
    fn confirm_drop_index(&self, index: &str, collection: &str) -> String {
        format!("Drop the \"{index}\" index?\n\nCollection: {collection}")
    }
    fn confirm_drop_vector_index_title(&self) -> &'static str {
        "Drop vector index"
    }
    fn confirm_drop_vector_index(&self, index: &str, collection: &str) -> String {
        format!("Drop the \"{index}\" vector index?\n\nCollection: {collection}")
    }
    fn confirm_rollback_title(&self) -> &'static str {
        "Roll back script"
    }
    fn confirm_rollback(&self, name: &str, version: u32) -> String {
        format!("Roll the \"{name}\" script back to v{version}?")
    }
    fn rollback_button(&self) -> &'static str {
        "Roll back"
    }
    fn confirm_disable_auto_embed_title(&self) -> &'static str {
        "Disable auto-embed"
    }
    fn confirm_disable_auto_embed(&self, collection: &str) -> String {
        format!("Disable auto-embed on the \"{collection}\" collection?")
    }
    fn disable_button(&self) -> &'static str {
        "Disable"
    }
    fn confirm_clear_cache_title(&self) -> &'static str {
        "Clear embedding cache"
    }
    fn confirm_clear_cache(&self) -> &'static str {
        "Clear the whole embedding cache?"
    }
    fn clear_button(&self) -> &'static str {
        "Clear"
    }
    fn confirm_switch_database_title(&self) -> &'static str {
        "Switch the server's database"
    }
    fn confirm_switch_database(&self, path: &str, host: &str) -> String {
        format!(
            "The server {host} serves the database \"{path}\" from now on: the switch applies to every connected client, not only this TUI."
        )
    }
    fn switch_button(&self) -> &'static str {
        "Switch"
    }
    fn connect_title(&self) -> &'static str {
        "Connect to a server"
    }
    fn key_connect(&self) -> &'static str {
        "Connect"
    }
    fn label_insecure(&self) -> &'static str {
        "Skip the TLS certificate check"
    }
    fn connect_hint(&self) -> &'static str {
        "For this session only; the config file is not changed. If the connection fails, the old one stays."
    }
    fn connected_to(&self, host: &str) -> String {
        format!("Connected: {host}")
    }
    fn url_required(&self) -> &'static str {
        "Enter the server URL"
    }
    fn stdio_needs_db_path(&self) -> &'static str {
        "Stdio mode needs a database path (e.g. ./data.mlite)"
    }
    fn confirm_cancel_job_title(&self) -> &'static str {
        "Cancel embed job"
    }
    fn confirm_cancel_job(&self, job_id: &str) -> String {
        format!("Cancel the \"{job_id}\" embed job?")
    }
    fn cancel_job_button(&self) -> &'static str {
        "Cancel job"
    }

    fn filter_title(&self) -> &'static str {
        "Filter"
    }
    fn key_choose_field(&self) -> &'static str {
        "Choose field"
    }
    fn key_next(&self) -> &'static str {
        "Next"
    }
    fn field_title(&self, count: usize) -> String {
        match count {
            0 => " Field ".to_string(),
            1 => " Field (1 field) [↑↓] ".to_string(),
            _ => format!(" Field ({count} fields) [↑↓] "),
        }
    }
    fn field_placeholder_examples(&self) -> &'static str {
        "e.g. name, age, email..."
    }
    fn field_placeholder_pick(&self) -> &'static str {
        "type, or pick with the arrows..."
    }
    fn label_operator(&self) -> &'static str {
        "Operator"
    }
    fn label_value(&self) -> &'static str {
        "Value"
    }
    fn value_placeholder(&self) -> &'static str {
        "value to search for..."
    }
    fn hint_type_field(&self) -> &'static str {
        "Type a field name (e.g. name, age, email)"
    }
    fn hint_field_next(&self) -> &'static str {
        "Enter/Tab: on to the operator"
    }
    fn hint_operator(&self) -> &'static str {
        "←/→: choose the operator, Enter/Tab: next"
    }
    fn hint_add_exists(&self) -> &'static str {
        "Enter: add the condition (no value needed)"
    }
    fn hint_type_value(&self) -> &'static str {
        "Type the value | ^T: value type | ^S: search now"
    }
    fn hint_add_condition(&self) -> &'static str {
        "Enter: add the condition | ^T: value type | ^S: search now"
    }
    fn hint_filters(&self) -> &'static str {
        "Enter: edit | Del: remove | o: OR | n: negate | Ctrl+↑↓: move | ^S"
    }
    fn hint_sort(&self) -> &'static str {
        "←/→: choose the field | Space: direction | ^S: search"
    }
    fn active_filters_title(&self, count: usize) -> String {
        format!(" Active filters ({count}) ")
    }
    fn no_active_filters(&self) -> &'static str {
        "No active filter – add one!"
    }
    fn label_sort(&self) -> &'static str {
        "Sort"
    }
    fn no_sort(&self) -> &'static str {
        "No sort"
    }
    fn press_ctrl_s_to_search(&self) -> &'static str {
        "Press ^S to search"
    }
    fn add_filters(&self) -> &'static str {
        "Add filters"
    }
    fn query_title(&self) -> &'static str {
        "Query builder"
    }
    fn aggregate_title(&self) -> &'static str {
        "Aggregation (pipeline)"
    }
    fn pipeline_must_be_array(&self) -> &'static str {
        "The pipeline must be a JSON array: [{\"$match\": ...}, ...]"
    }
    fn label_projection(&self) -> &'static str {
        "Projection"
    }
    fn label_hint(&self) -> &'static str {
        "Index hint"
    }
    fn option_must_be_object(&self, label: &str) -> String {
        format!("{label}: must be a JSON object, e.g. {{\"field\": 1}}")
    }
    fn key_options(&self) -> &'static str {
        "Options"
    }
    fn key_run(&self) -> &'static str {
        "Run"
    }
    fn key_plan(&self) -> &'static str {
        "Plan"
    }
    fn key_templates(&self) -> &'static str {
        "Templates"
    }
    fn query_results_header(&self, count: usize, total: usize) -> String {
        if total > count {
            format!("Results ({count}/{total}) [^j/k] [Enter: filter]:")
        } else {
            format!("Results ({count}) [^j/k] [Enter: filter]:")
        }
    }
    fn label_result(&self) -> &'static str {
        "Result"
    }
    fn query_prompt(&self) -> &'static str {
        "Write a query and press ^S (Ctrl+S)"
    }
    fn query_status(&self, line: usize, column: usize, collection: &str, plan: bool) -> String {
        {
            let plan = if plan { " [plan]" } else { "" };
            format!("Line: {line} Column: {column} | Collection: {collection}{plan}")
        }
    }
    fn query_plan_title(&self) -> &'static str {
        "Query plan"
    }
    fn label_plan(&self) -> &'static str {
        "Plan"
    }
    fn label_index(&self) -> &'static str {
        "Index"
    }
    fn label_estimated_rows(&self) -> &'static str {
        "Est. rows"
    }
    fn label_stage(&self) -> &'static str {
        "Stage"
    }
    fn label_cost(&self) -> &'static str {
        "Cost"
    }
    fn label_reason(&self) -> &'static str {
        "Reason"
    }
    fn no_query_plan(&self) -> &'static str {
        "No query plan yet. Press ^E."
    }
    fn query_plan_toggle_hint(&self) -> &'static str {
        "[^E] Switch between the results and the plan"
    }
    fn server_info_title(&self) -> &'static str {
        "Server info [j/k: scroll, Esc: close]"
    }
    fn loading(&self) -> &'static str {
        "Loading..."
    }
    fn database_info(&self) -> &'static str {
        "Database information"
    }
    fn label_server(&self) -> &'static str {
        "Server"
    }
    fn label_api_key(&self) -> &'static str {
        "API key"
    }
    fn api_key_required(&self) -> &'static str {
        "Required"
    }
    fn api_key_not_required(&self) -> &'static str {
        "Not required"
    }
    fn label_database(&self) -> &'static str {
        "Database"
    }
    fn label_file_size(&self) -> &'static str {
        "File size"
    }
    fn label_collection_count(&self) -> &'static str {
        "Collections"
    }
    fn label_total_documents(&self) -> &'static str {
        "Total documents"
    }
    fn label_total_indexes(&self) -> &'static str {
        "Total indexes"
    }
    fn label_of_which_vector(&self) -> &'static str {
        "of which vector"
    }
    fn vector_index_summary(&self, indexes: usize, vectors: usize) -> String {
        {
            let label = if vectors == 1 { "vector" } else { "vectors" };
            format!("{indexes} ({vectors} {label})")
        }
    }
    fn label_collections(&self) -> &'static str {
        "Collections"
    }
    fn available_tools(&self, count: usize) -> String {
        format!("Available MCP tools ({count})")
    }
    fn available_prompts(&self, count: usize) -> String {
        format!("Available MCP prompts ({count})")
    }
    fn no_description(&self) -> &'static str {
        "No description"
    }
    fn protocol_version(&self, version: &str) -> String {
        format!("MCP protocol version: {version}")
    }

    fn filter_operator(&self, operator: FilterOperator) -> &'static str {
        match operator {
            FilterOperator::Equals => "=",
            FilterOperator::NotEquals => "≠",
            FilterOperator::GreaterThan => ">",
            FilterOperator::LessThan => "<",
            FilterOperator::GreaterOrEq => ">=",
            FilterOperator::LessOrEq => "<=",
            FilterOperator::Contains => "contains",
            FilterOperator::StartsWith => "starts with",
            FilterOperator::EndsWith => "ends with",
            FilterOperator::Exists => "exists",
            FilterOperator::In => "in list",
            FilterOperator::NotIn => "not in list",
            FilterOperator::Type => "type is",
            FilterOperator::Size => "length is",
            FilterOperator::All => "contains all",
            FilterOperator::ElemMatch => "element matches",
            FilterOperator::Regex => "regex",
            FilterOperator::Fuzzy => "similar to",
            FilterOperator::Text => "text",
        }
    }
    fn value_type(&self, value_type: ValueType) -> &'static str {
        match value_type {
            ValueType::Auto => "automatic",
            ValueType::Text => "text",
            ValueType::Json => "JSON",
        }
    }
    fn filter_list_must_be_array(&self) -> &'static str {
        "The list must be a JSON array, e.g. [\"a,b\", 5]"
    }
    fn filter_size_must_be_count(&self) -> &'static str {
        "The length is a whole number, 0 or more"
    }
    fn filter_elem_match_must_be_object(&self) -> &'static str {
        "The element condition is a JSON object, e.g. {\"price\": {\"$gt\": 5}}"
    }
    fn filter_not(&self) -> &'static str {
        "NOT"
    }
    fn filter_or(&self) -> &'static str {
        "OR"
    }
    fn sort_direction(&self, direction: SortDirection) -> &'static str {
        match direction {
            SortDirection::Asc => "↑ ascending",
            SortDirection::Desc => "↓ descending",
        }
    }
    fn query_template(&self, template: QueryTemplate) -> &'static str {
        match template {
            QueryTemplate::All => "All",
            QueryTemplate::ById => "By _id",
            QueryTemplate::Equals => "Equality",
            QueryTemplate::GreaterThan => "Greater than",
            QueryTemplate::LessThan => "Less than",
            QueryTemplate::In => "In a list",
            QueryTemplate::Exists => "Exists",
            QueryTemplate::Regex => "Regex",
            QueryTemplate::And => "AND",
            QueryTemplate::Or => "OR",
            QueryTemplate::MatchGroup => "$match + $group",
            QueryTemplate::GroupCount => "Group and count",
            QueryTemplate::SortLimit => "Sort and limit",
            QueryTemplate::Project => "Select fields ($project)",
        }
    }
    fn tool_category(&self, category: ToolCategory) -> &'static str {
        match category {
            ToolCategory::Database => "Database",
            ToolCategory::Collections => "Collections",
            ToolCategory::Query => "Query",
            ToolCategory::Insert => "Insert",
            ToolCategory::Update => "Update",
            ToolCategory::Delete => "Delete",
            ToolCategory::Count => "Count",
            ToolCategory::Aggregate => "Aggregation",
            ToolCategory::Indexes => "Indexes",
            ToolCategory::Schema => "Schema",
            ToolCategory::Scripts => "Scripts",
            ToolCategory::Fuzzy => "Fuzzy search",
            ToolCategory::Other => "Other",
        }
    }

    fn no(&self) -> &'static str {
        "No"
    }
    fn key_new(&self) -> &'static str {
        "New"
    }
    fn key_tabs(&self) -> &'static str {
        "Tabs"
    }
    fn key_next_field(&self) -> &'static str {
        "Next field"
    }
    fn label_status(&self) -> &'static str {
        "Status"
    }
    fn label_field_name(&self) -> &'static str {
        "Field name"
    }
    fn status_active(&self) -> &'static str {
        "Active"
    }
    fn api_keys_title(&self) -> &'static str {
        "API keys"
    }
    fn key_revoke(&self) -> &'static str {
        "Revoke"
    }
    fn admin_needs_localhost(&self) -> &'static str {
        "(Admin operations need a localhost connection)"
    }
    fn admin_needs_key(&self) -> &'static str {
        "(Set IRONBASE_ADMIN_KEY for admin operations)"
    }
    fn new_key_label(&self) -> &'static str {
        "New key"
    }
    fn new_key_warning(&self) -> &'static str {
        "(copy it now, it won't be shown again!)"
    }
    fn no_api_keys(&self) -> &'static str {
        "No API keys"
    }
    fn label_key(&self) -> &'static str {
        "Key"
    }
    fn status_revoked(&self) -> &'static str {
        "Revoked"
    }
    fn enter_new_key_name(&self) -> &'static str {
        "Enter a name for the new API key:"
    }
    fn confirm_revoke_key(&self, name: &str) -> String {
        format!("Revoke the API key \"{name}\"?")
    }
    fn confirm_delete_key(&self, name: &str) -> String {
        format!("DELETE the API key \"{name}\"?")
    }
    fn listeners_title(&self) -> &'static str {
        "Listeners"
    }
    fn key_enable(&self) -> &'static str {
        "Enable"
    }
    fn key_disable(&self) -> &'static str {
        "Disable"
    }
    fn restart_needed(&self) -> &'static str {
        "Changes take effect after a server restart"
    }
    fn no_listeners(&self) -> &'static str {
        "No listeners configured"
    }
    fn label_bind(&self) -> &'static str {
        "Bind"
    }
    fn status_disabled(&self) -> &'static str {
        "Disabled"
    }
    fn enter_listener_details(&self) -> &'static str {
        "Enter the listener details (Tab: next field):"
    }
    fn label_bind_address(&self) -> &'static str {
        "Bind address"
    }
    fn checkbox_enabled(&self) -> &'static str {
        "[x] Enabled"
    }
    fn checkbox_disabled(&self) -> &'static str {
        "[ ] Disabled"
    }
    fn space_to_toggle(&self) -> &'static str {
        "(Space: toggle)"
    }
    fn confirm_delete_listener(&self, id: &str) -> String {
        format!("DELETE the listener \"{id}\"?")
    }
    fn confirm_enable_listener(&self, id: &str) -> String {
        format!("Enable the listener \"{id}\"?")
    }
    fn confirm_disable_listener(&self, id: &str) -> String {
        format!("Disable the listener \"{id}\"?")
    }
    fn listener_read_only(&self) -> &'static str {
        "Read-only: managing listeners needs a localhost connection"
    }
    fn vector_search_title(&self) -> &'static str {
        "Vector search"
    }
    fn tab_create_index(&self) -> &'static str {
        "Create index"
    }
    fn tab_list_indexes(&self) -> &'static str {
        "Index list"
    }
    fn label_k_limit(&self) -> &'static str {
        "K (limit)"
    }
    fn label_vector_json(&self) -> &'static str {
        "Vector (JSON array)"
    }
    fn label_filter_optional(&self) -> &'static str {
        "Filter (optional JSON)"
    }
    fn vector_results_title(&self, count: usize, loading: bool) -> String {
        if loading {
            " Results (loading...) ".to_string()
        } else {
            format!(" Results ({count}) ")
        }
    }
    fn no_vector_results(&self) -> &'static str {
        "No results. Enter a vector and press Enter to search."
    }
    fn key_toggle_metric(&self) -> &'static str {
        "Toggle metric"
    }
    fn label_dimension(&self) -> &'static str {
        "Dimension"
    }
    fn label_distance_metric(&self) -> &'static str {
        "Distance metric [Space: change]"
    }
    fn metric_cosine(&self) -> &'static str {
        "Cosine (recommended for embeddings)"
    }
    fn metric_euclidean(&self) -> &'static str {
        "Euclidean (L2 distance)"
    }
    fn metric_dot_product(&self) -> &'static str {
        "Dot product (for normalized vectors)"
    }
    fn dimension_tip(&self) -> &'static str {
        "Tip: common embeddings have 384, 768 or 1536 dimensions."
    }
    fn vector_indexes_title(&self, count: usize) -> String {
        format!(" Vector indexes ({count}) ")
    }
    fn no_vector_indexes(&self) -> &'static str {
        "No vector indexes. Create one on the \"Create index\" tab."
    }
    fn vector_index_row(
        &self,
        name: &str,
        field: &str,
        dimension: usize,
        metric: &str,
        vectors: usize,
    ) -> String {
        {
            let label = if vectors == 1 { "vector" } else { "vectors" };
            format!("{name} | {field} | dim:{dimension} | {metric} | {vectors} {label}")
        }
    }
    fn index_title(&self) -> &'static str {
        "Index management"
    }
    fn key_analyze(&self) -> &'static str {
        "Analyze"
    }
    fn existing_indexes_title(&self, analyzing: bool) -> String {
        if analyzing {
            " Existing indexes (analyzing...) ".to_string()
        } else {
            " Existing indexes ".to_string()
        }
    }
    fn no_indexes_only_id(&self) -> &'static str {
        "No index (only _id)"
    }
    fn index_statistics_title(&self) -> &'static str {
        "Index statistics"
    }
    fn no_index_selected(&self) -> &'static str {
        "No index selected"
    }
    fn load_statistics_hint(&self) -> &'static str {
        "Load the statistics: [a] Analyze"
    }
    fn staleness_partial(&self) -> &'static str {
        "Partial"
    }
    fn staleness_stale(&self) -> &'static str {
        "Stale"
    }
    fn label_keys(&self) -> &'static str {
        "Keys"
    }
    fn label_distinct(&self) -> &'static str {
        "Distinct"
    }
    fn label_histogram(&self) -> &'static str {
        "Histogram"
    }
    fn create_index_title(&self) -> &'static str {
        "Create a new index"
    }
    fn label_fields_comma(&self) -> &'static str {
        "Fields (comma separated)"
    }
    fn label_compound(&self) -> &'static str {
        "Compound"
    }
    fn compound_field_count(&self, count: usize) -> String {
        match count {
            1 => " [1 field]".to_string(),
            _ => format!(" [{count} fields]"),
        }
    }
    fn label_unique(&self) -> &'static str {
        "Unique"
    }
    fn label_sparse(&self) -> &'static str {
        "Sparse"
    }
    fn sparse_hint(&self) -> &'static str {
        "(only the documents that have the field)"
    }
    fn stale_indexes(&self, count: usize) -> String {
        match count {
            1 => "1 stale index – [a] Analyze".to_string(),
            _ => format!("{count} stale indexes – [a] Analyze"),
        }
    }

    fn confirm_discard_title(&self) -> &'static str {
        "Discard changes"
    }
    fn confirm_discard(&self) -> &'static str {
        "Discard the unsaved changes?"
    }
    fn confirm_delete_script_title(&self) -> &'static str {
        "Delete script"
    }
    fn confirm_delete_script(&self) -> &'static str {
        "Delete this script?"
    }
    fn scripts_title(&self) -> &'static str {
        "IronRhai scripts"
    }
    fn key_edit(&self) -> &'static str {
        "Edit"
    }
    fn key_history(&self) -> &'static str {
        "History"
    }
    fn key_inline(&self) -> &'static str {
        "Inline"
    }
    fn key_back(&self) -> &'static str {
        "Back"
    }
    fn key_save_run(&self) -> &'static str {
        "Save/run"
    }
    fn key_focus(&self) -> &'static str {
        "Focus"
    }
    fn key_view(&self) -> &'static str {
        "View"
    }
    fn no_scripts(&self) -> &'static str {
        "No scripts. New script: [n]."
    }
    fn run_count(&self, count: u64) -> String {
        match count {
            1 => format!("{count:>5} run "),
            _ => format!("{count:>5} runs"),
        }
    }
    fn no_description_parens(&self) -> &'static str {
        "(no description)"
    }
    fn never(&self) -> &'static str {
        "never"
    }
    fn label_description(&self) -> &'static str {
        "Description"
    }
    fn label_last_run(&self) -> &'static str {
        "Last run"
    }
    fn script_editor_new_title(&self) -> &'static str {
        "IronRhai – new script"
    }
    fn script_editor_inline_title(&self) -> &'static str {
        "IronRhai – inline"
    }
    fn script_editor_title(&self) -> &'static str {
        "IronRhai editor"
    }
    fn label_tags(&self) -> &'static str {
        "Tags"
    }
    fn label_code(&self) -> &'static str {
        "Code"
    }
    fn label_params_json(&self) -> &'static str {
        "Parameters (JSON)"
    }
    fn script_logs(&self, count: usize, first: &str) -> String {
        format!(" | Logs: [{count}] {first}")
    }
    fn result_error(&self) -> &'static str {
        "ERROR"
    }
    fn script_result_placeholder(&self) -> &'static str {
        "Result: (^S: run)"
    }
    fn script_history_title(&self, name: &str) -> String {
        format!("IronRhai history: {name}")
    }
    fn no_version_history(&self) -> &'static str {
        "No version history."
    }
    fn history_version_input(&self, current: u32, typed: usize) -> String {
        let typed = if typed > 0 {
            format!("v{typed}")
        } else {
            "_".to_string()
        };
        format!("Current: v{current}   Version number: {typed}")
    }
    fn key_version_number(&self) -> &'static str {
        "Version number"
    }
    fn script_stats(
        &self,
        runs: u64,
        last_success: Option<bool>,
        avg_ms: f64,
        total_ms: u64,
    ) -> String {
        let last = match last_success {
            Some(true) => "succeeded",
            Some(false) => "failed",
            None => "—",
        };
        format!("{runs} runs · last: {last} · average {avg_ms:.1} ms · total {total_ms} ms")
    }
    fn admin_collections_title(&self) -> &'static str {
        "Collection administration"
    }
    fn key_new_system_collection(&self) -> &'static str {
        "new system collection"
    }
    fn flag_system(&self) -> &'static str {
        "system"
    }
    fn flag_protected(&self) -> &'static str {
        "protected"
    }
    fn flag_hidden(&self) -> &'static str {
        "hidden"
    }
    fn flags_unknown(&self) -> &'static str {
        "(flags unknown: server before 1.0.716)"
    }
    fn enter_system_collection_name(&self) -> &'static str {
        "Name of the new system collection (conventionally prefixed with _system.)"
    }
    fn confirm_force_drop(&self, name: &str) -> String {
        format!("Drop for good, protected or not – type: {name}")
    }
    fn drop_name_mismatch(&self) -> &'static str {
        "The name typed is not the selected collection's"
    }
    fn system_collection_created(&self, name: &str) -> String {
        format!("System collection created: {name}")
    }
    fn collection_flag_set(&self, name: &str, flag: CollectionFlag, on: bool) -> String {
        let flag = match flag {
            CollectionFlag::System => self.flag_system(),
            CollectionFlag::Protected => self.flag_protected(),
            CollectionFlag::Hidden => self.flag_hidden(),
        };
        let state = if on { "on" } else { "off" };
        format!("\"{name}\": {flag} {state}")
    }
    fn key_acl_cleanup(&self) -> &'static str {
        "remove orphan rules"
    }
    fn confirm_acl_cleanup_title(&self) -> &'static str {
        "Remove orphan ACL rules"
    }
    fn confirm_acl_cleanup(&self) -> &'static str {
        "Delete the ACL rules of collections that no longer exist? A collection \
         created again under such a name gets the default rules."
    }
    fn acl_cleanup_done(&self, found: usize, deleted: usize, collections: &[String]) -> String {
        if found == 0 {
            return "No orphan ACL rules".to_string();
        }
        let names = collections.join(", ");
        if deleted == found {
            format!("{deleted} orphan ACL rule(s) deleted: {names}")
        } else {
            format!("{deleted} of {found} orphan ACL rules deleted: {names}")
        }
    }
    fn mcp_browser_title(&self) -> &'static str {
        "MCP resources and prompts"
    }
    fn tab_resources(&self) -> &'static str {
        "Resources"
    }
    fn tab_prompts(&self) -> &'static str {
        "Prompts"
    }
    fn no_resources(&self) -> &'static str {
        "The server offers no resources"
    }
    fn no_prompts(&self) -> &'static str {
        "The server offers no prompts"
    }
    fn prompt_arguments_title(&self, name: &str) -> String {
        format!("Arguments of “{name}” (* required)")
    }
    fn argument_required(&self, name: &str) -> String {
        format!("Required argument: {name}")
    }
    fn label_ping(&self) -> &'static str {
        "Ping"
    }
    fn ping_ms(&self, ms: f64) -> String {
        format!("{ms:.1} ms")
    }
    fn code_preview_title(&self) -> &'static str {
        "Code preview"
    }

    fn rag_title(&self) -> &'static str {
        "RAG & embedding"
    }
    fn tab_import(&self) -> &'static str {
        "Import"
    }
    fn tab_models(&self) -> &'static str {
        "Models"
    }
    fn tab_jobs(&self) -> &'static str {
        "Jobs"
    }
    fn label_query(&self) -> &'static str {
        "Query"
    }
    fn label_limit(&self) -> &'static str {
        "Limit"
    }
    fn rag_results_title(&self, count: usize, loading: bool, trimmed: bool) -> String {
        if loading {
            " Results (loading...) ".to_string()
        } else if trimmed {
            format!(" Results ({count}, trimmed) ")
        } else {
            format!(" Results ({count}) ")
        }
    }
    fn no_rag_results(&self) -> &'static str {
        "No results. Enter a query and press Enter."
    }
    fn key_fields(&self) -> &'static str {
        "Fields"
    }
    fn key_import(&self) -> &'static str {
        "Import"
    }
    fn label_title_optional(&self) -> &'static str {
        "Title (optional)"
    }
    fn title_placeholder(&self) -> &'static str {
        "Document title..."
    }
    fn content_title(&self, chars: usize) -> String {
        format!(" Content ({chars} chars) ")
    }
    fn content_placeholder(&self) -> &'static str {
        "Paste or type the content here..."
    }
    fn label_chunk_size(&self) -> &'static str {
        "Chunk size"
    }
    fn label_overlap(&self) -> &'static str {
        "Overlap"
    }
    fn key_stats(&self) -> &'static str {
        "Stats"
    }
    fn rag_collections_title(&self, count: usize) -> String {
        format!(" RAG collections ({count}) ")
    }
    fn no_rag_collections(&self) -> &'static str {
        "No RAG collections. Press [c] to create one."
    }
    fn key_toggle(&self) -> &'static str {
        "Toggle"
    }
    fn label_collection_name(&self) -> &'static str {
        "Collection name"
    }
    fn label_embedding_field(&self) -> &'static str {
        "Embedding field"
    }
    fn label_text_field(&self) -> &'static str {
        "Text field"
    }
    fn label_provider_space(&self) -> &'static str {
        "Provider [Space]"
    }
    fn label_language_space(&self) -> &'static str {
        "Language [Space]"
    }
    fn key_enable_auto_embed(&self) -> &'static str {
        "Enable auto-embed"
    }
    fn key_cache_stats(&self) -> &'static str {
        "Cache stats"
    }
    fn key_clear_cache(&self) -> &'static str {
        "Clear cache"
    }
    fn key_test_embed(&self) -> &'static str {
        "Test embed"
    }
    fn embedding_models_title(&self, count: usize) -> String {
        format!(" Embedding models ({count}) ")
    }
    fn loading_models(&self) -> &'static str {
        "Loading models..."
    }
    fn auto_embed_title(&self) -> &'static str {
        "Auto-embed"
    }
    fn cache_title(&self) -> &'static str {
        "Cache"
    }
    fn key_embed(&self) -> &'static str {
        "Embed"
    }
    fn text_to_embed_title(&self) -> &'static str {
        "Text to embed"
    }
    fn type_text_here(&self) -> &'static str {
        "Type text here..."
    }
    fn no_result_yet(&self) -> &'static str {
        "No result yet"
    }
    fn key_cancel_job(&self) -> &'static str {
        "Cancel job"
    }
    fn jobs_title(&self, count: usize) -> String {
        format!(" Jobs ({count}) ")
    }
    fn no_jobs(&self) -> &'static str {
        "No jobs. Press [r] to refresh."
    }
    fn import_result(
        &self,
        doc_id: &str,
        created: usize,
        replaced: u64,
        language_ignored: bool,
    ) -> String {
        {
            let chunks = if created == 1 { "chunk" } else { "chunks" };
            let mut text = format!("Imported \"{doc_id}\": {created} {chunks} created");
            if replaced > 0 {
                text.push_str(&format!(", {replaced} replaced"));
            }
            if language_ignored {
                text.push_str(" (language ignored: the collection keeps its own)");
            }
            text
        }
    }
    fn rag_collection_row(
        &self,
        name: &str,
        chunks: &dyn Display,
        documents: &dyn Display,
        provider: Option<&str>,
    ) -> String {
        {
            let provider = provider.unwrap_or("no RAG config");
            format!("{name} | {chunks} chunks | {documents} docs | {provider}")
        }
    }
    fn model_row(&self, provider: &str, model: &str, dimension: usize, available: bool) -> String {
        {
            let status = if available { "OK" } else { "N/A" };
            format!("{provider} | {model} | dim:{dimension} | {status}")
        }
    }
    fn not_loaded(&self) -> &'static str {
        "Not loaded"
    }
    fn auto_embed_off(&self) -> &'static str {
        "Disabled"
    }
    fn auto_embed_form_provider(&self, provider: &str, model: Option<&str>) -> String {
        match model {
            Some(model) => format!("Provider: {provider} ({model})"),
            None => format!("Provider: {provider}"),
        }
    }
    fn server_default_provider(&self) -> &'static str {
        "the server's default"
    }
    fn label_skip_if_exists(&self) -> &'static str {
        "Keep existing vectors"
    }
    fn label_chunking(&self) -> &'static str {
        "Chunking"
    }
    fn chunking_whole_text(&self) -> &'static str {
        "none (one text)"
    }
    fn dimension_from_provider(&self) -> &'static str {
        "0 = the provider's"
    }
    fn auto_embed_space(
        &self,
        model: Option<&str>,
        dimension: Option<usize>,
        chunking: Option<(&str, usize, usize)>,
        skip_if_exists: bool,
    ) -> String {
        let model = model.unwrap_or("unknown model");
        let dimension = dimension.map_or_else(|| "?".to_string(), |d| d.to_string());
        let mut text = format!("{model}, {dimension} dim");
        match chunking {
            Some((mode, size, overlap)) => {
                text.push_str(&format!(", chunking: {mode} {size}/{overlap}"))
            }
            None => text.push_str(", no chunking"),
        }
        if skip_if_exists {
            text.push_str(", keeps existing vectors");
        }
        text
    }
    fn auto_embed_reembed_field(&self, field: &str) -> String {
        format!("Re-embedding into: {field}")
    }
    fn auto_embed_status(
        &self,
        enabled: bool,
        source: &str,
        target: &str,
        provider: &str,
        reembed_pending: bool,
        provider_removed: bool,
    ) -> String {
        {
            let state = if enabled {
                "Enabled"
            } else {
                "Configured, off"
            };
            let mut text = format!("{state}: {source} -> {target} ({provider})");
            if reembed_pending {
                text.push_str(" | re-embed pending");
            }
            if provider_removed {
                text.push_str(" | provider removed: enable again");
            }
            text
        }
    }
    fn cache_not_loaded(&self) -> &'static str {
        "Press [c] to load"
    }
    fn cache_disabled_on_server(&self) -> &'static str {
        "Disabled on the server"
    }
    fn cache_stats(
        &self,
        entries: usize,
        max_entries: usize,
        hit_rate: f64,
        hits: u64,
        misses: u64,
    ) -> String {
        format!("{entries}/{max_entries} entries | {hit_rate:.1}% hit rate ({hits} hits, {misses} misses)")
    }
    fn embed_result(&self, provider: &str, model: &str, dimension: usize, preview: &str) -> String {
        format!("Provider: {provider} ({model}) | Dim: {dimension} | [{preview}]")
    }
    fn job_pending(&self) -> &'static str {
        "pending"
    }
    fn job_running(&self, progress: f64) -> String {
        format!("running {progress:.0}%")
    }
    fn job_completed(&self) -> &'static str {
        "completed"
    }
    fn job_failed(&self, error: &str) -> String {
        format!("failed: {error}")
    }
    fn job_cancelled(&self) -> &'static str {
        "cancelled"
    }
    fn job_backfill(&self, collection: &str) -> String {
        format!("backfill {collection}")
    }
    fn job_import(&self, collection: &str, doc_id: &str) -> String {
        format!("import {collection} / {doc_id}")
    }
    fn job_compact(&self) -> &'static str {
        "compact"
    }
    fn maintenance_title(&self) -> &'static str {
        "Maintenance"
    }
    fn storage_wastage(
        &self,
        file_mb: u64,
        live_mb: u64,
        bloat_ratio: &str,
        dead_writes: u64,
    ) -> String {
        format!("  File: {file_mb} MB, live data about {live_mb} MB, ratio: {bloat_ratio}, dead writes: {dead_writes}")
    }
    fn key_refresh(&self) -> &'static str {
        "refresh"
    }
    fn maintenance_needs_localhost(&self) -> &'static str {
        "Checkpoint and compact are available on a localhost connection only"
    }
    fn checkpoint_done(&self, indexes: usize, wal_before: &str, wal_ops: u64, ms: u64) -> String {
        format!("Checkpoint done: {indexes} indexes written, WAL {wal_before} → 0, {wal_ops} operations, {ms} ms")
    }
    fn confirm_compact_title(&self) -> &'static str {
        "Compact the database"
    }
    fn confirm_compact(&self) -> &'static str {
        "Compact rewrites the database file in the background and rebuilds every vector index. On a large database this can take long (minutes, up to a quarter of an hour with a large HNSW index) and loads the server meanwhile. Reads and writes keep working."
    }
    fn compact_button(&self) -> &'static str {
        "Compact"
    }
    fn compact_started(&self, job_id: &str) -> String {
        format!("Compact started in the background ({job_id}); state: [r]")
    }
    fn compact_job_gone(&self, job_id: &str) -> String {
        format!("Job {job_id} is no longer on the server (finished)")
    }
    fn transaction_title(&self) -> &'static str {
        "Transaction"
    }
    fn no_open_transaction(&self) -> &'static str {
        "No open transaction"
    }
    fn transaction_hint_open(&self) -> &'static str {
        "While it is open, inserting, editing and deleting a document go into it; the browser shows the previous state until the commit. From its first write every other write on the server (any client's) waits for it; bulk writes, switching the database and connecting elsewhere wait until it ends."
    }
    fn transaction_hint_none(&self) -> &'static str {
        "Once it begins, inserting, editing and deleting a document go into the transaction and are stored together at the commit."
    }
    fn key_begin(&self) -> &'static str {
        "begin"
    }
    fn write_lock_free(&self) -> &'static str {
        "The server's write lock is free."
    }
    fn write_lock_own(&self) -> &'static str {
        "This transaction holds the server's write lock."
    }
    fn transaction_writes_title(&self) -> &'static str {
        "Writes (latest first)"
    }
    fn label_insert(&self) -> &'static str {
        "Insert"
    }
    fn confirm_rollback_transaction_title(&self) -> &'static str {
        "Roll back the transaction"
    }
    fn rollback_transaction_button(&self) -> &'static str {
        "Roll back"
    }
    fn confirm_quit_transaction_title(&self) -> &'static str {
        "Quit with an open transaction"
    }
    fn quit_button(&self) -> &'static str {
        "Quit"
    }
    fn finish_transaction_first(&self, id: &str) -> String {
        format!("Transaction #{id} is open: commit or roll it back first (a → t)")
    }
    fn transaction_already_open(&self, id: &str) -> String {
        format!("A transaction is already open (#{id})")
    }
    fn transaction_begun(&self, id: &str) -> String {
        format!("Transaction begun (#{id})")
    }
    fn transaction_committed(&self, id: &str, writes: usize) -> String {
        format!("Transaction committed (#{id}, {writes} writes)")
    }
    fn transaction_rolled_back(&self, id: &str, writes: usize) -> String {
        format!("Transaction rolled back (#{id}, {writes} writes dropped)")
    }
    fn written_in_transaction(&self, id: &str, writes: usize) -> String {
        format!("Written in the transaction (#{id}, write {writes}); shown after the commit")
    }
    fn confirm_rollback_transaction(&self, id: &str, writes: usize) -> String {
        format!("The {writes} writes of transaction #{id} will be lost. Roll it back?")
    }
    fn confirm_quit_transaction(&self, id: &str, writes: usize) -> String {
        format!("The {writes} writes of transaction #{id} are not committed: quitting rolls them back. Quit?")
    }
    fn transaction_open(&self, id: &str, writes: usize, secs: u64) -> String {
        format!("Open transaction #{id}: {writes} writes, for {secs} s")
    }
    fn write_lock_other(&self, holder: &str) -> String {
        format!("Another transaction (#{holder}) holds the server's write lock: writes wait for it (and fail after 5 s).")
    }
    fn header_transaction(&self, id: &str, writes: usize) -> String {
        format!("[TX #{id}: {writes}]")
    }
    fn script_name_line(&self, name: &str) -> String {
        format!("Script: \"{name}\"")
    }

    fn acl_editor_title(&self, collection: &str) -> String {
        format!("ACL editor: {collection}")
    }
    fn acl_rules_title(&self) -> &'static str {
        "ACL rules"
    }
    fn key_add(&self) -> &'static str {
        "Add"
    }
    fn no_acl_rules(&self) -> &'static str {
        "No ACL rules. Press [a] on a collection to add ACL."
    }
    fn label_collection(&self) -> &'static str {
        "Collection"
    }
    fn label_rules(&self) -> &'static str {
        "Rules"
    }
    fn label_type(&self) -> &'static str {
        "Type"
    }
    fn acl_builtin(&self) -> &'static str {
        "builtin"
    }
    fn acl_custom(&self) -> &'static str {
        "custom"
    }
    fn rule_count(&self, count: usize) -> String {
        match count {
            1 => "1 rule".to_string(),
            _ => format!("{count} rules"),
        }
    }
    fn no_rules_defined(&self) -> &'static str {
        "No rules defined"
    }
    fn label_principal(&self) -> &'static str {
        "Principal"
    }
    fn label_permissions(&self) -> &'static str {
        "Permissions"
    }
    fn rules_title(&self, count: usize) -> String {
        format!(" Rules ({count}) ")
    }
    fn no_rules_yet(&self) -> &'static str {
        "No rules yet. Press [n] to add."
    }
    fn add_rule_title(&self) -> &'static str {
        "Add rule"
    }
    fn change_hint(&self) -> &'static str {
        "(←/→ to change)"
    }
    fn perm_read(&self) -> &'static str {
        "Read"
    }
    fn perm_write(&self) -> &'static str {
        "Write"
    }
    fn perm_admin(&self) -> &'static str {
        "Admin"
    }
    fn confirm_delete_acl(&self, collection: &str) -> String {
        format!(
            "DELETE the ACL for \"{collection}\"?\nThis will revert to the default permissions."
        )
    }
    fn confirm_save_acl(&self, collection: &str, rules: usize) -> String {
        {
            let rules = if rules == 1 {
                "1 rule".to_string()
            } else {
                format!("{rules} rules")
            };
            format!("Save the ACL for \"{collection}\"?\n\n{rules} will be applied.")
        }
    }
    fn acl_read_only(&self) -> &'static str {
        "Read-only: editing the ACL needs a localhost connection"
    }
    fn acl_uneditable(&self, collection: &str, reasons: &str) -> String {
        format!(
            "The ACL for \"{collection}\" contains rules this editor cannot edit yet: {reasons}"
        )
    }
    fn principal_value_empty(&self) -> &'static str {
        "The principal value cannot be empty"
    }
    fn add_a_rule(&self) -> &'static str {
        "Add at least one rule"
    }

    fn select_collection_first(&self) -> &'static str {
        "Select a collection first!"
    }
    fn acl_needs_localhost(&self) -> &'static str {
        "Editing the ACL needs a localhost connection"
    }
    fn refreshing(&self) -> &'static str {
        "Refreshing..."
    }
    fn refreshed(&self) -> &'static str {
        "Refreshed"
    }
    fn sort_applied(&self) -> &'static str {
        "Sort applied (Esc: clear)"
    }
    fn filter_cleared(&self) -> &'static str {
        "Filter cleared"
    }
    fn tasks_cancelled(&self) -> &'static str {
        "Loading stopped – r: reload"
    }
    fn loading_in_background(&self) -> &'static str {
        "Loading… (Esc: stop)"
    }
    fn id_cannot_change(&self) -> &'static str {
        "The _id cannot be changed"
    }
    fn unsaved_changes(&self) -> &'static str {
        "Unsaved changes – Esc again: discard, Ctrl+S: save"
    }
    fn edit_conflict(&self, fields: &str) -> String {
        format!("Changed meanwhile by another client: {fields} – Ctrl+S again: overwrite")
    }
    fn document_deleted_meanwhile(&self) -> &'static str {
        "The document was deleted meanwhile; your edit is kept here"
    }
    fn hidden_fields(&self, fields: &str) -> String {
        format!("Hidden, managed by the server: {fields}")
    }
    fn request_stopped(&self) -> &'static str {
        "Stopped"
    }
    fn index_create_stopped(&self) -> &'static str {
        "Stopped – if the server had already built it, the index shows in the list"
    }
    fn creating_index(&self) -> &'static str {
        "Creating index… (Esc: stop)"
    }
    fn exporting(&self, written: usize, total: usize) -> String {
        format!("Exporting: {written} / {total} documents… (Esc: stop)")
    }
    fn acl_deleted(&self, collection: &str) -> String {
        format!("ACL for \"{collection}\" deleted")
    }
    fn acl_not_found(&self) -> &'static str {
        "ACL not found"
    }
    fn acl_saved(&self, collection: &str, rules: usize) -> String {
        {
            let rules = if rules == 1 {
                "1 rule".to_string()
            } else {
                format!("{rules} rules")
            };
            format!("ACL for \"{collection}\" saved ({rules})")
        }
    }
    fn key_copied(&self) -> &'static str {
        "Key copied to the clipboard"
    }
    fn api_key_created(&self, name: &str) -> String {
        format!("API key \"{name}\" created")
    }
    fn api_key_revoked(&self, name: &str) -> String {
        format!("Key \"{name}\" revoked")
    }
    fn api_key_deleted(&self, name: &str) -> String {
        format!("Key \"{name}\" deleted")
    }
    fn key_not_found(&self) -> &'static str {
        "Key not found"
    }
    fn path_required(&self) -> &'static str {
        "The path cannot be empty"
    }
    fn database_opened(&self, path: &str) -> String {
        format!("Database opened: {path}")
    }
    fn database_created(&self, path: &str) -> String {
        format!("Database created: {path}")
    }
    fn opened_ok(&self) -> &'static str {
        "Opened"
    }
    fn created_ok(&self) -> &'static str {
        "Created"
    }
    fn file_missing_use_create(&self) -> &'static str {
        "The file does not exist – use the \"Create\" mode."
    }
    fn file_exists_use_open(&self) -> &'static str {
        "The file already exists – use the \"Open\" mode."
    }
    fn no_connection(&self) -> &'static str {
        "No active connection"
    }
    fn value_required(&self) -> &'static str {
        "A value is required"
    }
    fn id_required(&self) -> &'static str {
        "The ID cannot be empty"
    }
    fn bind_required(&self) -> &'static str {
        "The bind address cannot be empty"
    }
    fn listener_created(&self, id: &str, replaced: bool, note: &str) -> String {
        {
            let action = if replaced { "replaced" } else { "added" };
            format!("Listener \"{id}\" {action}. {note}")
        }
    }
    fn listener_not_found(&self) -> &'static str {
        "Listener not found"
    }
    fn json_object_required(&self) -> &'static str {
        "Enter a JSON object, e.g. {\"year\": 2026}"
    }
    fn label_doc_id(&self) -> &'static str {
        "Document id"
    }
    fn label_if_exists(&self) -> &'static str {
        "If it exists"
    }
    fn label_metadata_json(&self) -> &'static str {
        "Metadata (JSON object)"
    }
    fn label_text_fields(&self) -> &'static str {
        "More searched fields (comma-separated)"
    }
    fn label_context_fields(&self) -> &'static str {
        "Context fields for the vector (comma-separated)"
    }
    fn label_dependencies(&self) -> &'static str {
        "Dependencies (comma-separated)"
    }
    fn label_cert_path(&self) -> &'static str {
        "TLS certificate (PEM)"
    }
    fn label_key_path(&self) -> &'static str {
        "TLS private key (PEM)"
    }
    fn cert_path_required(&self) -> &'static str {
        "TLS needs the certificate path"
    }
    fn key_path_required(&self) -> &'static str {
        "TLS needs the private key path"
    }
    fn edit_listener_details(&self, id: &str) -> String {
        format!("Edit listener \"{}\" (Tab: next field):", id)
    }
    fn listener_kept_disabled(&self) -> &'static str {
        "It stays disabled, as it was."
    }
    fn query_empty(&self) -> &'static str {
        "The query is empty"
    }
    fn content_empty(&self) -> &'static str {
        "The content is empty"
    }
    fn collection_name_required(&self) -> &'static str {
        "A collection name is required"
    }
    fn stats_refreshed(&self) -> &'static str {
        "Stats refreshed"
    }
    fn text_empty(&self) -> &'static str {
        "The text is empty"
    }
    fn auto_embed_enabled(&self) -> &'static str {
        "Auto-embed enabled"
    }
    fn job_suffix(&self, job_id: &str) -> String {
        format!(" (job {job_id})")
    }
    fn warning_suffix(&self, warning: &str) -> String {
        format!(" Warning: {warning}")
    }
    fn cache_stats_loaded(&self) -> &'static str {
        "Cache stats loaded"
    }
    fn jobs_refreshed(&self) -> &'static str {
        "Jobs refreshed"
    }
    fn rag_collection_ready(
        &self,
        collection: &str,
        vector_created: bool,
        fulltext_created: usize,
        dimension: usize,
        provider: &str,
    ) -> String {
        {
            let vector = if vector_created {
                "created"
            } else {
                "already existed"
            };
            let fulltext = if fulltext_created == 1 {
                "1 fulltext index".to_string()
            } else {
                format!("{fulltext_created} fulltext indexes")
            };
            format!("RAG collection \"{collection}\" ready: vector index {vector}, {fulltext} created ({dimension} dims, {provider})")
        }
    }
    fn dimension_positive(&self) -> &'static str {
        "The dimension must be > 0"
    }
    fn version_loaded_readonly(&self, version: u32) -> String {
        format!("Version v{version} loaded (read-only)")
    }
    fn unknown(&self) -> &'static str {
        "unknown"
    }
    fn vector_index_created(&self, name: &str) -> String {
        format!("Index \"{name}\" created")
    }
    fn rag_stats_line(
        &self,
        collection: &str,
        chunks: &dyn Display,
        documents: &dyn Display,
    ) -> String {
        format!("{collection}: {chunks} chunks, {documents} source docs")
    }

    fn action_label(&self, action: Action) -> &'static str {
        match action {
            Action::Quit => "Quit",
            Action::NextPane => "Next pane",
            Action::PrevPane => "Previous pane",
            Action::Up => "Up in the list",
            Action::Down => "Down in the list",
            Action::PageUp => "Previous page",
            Action::PageDown => "Next page",
            Action::GoToStart => "To the start of the list",
            Action::GoToEnd => "To the end of the list",
            Action::ClearFilter => "Clear the filter (if any)",
            Action::CancelTasks => "Stop the running load",
            Action::OpenSearch => "Search",
            Action::OpenActions => "Actions menu",
            Action::OpenHelp => "Help",
            Action::ServerInfo => "Server info",
            Action::UpdateCheck => "Check for updates",
            Action::Rag => "RAG & embedding",
            Action::Filter => "Visual filter",
            Action::Fulltext => "Full-text search",
            Action::VectorSearch => "Vector search and indexes",
            Action::AclRules => "ACL rules",
            Action::Listeners => "Listeners",
            Action::ApiKeys => "API keys",
            Action::ErrorDetails => "Error details (if there is an error)",
            Action::RefreshCollections => "Refresh the collection list",
            Action::Refresh => "Reload the data",
            Action::NextTheme => "Next theme",
            Action::InsertDocument => "Insert a document",
            Action::EditDocument => "Edit the document",
            Action::DeleteDocument => "Delete the document",
            Action::CopyDocument => "Copy the document to the clipboard",
            Action::NextMatch => "Next match (Details)",
            Action::PrevMatch => "Previous match (Details)",
            Action::DeleteCollection => "Drop the collection",
            Action::EditAcl => "Edit the collection's ACL",
            Action::NewCollection => "Create a collection",
            Action::RenameCollection => "Rename the collection",
            Action::Schema => "Edit the schema (JSON Schema)",
            Action::Distinct => "Distinct values of a field",
            Action::FuzzySearch => "Fuzzy (similarity) search",
            Action::Transaction => "Transaction (begin, commit, roll back)",
            Action::AdminCollections => "Administer collections (hidden, protected)",
            Action::McpBrowser => "MCP resources and prompts",
            Action::BulkWrite => "Bulk write (update/delete/insert_many, upsert)",
            Action::Indexes => "Index management",
            Action::Query => "Query (JSON)",
            Action::Export => "Export the collection",
            Action::Scripts => "IronRhai scripts",
            Action::OpenDatabase => "Open/create a database",
            Action::Connect => "Connection: server URL, API key",
        }
    }
    fn section_title(&self, section: Section) -> &'static str {
        match section {
            Section::Navigation => "Navigation",
            Section::General => "Functions",
            Section::Documents => "Collections and documents",
        }
    }
    fn help_title(&self) -> &'static str {
        "Help [j/k: scroll]"
    }
    fn actions_title(&self) -> &'static str {
        "Actions"
    }
    fn help_menu_note(&self) -> &'static str {
        "The actions menu (a) and each window show their own keys in their bottom line."
    }
}
