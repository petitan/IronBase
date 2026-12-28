//! Exporting a collection's documents (the document list's view) to a file
//!
//! The export goes to a temp file next to the target, renamed over it only
//! when complete (a stopped or failed export leaves the target as it was).
//! The documents are read page by page:
//! - Without a sort: by `_id` ranges (`_id > last` of the page before), one
//!   pass per `_id` type (number, then string: the only `_id` types, and a
//!   comparison matches only values of one type). Each page is a range read:
//!   no growing `skip` to step over.
//! - With the list's sort: the order comes from pages of keys (`_id` and
//!   the sort fields, by `skip`, with `_id` breaking ties so the pages
//!   follow one fixed order), then the page's documents by `_id`. The
//!   server's sort holds skip + limit entries; keys instead of whole
//!   documents keep that small, so a deep page stays under its byte limit
//!   much longer. A range on the last key (as without a sort) cannot follow
//!   the server's order: a filter reaches into arrays (`$gt`, `$type`) and
//!   the sort does not. The fetch by `_id` applies the filter again: a
//!   document changed out of the view since its key page is left out.
//!   Pages by `skip` still shift when documents enter or leave the view
//!   during the export (only a server-side cursor reads one snapshot).
//! - A page over the server's response byte limit is asked again at half
//!   the size, and the smaller size is kept for the pages after.
//!
//! A CSV's header names every field of every exported document: the rows
//! go to a JSON-lines spool file first while the field names are gathered,
//! then the header and the rows are written (only the names are in memory).

use crate::db::{sort_with_id_tiebreak, DbWrapper};
use crate::i18n::{t, Op};
use crate::modals::export::ExportFormat;
use ironbase_mcp_types::params::FindParams;
use ironbase_mcp_types::tools::Find;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Documents read per request (halved while a page is over the server's
/// response byte limit)
const BATCH_SIZE: usize = 1000;

/// What the server's `find` error says when a page is over its response
/// byte limit
const RESPONSE_SIZE_LIMIT: &str = "Response size limit exceeded";

/// The `_id` types, in the order a sort by `_id` puts them
const ID_TYPES: [&str; 2] = ["number", "string"];

/// A temp file: removed when dropped (a failed or stopped export) unless
/// persisted as the target
pub(crate) struct TempFile(pub(crate) PathBuf);

impl TempFile {
    /// Rename onto the target (the temp file is gone either way after a success)
    pub(crate) fn persist(self, target: &Path) -> Result<(), String> {
        std::fs::rename(&self.0, target).map_err(|e| t().failed(Op::File, &e))
        // On failure the drop removes the temp file
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        // After a successful rename the file is gone: nothing to remove
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Temp file next to the export target (same directory, so the final rename
/// stays on one filesystem)
pub(crate) fn export_temp_path(target: &Path) -> Option<PathBuf> {
    // One per export: a stopped export may still be writing its own when the
    // next one to the same target starts
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = target.file_name()?.to_string_lossy();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    Some(target.with_file_name(format!(".{}.{}.{}.tmp", name, std::process::id(), n)))
}

/// What an export writes: the documents of the list's view
pub(crate) struct ExportJob<'a> {
    pub(crate) db: &'a DbWrapper,
    pub(crate) collection: &'a str,
    pub(crate) query: &'a Value,
    pub(crate) sort: Option<&'a Value>,
    /// Documents written so far (read by the modal while it draws)
    pub(crate) written: &'a AtomicUsize,
}

/// Where the paging is, and the page size
struct Cursor {
    page: Page,
    /// Documents per request
    batch: usize,
}

/// Where the paging is
enum Page {
    /// By `_id` ranges: the `_id` type being read and the last `_id` read
    ById {
        type_index: usize,
        last: Option<Value>,
    },
    /// Key pages by `skip` in the given sort (with `_id` breaking ties),
    /// `projection` the keys; `done` after a short page
    Offset {
        sort: Value,
        projection: Value,
        skip: usize,
        done: bool,
    },
}

impl ExportJob<'_> {
    /// Write the export into `path` (the temp file); returns the exported
    /// document count
    pub(crate) async fn write(&self, path: &Path, format: ExportFormat) -> Result<usize, String> {
        match format {
            ExportFormat::Json => self.write_json(path).await,
            ExportFormat::Csv => self.write_csv(path).await,
        }
    }

    async fn write_json(&self, path: &Path) -> Result<usize, String> {
        let mut writer = create(path)?;
        write_or_fail(writeln!(writer, "["))?;
        let mut exported = 0;
        let mut cursor = self.first_cursor();
        while let Some(docs) = self.next_page(&mut cursor).await? {
            for doc in &docs {
                let prefix = if exported == 0 { "  " } else { ",\n  " };
                let json = serde_json::to_string(doc).map_err(|e| t().invalid_json(&e))?;
                write_or_fail(write!(writer, "{prefix}{json}"))?;
                exported += 1;
            }
            self.written.store(exported, Ordering::Relaxed);
        }
        write_or_fail(writeln!(writer, "\n]"))?;
        writer.flush().map_err(|e| t().failed(Op::Flush, &e))?;
        Ok(exported)
    }

    async fn write_csv(&self, path: &Path) -> Result<usize, String> {
        // The rows, one JSON document per line, while the field names are
        // gathered (in the order they first appear)
        let spool = TempFile(path.with_extension("rows"));
        let mut rows = create(&spool.0)?;
        let mut fields: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut exported = 0;
        let mut cursor = self.first_cursor();
        while let Some(docs) = self.next_page(&mut cursor).await? {
            for doc in &docs {
                for key in doc.as_object().into_iter().flat_map(|o| o.keys()) {
                    if seen.insert(key.clone()) {
                        fields.push(key.clone());
                    }
                }
                let json = serde_json::to_string(doc).map_err(|e| t().invalid_json(&e))?;
                write_or_fail(writeln!(rows, "{json}"))?;
                exported += 1;
            }
            self.written.store(exported, Ordering::Relaxed);
        }
        if exported == 0 {
            return Err(t().nothing_to_export().to_string());
        }
        rows.flush().map_err(|e| t().failed(Op::Flush, &e))?;
        drop(rows);

        let mut writer = create(path)?;
        let header: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
        write_or_fail(writeln!(writer, "{}", header.join(",")))?;
        let reader = BufReader::new(File::open(&spool.0).map_err(|e| t().failed(Op::File, &e))?);
        for line in reader.lines() {
            let line = line.map_err(|e| t().failed(Op::File, &e))?;
            let doc: Value = serde_json::from_str(&line).map_err(|e| t().invalid_json(&e))?;
            let row: Vec<String> = fields
                .iter()
                .map(|f| doc.get(f).map(csv_value).unwrap_or_default())
                .collect();
            write_or_fail(writeln!(writer, "{}", row.join(",")))?;
        }
        writer.flush().map_err(|e| t().failed(Op::Flush, &e))?;
        Ok(exported)
    }

    fn first_cursor(&self) -> Cursor {
        let page = match self.sort {
            None => Page::ById {
                type_index: 0,
                last: None,
            },
            Some(sort) => {
                let sort = sort_with_id_tiebreak(sort);
                let projection = sort
                    .as_object()
                    .map(|keys| keys.keys().map(|k| (k.clone(), json!(1))).collect())
                    .map(Value::Object)
                    .unwrap_or_else(|| json!({"_id": 1}));
                Page::Offset {
                    sort,
                    projection,
                    skip: 0,
                    done: false,
                }
            }
        };
        Cursor {
            page,
            batch: BATCH_SIZE,
        }
    }

    /// One `find` of the export's collection
    async fn find(
        &self,
        query: Value,
        projection: Option<Value>,
        sort: Option<Value>,
        skip: usize,
        limit: usize,
    ) -> anyhow::Result<Vec<Value>> {
        let args = FindParams {
            collection: self.collection.to_string(),
            query,
            projection,
            sort,
            limit: Some(limit),
            skip: Some(skip),
            include_total: false,
        };
        Ok(self.db.call::<Find>(&args).await?.documents)
    }

    /// The first `*batch` documents from `skip` on; a page over the
    /// server's response byte limit is asked again at half the size (kept
    /// in `batch` for the pages after)
    async fn find_page(
        &self,
        query: &Value,
        projection: Option<&Value>,
        sort: &Value,
        skip: usize,
        batch: &mut usize,
    ) -> Result<Vec<Value>, String> {
        loop {
            let found = self
                .find(
                    query.clone(),
                    projection.cloned(),
                    Some(sort.clone()),
                    skip,
                    *batch,
                )
                .await;
            match found {
                Err(e) if *batch > 1 && over_size_limit(&e) => *batch /= 2,
                other => return other.map_err(|e| t().failed(Op::Query, &e)),
            }
        }
    }

    /// The documents of a key page, in its order, by `_id` (at most
    /// `*batch` per request, halved like [`Self::find_page`]). A document
    /// deleted or changed out of the view since its key was read is left
    /// out.
    pub(crate) async fn documents_of(
        &self,
        keys: &[Value],
        batch: &mut usize,
    ) -> Result<Vec<Value>, String> {
        let mut order = Vec::with_capacity(keys.len());
        for key in keys {
            let id = key
                .get("_id")
                .ok_or_else(|| t().document_id_missing().to_string())?;
            order.push(id.clone());
        }
        // `_id`s as their JSON text: a number and a string of the same
        // digits stay apart
        let mut by_id: HashMap<String, Value> = HashMap::with_capacity(order.len());
        let mut rest = &order[..];
        while !rest.is_empty() {
            let ids = &rest[..rest.len().min(*batch)];
            let query = json!({"$and": [self.query, {"_id": {"$in": ids}}]});
            match self.find(query, None, None, 0, ids.len()).await {
                Ok(found) => {
                    for doc in found {
                        if let Some(id) = doc.get("_id") {
                            by_id.insert(id.to_string(), doc);
                        }
                    }
                    rest = &rest[ids.len()..];
                }
                Err(e) if ids.len() > 1 && over_size_limit(&e) => *batch = ids.len() / 2,
                Err(e) => return Err(t().failed(Op::Query, &e)),
            }
        }
        Ok(order
            .iter()
            .filter_map(|id| by_id.remove(&id.to_string()))
            .collect())
    }

    /// The next page (`None`: all read)
    async fn next_page(&self, cursor: &mut Cursor) -> Result<Option<Vec<Value>>, String> {
        let batch = &mut cursor.batch;
        match &mut cursor.page {
            Page::ById { type_index, last } => self.next_id_range(type_index, last, batch).await,
            Page::Offset {
                sort,
                projection,
                skip,
                done,
            } => {
                if *done {
                    return Ok(None);
                }
                let keys = self
                    .find_page(self.query, Some(projection), sort, *skip, batch)
                    .await?;
                if keys.is_empty() {
                    return Ok(None);
                }
                *skip += keys.len();
                *done = keys.len() < *batch;
                self.documents_of(&keys, batch).await.map(Some)
            }
        }
    }

    /// The next page of `_id`s after `last` of the `_id` type at
    /// `type_index` (`None`: every type read)
    async fn next_id_range(
        &self,
        type_index: &mut usize,
        last: &mut Option<Value>,
        batch: &mut usize,
    ) -> Result<Option<Vec<Value>>, String> {
        loop {
            let Some(id_type) = ID_TYPES.get(*type_index) else {
                return Ok(None);
            };
            let mut range = json!({"$type": id_type});
            if let Some(last) = last.as_ref() {
                range["$gt"] = last.clone();
            }
            let query = json!({"$and": [self.query, {"_id": range}]});
            let docs = self
                .find_page(&query, None, &json!({"_id": 1}), 0, batch)
                .await?;
            if docs.is_empty() {
                // This `_id` type is done: the next one
                *type_index += 1;
                *last = None;
                continue;
            }
            if docs.len() < *batch {
                // A short page is this type's last: no empty request
                *type_index += 1;
                *last = None;
            } else {
                *last = docs.last().and_then(|d| d.get("_id")).cloned();
                if last.is_none() {
                    // A document without `_id`: the range cannot go on
                    return Err(t().document_id_missing().to_string());
                }
            }
            return Ok(Some(docs));
        }
    }
}

/// Whether `error` is the server's response byte limit
fn over_size_limit(error: &anyhow::Error) -> bool {
    error.to_string().contains(RESPONSE_SIZE_LIMIT)
}

fn create(path: &Path) -> Result<BufWriter<File>, String> {
    File::create(path)
        .map(BufWriter::new)
        .map_err(|e| t().failed(Op::File, &e))
}

fn write_or_fail(result: std::io::Result<()>) -> Result<(), String> {
    result.map_err(|e| t().failed(Op::Write, &e))
}

/// A value as a CSV field: text as it is, null as empty, anything else as
/// JSON (an array or object keeps its commas inside the quoted field)
fn csv_value(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => csv_field(s),
        other => csv_field(&other.to_string()),
    }
}

/// `text` as one CSV field (RFC 4180): quoted when it holds a comma, a
/// quote or a line break, its quotes doubled
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Commas, quotes and line breaks stay inside their field; arrays and
    /// objects are JSON in one field (their commas split the row before)
    #[test]
    fn test_csv_fields() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("two\nlines"), "\"two\nlines\"");
        assert_eq!(csv_value(&json!([1, 2])), "\"[1,2]\"");
        assert_eq!(csv_value(&json!({"a": 1})), r#""{""a"":1}""#);
        assert_eq!(csv_value(&json!(null)), "");
        assert_eq!(csv_value(&json!(1.5)), "1.5");
        assert_eq!(csv_value(&json!(true)), "true");
    }

    /// The temp file of a stopped (dropped) export is removed; a persisted
    /// one becomes the target
    #[test]
    fn test_export_temp_file_is_removed_unless_persisted() {
        let dir = std::env::temp_dir().join(format!("tuti-tui-export-tmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let dropped = dir.join(".a.tmp");
        std::fs::write(&dropped, "half").unwrap();
        drop(TempFile(dropped.clone()));
        assert!(!dropped.exists());

        let kept = dir.join(".b.tmp");
        std::fs::write(&kept, "whole").unwrap();
        TempFile(kept.clone()).persist(&dir.join("b.json")).unwrap();
        assert!(!kept.exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("b.json")).unwrap(),
            "whole"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_export_temp_path_is_next_to_target() {
        let tmp = export_temp_path(Path::new("/data/v1.2/users.json")).unwrap();
        assert_eq!(tmp.parent(), Some(Path::new("/data/v1.2")));
        assert_ne!(tmp.file_name().unwrap(), "users.json");
        assert_eq!(export_temp_path(Path::new("/data/..")), None);
    }
}
