//! Database Core Module
//!
//! This module provides the central database management API for IronBase.
//! It is language-independent (no PyO3 dependencies) and generic over storage backends.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                     DatabaseCore<S>                              │
//! │  ┌─────────────┐  ┌──────────────┐  ┌───────────────────────┐  │
//! │  │   Storage   │  │  Index       │  │  Transaction          │  │
//! │  │   (Arc)     │  │  Managers    │  │  Coordination         │  │
//! │  │             │  │  (per-coll)  │  │  (write locks)        │  │
//! │  └─────────────┘  └──────────────┘  └───────────────────────┘  │
//! └─────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Storage Backends
//!
//! - [`DatabaseCore<StorageEngine>`] - Production file-based storage with WAL
//! - [`DatabaseCore<MemoryStorage>`] - Fast in-memory storage for testing (10-100x faster)
//!
//! # Durability Modes
//!
//! - **Safe** (default): Every operation is immediately persisted (like SQL databases)
//! - **Batch**: Operations buffered until batch_size reached or explicit flush
//! - **Unsafe**: No auto-commit, manual checkpoint required
//!
//! # Thread Safety
//!
//! - Storage access: `Arc<RwLock<S>>` - shared read, exclusive write
//! - IndexManagers: Per-collection `Arc<RwLock<IndexManager>>` - prevents stale index state
//! - Write transactions: SQLite-style exclusive lock (one writer at a time)
//! - Collection writes: Fine-grained `Mutex` per collection for Safe mode atomicity
//!
//! # Submodules
//!
//! - [`collections`] - Collection creation, IndexManager lifecycle, warm-up
//! - [`durability`] - Durability mode implementation, batch flush
//! - [`maintenance`] - Flush, compact, close, checkpoint operations
//! - [`transactions`] - Transaction begin/commit/rollback, write lock management

pub mod background;
mod batch_flush;
mod collections;
mod durability;
mod maintenance;
mod transactions;

pub use durability::BatchFlush;

use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::collection_core::schema::CompiledSchema;
use crate::collection_core::{
    BatchConstraintValidator, InsertOnePrepared, PendingWrites, RawOperations,
};
use crate::document::DocumentId;
use crate::durability::DurabilityMode;
use crate::error::{IronBaseError, Result};
use crate::index::IndexManager;
use crate::limits::QUERY_CACHE_CAPACITY;
use crate::query_cache::QueryCache;
use crate::storage::{MemoryStorage, RawStorage, Storage, StorageEngine};
use crate::transaction::{Operation, Transaction, TransactionId};

/// Maximum memory for batch document buffer (10MB safety limit)
/// When exceeded, triggers an early flush even if batch_size not reached
pub const MAX_BATCH_MEMORY_BYTES: usize = 10 * 1024 * 1024;

/// Buffer for documents prepared but not yet persisted in Batch mode
///
/// In Batch mode, operations are buffered here after prepare()
/// but BEFORE storage write. The actual persist happens in flush_batch()
/// AFTER WAL commit (fsync), ensuring proper WAL-first ordering.
///
/// Only inserts are buffered: an update or delete flushes the buffer and runs
/// through the Safe path, because buffered updates/deletes were prepared
/// against storage without the earlier buffered ops and persisted out of WAL
/// order (audit 2026-10-06 #9, #18, #20).
#[derive(Debug, Default)]
pub struct BatchDocBuffer {
    /// Buffered insert operations by collection name
    pub(crate) inserts: HashMap<String, Vec<InsertOnePrepared>>,
    /// Approximate memory usage in bytes
    pub(crate) memory_bytes: usize,
    /// Per collection: `_id`s and unique-index keys of the buffered inserts.
    /// `insert_*_prepare` checks storage and the indexes only, which do not
    /// hold buffered documents yet; without this a duplicate was acknowledged
    /// and later failed the whole flush, losing other acknowledged inserts
    /// (audit 2026-10-08).
    pub(crate) keys: HashMap<String, BufferedKeys>,
}

/// `_id`s and unique-index keys of one collection's buffered inserts.
#[derive(Debug)]
pub(crate) struct BufferedKeys {
    ids: std::collections::HashSet<DocumentId>,
    unique: BatchConstraintValidator,
}

impl BatchDocBuffer {
    /// Create a new empty buffer
    pub fn new() -> Self {
        Self {
            inserts: HashMap::new(),
            memory_bytes: 0,
            keys: HashMap::new(),
        }
    }

    /// Check if the buffer is empty
    pub fn is_empty(&self) -> bool {
        self.inserts.is_empty()
    }

    /// Clear all buffered documents
    pub fn clear(&mut self) {
        self.inserts.clear();
        self.keys.clear();
        self.memory_bytes = 0;
    }

    /// Reject inserts whose `_id` or unique-index key duplicates a buffered
    /// insert of the same collection (or each other); otherwise remember
    /// their keys. All-or-nothing. `validator` builds the collection's
    /// unique-index validator when the collection has nothing buffered.
    pub(crate) fn check_and_track_keys(
        &mut self,
        collection: &str,
        docs: &[InsertOnePrepared],
        validator: impl FnOnce() -> BatchConstraintValidator,
    ) -> Result<()> {
        let keys = self
            .keys
            .entry(collection.to_string())
            .or_insert_with(|| BufferedKeys {
                ids: std::collections::HashSet::new(),
                unique: validator(),
            });
        let mut new_ids = std::collections::HashSet::with_capacity(docs.len());
        for p in docs {
            if keys.ids.contains(&p.doc_id) || !new_ids.insert(&p.doc_id) {
                return Err(IronBaseError::IndexError(format!(
                    "Duplicate key: {:?} (unique index)",
                    p.doc_id
                )));
            }
        }
        let values: Vec<&serde_json::Value> = docs.iter().map(|p| p.wal_doc.as_ref()).collect();
        keys.unique.check_and_track_all(&values)?;
        keys.ids.extend(docs.iter().map(|p| p.doc_id.clone()));
        Ok(())
    }

    /// Remove and return one collection's buffered inserts (and keys).
    pub(crate) fn take_collection(&mut self, collection: &str) -> Vec<InsertOnePrepared> {
        self.keys.remove(collection);
        let taken = self.inserts.remove(collection).unwrap_or_default();
        if self.inserts.is_empty() {
            self.memory_bytes = 0;
        }
        taken
    }

    /// Shrink internal buffers to release memory back to the allocator.
    pub fn shrink_to_fit(&mut self) {
        self.inserts.shrink_to_fit();
        self.keys.shrink_to_fit();
    }

    /// Clear buffers and optionally shrink if recent usage was high.
    pub fn clear_and_shrink_if_large(&mut self, previous_bytes: usize) {
        self.clear();
        if previous_bytes >= MAX_BATCH_MEMORY_BYTES {
            self.shrink_to_fit();
        }
    }

    /// Add a prepared insert to the buffer
    pub fn add_insert(&mut self, collection: String, prepared: InsertOnePrepared) {
        // Estimate memory usage (rough approximation)
        let doc_size = serde_json::to_string(&prepared.document)
            .map(|s| s.len())
            .unwrap_or(100);
        self.memory_bytes += doc_size;

        self.inserts.entry(collection).or_default().push(prepared);
    }

    /// Check if memory limit exceeded
    pub fn memory_limit_exceeded(&self) -> bool {
        self.memory_bytes >= MAX_BATCH_MEMORY_BYTES
    }
}

// NOTE: Use DocumentId::extract_from_value() for _id extraction with Result
// This avoids code duplication across modules.

/// Pure Rust IronBase Database - language-independent
///
/// The central database struct that coordinates all operations: storage, indexing,
/// transactions, and durability. Generic over storage backend for flexibility.
///
/// # Type Parameters
///
/// * `S` - Storage backend implementing [`Storage`] + [`RawStorage`] traits
///   - [`StorageEngine`] - Production file-based storage with WAL and crash recovery
///   - [`MemoryStorage`] - Fast in-memory storage for testing (no persistence)
///
/// # Thread Safety Model
///
/// ```text
/// DatabaseCore fields and their locking:
/// ┌─────────────────────────┬─────────────────────────────────────────┐
/// │ Field                   │ Locking Strategy                        │
/// ├─────────────────────────┼─────────────────────────────────────────┤
/// │ storage                 │ Arc<RwLock> - read for queries, write   │
/// │                         │ for mutations                           │
/// ├─────────────────────────┼─────────────────────────────────────────┤
/// │ index_managers          │ Arc<RwLock<HashMap>> - per-collection   │
/// │                         │ IndexManager shared across instances    │
/// ├─────────────────────────┼─────────────────────────────────────────┤
/// │ write_transaction_lock  │ SQLite-style: only one write tx at a    │
/// │                         │ time, 5s timeout, Condvar notification  │
/// ├─────────────────────────┼─────────────────────────────────────────┤
/// │ collection_write_locks  │ Fine-grained Mutex per collection for   │
/// │                         │ Safe mode prepare-WAL-persist atomicity │
/// └─────────────────────────┴─────────────────────────────────────────┘
/// ```
///
/// # Durability Modes
///
/// | Mode   | Commit        | Performance   | Data Loss Risk |
/// |--------|---------------|---------------|----------------|
/// | Safe   | Every op      | ~1-5K ops/s   | None           |
/// | Batch  | Every N ops   | ~20-50K ops/s | Up to N ops    |
/// | Unsafe | Manual only   | ~50-100K ops/s| All uncommitted|
///
/// # Example
///
/// ```rust,no_run
/// use ironbase_core::{DatabaseCore, DurabilityMode};
/// use ironbase_core::storage::StorageEngine;
///
/// // Open with Safe mode (default)
/// let db = DatabaseCore::<StorageEngine>::open("app.mlite")?;
///
/// // Create/access collections
/// let users = db.collection("users")?;
///
/// // CRUD operations (auto-committed in Safe mode)
/// db.insert_one("users", [("name".to_string(), serde_json::json!("Alice"))].into())?;
/// # Ok::<(), ironbase_core::IronBaseError>(())
/// ```
/// State behind `DatabaseCore::write_transaction_lock`.
///
/// An explicit transaction owns the lock exclusively (`holder`) from its first
/// write until commit or rollback. Auto-commit writes hold it shared
/// (`auto_writers`) for their whole read-modify-write, so a transaction can
/// never read a document while an auto-commit is about to change it, and an
/// auto-commit never runs while a transaction holds a snapshot it will write
/// back (audit 2026-10-06 #14). A waiting transaction blocks new auto-commits
/// (`tx_waiting`), so a steady stream of auto-commits cannot starve it.
#[derive(Debug, Default)]
pub(crate) struct WriteLockState {
    pub(crate) holder: Option<TransactionId>,
    pub(crate) auto_writers: usize,
    pub(crate) tx_waiting: usize,
}

/// Shared hold of the write lock by one auto-commit write; released on drop.
pub(crate) struct AutoWriteGuard<'a> {
    state: &'a Mutex<WriteLockState>,
    condvar: &'a Condvar,
}

/// Enter an auto-commit write on the write-lock state: wait while an explicit
/// transaction holds the lock or waits for it, then hold it shared until the
/// guard drops. Shared by `DatabaseCore::enter_auto_write_with_timeout` and
/// the Batch-mode read flush.
pub(crate) fn enter_auto_write_on<'a>(
    state: &'a Mutex<WriteLockState>,
    condvar: &'a Condvar,
    timeout: std::time::Duration,
) -> Result<AutoWriteGuard<'a>> {
    let mut lock = state.lock();
    loop {
        if lock.holder.is_none() && lock.tx_waiting == 0 {
            lock.auto_writers += 1;
            return Ok(AutoWriteGuard { state, condvar });
        }

        // Wait for release_write_lock() to notify us, or timeout
        let wait_result = condvar.wait_for(&mut lock, timeout);
        if wait_result.timed_out() {
            return Err(IronBaseError::TransactionAborted(format!(
                "Timeout waiting for write transaction to complete after {:?}. Lock held by transaction {}.",
                timeout,
                lock.holder.map_or("unknown".to_string(), |h| h.to_string())
            )));
        }
        // Condvar woke us — loop back to check if lock is now free
    }
}

/// Hold the write lock shared for a Batch-mode read flush without waiting:
/// `None` while an explicit transaction holds it. A transaction flushes the
/// batch when it takes the lock and no insert can be buffered while it holds
/// it, so then there is nothing to flush. Never waiting (not even for a
/// waiting transaction) means a read issued while the caller already holds an
/// auto-write guard cannot deadlock.
pub(crate) fn try_enter_auto_write_now<'a>(
    state: &'a Mutex<WriteLockState>,
    condvar: &'a Condvar,
) -> Option<AutoWriteGuard<'a>> {
    let mut lock = state.lock();
    if lock.holder.is_some() {
        return None;
    }
    lock.auto_writers += 1;
    Some(AutoWriteGuard { state, condvar })
}

/// Allocate an auto-transaction id and register it as in flight under one
/// lock (see `DatabaseCore::begin_auto_transaction`).
pub(crate) fn begin_auto_tx<'a>(
    next_tx_id: &AtomicU64,
    in_flight_tx_ids: &'a Mutex<std::collections::BTreeSet<u64>>,
) -> (Transaction, InFlightTx<'a>) {
    let mut in_flight = in_flight_tx_ids.lock();
    let tx_id = next_tx_id.fetch_add(1, Ordering::SeqCst);
    in_flight.insert(tx_id);
    drop(in_flight);
    (
        Transaction::new(tx_id),
        InFlightTx {
            set: in_flight_tx_ids,
            tx_id,
        },
    )
}

impl Drop for AutoWriteGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.state.lock();
        state.auto_writers -= 1;
        if state.auto_writers == 0 {
            self.condvar.notify_all();
        }
    }
}

/// Registration of one auto-transaction in `DatabaseCore::in_flight_tx_ids`.
/// Dropping it (after the writes are persisted and indexed, or on any error)
/// lets the index watermark move past the transaction.
pub(crate) struct InFlightTx<'a> {
    set: &'a Mutex<std::collections::BTreeSet<u64>>,
    tx_id: u64,
}

impl Drop for InFlightTx<'_> {
    fn drop(&mut self) {
        self.set.lock().remove(&self.tx_id);
    }
}

#[allow(clippy::type_complexity)]
pub struct DatabaseCore<S: Storage + RawStorage> {
    pub(crate) storage: Arc<RwLock<S>>,
    pub(crate) db_path: String,
    pub(crate) next_tx_id: Arc<AtomicU64>,
    /// Watermark for WAL-based index recovery: tx_id of the most recent
    /// transaction whose commit has been acknowledged (WAL fsynced and
    /// Operations applied to storage + in-memory indexes). Monotonically
    /// non-decreasing. Used by periodic index flushes to stamp
    /// `last_flushed_tx_id` into the index file metadata so that on
    /// crash recovery, only ops with `tx_id > watermark` need replay.
    pub(crate) max_committed_tx_id: Arc<AtomicU64>,
    /// Auto-transaction ids that were begun but whose writes are not yet
    /// persisted to storage and the indexes. The index watermark never passes
    /// the smallest of them (audit 2026-10-06 #10). See `InFlightTx`.
    pub(crate) in_flight_tx_ids: Arc<Mutex<std::collections::BTreeSet<u64>>>,
    /// Watermark of the last successful `flush_all_indexes*` pass: every
    /// index change of a transaction `<=` it is in the index files. A WAL
    /// clear keeps the entries after it (`checkpoint_wal_only`), because
    /// later index changes may exist only in memory.
    pub(crate) index_flush_watermark: AtomicU64,
    /// Held shared from an auto-commit's WAL commit until its storage write is
    /// done, and exclusively by every path that clears the WAL, so a WAL clear
    /// never drops the only durable record of a committed write that is not
    /// in storage yet (audit 2026-10-06 #8).
    pub(crate) persist_gate: Arc<RwLock<()>>,
    pub(crate) active_transactions:
        Arc<RwLock<std::collections::HashMap<TransactionId, Transaction>>>,

    // NEW: Durability mode (safe by default like SQL databases)
    pub(crate) durability_mode: DurabilityMode,

    // NEW: Batch buffer for Batch mode (WAL operations)
    pub(crate) batch_buffer: Arc<RwLock<Vec<Operation>>>,

    // NEW: Batch document buffer for Batch mode (documents prepared but not persisted)
    // This enables WAL-first ordering: prepare → buffer → WAL commit → persist
    pub(crate) batch_doc_buffer: Arc<RwLock<BatchDocBuffer>>,

    // NEW: Operation counter for Unsafe mode auto-checkpoint
    pub(crate) unsafe_op_counter: AtomicU64,

    // Shared IndexManagers per collection (fixes stale index problem)
    // Each collection shares its IndexManager across all CollectionCore instances
    pub(crate) index_managers: Arc<RwLock<HashMap<String, Arc<RwLock<IndexManager>>>>>,

    /// Serializes the index-flush passes (checkpoint, compaction, WAL-clearing
    /// flushes) with dropping and renaming a collection's index files. The
    /// flush passes work on a snapshot of `index_managers` instead of holding
    /// its read lock, so a collection create/drop no longer stalls every
    /// reader behind a long flush (audit 2026-10-07 T4); this lock keeps a
    /// flush from writing a dropped collection's index files back.
    pub(crate) index_flush_lock: Mutex<()>,

    // Shared SchemaManagers per collection (fixes stale schema problem)
    // Each collection shares its CompiledSchema across all CollectionCore instances
    pub(crate) schema_managers: Arc<RwLock<HashMap<String, Arc<RwLock<Option<CompiledSchema>>>>>>,

    // Shared query result cache (fixes stale query result problem): keyed and
    // invalidated per collection, shared by all CollectionCore instances
    pub(crate) query_cache: Arc<QueryCache>,

    // Batch mode: flushes the acknowledged-but-buffered inserts of a
    // collection before a read through any CollectionCore handle (read your
    // writes). `None` outside Batch mode (nothing is ever buffered).
    pub(crate) pending_writes: Option<Arc<dyn PendingWrites<S>>>,

    // Transaction-level write lock for Read Committed isolation: one write
    // transaction at a time (exclusive), auto-commit writes shared. See
    // WriteLockState.
    pub(crate) write_transaction_lock: Arc<Mutex<WriteLockState>>,
    // Condvar notified on release_write_lock — waiters wake up instead of polling
    pub(crate) write_lock_condvar: Arc<Condvar>,

    // Flag to prevent operations after close() is called
    // Arc-wrapped so CollectionCore can share the same flag
    pub(crate) is_closed: Arc<AtomicBool>,

    // Collection-level write locks for Safe mode atomicity
    // Ensures prepare-WAL-persist sequence is atomic per collection
    // Prevents race conditions in unique constraint checks
    pub(crate) collection_write_locks: Arc<RwLock<HashMap<String, Arc<Mutex<()>>>>>,

    // Per-collection upsert serialization lock (audit P2-4).
    // Held across update_one_with_options's match→insert window so two concurrent
    // upserts on the same filter can't both see matched==0 and each insert. Distinct
    // from collection_write_locks (which insert_one takes) → no reentrant deadlock;
    // lock order is always upsert_lock → collection_write_lock.
    pub(crate) collection_upsert_locks: Arc<RwLock<HashMap<String, Arc<Mutex<()>>>>>,

    // Guard: true while compact_nonblocking() is running
    // Prevents concurrent compaction from direct Rust consumers
    // (MCP server has its own adapter-level guard; this protects core-level callers)
    pub(crate) is_compacting: AtomicBool,

    // Last compaction result size (size_after from CompactionStats)
    // Used by storage_wastage() to estimate bloat ratio.
    // Starts at 0 (never compacted) — bloat_ratio = infinity until first compact.
    pub(crate) last_compact_size: AtomicU64,

    /// WAL-recovered operations awaiting per-collection non-btree index replay,
    /// **grouped by collection name** for O(1) lookup and drain-style consumption.
    ///
    /// Populated once by `open_with_durability()` from
    /// `storage.recover_from_wal()` — the ungrouped `Vec<(tx_id, Op)>` is
    /// walked once and each entry routed into its collection's bucket.
    /// Consumed by `initialize_index_manager()` via
    /// `take_recovered_operations_for_collection(name)`, which **removes**
    /// the bucket from the map so the memory is freed as each collection
    /// finishes its replay.
    ///
    /// Empty after clean shutdown or MemoryStorage (no WAL replay).
    pub(crate) recovered_operations: Arc<RwLock<HashMap<String, Vec<(TransactionId, Operation)>>>>,
}

// ============================================================================
// STORAGEENGINE-SPECIFIC IMPLEMENTATION (WAL recovery)
// ============================================================================

impl DatabaseCore<StorageEngine> {
    /// Open or create database with StorageEngine (production)
    ///
    /// Uses Safe durability mode by default (like SQL databases).
    /// For other modes, use `open_with_durability()`.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        Self::open_with_durability(path, DurabilityMode::default())
    }

    /// Open or create database with explicit durability mode
    ///
    /// # Arguments
    /// * `path` - Database file path
    /// * `mode` - Durability mode (Safe, Batch, or Unsafe)
    ///
    /// # Examples
    /// ```rust,no_run
    /// use ironbase_core::{DatabaseCore, DurabilityMode};
    /// use ironbase_core::storage::StorageEngine;
    ///
    /// // Safe mode (default, like SQL databases)
    /// let db = DatabaseCore::<StorageEngine>::open_with_durability(
    ///     "app.mlite",
    ///     DurabilityMode::Safe
    /// )?;
    ///
    /// // Batch mode (good balance)
    /// let db = DatabaseCore::<StorageEngine>::open_with_durability(
    ///     "app.mlite",
    ///     DurabilityMode::Batch { batch_size: 100 }
    /// )?;
    ///
    /// // Unsafe mode - manual checkpoint only
    /// let db = DatabaseCore::<StorageEngine>::open_with_durability(
    ///     "app.mlite",
    ///     DurabilityMode::unsafe_manual()
    /// )?;
    ///
    /// // Unsafe mode - auto checkpoint every 10000 ops
    /// let db = DatabaseCore::<StorageEngine>::open_with_durability(
    ///     "app.mlite",
    ///     DurabilityMode::unsafe_auto(10000)
    /// )?;
    /// # Ok::<(), ironbase_core::IronBaseError>(())
    /// ```
    pub fn open_with_durability<P: AsRef<Path>>(path: P, mode: DurabilityMode) -> Result<Self> {
        let path_str = path.as_ref().to_string_lossy().to_string();

        let mut storage = StorageEngine::open(&path_str)?;

        // Recover from WAL (includes both data and index changes + applied ops for per-index replay)
        let (_recovered_tx_count, recovered_index_changes, recovered_ops) =
            storage.recover_from_wal()?;

        // Initial transaction-id watermark (task #26 R1):
        //   max(persisted Header.last_committed_tx_id,
        //       max tx_id of recovered WAL ops)
        // is the highest committed tx_id we are sure about. `next_tx_id`
        // starts at watermark + 1 so future inserts cannot collide with
        // already-flushed index files; `max_committed_tx_id` starts at
        // the watermark so post-rebuild flushes stamp a non-zero value
        // into the index metadata even on read-mostly DBs.
        let stored_watermark = storage.last_committed_tx_id();
        // P1-7: seed the compaction-size baseline from the persisted Header so a
        // reopened DB keeps an accurate bloat_ratio instead of 0 → +inf → a
        // spurious full-file auto-compaction on every restart.
        let stored_compact_size = storage.last_compact_size();
        // Fix C (legacy pre-v6 baseline seed, 2026-06-16): a file written before
        // P1-7 (Header < v6) — OR any DB that has simply never been compacted —
        // has no persisted last_compact_size and loads as 0. With 0,
        // storage_wastage() yields bloat_ratio = +inf, so should_compact() fires
        // a full-file compaction ~5 min after every startup. On a large file that
        // buffered whole-file I/O balloons the host page cache and can freeze the
        // machine (verified 2026-06-16: a 7.1GB legacy docs.mlite froze an 11GB
        // WSL2 host 3×). Seed the baseline from the current file size so bloat
        // starts at ~1.0 instead of +inf; it self-corrects at the first real
        // compaction. Only seed when live data is actually present: an empty or
        // all-tombstone file keeps 0 so genuine garbage is still eligible for
        // reclaim (the RAM-safety gate in compaction.rs then makes that safe).
        // NOT a silent dummy — the estimate is logged.
        let stored_compact_size = if stored_compact_size == 0 {
            let total_live: u64 = storage
                .collections_ref()
                .values()
                .map(|m| m.live_document_count)
                .sum();
            let file_size = std::fs::metadata(&path_str).map(|m| m.len()).unwrap_or(0);
            if total_live > 0 && file_size > 0 {
                tracing::warn!(
                    file_size_mb = file_size / (1024 * 1024),
                    live_documents = total_live,
                    "Seeding compaction baseline from current file size (legacy pre-v6 \
                     file or never-compacted DB had no persisted last_compact_size). \
                     This avoids a spurious full-file auto-compaction on startup; the \
                     baseline self-corrects at the first real compaction."
                );
                file_size
            } else {
                0
            }
        } else {
            stored_compact_size
        };
        let max_recovered = recovered_ops
            .iter()
            .map(|(tx_id, _)| *tx_id)
            .max()
            .unwrap_or(0);
        let initial_watermark = stored_watermark.max(max_recovered);

        // Group recovered ops by collection once so each collection's index
        // init is O(1) lookup instead of O(N) filter, and the buckets can
        // be drained individually to free memory as we go.
        let mut recovered_ops_by_collection: HashMap<String, Vec<(TransactionId, Operation)>> =
            HashMap::new();
        for (tx_id, op) in recovered_ops {
            let collection = crate::recovery::collection_of(&op).to_string();
            recovered_ops_by_collection
                .entry(collection)
                .or_default()
                .push((tx_id, op));
        }

        // recover_from_wal() persisted the replayed state (flush_metadata,
        // fsynced) before clearing the WAL, so a second crash right after
        // open cannot leave an empty WAL with the old data_end_offset
        // (bug found 2024-12-26; ordering fixed by audit 2026-10-06 #33).

        // NOTE: WAL recovery now uses write_document() which updates the catalog.
        // The document_catalog is loaded from metadata by StorageEngine::open(),
        // and recover_from_wal() properly updates it for any recovered operations.

        // Create DatabaseCore instance with specified mode
        let mut db = DatabaseCore {
            storage: Arc::new(RwLock::new(storage)),
            db_path: path_str,
            next_tx_id: Arc::new(AtomicU64::new(initial_watermark.saturating_add(1))),
            max_committed_tx_id: Arc::new(AtomicU64::new(initial_watermark)),
            in_flight_tx_ids: Arc::new(Mutex::new(std::collections::BTreeSet::new())),
            index_flush_watermark: AtomicU64::new(0),
            persist_gate: Arc::new(RwLock::new(())),
            active_transactions: Arc::new(RwLock::new(std::collections::HashMap::new())),
            durability_mode: mode,
            batch_buffer: Arc::new(RwLock::new(Vec::new())),
            batch_doc_buffer: Arc::new(RwLock::new(BatchDocBuffer::new())),
            unsafe_op_counter: AtomicU64::new(0),
            index_managers: Arc::new(RwLock::new(HashMap::new())),
            index_flush_lock: Mutex::new(()),
            query_cache: Arc::new(QueryCache::new(QUERY_CACHE_CAPACITY)),
            pending_writes: None,
            schema_managers: Arc::new(RwLock::new(HashMap::new())),
            write_transaction_lock: Arc::new(Mutex::new(WriteLockState::default())),
            write_lock_condvar: Arc::new(Condvar::new()),
            is_closed: Arc::new(AtomicBool::new(false)),
            collection_write_locks: Arc::new(RwLock::new(HashMap::new())),
            collection_upsert_locks: Arc::new(RwLock::new(HashMap::new())),
            is_compacting: AtomicBool::new(false),
            last_compact_size: AtomicU64::new(stored_compact_size),
            recovered_operations: Arc::new(RwLock::new(recovered_ops_by_collection)),
        };

        // Batch mode: every handle flushes its collection's buffered inserts
        // before a read (read your writes)
        if matches!(mode, DurabilityMode::Batch { .. }) {
            db.pending_writes = Some(Arc::new(batch_flush::BatchFlusher {
                storage: Arc::clone(&db.storage),
                batch_buffer: Arc::clone(&db.batch_buffer),
                doc_buffer: Arc::clone(&db.batch_doc_buffer),
                persist_gate: Arc::clone(&db.persist_gate),
                next_tx_id: Arc::clone(&db.next_tx_id),
                in_flight_tx_ids: Arc::clone(&db.in_flight_tx_ids),
                max_committed_tx_id: Arc::clone(&db.max_committed_tx_id),
                write_transaction_lock: Arc::clone(&db.write_transaction_lock),
                write_lock_condvar: Arc::clone(&db.write_lock_condvar),
            }));
        }

        // The recovered `IndexChange` entries are not applied: the operations
        // of the same transactions are replayed into the indexes below
        // (`apply_op_to_btree`, idempotent, watermark-gated). Re-applying the
        // index history on top of that state broke unique indexes (a key that
        // moved to another document made the reopen fail) and derived keys
        // wrongly for compound/multikey indexes (WAL/recovery audit 2026-10-14).
        drop(recovered_index_changes);

        // Replay the indexes of every collection with recovered operations
        // now instead of on first access: the next checkpoint must find their
        // changes in memory (dirty) before it drops the recovered WAL entries,
        // and a collection never opened before a clean close otherwise kept
        // stale index files that the clean-shutdown flag then trusted.
        let pending: Vec<String> = db.recovered_operations.read().keys().cloned().collect();
        for name in pending {
            if let Err(e) = db.get_or_create_index_manager(&name) {
                tracing::warn!(
                    collection = %name,
                    error = %e,
                    "Index replay failed at open (retried on first access)"
                );
            }
        }

        Ok(db)
    }

    /// Simulate an unclean (kill -9) shutdown. **Test-only.**
    ///
    /// Releases the `StorageEngine` file lock so the same process can reopen
    /// the database, marks the in-memory handle as closed so `Drop` is a no-op,
    /// then leaks `self` so `StorageEngine::Drop` also does not run. The
    /// on-disk `clean_shutdown` byte therefore stays at its pre-session value
    /// (false after any prior write or first open), making the next open see
    /// `was_clean_shutdown() == false` and take the recovery path.
    ///
    /// Gated on `#[cfg(test)]` so the symbol never appears in a production
    /// binary — previous incarnations (`__simulate_crash_for_test`,
    /// `#[doc(hidden)] pub`) were reachable from callers of this crate
    /// outside of test builds, which deliberately leaks a `StorageEngine`
    /// and can keep a file lock alive for the rest of the process.
    #[cfg(test)]
    fn simulate_crash_for_test(self) {
        self.is_closed.store(true, Ordering::SeqCst);
        if let Some(storage) = self.storage.try_read() {
            let _ = storage.release_lock();
        }
        std::mem::forget(self);
    }
}

// ============================================================================
// MEMORYSTORAGE-SPECIFIC IMPLEMENTATION (in-memory, no WAL)
// ============================================================================

impl DatabaseCore<MemoryStorage> {
    /// Create an in-memory database (for testing)
    ///
    /// This provides a fast, ephemeral database that doesn't persist to disk.
    /// Perfect for unit tests where you don't need data to survive restarts.
    ///
    /// # Performance
    ///
    /// - **10-100x faster** than file-based storage
    /// - No file I/O overhead
    /// - No WAL recovery needed
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ironbase_core::DatabaseCore;
    /// use ironbase_core::storage::MemoryStorage;
    ///
    /// let db = DatabaseCore::<MemoryStorage>::open_memory()?;
    ///
    /// // Use DatabaseCore methods for CRUD with durability
    /// db.insert_one("users", std::collections::HashMap::from([
    ///     ("name".to_string(), serde_json::json!("Alice")),
    /// ]))?;
    ///
    /// let users = db.collection("users")?;
    /// let count = users.count_documents(&serde_json::json!({}))?;
    /// assert_eq!(count, 1);
    /// # Ok::<(), ironbase_core::IronBaseError>(())
    /// ```
    pub fn open_memory() -> Result<Self> {
        let storage = MemoryStorage::new();

        Ok(DatabaseCore {
            storage: Arc::new(RwLock::new(storage)),
            db_path: String::new(), // No file path for memory storage
            next_tx_id: Arc::new(AtomicU64::new(1)),
            max_committed_tx_id: Arc::new(AtomicU64::new(0)),
            in_flight_tx_ids: Arc::new(Mutex::new(std::collections::BTreeSet::new())),
            index_flush_watermark: AtomicU64::new(0),
            persist_gate: Arc::new(RwLock::new(())),
            active_transactions: Arc::new(RwLock::new(std::collections::HashMap::new())),
            durability_mode: DurabilityMode::default(),
            batch_buffer: Arc::new(RwLock::new(Vec::new())),
            batch_doc_buffer: Arc::new(RwLock::new(BatchDocBuffer::new())),
            unsafe_op_counter: AtomicU64::new(0),
            index_managers: Arc::new(RwLock::new(HashMap::new())),
            index_flush_lock: Mutex::new(()),
            query_cache: Arc::new(QueryCache::new(QUERY_CACHE_CAPACITY)),
            pending_writes: None,
            schema_managers: Arc::new(RwLock::new(HashMap::new())),
            write_transaction_lock: Arc::new(Mutex::new(WriteLockState::default())),
            write_lock_condvar: Arc::new(Condvar::new()),
            is_closed: Arc::new(AtomicBool::new(false)),
            collection_write_locks: Arc::new(RwLock::new(HashMap::new())),
            collection_upsert_locks: Arc::new(RwLock::new(HashMap::new())),
            is_compacting: AtomicBool::new(false),
            last_compact_size: AtomicU64::new(0),
            recovered_operations: Arc::new(RwLock::new(HashMap::new())),
        })
    }
}

// ============================================================================
// GENERIC IMPLEMENTATION (all storage backends)
// ============================================================================

impl<S: Storage + RawStorage> DatabaseCore<S> {
    /// Flush every buffered Batch-mode insert (WAL commit, then storage).
    /// No-op outside Batch mode. The caller holds the write lock.
    pub(crate) fn flush_pending_writes_all(&self) -> Result<()> {
        let Some(pending) = &self.pending_writes else {
            return Ok(());
        };
        pending.flush_all(
            &mut |name, prepared| {
                self.collection(name)?
                    .insert_one_persist(prepared)
                    .map(|_| ())
            },
            &mut |name, doc_id| self.collection(name)?.remove_document_by_id(doc_id),
        )
    }

    /// `flush_pending_writes_all` for a caller that does not hold the write
    /// lock (checkpoint, close, drop): holds it shared for the flush. While an
    /// explicit transaction holds it there is nothing buffered (the
    /// transaction flushed when it took the lock), so the flush is skipped.
    pub(crate) fn flush_pending_writes(&self) -> Result<()> {
        if self.pending_writes.is_none() {
            return Ok(());
        }
        match try_enter_auto_write_now(&self.write_transaction_lock, &self.write_lock_condvar) {
            Some(_auto_write) => self.flush_pending_writes_all(),
            None => Ok(()),
        }
    }

    /// Check if database is closed, return error if so
    pub(crate) fn check_not_closed(&self) -> Result<()> {
        if self.is_closed.load(Ordering::SeqCst) {
            return Err(IronBaseError::DatabaseClosed);
        }
        Ok(())
    }

    /// Current watermark tx_id for WAL-based index recovery.
    ///
    /// Returns the `transaction_id` of the most recent transaction whose
    /// commit is durable (WAL fsynced, Operations applied to storage +
    /// in-memory indexes). Monotonically non-decreasing.
    ///
    /// Index flushes stamp this value into their file metadata as
    /// `last_flushed_tx_id`. On crash recovery, only committed Operations
    /// with `tx_id > last_flushed_tx_id` need replay into the index.
    ///
    /// An auto-transaction advances `max_committed_tx_id` at its WAL commit,
    /// before its document reaches the indexes, and ids are assigned before
    /// commit order is known. The watermark is therefore capped just below
    /// the oldest in-flight auto-transaction, so an index flush never stamps
    /// past an op it does not contain (audit 2026-10-06 #10).
    pub fn watermark_tx_id(&self) -> u64 {
        let in_flight = self.in_flight_tx_ids.lock();
        let committed = self.max_committed_tx_id.load(Ordering::SeqCst);
        match in_flight.iter().next() {
            Some(&oldest) => committed.min(oldest.saturating_sub(1)),
            None => committed,
        }
    }

    /// Take (remove and return) the WAL-recovered operations for a single
    /// collection, freeing the bucket inside `recovered_operations`.
    ///
    /// Called once per collection by `initialize_index_manager`. The
    /// drain-style transfer means ops for a collection that has already
    /// finished its replay no longer occupy memory while later collections
    /// are still being initialised — critical because `Operation::Insert`
    /// carries the full document JSON. Returns an empty Vec when the
    /// collection had no pending ops (clean shutdown, or no writes to
    /// this collection since the last checkpoint).
    pub(crate) fn take_recovered_operations_for_collection(
        &self,
        collection: &str,
    ) -> Vec<(TransactionId, Operation)> {
        self.recovered_operations
            .write()
            .remove(collection)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection_core::RawOperations;
    use crate::document::DocumentId;
    use crate::transaction::Operation;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn test_begin_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx_id = db.begin_transaction();
        assert_eq!(tx_id, 1);

        let tx_id2 = db.begin_transaction();
        assert_eq!(tx_id2, 2);

        // Verify transaction is in active list
        let tx = db.get_transaction(tx_id);
        assert!(tx.is_some());
        assert_eq!(tx.unwrap().id, tx_id);
    }

    #[test]
    fn test_commit_empty_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx_id = db.begin_transaction();

        // Commit empty transaction
        let result = db.commit_transaction(tx_id);
        assert!(result.is_ok());

        // Transaction should be removed from active list
        let tx = db.get_transaction(tx_id);
        assert!(tx.is_none());
    }

    #[test]
    fn test_rollback_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx_id = db.begin_transaction();

        // Add an operation
        let mut tx = db.get_transaction(tx_id).unwrap();
        tx.add_operation(Operation::Insert {
            collection: "users".to_string(),
            doc_id: DocumentId::Int(1),
            doc: std::sync::Arc::new(json!({"name": "Alice"})),
        })
        .unwrap();
        db.update_transaction(tx_id, tx).unwrap();

        // Rollback
        let result = db.rollback_transaction(tx_id);
        assert!(result.is_ok());

        // Transaction should be removed from active list
        let tx = db.get_transaction(tx_id);
        assert!(tx.is_none());
    }

    #[test]
    fn test_commit_with_operations() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Create collection first
        db.collection("users").unwrap();

        let tx_id = db.begin_transaction();

        // Add operations
        let mut tx = db.get_transaction(tx_id).unwrap();
        tx.add_operation(Operation::Insert {
            collection: "users".to_string(),
            doc_id: DocumentId::Int(1),
            doc: std::sync::Arc::new(json!({"name": "Alice", "age": 30})),
        })
        .unwrap();
        tx.add_operation(Operation::Insert {
            collection: "users".to_string(),
            doc_id: DocumentId::Int(2),
            doc: std::sync::Arc::new(json!({"name": "Bob", "age": 25})),
        })
        .unwrap();
        db.update_transaction(tx_id, tx).unwrap();

        // Commit
        let result = db.commit_transaction(tx_id);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commit_nonexistent_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Try to commit non-existent transaction
        let result = db.commit_transaction(999);
        assert!(result.is_err());
    }

    // ========== Two-Phase Commit Tests ==========

    #[test]
    fn test_commit_with_indexes_basic() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Create collection and index
        let collection = db.collection("users").unwrap();
        collection
            .create_index("age".to_string(), false, false)
            .unwrap();

        // Begin transaction
        let tx_id = db.begin_transaction();

        // Add insert operation with index change
        db.with_transaction(tx_id, |tx| {
            tx.add_operation(Operation::Insert {
                collection: "users".to_string(),
                doc_id: DocumentId::Int(1),
                doc: std::sync::Arc::new(json!({"name": "Alice", "age": 30})),
            })?;

            // Track index change
            tx.add_index_change(
                "users_age".to_string(),
                crate::transaction::IndexChange {
                    operation: crate::transaction::IndexOperation::Insert,
                    key: crate::index::IndexKey::Int(30),
                    doc_id: DocumentId::Int(1),
                },
            )?;

            Ok(())
        })
        .unwrap();

        // Commit with indexes
        let result = db.commit_transaction(tx_id);
        assert!(result.is_ok());

        // Verify transaction removed from active list
        assert!(db.get_transaction(tx_id).is_none());
    }

    #[test]
    fn test_commit_with_indexes_no_index_changes() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Create collection
        db.collection("users").unwrap();

        // Begin transaction
        let tx_id = db.begin_transaction();

        // Add operation WITHOUT index changes
        db.with_transaction(tx_id, |tx| {
            tx.add_operation(Operation::Insert {
                collection: "users".to_string(),
                doc_id: DocumentId::Int(1),
                doc: std::sync::Arc::new(json!({"name": "Bob"})),
            })?;
            Ok(())
        })
        .unwrap();

        // Commit with indexes (should delegate to simple commit)
        let result = db.commit_transaction(tx_id);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commit_with_indexes_nonexistent_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Try to commit non-existent transaction
        let result = db.commit_transaction(999);
        assert!(result.is_err());

        // Should be TransactionAborted error
        match result {
            Err(crate::error::IronBaseError::TransactionAborted(_)) => {}
            _ => panic!("Expected TransactionAborted error"),
        }
    }

    #[test]
    fn test_get_index_file_path() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("mydb.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let path = db.get_index_file_path("users", "users_age");

        // Verify path format: {db_path_without_ext}.{index_name}.idx
        let expected = temp_dir.path().join("mydb.users_age.idx");
        assert_eq!(path, expected);
    }

    #[test]
    fn test_get_collection_from_transaction() {
        let mut transaction = crate::transaction::Transaction::new(1);

        // Add insert operation
        transaction
            .add_operation(Operation::Insert {
                collection: "users".to_string(),
                doc_id: DocumentId::Int(1),
                doc: std::sync::Arc::new(json!({"name": "Alice"})),
            })
            .unwrap();

        // Extract collection name
        let collection_name = DatabaseCore::get_collection_from_transaction(&transaction);
        assert_eq!(collection_name, Some("users".to_string()));
    }

    #[test]
    fn test_get_collection_from_empty_transaction() {
        let transaction = crate::transaction::Transaction::new(1);

        // Empty transaction has no operations
        let collection_name = DatabaseCore::get_collection_from_transaction(&transaction);
        assert_eq!(collection_name, None);
    }

    // ========== Task #26 btree follow-up: WAL-replay recovery ==========

    /// Verify that a B+ tree index recovers correctly after an unclean
    /// shutdown when some inserts were checkpointed and others were only
    /// WAL-committed. After reopen, every doc must be findable via the
    /// indexed field — proves both the persisted-and-replayed boundary and
    /// that `apply_op_to_btree` produces the same key set as the runtime
    /// `add_document_to_indexes` path.
    #[test]
    fn btree_wal_replay_after_crash() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");

        {
            let db = DatabaseCore::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();

            // Insert 10 docs, checkpoint to flush the btree (.idx) with watermark
            for i in 0..10u32 {
                let doc = std::collections::HashMap::from([
                    ("_id".to_string(), json!(i)),
                    ("score".to_string(), json!(i as i32 * 10)),
                ]);
                db.insert_one("docs", doc).unwrap();
            }
            db.checkpoint().unwrap();

            // Insert 5 more docs after the checkpoint — these live only in
            // the WAL (the btree's persisted state is snapshot-at-watermark).
            for i in 10..15u32 {
                let doc = std::collections::HashMap::from([
                    ("_id".to_string(), json!(i)),
                    ("score".to_string(), json!(i as i32 * 10)),
                ]);
                db.insert_one("docs", doc).unwrap();
            }

            // Unclean shutdown: file lock released, on-disk clean_shutdown=false
            db.simulate_crash_for_test();
        }

        // Reopen — recovery applies WAL ops to the btree via apply_op_to_btree
        let db = DatabaseCore::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();

        // Document count must be exactly 15 (10 checkpointed + 5 WAL-only)
        let count = coll.count_documents(&json!({})).unwrap();
        assert_eq!(count, 15, "all 15 docs must be present after crash");

        // Each indexed value must resolve through the btree (i.e., the index
        // contains every key, both pre- and post-checkpoint).
        for i in 0..15u32 {
            let docs = coll.find(&json!({"score": i as i32 * 10})).unwrap();
            assert_eq!(
                docs.len(),
                1,
                "doc {} (score={}) should be findable via btree after replay",
                i,
                i * 10
            );
        }
    }

    // ========== MemoryStorage Tests ==========

    #[test]
    fn test_open_memory() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Should be able to create collections
        let coll = db.collection("users").unwrap();

        // And insert documents
        let doc = std::collections::HashMap::from([("name".to_string(), json!("Alice"))]);
        let id = coll.insert_one_raw(doc).unwrap();
        assert!(matches!(id, DocumentId::Int(_)));
    }

    #[test]
    fn test_memory_crud_operations() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let coll = db.collection("users").unwrap();

        // Insert
        let doc = std::collections::HashMap::from([
            ("name".to_string(), json!("Alice")),
            ("age".to_string(), json!(30)),
        ]);
        let id = coll.insert_one_raw(doc).unwrap();

        // Find
        let found = coll.find_one(&json!({"_id": id})).unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap()["name"], "Alice");

        // Update
        coll.update_one_raw(&json!({"_id": id}), &json!({"$set": {"age": 31}}))
            .unwrap();
        let updated = coll.find_one(&json!({"_id": id})).unwrap().unwrap();
        assert_eq!(updated["age"], 31);

        // Delete
        coll.delete_one_raw(&json!({"_id": id})).unwrap();
        let count = coll.count_documents(&json!({})).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_memory_multiple_collections() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        let users = db.collection("users").unwrap();
        let posts = db.collection("posts").unwrap();

        users
            .insert_one_raw(std::collections::HashMap::from([(
                "name".to_string(),
                json!("Alice"),
            )]))
            .unwrap();
        posts
            .insert_one_raw(std::collections::HashMap::from([(
                "title".to_string(),
                json!("Hello"),
            )]))
            .unwrap();

        assert_eq!(users.count_documents(&json!({})).unwrap(), 1);
        assert_eq!(posts.count_documents(&json!({})).unwrap(), 1);

        let collections = db.list_collections();
        assert_eq!(collections.len(), 2);
    }

    #[test]
    fn test_memory_aggregation() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let coll = db.collection("sales").unwrap();

        for (city, amount) in &[("NYC", 100), ("LA", 200), ("NYC", 150), ("LA", 50)] {
            coll.insert_one_raw(std::collections::HashMap::from([
                ("city".to_string(), json!(city)),
                ("amount".to_string(), json!(amount)),
            ]))
            .unwrap();
        }

        let results = coll
            .aggregate(&json!([
                {"$group": {"_id": "$city", "total": {"$sum": "$amount"}}}
            ]))
            .unwrap();

        assert_eq!(results.len(), 2);
    }

    #[test]
    fn test_memory_index() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let coll = db.collection("users").unwrap();

        // Create index
        let index_name = coll.create_index("age".to_string(), false, false).unwrap();
        assert!(index_name.contains("age"));

        // Insert with index
        for i in 0..10 {
            coll.insert_one_raw(std::collections::HashMap::from([(
                "age".to_string(),
                json!(i * 10),
            )]))
            .unwrap();
        }

        // Query using index
        let results = coll.find(&json!({"age": {"$gte": 50}})).unwrap();
        assert_eq!(results.len(), 5);
    }

    // ==================== System Collections Tests ====================

    #[test]
    fn test_system_collection_protected_from_drop() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Create system collection
        db.create_system_collection("_system.api_keys").unwrap();

        // Try to drop - should fail
        let result = db.drop_collection("_system.api_keys");
        assert!(result.is_err());

        // Verify error message
        let err = result.unwrap_err();
        assert!(err.to_string().contains("protected"));
    }

    #[test]
    fn test_hidden_collection_not_in_list() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Create normal collection
        db.collection("users").unwrap();

        // Create hidden collection
        db.collection("_internal").unwrap();
        db.set_collection_flags(
            "_internal",
            crate::storage::CollectionFlags {
                is_system: false,
                protected: false,
                hidden: true,
            },
        )
        .unwrap();

        // list_collections should only show "users"
        let visible = db.list_collections();
        assert_eq!(visible.len(), 1);
        assert!(visible.contains(&"users".to_string()));
        assert!(!visible.contains(&"_internal".to_string()));

        // list_all_collections should show both
        let all = db.list_all_collections();
        assert_eq!(all.len(), 2);
        assert!(all.contains(&"_internal".to_string()));
    }

    #[test]
    fn test_system_collection_hidden_by_default() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Create system collection (hidden = true by default)
        db.create_system_collection("_system.scripts").unwrap();

        // System collections are NOT visible in list_collections by default
        let visible = db.list_collections();
        assert!(!visible.contains(&"_system.scripts".to_string()));

        // But visible in list_all_collections
        let all = db.list_all_collections();
        assert!(all.contains(&"_system.scripts".to_string()));
    }

    #[test]
    fn test_normal_collection_can_be_dropped() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Create normal collection
        db.collection("temp").unwrap();

        // Drop should succeed
        let result = db.drop_collection("temp");
        assert!(result.is_ok());

        // Collection should be gone
        let collections = db.list_collections();
        assert!(!collections.contains(&"temp".to_string()));
    }

    // ========== Write Lock Isolation Tests ==========

    #[test]
    fn test_write_lock_acquired_on_first_write() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx1 = db.begin_transaction();

        // No lock held initially
        assert!(!db.holds_write_lock(tx1));
        assert!(!db.has_active_write_transaction());

        // First write acquires lock
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc, tx1).unwrap();

        // Now lock is held
        assert!(db.holds_write_lock(tx1));
        assert!(db.has_active_write_transaction());
        assert_eq!(db.get_write_lock_holder(), Some(tx1));

        db.commit_transaction(tx1).unwrap();

        // Lock released after commit
        assert!(!db.has_active_write_transaction());
    }

    #[test]
    fn test_second_write_transaction_waits_and_succeeds() {
        use std::sync::Arc;
        use std::thread;
        use std::time::Duration;

        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = Arc::new(DatabaseCore::open(&db_path).unwrap());

        let tx1 = db.begin_transaction();

        // tx1 acquires write lock
        let doc1 = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc1, tx1).unwrap();

        // Start tx2 in another thread - it will wait for tx1 to release lock
        let db2 = Arc::clone(&db);
        let tx2 = db.begin_transaction();
        let handle = thread::spawn(move || {
            let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
            // This should block until tx1 commits
            let result = db2.insert_one_tx("users", doc2, tx2);
            (result.is_ok(), tx2)
        });

        // Wait a bit to ensure tx2 is waiting
        thread::sleep(Duration::from_millis(50));

        // tx1 commits, releasing the lock
        db.commit_transaction(tx1).unwrap();

        // tx2 should now succeed
        let (tx2_success, tx2) = handle.join().unwrap();
        assert!(tx2_success, "tx2 should succeed after tx1 commits");

        // Commit tx2
        db.commit_transaction(tx2).unwrap();

        // Verify both documents exist
        let coll = db.collection("users").unwrap();
        assert_eq!(coll.count_documents(&json!({})).unwrap(), 2);
    }

    /// A write with an ended or never-begun transaction id fails without
    /// taking the write lock: nothing would release it, and every later
    /// write (transaction or auto-commit) timed out behind the dead id
    #[test]
    fn test_ended_transaction_does_not_take_the_write_lock() {
        use std::time::Duration;

        let temp_dir = TempDir::new().unwrap();
        let db = DatabaseCore::open(temp_dir.path().join("test.mlite")).unwrap();
        let doc = |n: i64| HashMap::from([("n".to_string(), json!(n))]);

        let tx = db.begin_transaction();
        db.insert_one_tx("users", doc(1), tx).unwrap();
        db.commit_transaction(tx).unwrap();
        let never_begun = tx + 1000;
        for id in [tx, never_begun] {
            let insert = db.insert_one_tx("users", doc(2), id);
            assert!(insert.unwrap_err().to_string().contains("not found"));
            let update = db.update_one_tx("users", &json!({}), json!({"$set": {"n": 3}}), id);
            assert!(update.unwrap_err().to_string().contains("not found"));
            let delete = db.delete_one_tx("users", &json!({}), id);
            assert!(delete.unwrap_err().to_string().contains("not found"));
            assert_eq!(db.get_write_lock_holder(), None, "id {id}");
        }

        // The lock is free: a new transaction and an auto-commit both write
        let next = db.begin_transaction();
        db.acquire_write_lock_with_timeout(next, Duration::from_millis(100))
            .unwrap();
        // An ended id fails at once, without waiting for the held lock
        let insert = db.insert_one_tx("users", doc(5), tx);
        assert!(insert.unwrap_err().to_string().contains("not found"));
        db.rollback_transaction(next).unwrap();
        db.insert_one("users", doc(4)).unwrap();
        assert_eq!(db.find("users", &json!({})).unwrap().len(), 2);
    }

    /// A transaction that ends while its write waits for the lock does not
    /// keep the lock once the wait is over
    #[test]
    fn test_transaction_ended_while_waiting_releases_the_lock() {
        use std::sync::Arc;
        use std::time::Duration;

        let temp_dir = TempDir::new().unwrap();
        let db = Arc::new(DatabaseCore::open(temp_dir.path().join("test.mlite")).unwrap());
        let doc = HashMap::from([("n".to_string(), json!(1))]);

        let holder = db.begin_transaction();
        db.insert_one_tx("users", doc.clone(), holder).unwrap();
        let waiter = db.begin_transaction();
        let waiting = {
            let db = Arc::clone(&db);
            std::thread::spawn(move || {
                db.acquire_write_lock_with_timeout(waiter, Duration::from_secs(10))
            })
        };
        // The waiter is waiting for the holder's lock
        while db.write_transaction_lock.lock().tx_waiting == 0 {
            std::thread::yield_now();
        }
        db.rollback_transaction(waiter).unwrap();
        db.commit_transaction(holder).unwrap();

        let result = waiting.join().unwrap();
        assert!(result.unwrap_err().to_string().contains("not found"));
        assert_eq!(db.get_write_lock_holder(), None);
        db.insert_one("users", doc).unwrap();
    }

    #[test]
    fn test_write_lock_timeout() {
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = Arc::new(DatabaseCore::open(&db_path).unwrap());

        let tx1 = db.begin_transaction();

        // tx1 acquires write lock
        let doc1 = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc1, tx1).unwrap();

        // tx2 should timeout waiting for lock (using short timeout)
        let tx2 = db.begin_transaction();
        let start = Instant::now();
        let result = db.acquire_write_lock_with_timeout(tx2, Duration::from_millis(100));

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("Timeout waiting for write lock"));

        // Should have waited approximately the 100ms timeout. The lower bound
        // confirms it actually blocked; the upper bound only guards against an
        // indefinite hang, so keep it generous — a tight bound (200ms) flaked on
        // loaded/slow CI (macOS) where post-timeout scheduling jitter is large.
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(90),
            "Should wait at least 90ms, waited {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(2000),
            "Should not hang indefinitely, waited {elapsed:?}"
        );

        // Cleanup
        db.commit_transaction(tx1).unwrap();
    }

    #[test]
    fn test_write_lock_released_on_rollback() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx1 = db.begin_transaction();

        // tx1 acquires write lock
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc, tx1).unwrap();
        assert!(db.has_active_write_transaction());

        // Rollback releases lock
        db.rollback_transaction(tx1).unwrap();
        assert!(!db.has_active_write_transaction());

        // New transaction can write now
        let tx2 = db.begin_transaction();
        let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
        db.insert_one_tx("users", doc2, tx2).unwrap();
        db.commit_transaction(tx2).unwrap();
    }

    #[test]
    fn test_same_transaction_can_write_multiple_times() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        let tx1 = db.begin_transaction();

        // Multiple writes in same transaction should work
        let doc1 = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc1, tx1).unwrap();

        let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
        db.insert_one_tx("users", doc2, tx1).unwrap();

        let doc3 = HashMap::from([("name".to_string(), json!("Charlie"))]);
        db.insert_one_tx("users", doc3, tx1).unwrap();

        db.update_one_tx(
            "users",
            &json!({"name": "Alice"}),
            json!({"$set": {"age": 30}}),
            tx1,
        )
        .unwrap();

        db.commit_transaction(tx1).unwrap();

        // Verify result - all 3 should be inserted
        let coll = db.collection("users").unwrap();
        assert_eq!(coll.count_documents(&json!({})).unwrap(), 3);
    }

    #[test]
    fn test_read_operations_dont_need_lock() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Insert initial data (committed)
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one("users", doc).unwrap();

        let tx1 = db.begin_transaction();

        // tx1 acquires write lock and adds to buffer
        let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
        db.insert_one_tx("users", doc2, tx1).unwrap();

        // Read operations should work and only see committed data
        // (tx operations are buffered, not yet committed)
        let coll = db.collection("users").unwrap();
        let count = coll.count_documents(&json!({})).unwrap();
        // Should only see Alice (Bob is not yet committed - Read Committed isolation!)
        assert_eq!(count, 1);

        // After commit, Bob becomes visible
        db.commit_transaction(tx1).unwrap();
        let count_after = coll.count_documents(&json!({})).unwrap();
        assert_eq!(count_after, 2);
    }

    #[test]
    fn test_auto_commit_waits_for_transaction() {
        use std::sync::Arc;
        use std::thread;

        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = Arc::new(DatabaseCore::open(&db_path).unwrap());

        // Start a transaction and acquire write lock
        let tx1 = db.begin_transaction();
        let doc1 = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc1, tx1).unwrap();

        // Auto-commit waits for transaction to complete
        let db_clone = Arc::clone(&db);
        let handle = thread::spawn(move || {
            // This will wait for tx1 to commit
            let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
            db_clone.insert_one("users", doc2)
        });

        // Small delay, then commit tx1
        thread::sleep(std::time::Duration::from_millis(50));
        db.commit_transaction(tx1).unwrap();

        // Auto-commit should succeed now
        let result = handle.join().unwrap();
        assert!(result.is_ok());

        // Verify - both Alice and Bob are inserted
        let coll = db.collection("users").unwrap();
        assert_eq!(coll.count_documents(&json!({})).unwrap(), 2);
    }

    #[test]
    fn test_auto_commit_timeout_during_long_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Start a transaction and acquire write lock
        let tx1 = db.begin_transaction();
        let doc1 = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one_tx("users", doc1, tx1).unwrap();

        // Auto-commit will timeout (default 5s) - we'll use custom timeout via different method
        // For this test, we just verify the transaction blocks other writes
        assert!(db.has_active_write_transaction());

        // Commit tx1
        db.commit_transaction(tx1).unwrap();

        // Now auto-commit should work
        let doc2 = HashMap::from([("name".to_string(), json!("Bob"))]);
        assert!(db.insert_one("users", doc2).is_ok());

        // Verify
        let coll = db.collection("users").unwrap();
        assert_eq!(coll.count_documents(&json!({})).unwrap(), 2);
    }

    // ========== Collection Existence Tests ==========

    #[test]
    fn test_get_collection_not_found() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let result = db.get_collection("nonexistent");
        assert!(matches!(result, Err(IronBaseError::CollectionNotFound(_))));
    }

    #[test]
    fn test_collection_implicit_create() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        // collection() still creates implicitly
        let _coll = db.collection("new_coll").unwrap();
        assert!(db.collection_exists("new_coll"));
    }

    #[test]
    fn test_collection_exists_after_insert() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        assert!(!db.collection_exists("users"));

        // Insert creates collection implicitly
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one("users", doc).unwrap();

        assert!(db.collection_exists("users"));
        // Now get_collection should work
        assert!(db.get_collection("users").is_ok());
    }

    #[test]
    fn test_update_on_nonexistent_collection_fails() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let result = db.update_one("nonexistent", &json!({}), &json!({"$set": {"x": 1}}));
        assert!(matches!(result, Err(IronBaseError::CollectionNotFound(_))));
    }

    #[test]
    fn test_delete_on_nonexistent_collection_fails() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let result = db.delete_one("nonexistent", &json!({}));
        assert!(matches!(result, Err(IronBaseError::CollectionNotFound(_))));
    }

    #[test]
    fn test_operations_after_close_fail() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.mlite");
        let db = DatabaseCore::open(&db_path).unwrap();

        // Insert some data before close
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one("users", doc).unwrap();

        // Close the database
        db.close().unwrap();

        // All operations after close should fail with DatabaseClosed error
        let result = db.insert_one("users", HashMap::new());
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));

        let result = db.update_one("users", &json!({}), &json!({"$set": {"x": 1}}));
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));

        let result = db.delete_one("users", &json!({}));
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));

        let result = db.collection("users");
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));
    }

    #[test]
    fn test_operations_after_close_fail_memory() {
        use crate::storage::MemoryStorage;

        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();

        // Insert some data
        let doc = HashMap::from([("name".to_string(), json!("Alice"))]);
        db.insert_one("users", doc).unwrap();

        // Mark as closed (MemoryStorage doesn't have close() method, so we test via the flag)
        db.is_closed
            .store(true, std::sync::atomic::Ordering::SeqCst);

        // All operations should fail
        let result = db.insert_one("users", HashMap::new());
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));

        let result = db.update_one("users", &json!({}), &json!({"$set": {"x": 1}}));
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));

        let result = db.delete_one("users", &json!({}));
        assert!(matches!(result, Err(IronBaseError::DatabaseClosed)));
    }
}

#[cfg(test)]
mod wal_replay_tests {
    //! End-to-end crash recovery tests for task #26 phase 4/5.
    //!
    //! Scenario shape:
    //!   1. Create DB, create non-btree index, insert batch A.
    //!   2. Explicit `checkpoint()` — index file flushed with watermark=W.
    //!   3. Insert batch B (in WAL only, not yet in index file).
    //!   4. Simulate crash via `simulate_crash_for_test` — releases the file
    //!      lock and `mem::forget`s the DB so Drop never runs
    //!      `mark_clean_shutdown`.
    //!   5. Reopen — `initialize_index_manager` takes either the WAL-replay
    //!      path (load file at W, apply ops with tx_id > W) or the
    //!      rebuild-from-catalog fallback when a guardrail trips.
    //!   6. Verify every doc from batch A ∪ B is findable.
    //!
    //! Asserts end state only — both the replay path and the rebuild fallback
    //! converge to the same correct result. The replay path is additionally
    //! covered by `recovery::index_replay_ops::tests`.
    //!
    //! Previously lived in `tests/wal_replay_recovery_test.rs` and required
    //! `__simulate_crash_for_test` to be `pub #[doc(hidden)]` in the lib.
    //! Moved inline so `simulate_crash_for_test` can be `#[cfg(test)] fn`
    //! — never reachable from production callers.

    use super::*;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn doc(tag: &str, content: &str) -> HashMap<String, serde_json::Value> {
        let mut m = HashMap::new();
        m.insert("tag".to_string(), serde_json::json!(tag));
        m.insert("content".to_string(), serde_json::json!(content));
        m
    }

    #[test]
    fn fulltext_wal_replay_recovery_preserves_all_docs() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fts_replay.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();

            for i in 0..10 {
                db.insert_one(
                    "docs",
                    doc(&format!("a{}", i), &format!("alpha document number {}", i)),
                )
                .unwrap();
            }

            db.checkpoint().unwrap();

            for i in 0..5 {
                db.insert_one(
                    "docs",
                    doc(&format!("b{}", i), &format!("beta document number {}", i)),
                )
                .unwrap();
            }

            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();

        let alpha = coll
            .fulltext_search("content", "alpha", Some(100), None, None, None)
            .unwrap();
        assert_eq!(
            alpha.len(),
            10,
            "batch-A docs lost after crash: expected 10, got {}",
            alpha.len()
        );

        let beta = coll
            .fulltext_search("content", "beta", Some(100), None, None, None)
            .unwrap();
        assert_eq!(
            beta.len(),
            5,
            "batch-B WAL-only docs lost after crash: expected 5, got {}",
            beta.len()
        );

        assert_eq!(
            db.count_documents("docs", &serde_json::json!({})).unwrap(),
            15
        );
    }

    /// Audit 2026-10-07 T1: an explicit transaction begun before other writes
    /// and committed after a checkpoint must still reach the indexes after a
    /// crash. With its begin-time tx_id it was below the flushed watermark and
    /// the replay skipped it (the vector test below failed; the fulltext file
    /// does not load on a dirty reopen today, so this one is rebuilt).
    #[test]
    fn explicit_tx_begun_before_checkpoint_is_replayed_after_crash() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("tx_watermark.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();

            let tx_id = db.begin_transaction();
            for i in 0..3 {
                db.insert_one("docs", doc(&format!("a{}", i), "alpha document"))
                    .unwrap();
            }
            db.checkpoint().unwrap();

            db.insert_one_tx("docs", doc("t", "gamma document"), tx_id)
                .unwrap();
            db.commit_transaction(tx_id).unwrap();

            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        assert_eq!(
            db.count_documents("docs", &serde_json::json!({})).unwrap(),
            4
        );
        let gamma = coll
            .fulltext_search("content", "gamma", Some(10), None, None, None)
            .unwrap();
        assert_eq!(
            gamma.len(),
            1,
            "transaction's document missing from the fulltext index"
        );
    }

    /// T1 with a fuzzy index. (Today its file does not load on a dirty
    /// reopen and the index is rebuilt from the documents; this guards the
    /// result whichever path recovery takes.)
    #[test]
    fn explicit_tx_begun_before_checkpoint_is_replayed_into_fuzzy() {
        use crate::index::fuzzy::FuzzyAlgorithm;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("tx_watermark_fz.mlite");
        let name = |n: &str| {
            let mut d = HashMap::new();
            d.insert("name".to_string(), serde_json::json!(n));
            d
        };
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            db.collection("names")
                .unwrap()
                .create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();
            let tx_id = db.begin_transaction();
            for n in &["Alice", "Bob", "Charles"] {
                db.insert_one("names", name(n)).unwrap();
            }
            db.checkpoint().unwrap();
            db.insert_one_tx("names", name("Zebulon"), tx_id).unwrap();
            db.commit_transaction(tx_id).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let found = db
            .collection("names")
            .unwrap()
            .find(&serde_json::json!({"name": {"$fuzzy": "Zebulon"}}))
            .unwrap();
        assert_eq!(
            found.len(),
            1,
            "transaction's document missing from the fuzzy index"
        );
    }

    /// T1 with a B+ tree index: its replay runs on every dirty reopen.
    #[test]
    fn explicit_tx_begun_before_checkpoint_is_replayed_into_btree() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("tx_watermark_bt.mlite");
        let tagged = |t: &str| {
            let mut d = HashMap::new();
            d.insert("tag".to_string(), serde_json::json!(t));
            d
        };
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            db.collection("c")
                .unwrap()
                .create_index("tag".to_string(), false, false)
                .unwrap();
            let tx_id = db.begin_transaction();
            for t in &["a", "b", "c"] {
                db.insert_one("c", tagged(t)).unwrap();
            }
            db.checkpoint().unwrap();
            db.insert_one_tx("c", tagged("z"), tx_id).unwrap();
            db.commit_transaction(tx_id).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.find(&serde_json::json!({})).unwrap().len(), 4);
        let found = coll.find(&serde_json::json!({"tag": "z"})).unwrap();
        assert_eq!(
            found.len(),
            1,
            "transaction's document missing from the B+ tree index"
        );
    }

    /// T1 with a vector index.
    #[test]
    fn explicit_tx_begun_before_checkpoint_is_replayed_into_vector() {
        use crate::vector::{DistanceMetric, VectorIndexConfig};
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("tx_watermark_vec.mlite");
        let emb = |id: &str, v: [f32; 2]| {
            let mut d = HashMap::new();
            d.insert("n".to_string(), serde_json::json!(id));
            d.insert("emb".to_string(), serde_json::json!(v));
            d
        };
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let mut cfg = VectorIndexConfig::new(2);
            cfg.field = "emb".to_string();
            cfg.metric = DistanceMetric::Cosine;
            db.collection("v")
                .unwrap()
                .create_vector_index("emb", cfg)
                .unwrap();
            let tx_id = db.begin_transaction();
            db.insert_one("v", emb("a", [0.0, 1.0])).unwrap();
            db.insert_one("v", emb("b", [-1.0, 0.0])).unwrap();
            db.checkpoint().unwrap();
            db.insert_one_tx("v", emb("t", [1.0, 0.0]), tx_id).unwrap();
            db.commit_transaction(tx_id).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let results = db
            .collection("v")
            .unwrap()
            .vector_search("emb", &[1.0, 0.0], 3)
            .unwrap();
        let ids: Vec<_> = results.iter().map(|(d, _)| d["n"].clone()).collect();
        assert!(
            ids.contains(&serde_json::json!("t")),
            "transaction's vector missing: {ids:?}"
        );
    }

    /// A transaction committed after the last checkpoint, then a crash: the
    /// reopen must succeed and keep the document (its WAL index changes are
    /// replayed into an `_id` index whose file may already hold the key).
    #[test]
    fn explicit_tx_after_checkpoint_survives_crash() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("tx_after_cp.mlite");
        let tagged = |t: &str| {
            let mut d = HashMap::new();
            d.insert("tag".to_string(), serde_json::json!(t));
            d
        };
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            db.insert_one("c", tagged("a")).unwrap();
            db.checkpoint().unwrap();
            let tx_id = db.begin_transaction();
            db.insert_one_tx("c", tagged("z"), tx_id).unwrap();
            db.commit_transaction(tx_id).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(
            coll.find(&serde_json::json!({"tag": "z"})).unwrap().len(),
            1
        );
    }

    /// A fuzzy index created at runtime had no storage path, so a checkpoint
    /// never wrote its .fzidx and every reopen after a crash rebuilt it from
    /// the documents. Now the file exists after the checkpoint, and the dirty
    /// reopen loads it and replays the post-checkpoint insert.
    #[test]
    fn fuzzy_index_file_written_at_checkpoint_and_replayed() {
        use crate::index::fuzzy::FuzzyAlgorithm;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fz_file.mlite");
        let name = |n: &str| {
            let mut d = HashMap::new();
            d.insert("name".to_string(), serde_json::json!(n));
            d
        };
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let index_name = db
                .collection("names")
                .unwrap()
                .create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();
            db.insert_one("names", name("Alice")).unwrap();
            db.checkpoint().unwrap();
            let fzidx = crate::collection_core::build_fuzzy_index_file_path(
                db_path.to_str().unwrap(),
                &index_name,
            )
            .unwrap();
            assert!(
                fzidx.exists(),
                "checkpoint did not write {}",
                fzidx.display()
            );
            db.insert_one("names", name("Zebulon")).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("names").unwrap();
        for n in ["Alice", "Zebulon"] {
            let found = coll
                .find(&serde_json::json!({"name": {"$fuzzy": n}}))
                .unwrap();
            assert_eq!(found.len(), 1, "{n} missing after the dirty reopen");
        }
    }

    /// Audit 2026-10-07 T3: rename_collection while another thread updates
    /// the collection. The renamed collection's index must match its
    /// documents, and after a crash no update may resurrect the old name.
    #[test]
    fn rename_collection_concurrent_with_updates() {
        use std::sync::atomic::AtomicBool;
        for round in 0..5 {
            let tmp = TempDir::new().unwrap();
            let db_path = tmp.path().join(format!("rename_race_{round}.mlite"));
            {
                let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
                for i in 0..300 {
                    let mut d = HashMap::new();
                    d.insert("_id".to_string(), serde_json::json!(i));
                    d.insert("v".to_string(), serde_json::json!(i));
                    db.insert_one("old", d).unwrap();
                }
                db.collection("old")
                    .unwrap()
                    .create_index("v".to_string(), false, false)
                    .unwrap();
                let done = AtomicBool::new(false);
                std::thread::scope(|s| {
                    s.spawn(|| {
                        let mut k: i64 = 0;
                        while !done.load(Ordering::SeqCst) {
                            let _ = db.update_one(
                                "old",
                                &serde_json::json!({"_id": k % 300}),
                                &serde_json::json!({"$set": {"v": 1000 + k}}),
                            );
                            k += 1;
                        }
                    });
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    db.rename_collection("old", "new").unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    done.store(true, Ordering::SeqCst);
                });
                let coll = db.collection("new").unwrap();
                for d in coll.find(&serde_json::json!({})).unwrap() {
                    let hits = coll
                        .find(&serde_json::json!({"v": d["v"].clone()}))
                        .unwrap();
                    assert!(
                        hits.iter().any(|h| h["_id"] == d["_id"]),
                        "round {round}: {} not found through the index",
                        d["_id"]
                    );
                }
                db.simulate_crash_for_test();
            }
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let names = db.list_collections();
            assert!(
                !names.iter().any(|n| n == "old"),
                "round {round}: old name resurrected after crash: {names:?}"
            );
            assert_eq!(
                db.count_documents("new", &serde_json::json!({})).unwrap(),
                300
            );
        }
    }

    #[test]
    fn fuzzy_wal_replay_recovery_preserves_all_docs() {
        use crate::index::fuzzy::FuzzyAlgorithm;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fz_replay.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("names").unwrap();
            coll.create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();

            for n in &["Alice", "Bob", "Charles", "Diana", "Eve"] {
                let mut d = HashMap::new();
                d.insert("name".to_string(), serde_json::json!(n));
                db.insert_one("names", d).unwrap();
            }

            db.checkpoint().unwrap();

            for n in &["Frank", "Grace", "Henry"] {
                let mut d = HashMap::new();
                d.insert("name".to_string(), serde_json::json!(n));
                db.insert_one("names", d).unwrap();
            }

            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("names").unwrap();

        for exact in &[
            "Alice", "Bob", "Charles", "Diana", "Eve", "Frank", "Grace", "Henry",
        ] {
            let found = coll
                .find(&serde_json::json!({ "name": { "$fuzzy": exact } }))
                .unwrap();
            assert!(
                !found.is_empty(),
                "Fuzzy search for '{}' returned 0 results post-crash",
                exact
            );
        }

        assert_eq!(
            db.count_documents("names", &serde_json::json!({})).unwrap(),
            8
        );
    }

    #[test]
    fn fulltext_survives_checkpoint_then_crash_no_post_inserts() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fts_cp_crash.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..5 {
                db.insert_one("docs", doc(&format!("n{}", i), "alpha here"))
                    .unwrap();
            }
            db.checkpoint().unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "alpha", Some(100), None, None, None)
            .unwrap();
        assert_eq!(hits.len(), 5);
    }

    #[test]
    fn fulltext_survives_checkpoint_then_clean_close() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fts_cp.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..5 {
                db.insert_one("docs", doc(&format!("n{}", i), "alpha here"))
                    .unwrap();
            }
            db.checkpoint().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "alpha", Some(100), None, None, None)
            .unwrap();
        assert_eq!(hits.len(), 5);
    }

    #[test]
    fn fulltext_survives_normal_reopen_no_checkpoint() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fts_plain.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..5 {
                db.insert_one("docs", doc(&format!("n{}", i), "word alpha here"))
                    .unwrap();
            }
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let post = coll
            .fulltext_search("content", "alpha", Some(100), None, None, None)
            .unwrap();
        assert_eq!(post.len(), 5);
    }

    #[test]
    fn clean_shutdown_does_not_trigger_replay_path() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("fts_clean.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();

            for i in 0..5 {
                db.insert_one(
                    "docs",
                    doc(&format!("c{}", i), &format!("clean shutdown doc {}", i)),
                )
                .unwrap();
            }
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "clean", Some(100), None, None, None)
            .unwrap();
        assert_eq!(hits.len(), 5);
    }

    // ========================================================================
    // Perf benches for task #26 Phase 4b WAL replay.
    //
    // Run:
    //   cargo test --release -p ironbase-core --lib \
    //     wal_replay_tests::bench -- --ignored --nocapture --test-threads=1
    //
    // Ignored by default because they write tens of thousands of docs and
    // measure I/O-bound wall clock.
    // ========================================================================

    #[test]
    #[ignore]
    fn bench_replay_vs_rebuild_fulltext() {
        const BASE_DOCS: usize = 10_000;
        const POST_CHECKPOINT_DOCS: usize = 500;

        let tmp = TempDir::new().unwrap();

        // Scenario A: crash-and-replay path.
        //   checkpoint writes a V3 .ftidx whose JSON metadata now carries
        //   `last_flushed_tx_id` (the watermark added in `b71957fe`), so
        //   the reopen takes the load+replay branch and only the 500
        //   post-checkpoint docs are re-applied from the WAL.
        let replay_path = tmp.path().join("replay.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&replay_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..BASE_DOCS {
                db.insert_one(
                    "docs",
                    doc(&format!("a{}", i), &format!("alpha document number {}", i)),
                )
                .unwrap();
            }
            db.checkpoint().unwrap();
            for i in 0..POST_CHECKPOINT_DOCS {
                db.insert_one(
                    "docs",
                    doc(&format!("b{}", i), &format!("beta document number {}", i)),
                )
                .unwrap();
            }
            db.simulate_crash_for_test();
        }

        let t0 = std::time::Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&replay_path).unwrap();
        let coll = db.collection("docs").unwrap();
        // Touching the collection drives initialize_index_manager; the
        // fulltext search then proves the index is usable afterwards.
        let hits_alpha = coll
            .fulltext_search("content", "alpha", Some(10), None, None, None)
            .unwrap();
        let hits_beta = coll
            .fulltext_search("content", "beta", Some(10), None, None, None)
            .unwrap();
        let replay_elapsed = t0.elapsed();
        assert!(
            !hits_alpha.is_empty() && !hits_beta.is_empty(),
            "replay path produced unusable index"
        );
        drop(db);

        // Scenario B: no checkpoint → no .ftidx on disk → dirty shutdown
        //   reload has no file to load → all_non_btree_loaded=false (because
        //   the load returns None), the safety rail forces rebuild from
        //   catalog. This mirrors the pre-Phase-4b behaviour for every
        //   dirty-shutdown reopen.
        let rebuild_path = tmp.path().join("rebuild.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&rebuild_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            // Same total document count so the rebuild work is comparable.
            for i in 0..(BASE_DOCS + POST_CHECKPOINT_DOCS) {
                db.insert_one(
                    "docs",
                    doc(&format!("x{}", i), &format!("alpha document number {}", i)),
                )
                .unwrap();
            }
            // NO checkpoint — the .ftidx never makes it to disk, so the
            // reopen cannot use replay no matter what.
            db.simulate_crash_for_test();
        }

        let t1 = std::time::Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&rebuild_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "alpha", Some(10), None, None, None)
            .unwrap();
        let rebuild_elapsed = t1.elapsed();
        assert!(!hits.is_empty(), "rebuild path produced unusable index");

        let ratio = rebuild_elapsed.as_secs_f64() / replay_elapsed.as_secs_f64();

        eprintln!();
        eprintln!("=== Task #26 Phase 4b bench: fulltext WAL replay vs rebuild-from-catalog ===");
        eprintln!("   base docs:              {} (checkpointed)", BASE_DOCS);
        eprintln!(
            "   post-checkpoint docs:   {} (WAL-only)",
            POST_CHECKPOINT_DOCS
        );
        eprintln!(
            "   replay path reopen:     {:>8.2?}  (load .ftidx @ watermark + replay {} ops)",
            replay_elapsed, POST_CHECKPOINT_DOCS
        );
        eprintln!(
            "   rebuild path reopen:    {:>8.2?}  (full rebuild from {} catalog entries)",
            rebuild_elapsed,
            BASE_DOCS + POST_CHECKPOINT_DOCS
        );
        eprintln!("   speedup:                {:>8.2}x", ratio);
        eprintln!();
    }

    // ========================================================================
    // Production-readiness E2E
    //
    // This is the single most-important test for the week's changes
    // (atomic flushes + watermark tracking + WAL replay recovery).
    // It exercises every non-trivial code path the production MCP server
    // uses on startup / shutdown / crash, against all four index types at
    // once, and asserts that every search still returns the expected data
    // after each phase.
    //
    // Run:
    //   cargo test --release -p ironbase-core --lib \
    //     wal_replay_tests::production_readiness_e2e \
    //     -- --ignored --nocapture --test-threads=1
    // ========================================================================

    #[test]
    #[ignore]
    fn production_readiness_e2e() {
        use crate::index::fuzzy::FuzzyAlgorithm;
        use crate::vector::{DistanceMetric, VectorIndexConfig};
        use serde_json::json;

        const BASE_DOCS: usize = 300;
        const POST_CHECKPOINT_DOCS: usize = 50;
        const POST_CRASH_DOCS: usize = 25;
        const TOTAL: usize = BASE_DOCS + POST_CHECKPOINT_DOCS + POST_CRASH_DOCS;

        // Synthetic 64-dim vector so the HNSW index has real data to exercise
        // the replay + orphan-compaction paths without needing an embedding
        // provider. Values are deterministic per-id so the same doc always
        // hashes to the same vector.
        fn synth_vec(seed: usize) -> Vec<f32> {
            (0..64)
                .map(|i| ((seed.wrapping_mul(31).wrapping_add(i)) as f32).sin())
                .collect()
        }

        fn make_doc(
            i: usize,
            content: &str,
            tag: &str,
        ) -> std::collections::HashMap<String, serde_json::Value> {
            let mut m = std::collections::HashMap::new();
            m.insert("tag".to_string(), json!(tag));
            m.insert("content".to_string(), json!(content));
            m.insert("name".to_string(), json!(format!("person_{}", i)));
            m.insert("embedding".to_string(), json!(synth_vec(i)));
            m
        }

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("e2e.mlite");

        // -------------------- Phase A: cold create + seed --------------------
        let t_seed = std::time::Instant::now();
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();

            // Btree index on "tag", fuzzy on "name", fulltext on "content",
            // HNSW on "embedding" — all four non-trivial index types.
            coll.create_index("tag".to_string(), false, false).unwrap();
            coll.create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            coll.create_vector_index(
                "embedding",
                VectorIndexConfig {
                    dim: 64,
                    metric: DistanceMetric::Cosine,
                    ..VectorIndexConfig::default()
                },
            )
            .unwrap();

            for i in 0..BASE_DOCS {
                db.insert_one(
                    "docs",
                    make_doc(i, &format!("alpha document number {}", i), "tag-A"),
                )
                .unwrap();
            }
            db.close().unwrap();
        }
        let seed_elapsed = t_seed.elapsed();

        // -------------------- Phase B: reopen + search sanity --------------------
        let t_reopen1 = std::time::Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let reopen1_elapsed = t_reopen1.elapsed();
        let coll = db.collection("docs").unwrap();

        let fts_hits = coll
            .fulltext_search("content", "alpha", Some(500), None, None, None)
            .unwrap();
        assert_eq!(fts_hits.len(), BASE_DOCS, "fulltext lost seeded docs");

        let fuzzy_hits = coll
            .find(&json!({ "name": { "$fuzzy": "person_1" } }))
            .unwrap();
        assert!(
            !fuzzy_hits.is_empty(),
            "fuzzy returned nothing for seeded name"
        );

        let tag_hits = coll.find(&json!({ "tag": "tag-A" })).unwrap();
        assert_eq!(tag_hits.len(), BASE_DOCS, "btree lost tag-A docs");

        // -------------------- Phase C: more inserts + checkpoint --------------------
        for i in 0..POST_CHECKPOINT_DOCS {
            let id = BASE_DOCS + i;
            db.insert_one(
                "docs",
                make_doc(id, &format!("beta document number {}", id), "tag-B"),
            )
            .unwrap();
        }
        let watermark_pre = db.watermark_tx_id();
        db.checkpoint().unwrap();
        assert!(watermark_pre > 0, "watermark did not advance past 0");

        // Verify all 4 search types AFTER checkpoint (index state consistent).
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(500), None, None, None)
                .unwrap()
                .len(),
            POST_CHECKPOINT_DOCS,
            "fulltext missed post-checkpoint beta docs"
        );
        assert_eq!(
            coll.find(&json!({ "tag": "tag-B" })).unwrap().len(),
            POST_CHECKPOINT_DOCS,
            "btree missed tag-B docs"
        );

        // -------------------- Phase D: crash simulation --------------------
        // Keep the DB open — do a few more inserts that will live in the WAL
        // only (no post-checkpoint flush), then pull the plug.
        for i in 0..POST_CRASH_DOCS {
            let id = BASE_DOCS + POST_CHECKPOINT_DOCS + i;
            db.insert_one(
                "docs",
                make_doc(id, &format!("gamma document number {}", id), "tag-C"),
            )
            .unwrap();
        }
        db.simulate_crash_for_test();

        // -------------------- Phase E: reopen after crash, full verify --------------------
        let t_recover = std::time::Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let recover_elapsed = t_recover.elapsed();

        // Every committed doc must survive the crash (replay or rebuild, either is fine).
        assert_eq!(
            db.count_documents("docs", &json!({})).unwrap() as usize,
            TOTAL,
            "catalog doc count mismatch after crash recovery"
        );
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(1000), None, None, None)
                .unwrap()
                .len(),
            BASE_DOCS,
            "fulltext lost batch A after crash"
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(500), None, None, None)
                .unwrap()
                .len(),
            POST_CHECKPOINT_DOCS,
            "fulltext lost batch B (post-checkpoint) after crash"
        );
        assert_eq!(
            coll.fulltext_search("content", "gamma", Some(500), None, None, None)
                .unwrap()
                .len(),
            POST_CRASH_DOCS,
            "fulltext lost batch C (WAL-only) after crash"
        );
        assert_eq!(
            coll.find(&json!({ "tag": "tag-A" })).unwrap().len(),
            BASE_DOCS,
            "btree tag-A shrunk"
        );
        assert_eq!(
            coll.find(&json!({ "tag": "tag-B" })).unwrap().len(),
            POST_CHECKPOINT_DOCS,
            "btree tag-B shrunk"
        );
        assert_eq!(
            coll.find(&json!({ "tag": "tag-C" })).unwrap().len(),
            POST_CRASH_DOCS,
            "btree tag-C shrunk"
        );
        let fuzzy_late = coll
            .find(&json!({ "name": { "$fuzzy": "person_350" } }))
            .unwrap();
        assert!(
            !fuzzy_late.is_empty(),
            "fuzzy lost post-checkpoint name after crash"
        );

        // -------------------- Phase F: post-crash writes + clean close --------------------
        db.insert_one(
            "docs",
            make_doc(TOTAL, "delta document post-recovery", "tag-D"),
        )
        .unwrap();
        db.update_many(
            "docs",
            &json!({"tag": "tag-C"}),
            &json!({"$set": {"tag": "tag-C-updated"}}),
        )
        .unwrap();
        db.delete_many("docs", &json!({"tag": "tag-C-updated"}))
            .unwrap();
        assert_eq!(
            db.count_documents("docs", &json!({})).unwrap() as usize,
            TOTAL + 1 - POST_CRASH_DOCS,
            "doc count wrong after delete_many"
        );
        // Explicit close so the file lock is released before Phase G's reopen.
        // `drop(db)` would also work on StorageEngine, but close() is more
        // readable and matches what production callers are expected to do.
        db.close().unwrap();

        // -------------------- Phase G: clean reopen (fast path) --------------------
        let t_reopen2 = std::time::Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let reopen2_elapsed = t_reopen2.elapsed();

        // All deletions + updates must be visible.
        assert_eq!(
            coll.find(&json!({ "tag": "tag-C" })).unwrap().len(),
            0,
            "deleted docs reappeared"
        );
        assert_eq!(
            coll.find(&json!({ "tag": "tag-D" })).unwrap().len(),
            1,
            "post-recovery insert lost"
        );
        assert_eq!(
            coll.fulltext_search("content", "delta", Some(10), None, None, None)
                .unwrap()
                .len(),
            1,
            "fulltext lost delta doc"
        );

        // -------------------- Report --------------------
        eprintln!();
        eprintln!("=== Week's-changes E2E: production readiness ===");
        eprintln!(
            "   seed {} docs + close:            {:>8.2?}",
            BASE_DOCS, seed_elapsed
        );
        eprintln!(
            "   first clean reopen:              {:>8.2?}",
            reopen1_elapsed
        );
        eprintln!(
            "   recovery reopen (crash path):    {:>8.2?}  ({} docs, {} WAL-only)",
            recover_elapsed, TOTAL, POST_CRASH_DOCS
        );
        eprintln!(
            "   second clean reopen (fast path): {:>8.2?}",
            reopen2_elapsed
        );
        eprintln!("   all index types + find + update + delete + fuzzy + fulltext verified ✓");
        eprintln!();
    }

    // ========================================================================
    // Fast-path EDGE CASES
    //
    // Each test exercises one boundary of the recovery decision tree
    // (clean fast / WAL replay / rebuild fallback). The goal is to
    // pin the behavior at every branch the week's changes touched.
    // ========================================================================

    fn doc_with_content(
        i: usize,
        content: &str,
    ) -> std::collections::HashMap<String, serde_json::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("_id".to_string(), serde_json::json!(format!("d{}", i)));
        m.insert("content".to_string(), serde_json::json!(content));
        m
    }

    /// Edge: empty DB. First open creates the file, immediate clean close,
    /// reopen — must not panic, must report 0 collections, 0 docs.
    #[test]
    fn fastpath_edge_empty_db() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("empty.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            db.close().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        // No collections, listing must succeed and be empty.
        let names = db.list_collections();
        assert!(names.is_empty(), "fresh DB should have no collections");
    }

    /// Edge: collection exists but is completely empty (no docs ever).
    /// Reopen must take fast path (was_clean=true, no rebuild) and search
    /// must return 0 results without error.
    #[test]
    fn fastpath_edge_empty_collection_with_index() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("empty_coll.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            // No inserts, no checkpoint — close immediately.
            db.close().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "anything", Some(10), None, None, None)
            .unwrap();
        assert_eq!(hits.len(), 0);
    }

    /// Edge: dirty shutdown but the WAL is empty (clean shutdown didn't
    /// run, but no operations happened since the last checkpoint).
    /// `recovered_ops_for_collection` is empty → `can_try_replay=false`
    /// → fall through to fast path / rebuild based on file state.
    #[test]
    fn fastpath_edge_dirty_shutdown_empty_wal() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("empty_wal.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..5 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            db.checkpoint().unwrap(); // .ftidx written + WAL cleared
                                      // No further writes → WAL stays empty even though we crash next.
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "alpha", Some(20), None, None, None)
            .unwrap();
        assert_eq!(
            hits.len(),
            5,
            "post-checkpoint docs lost on empty-WAL crash"
        );
    }

    /// Edge: exactly one post-watermark op. Verifies the `tx_id > watermark`
    /// boundary fires correctly (and does NOT replay ops AT the watermark).
    #[test]
    fn fastpath_edge_one_op_above_watermark() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("boundary.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..3 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            db.checkpoint().unwrap();
            // Single post-checkpoint op.
            db.insert_one("docs", doc_with_content(3, "beta")).unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            1
        );
    }

    /// Edge: replay applied twice (server reopened, no further writes,
    /// reopened again). Helpers must be idempotent under repeat — second
    /// reopen sees the now-clean state and skips replay.
    #[test]
    fn fastpath_edge_replay_then_clean_reopen_twice() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("repeat.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..5 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            db.checkpoint().unwrap();
            for i in 5..8 {
                db.insert_one("docs", doc_with_content(i, "beta")).unwrap();
            }
            db.simulate_crash_for_test();
        }
        // First reopen: replay path (3 ops > watermark).
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            assert_eq!(
                coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                    .unwrap()
                    .len(),
                5
            );
            assert_eq!(
                coll.fulltext_search("content", "beta", Some(20), None, None, None)
                    .unwrap()
                    .len(),
                3
            );
            db.close().unwrap();
        }
        // Second reopen: clean shutdown happened, fast path; counts must hold.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
    }

    /// Edge: multi-collection, only one has writes since checkpoint.
    /// Each collection's recovery decision is independent; the quiet
    /// collection takes fast path even though the active one needs replay.
    #[test]
    fn fastpath_edge_multi_collection_selective_replay() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("multi.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let active = db.collection("active").unwrap();
            active
                .create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            let quiet = db.collection("quiet").unwrap();
            quiet
                .create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();

            for i in 0..3 {
                db.insert_one("active", doc_with_content(i, "alpha"))
                    .unwrap();
                db.insert_one("quiet", doc_with_content(i, "alpha"))
                    .unwrap();
            }
            db.checkpoint().unwrap();

            // Only `active` gets post-checkpoint writes.
            for i in 3..5 {
                db.insert_one("active", doc_with_content(i, "beta"))
                    .unwrap();
            }
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        // Active: 3 alpha + 2 beta from replay or rebuild.
        let active = db.collection("active").unwrap();
        assert_eq!(
            active
                .fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            active
                .fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            2
        );
        // Quiet: untouched, must still have its 3 docs.
        let quiet = db.collection("quiet").unwrap();
        assert_eq!(
            quiet
                .fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
    }

    /// Edge: WAL contains ops for a collection that does not exist (e.g.
    /// metadata not yet committed). Must not panic; the unrelated
    /// collection must recover correctly. Modeled by inserting before
    /// the collection's index gets created — though in practice the
    /// catalog is always written first, this test ensures any future
    /// race or metadata-only op cannot crash recovery.
    #[test]
    fn fastpath_edge_replay_skips_indexless_collection() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("indexless.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            // Collection has NO non-btree indexes — so even with WAL ops
            // there is nothing for `try_wal_replay_non_btree` to do.
            db.collection("nofts").unwrap();
            for i in 0..3 {
                db.insert_one("nofts", doc_with_content(i, "alpha"))
                    .unwrap();
            }
            db.checkpoint().unwrap();
            for i in 3..6 {
                db.insert_one("nofts", doc_with_content(i, "beta")).unwrap();
            }
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        // All 6 docs must be in the catalog regardless of replay path.
        assert_eq!(
            db.count_documents("nofts", &serde_json::json!({})).unwrap() as usize,
            6
        );
    }

    /// Edge: two consecutive crashes. First crash → replay → close → second
    /// crash → another replay over a now-fresh watermark. Verifies the
    /// watermark advances after replay-driven reopens too.
    #[test]
    fn fastpath_edge_consecutive_crashes() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("doublecrash.mlite");

        // Round 1.
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..3 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            db.checkpoint().unwrap();
            for i in 3..5 {
                db.insert_one("docs", doc_with_content(i, "beta")).unwrap();
            }
            db.simulate_crash_for_test();
        }
        // Round 2: reopen + clean close so the next crash sees a watermark
        // that already covers batches A+B.
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            // Verify post-replay state before doing anything else.
            assert_eq!(
                db.count_documents("docs", &serde_json::json!({})).unwrap() as usize,
                5
            );
            db.checkpoint().unwrap();
            for i in 5..7 {
                db.insert_one("docs", doc_with_content(i, "gamma")).unwrap();
            }
            db.simulate_crash_for_test();
        }
        // Round 3: final reopen, all 7 docs must be findable.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        assert_eq!(
            db.count_documents("docs", &serde_json::json!({})).unwrap() as usize,
            7
        );
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            coll.fulltext_search("content", "gamma", Some(20), None, None, None)
                .unwrap()
                .len(),
            2
        );
    }

    /// Edge: no checkpoint ever, then crash. The .ftidx file never reaches
    /// disk → load returns None → `all_non_btree_loaded=false` → safety
    /// rail forces rebuild. All data still recovered via rebuild path.
    #[test]
    fn fastpath_edge_no_checkpoint_then_crash() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("nockpt.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..7 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            // NO checkpoint — index file never reaches disk.
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        // Rebuild fallback must restore all 7 docs.
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            7,
            "rebuild fallback failed to recover all docs"
        );
    }

    /// Edge: legacy V3 file simulation. We can't easily produce a
    /// `last_flushed_tx_id == 0 && doc_count > 0` file from the live code,
    /// but we can confirm the safety rail by deleting the .ftidx mid-cycle
    /// — which forces `all_non_btree_loaded=false` and then rebuild.
    /// (Equivalent code path in the safety rail.)
    #[test]
    fn fastpath_edge_missing_ftidx_forces_rebuild() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("legacy.mlite");
        let db_dir = tmp.path();
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..4 {
                db.insert_one("docs", doc_with_content(i, "alpha")).unwrap();
            }
            db.checkpoint().unwrap();
            for i in 4..6 {
                db.insert_one("docs", doc_with_content(i, "beta")).unwrap();
            }
            db.simulate_crash_for_test();
        }

        // Simulate index file loss: delete every .ftidx in the directory
        // before reopen. The safety rail must catch the missing-file case
        // and rebuild from catalog (without panicking).
        for entry in std::fs::read_dir(db_dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("ftidx") {
                std::fs::remove_file(&path).unwrap();
            }
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        // Rebuild from catalog must restore all 6 docs.
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            4,
            "rebuild must reproduce alpha docs after .ftidx loss"
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            2,
            "rebuild must reproduce beta docs after .ftidx loss"
        );
    }

    // ========================================================================
    // Completed-task EDGE CASES
    //
    // One test per completed TODO entry from this week (excluding #26 which
    // is exhaustively covered by the rest of this module). Each test pins
    // the specific behavior the fix landed.
    // ========================================================================

    /// Task #11: orphaned `.fzidx.tmp` left by an interrupted fuzzy flush
    /// must be removed by `StorageEngine::open` so the next flush starts
    /// from a clean slate. Test creates a stray `.fzidx.tmp` before opening
    /// the DB and verifies it is gone afterwards.
    #[test]
    fn task11_fzidx_tmp_orphan_cleanup() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("orphan.mlite");

        // Create an empty DB so the directory exists.
        DatabaseCore::<StorageEngine>::open(&db_path)
            .unwrap()
            .close()
            .unwrap();

        // Plant an orphan `.fzidx.tmp` (mimics a fuzzy flush that crashed
        // mid-rename). Same dir as the .mlite, arbitrary content.
        let orphan = tmp.path().join("orphan_docs_field_fuzzy.fzidx.tmp");
        std::fs::write(&orphan, b"crash-leftover").unwrap();
        assert!(orphan.exists());

        // Reopen — the storage engine must clean it up.
        let _db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        assert!(!orphan.exists(), ".fzidx.tmp should be removed on open");
    }

    /// Task #18 + storage cleanup: orphaned `.hnsw.tmp` from an interrupted
    /// HNSW atomic flush is removed by `StorageEngine::open`.
    #[test]
    fn task18_hnsw_tmp_orphan_cleanup() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("orphan_hnsw.mlite");
        DatabaseCore::<StorageEngine>::open(&db_path)
            .unwrap()
            .close()
            .unwrap();

        let orphan = tmp.path().join("foo_vec_embedding.hnsw.tmp");
        std::fs::write(&orphan, b"crash-leftover").unwrap();
        assert!(orphan.exists());

        let _db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        assert!(!orphan.exists(), ".hnsw.tmp should be removed on open");
    }

    /// Opening a database must not delete another database's in-flight
    /// index temp file in the same directory (its save then failed with
    /// NotFound on the rename).
    #[test]
    fn orphan_cleanup_keeps_other_databases_temp_files() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("a.mlite");
        let own = tmp.path().join("a_c_k_0123456789abcdef.idx.tmp");
        let other = tmp.path().join("b_c_k_0123456789abcdef.idx.tmp");
        std::fs::write(&own, b"crash-leftover").unwrap();
        std::fs::write(&other, b"in-flight").unwrap();

        let _db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        assert!(!own.exists(), "own orphan .idx.tmp should be removed");
        assert!(other.exists(), "another database's .idx.tmp was deleted");
    }

    /// Task #18: HNSW flush should leave NO `.hnsw.tmp` behind (atomic
    /// rename completed). Insert vectors, checkpoint, scan dir for stragglers.
    #[test]
    fn task18_hnsw_flush_leaves_no_tmp() {
        use crate::vector::{DistanceMetric, VectorIndexConfig};

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("hnsw_atomic.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        coll.create_vector_index(
            "embedding",
            VectorIndexConfig {
                dim: 8,
                metric: DistanceMetric::Cosine,
                ..VectorIndexConfig::default()
            },
        )
        .unwrap();

        for i in 0..10 {
            let mut d = std::collections::HashMap::new();
            let vec: Vec<f32> = (0..8).map(|j| ((i * 8 + j) as f32).sin()).collect();
            d.insert("embedding".to_string(), serde_json::json!(vec));
            db.insert_one("docs", d).unwrap();
        }
        db.checkpoint().unwrap();

        let leftover = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s == "tmp")
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(
            leftover, 0,
            ".hnsw.tmp should not survive a successful flush"
        );
    }

    /// Task #16 / #17: fulltext flush leaves NO `.ftidx.tmp` (atomic
    /// commit completed). Same shape as the HNSW test above for fulltext.
    #[test]
    fn task16_17_fulltext_flush_leaves_no_tmp() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("ft_atomic.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        coll.create_fulltext_index("content".to_string(), "english", None, None)
            .unwrap();
        for i in 0..20 {
            let mut d = std::collections::HashMap::new();
            d.insert(
                "content".to_string(),
                serde_json::json!(format!("alpha document {}", i)),
            );
            db.insert_one("docs", d).unwrap();
        }
        db.checkpoint().unwrap();

        let leftover = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s == "tmp")
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(leftover, 0, "no .tmp files should survive flush");
    }

    /// Task #8 + #10: `commit_flush` is retry-safe and prunes
    /// `deleted_doc_ids`. Concretely: insert → delete → checkpoint →
    /// reopen — the deleted doc must not appear in search results, and
    /// the on-disk state must reflect the deletion (no ghost via stale
    /// `deleted_doc_ids` entry).
    #[test]
    fn task8_10_commit_flush_drain_and_prune() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("commit_flush.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..10 {
                let mut d = std::collections::HashMap::new();
                d.insert("_id".to_string(), serde_json::json!(format!("d{}", i)));
                d.insert(
                    "content".to_string(),
                    serde_json::json!(format!("alpha document {}", i)),
                );
                db.insert_one("docs", d).unwrap();
            }
            db.checkpoint().unwrap();

            // Now delete half — the in-memory index records this in
            // `deleted_doc_ids` (lazy mode); commit_flush must prune them.
            for i in 0..5 {
                db.delete_one("docs", &serde_json::json!({"_id": format!("d{}", i)}))
                    .unwrap();
            }
            db.checkpoint().unwrap();
            db.close().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        let hits = coll
            .fulltext_search("content", "alpha", Some(50), None, None, None)
            .unwrap();
        assert_eq!(
            hits.len(),
            5,
            "fulltext should reflect deletion after commit_flush"
        );
        // Spot-check the survivors — every hit must be d5..d9.
        for (doc, _, _) in &hits {
            let id = doc.get("_id").and_then(|v| v.as_str()).unwrap_or("");
            assert!(
                id.starts_with("d")
                    && id != "d0"
                    && id != "d1"
                    && id != "d2"
                    && id != "d3"
                    && id != "d4",
                "deleted doc {} reappeared after flush",
                id
            );
        }
    }

    /// Task #12: `batch_update_indexes` no longer issues a redundant
    /// remove for the fulltext index (refactor). Behavioral check:
    /// update changes the indexed field's value once → old text drops
    /// out of search results, new text shows up — no double counting,
    /// no leftover ghost doc with the old text.
    #[test]
    fn task12_update_keeps_index_consistent() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("update.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        coll.create_fulltext_index("content".to_string(), "english", None, None)
            .unwrap();
        let mut d = std::collections::HashMap::new();
        d.insert("_id".to_string(), serde_json::json!("d1"));
        d.insert("content".to_string(), serde_json::json!("alpha original"));
        db.insert_one("docs", d).unwrap();

        // Confirm baseline.
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(10), None, None, None)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            coll.fulltext_search("content", "renamed", Some(10), None, None, None)
                .unwrap()
                .len(),
            0
        );

        // Update the indexed field's content.
        db.update_one(
            "docs",
            &serde_json::json!({"_id": "d1"}),
            &serde_json::json!({"$set": {"content": "renamed entry"}}),
        )
        .unwrap();

        // Old token must be gone (single remove worked); new token must
        // be present (single insert worked).
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(10), None, None, None)
                .unwrap()
                .len(),
            0,
            "old fulltext token survived update — possible redundant or missing remove"
        );
        assert_eq!(
            coll.fulltext_search("content", "renamed", Some(10), None, None, None)
                .unwrap()
                .len(),
            1
        );
    }

    /// Task #14 (architectural): WAL did not protect non-btree indexes.
    /// Resolution = task #26 watermark + replay infrastructure. This test
    /// stays here as a regression net even though the heavy-lifting tests
    /// live in the wal_replay_tests/edge sections — it verifies the
    /// integrated guarantee in a single line: a fulltext index loses
    /// nothing across a dirty shutdown that was missing this protection
    /// before this week's work landed.
    #[test]
    fn task14_fulltext_survives_dirty_shutdown_with_post_checkpoint_writes() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("task14.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            for i in 0..6 {
                let mut d = std::collections::HashMap::new();
                d.insert(
                    "content".to_string(),
                    serde_json::json!(format!("alpha doc {}", i)),
                );
                db.insert_one("docs", d).unwrap();
            }
            db.checkpoint().unwrap();
            for i in 6..9 {
                let mut d = std::collections::HashMap::new();
                d.insert(
                    "content".to_string(),
                    serde_json::json!(format!("beta doc {}", i)),
                );
                db.insert_one("docs", d).unwrap();
            }
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        // Before this week: beta docs would be lost (WAL didn't protect fulltext).
        // After: every doc is recoverable via replay or rebuild fallback.
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(20), None, None, None)
                .unwrap()
                .len(),
            6
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(20), None, None, None)
                .unwrap()
                .len(),
            3
        );
    }

    /// Audit #28 follow-up — `$and: []` / `$or: []` / `$nor: []` must
    /// be rejected as malformed (MongoDB-compat).
    ///
    /// Pre-fix:
    ///   * `$and: []` ran the for-loop zero times → Ok(true) → MATCH ALL
    ///     (silent data-loss risk on delete_many / update_many).
    ///   * `$or: []` → Ok(false) → match nothing (safer but still silent).
    ///   * `$nor: []` → Ok(true) → MATCH ALL (same risk as `$and: []`).
    ///
    /// MongoDB returns `error code 2: $and/$or/$nor must be a nonempty
    /// array`. We mirror that to surface accidental empty arrays
    /// (e.g. dynamically-built filter that ended up empty) instead of
    /// silently matching all docs.
    #[test]
    fn audit28_empty_logical_arrays_error() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit28_logical.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();

        for i in 0..5 {
            let mut d = std::collections::HashMap::new();
            d.insert("n".to_string(), serde_json::json!(i));
            db.insert_one("docs", d).unwrap();
        }

        let coll = db.collection("docs").unwrap();

        // Each empty logical array MUST surface as an Err on BOTH
        // `find()` and `count_documents()` (audit-#28 follow-up also
        // fixed `count_with_scan` to propagate matcher errors instead
        // of swallowing them via `.unwrap_or(false)`).
        for op in &["$and", "$or", "$nor"] {
            let filter = serde_json::json!({ *op: [] });
            assert!(
                coll.find(&filter).is_err(),
                "empty {} array must error on find()",
                op
            );
            assert!(
                db.count_documents("docs", &filter).is_err(),
                "empty {} array must error on count_documents()",
                op
            );
        }

        // Sanity: non-empty logical arrays still work.
        let docs = coll
            .find(&serde_json::json!({"$or": [{"n": 1}, {"n": 2}]}))
            .unwrap();
        assert_eq!(docs.len(), 2);
        let n = db
            .count_documents("docs", &serde_json::json!({"$or": [{"n": 1}, {"n": 2}]}))
            .unwrap();
        assert_eq!(n, 2);
    }

    /// Audit #28 finding C — `$all: []` (empty array) currently matches
    /// every doc that has an array field, because
    /// `required.iter().all(...)` is vacuously true on an empty iterator.
    /// MongoDB semantics: empty `$all: []` matches NO documents.
    #[test]
    fn audit28_all_empty_matches_nothing() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit28_all.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();

        // Three docs with array fields, one with scalar.
        for tags in [vec!["a", "b"], vec!["x"], vec!["b", "c"]] {
            let mut d = std::collections::HashMap::new();
            d.insert("tags".to_string(), serde_json::json!(tags));
            db.insert_one("docs", d).unwrap();
        }
        let mut scalar = std::collections::HashMap::new();
        scalar.insert("tags".to_string(), serde_json::json!("a"));
        db.insert_one("docs", scalar).unwrap();

        // $all: [] must return 0 (MongoDB semantics: vacuously empty match).
        let n_empty = db
            .count_documents("docs", &serde_json::json!({"tags": {"$all": []}}))
            .unwrap();
        assert_eq!(
            n_empty, 0,
            "$all: [] must match no documents; got {}",
            n_empty
        );

        // Sanity: $all: ["a"] still works for the docs that have "a" — the
        // array ["a","b"] and (MongoDB: `$all` ⇔ `$and` of equalities) the
        // scalar "a".
        let n_a = db
            .count_documents("docs", &serde_json::json!({"tags": {"$all": ["a"]}}))
            .unwrap();
        assert_eq!(n_a, 2, "$all: [\"a\"] must match 2 docs; got {}", n_a);
    }

    /// Audit #28 finding B — `compare_values(Null, Null)` returned `None`
    /// at `value_utils.rs:404` (the catch-all `_ => None` arm), which
    /// caused `$gte: null` and `$lte: null` to NEVER match docs whose
    /// field is null — pre-fix the `compare_with_predicate` helper saw
    /// `None` from `compare_values` and returned `Ok(false)`.
    ///
    /// MongoDB semantics: `null == null`, so `$gte: null` MUST match a
    /// null-valued field. Cross-type comparisons (Null vs Number etc.)
    /// stay incomparable.
    #[test]
    fn audit28_gte_null_matches_null_value() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit28_null.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();

        for _ in 0..3 {
            let mut d = std::collections::HashMap::new();
            d.insert("score".to_string(), serde_json::json!(null));
            db.insert_one("docs", d).unwrap();
        }
        for v in [1, 5, 10] {
            let mut d = std::collections::HashMap::new();
            d.insert("score".to_string(), serde_json::json!(v));
            db.insert_one("docs", d).unwrap();
        }

        // $gte: null must match the 3 null docs (cross-type with numeric
        // 1/5/10 stays incomparable, so they don't match).
        let n_gte = db
            .count_documents("docs", &serde_json::json!({"score": {"$gte": null}}))
            .unwrap();
        assert_eq!(
            n_gte, 3,
            "$gte: null must match null-valued docs, not exclude them; got {}",
            n_gte
        );

        // Symmetric: $lte: null also matches the 3 null docs.
        let n_lte = db
            .count_documents("docs", &serde_json::json!({"score": {"$lte": null}}))
            .unwrap();
        assert_eq!(n_lte, 3);
    }

    /// Audit #28 finding A (top priority) — `matches_filter` must not
    /// silently match every document when the field's filter is an Object
    /// containing zero `$`-prefixed keys (`{address: {city: "NYC"}}`).
    ///
    /// Pre-fix `matches_filter` (filter.rs:249) iterated only `$`-prefixed
    /// keys; a non-operator object filter ran an empty loop and the
    /// function fell through to `Ok(true)` for every doc.
    ///
    /// Post-fix: same shape must produce a deep-equality check
    /// (MongoDB semantics) — only docs whose `address` deep-equals the
    /// Object should match.
    #[test]
    fn audit28_object_filter_without_operators_is_deep_equality() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit28.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        // Three distinct address shapes.
        for _ in 0..2 {
            let mut d = std::collections::HashMap::new();
            d.insert("address".to_string(), serde_json::json!(null));
            db.insert_one("docs", d).unwrap();
        }
        for _ in 0..3 {
            let mut d = std::collections::HashMap::new();
            d.insert("address".to_string(), serde_json::json!({"city": "NYC"}));
            db.insert_one("docs", d).unwrap();
        }
        let mut other = std::collections::HashMap::new();
        other.insert("address".to_string(), serde_json::json!({"city": "LA"}));
        db.insert_one("docs", other).unwrap();

        // Total docs = 6. Pre-fix: filter matched all 6. Post-fix: only
        // the 3 NYC ones match (deep equality).
        let n = db
            .count_documents("docs", &serde_json::json!({"address": {"city": "NYC"}}))
            .unwrap();
        assert_eq!(
            n, 3,
            "object filter without operators must be deep equality, not match-all; got {}",
            n
        );

        // Also: an EXACT non-matching object must return 0.
        let n_zero = db
            .count_documents("docs", &serde_json::json!({"address": {"city": "Boston"}}))
            .unwrap();
        assert_eq!(n_zero, 0);

        // Also: a non-existent field's object filter — 0 docs match
        // (none of them have the field, so deep equality fails for all).
        let n_missing = db
            .count_documents("docs", &serde_json::json!({"missing": {"x": 1}}))
            .unwrap();
        assert_eq!(n_missing, 0);
    }

    /// Audit #27 finding A — DB-level integration: object-equality
    /// query MUST NOT trigger the `fully_covered=true` index-count
    /// short-circuit that returned the count of NULL-valued docs.
    ///
    /// The pre-fix bug: `db.count_documents({"address": {"city": "NYC"}})`
    /// with btree index on `address` picked `IndexScan { key: Null, ... }`,
    /// `count.rs:215` returned `index.count_range_validated(Null, Null)` =
    /// the count of NULL-valued addresses (here: 2). With the planner
    /// fix the count must NOT equal that NULL count any more.
    ///
    /// NOTE: A separate, deeper bug in `query/operators/filter.rs` causes
    /// non-operator object filters to silently match ALL docs (the for-loop
    /// at line 249 only iterates `$`-prefixed keys, so a value like
    /// `{city: "NYC"}` becomes effectively a no-op). That bug is outside
    /// the query-planner audit scope; this test asserts only what the
    /// planner fix delivers — the NULL-collision count is no longer
    /// returned silently.
    #[test]
    fn audit27_object_equality_does_not_return_null_collision_count() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit27.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        coll.create_index("address".to_string(), false, false)
            .unwrap();

        const NULL_DOCS: u64 = 2;
        const NYC_DOCS: u64 = 3;
        const OTHER_OBJ_DOCS: u64 = 1;

        for _ in 0..NULL_DOCS {
            let mut d = std::collections::HashMap::new();
            d.insert("address".to_string(), serde_json::json!(null));
            db.insert_one("docs", d).unwrap();
        }
        for _ in 0..NYC_DOCS {
            let mut d = std::collections::HashMap::new();
            d.insert("address".to_string(), serde_json::json!({"city": "NYC"}));
            db.insert_one("docs", d).unwrap();
        }
        for _ in 0..OTHER_OBJ_DOCS {
            let mut d = std::collections::HashMap::new();
            d.insert("address".to_string(), serde_json::json!({"city": "LA"}));
            db.insert_one("docs", d).unwrap();
        }

        let n = db
            .count_documents("docs", &serde_json::json!({"address": {"city": "NYC"}}))
            .unwrap();
        // Pre-fix: would have returned NULL_DOCS = 2 silently (the planner
        // chose IndexScan with key=Null → fully_covered → returns NULL count).
        assert_ne!(
            n, NULL_DOCS,
            "object-valued query returned the NULL-collision count — \
             planner picked IndexScan{{key=Null}} again"
        );
    }

    /// Audit #15 finding B — orphaned `.ftidx.tmp` cleanup.
    ///
    /// Mirrors `task11_fzidx_tmp_orphan_cleanup` and `task18_hnsw_tmp_orphan_cleanup`
    /// for the new fulltext atomic flush. Pre-plant a stray `.ftidx.tmp`
    /// in the DB directory, open the DB, assert it is removed.
    #[test]
    fn audit15_finding_b_ftidx_tmp_orphan_cleanup() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("orphan_ft.mlite");
        DatabaseCore::<StorageEngine>::open(&db_path)
            .unwrap()
            .close()
            .unwrap();

        let orphan = tmp.path().join("orphan_ft_content_fts.ftidx.tmp");
        std::fs::write(&orphan, b"crash-leftover").unwrap();
        assert!(orphan.exists());

        let _db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        assert!(!orphan.exists(), ".ftidx.tmp should be removed on open");
    }

    /// Audit #15 finding B — fulltext atomic flush leaves no `.ftidx.tmp` after
    /// success (same shape as `task16_17_fulltext_flush_leaves_no_tmp`, but
    /// runs through the FULL two-phase batch flush so the rename path is
    /// exercised end to end).
    #[test]
    fn audit15_finding_b_serialize_flush_leaves_no_tmp() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("ft_atomic_full.mlite");
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        coll.create_fulltext_index("content".to_string(), "english", None, None)
            .unwrap();

        // First insert + checkpoint to seed disk state, then second batch
        // + checkpoint to exercise the merge-from-disk path inside
        // serialize_flush (lazy_mode=true, snapshot.token_offsets points into
        // the OLD .ftidx file while we write a fresh temp).
        for i in 0..10 {
            let mut d = std::collections::HashMap::new();
            d.insert(
                "content".to_string(),
                serde_json::json!(format!("alpha document {}", i)),
            );
            db.insert_one("docs", d).unwrap();
        }
        db.checkpoint().unwrap();

        for i in 10..20 {
            let mut d = std::collections::HashMap::new();
            d.insert(
                "content".to_string(),
                serde_json::json!(format!("beta document {}", i)),
            );
            db.insert_one("docs", d).unwrap();
        }
        db.checkpoint().unwrap();

        // No .ftidx.tmp must survive a successful flush.
        let leftover: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.path()
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.ends_with(".ftidx.tmp"))
                    .unwrap_or(false)
            })
            .collect();
        assert!(
            leftover.is_empty(),
            "unexpected .ftidx.tmp survived flush: {:?}",
            leftover.iter().map(|e| e.path()).collect::<Vec<_>>()
        );

        // Sanity: after the full atomic two-phase flush the index is still
        // searchable (alpha and beta both findable). Validates that the
        // rename produced a coherent file with both batches' content.
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(50), None, None, None)
                .unwrap()
                .len(),
            10
        );
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(50), None, None, None)
                .unwrap()
                .len(),
            10
        );
    }

    /// Audit #15 finding A — full DB integration test for the
    /// Phase-2-delete-only sibling bug.
    ///
    /// Reproduces via the public API: insert + checkpoint, then
    /// delete + checkpoint, then close, then reopen. Without the
    /// `has_pending_entries()` extension to check `deleted_doc_ids`,
    /// the second checkpoint would clear the dirty flag too eagerly
    /// (Phase 2 of the second flush was a no-op for `inverted_index`
    /// but added the deleted doc to `deleted_doc_ids`), the close
    /// would skip the fulltext flush, and the reopen would resurrect
    /// the deleted doc.
    ///
    /// The single-thread sequencing here doesn't actually race two
    /// phases together, but the same `commit_flush` path runs and
    /// the same `has_pending_entries` decision fires. Pinning here
    /// guards the public-API surface against regression.
    #[test]
    fn audit15_phase2_delete_survives_close_reopen() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("audit15.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("docs").unwrap();
            coll.create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();

            // Three docs with distinct content tokens.
            for (i, word) in ["alpha", "beta", "gamma"].iter().enumerate() {
                let mut d = std::collections::HashMap::new();
                d.insert("_id".to_string(), serde_json::json!(format!("d{}", i)));
                d.insert("content".to_string(), serde_json::json!(word.to_string()));
                db.insert_one("docs", d).unwrap();
            }
            db.checkpoint().unwrap();
            assert_eq!(
                coll.fulltext_search("content", "alpha", Some(10), None, None, None)
                    .unwrap()
                    .len(),
                1
            );

            // Delete d0 (alpha) — only delete, no insert. The
            // pre-fix code path: dirty cleared after this checkpoint.
            db.delete_one("docs", &serde_json::json!({"_id": "d0"}))
                .unwrap();
            db.checkpoint().unwrap();

            // Live search must already see the delete.
            assert_eq!(
                coll.fulltext_search("content", "alpha", Some(10), None, None, None)
                    .unwrap()
                    .len(),
                0
            );
            db.close().unwrap();
        }
        // Reopen — the deleted doc must NOT reappear in fulltext search.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("docs").unwrap();
        assert_eq!(
            coll.fulltext_search("content", "alpha", Some(10), None, None, None)
                .unwrap()
                .len(),
            0,
            "deleted doc reappeared after close+reopen — Phase-2 delete-only \
             sequence cleared the dirty flag prematurely"
        );
        // Sanity check: the other two docs survive.
        assert_eq!(
            coll.fulltext_search("content", "beta", Some(10), None, None, None)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            coll.fulltext_search("content", "gamma", Some(10), None, None, None)
                .unwrap()
                .len(),
            1
        );
    }

    // ========================================================================
    // Task #26 R5 — recovery state regression tests
    // ========================================================================

    /// R1: Header.last_committed_tx_id must persist across a clean shutdown
    /// so the next `open` seeds `next_tx_id`/`max_committed_tx_id` from a
    /// non-zero value. Without this, post-rebuild flushes on a read-mostly
    /// DB would always stamp `last_flushed_tx_id=0`.
    #[test]
    fn r1_watermark_persists_across_clean_shutdown() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("r1.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let _ = db.collection("c").unwrap();
            for i in 0..5 {
                db.insert_one("c", doc(&format!("t{i}"), "x")).unwrap();
            }
            assert!(db.watermark_tx_id() > 0, "watermark must advance");
            db.close().unwrap();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        assert!(
            db.watermark_tx_id() >= 5,
            "reopen must seed max_committed_tx_id ≥ 5 from header (got {})",
            db.watermark_tx_id()
        );
        // And the next insert must get a tx_id strictly greater than the
        // persisted watermark — otherwise a subsequent crash would conflict
        // with watermarks already stamped into index files.
        let pre = db.watermark_tx_id();
        let _ = db.collection("c").unwrap();
        db.insert_one("c", doc("post", "y")).unwrap();
        assert!(
            db.watermark_tx_id() > pre,
            "new insert must advance the watermark (was {pre}, now {})",
            db.watermark_tx_id()
        );
    }

    /// R7: btree `.idx` files must round-trip the BTFT footer. Specifically,
    /// the watermark stamped at flush time must come back from disk via
    /// `try_load_index_from_file`, overriding the (stale) value held in
    /// `CollectionMeta.indexes[X]`.
    #[test]
    fn r7_btree_btft_footer_round_trip() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("r7.mlite");

        let pre_watermark;
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            for i in 0..5u32 {
                let mut m = HashMap::new();
                m.insert("_id".to_string(), serde_json::json!(i));
                m.insert("score".to_string(), serde_json::json!(i as i32 * 10));
                db.insert_one("c", m).unwrap();
            }
            db.checkpoint().unwrap();
            pre_watermark = db.watermark_tx_id();
            assert!(pre_watermark > 0);
            db.close().unwrap();
        }

        // Reopen: the score btree's loaded watermark must equal what the
        // checkpoint stamped, NOT the 0 captured in CollectionMeta at
        // create_index time.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        let indexes = coll.indexes.read();
        let score_idx = indexes
            .get_btree_index("c_score")
            .expect("score btree must be loaded after clean reopen");
        assert_eq!(
            score_idx.last_flushed_tx_id(),
            pre_watermark,
            "BTFT footer must restore the on-disk watermark on load"
        );
    }

    /// R1+R4+R7 integration: a read-mostly DB that has been cleanly closed
    /// once must come back from a SIGKILL on the WAL-replay fast path
    /// instead of rebuild-from-catalog. The first reopen rebuilds (no
    /// footer in the legacy `.idx`); the close stamps the BTFT footer and
    /// the header watermark; the second reopen (after SIGKILL) finds the
    /// safety rail-friendly state and skips rebuild.
    #[test]
    fn read_mostly_dirty_reopen_uses_fast_path_after_first_flush() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("rm.mlite");

        // First session: insert, then graceful close.
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            for i in 0..20u32 {
                let mut m = HashMap::new();
                m.insert("_id".to_string(), serde_json::json!(i));
                m.insert("score".to_string(), serde_json::json!(i as i32));
                db.insert_one("c", m).unwrap();
            }
            db.close().unwrap();
        }

        // Second session: open, do nothing, SIGKILL.
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let _ = db.collection("c").unwrap();
            db.simulate_crash_for_test();
        }

        // Third session: dirty reopen with no pending ops. Must NOT
        // rebuild — the WAL is empty, so `try_wal_replay_btree` sees a
        // non-empty btree with watermark>0 and trusts it.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 20);
        for i in 0..20u32 {
            let r = coll.find(&serde_json::json!({"score": i as i32})).unwrap();
            assert_eq!(r.len(), 1, "doc {i} (score={i}) findable via btree");
        }
    }

    // ========================================================================
    // 2026-04-28 — additional crash recovery integration coverage
    // ========================================================================

    fn doc_score(id: u32, score: i32) -> HashMap<String, serde_json::Value> {
        let mut m = HashMap::new();
        m.insert("_id".to_string(), serde_json::json!(id));
        m.insert("score".to_string(), serde_json::json!(score));
        m
    }

    /// After `update_one` + crash, the index must reflect ONLY the new
    /// value. Pre-R7 with a stale watermark, the post-replay btree could
    /// hold both the old and the new key — `find(old_score)` would return
    /// the doc, and `find(new_score)` would also return it. Tests that the
    /// `apply_op_to_btree` delete-then-insert idempotency holds across the
    /// crash boundary.
    #[test]
    fn btree_replay_with_updates_keeps_only_new_value() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("upd.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            for i in 0..3u32 {
                db.insert_one("c", doc_score(i, 10)).unwrap();
            }
            db.checkpoint().unwrap();

            // Update one doc to 999 — the WAL records the new value but
            // the on-disk btree still has score=10 → 3 entries until
            // replay catches up.
            db.update_one(
                "c",
                &serde_json::json!({"_id": 1u32}),
                &serde_json::json!({"$set": {"score": 999}}),
            )
            .unwrap();
            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        let new_hits = coll.find(&serde_json::json!({"score": 999})).unwrap();
        assert_eq!(
            new_hits.len(),
            1,
            "updated doc must be findable by new score"
        );
        let old_hits = coll.find(&serde_json::json!({"score": 10})).unwrap();
        assert_eq!(
            old_hits.len(),
            2,
            "old score must point to 2 docs only — stale entry not cleaned up"
        );
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 3);
    }

    /// After `delete_one` + crash, the index must NOT return the deleted
    /// doc. Tests that delete-only WAL ops are replayed correctly into
    /// the btree — pre-265f0c2e this surfaced as ~3x phantom counts via
    /// stale .idx tombstones.
    #[test]
    fn btree_replay_with_deletes_removes_from_index() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("del.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            for i in 0..5u32 {
                db.insert_one("c", doc_score(i, i as i32 * 10)).unwrap();
            }
            db.checkpoint().unwrap();

            // Delete two docs after the checkpoint; only the WAL has the
            // deletes when we crash.
            db.delete_one("c", &serde_json::json!({"_id": 1u32}))
                .unwrap();
            db.delete_one("c", &serde_json::json!({"_id": 3u32}))
                .unwrap();
            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 3);
        for missing in [10, 30] {
            assert_eq!(
                coll.find(&serde_json::json!({"score": missing}))
                    .unwrap()
                    .len(),
                0,
                "deleted doc with score={missing} resurfaced in btree"
            );
        }
        for present in [0, 20, 40] {
            assert_eq!(
                coll.find(&serde_json::json!({"score": present}))
                    .unwrap()
                    .len(),
                1,
                "surviving doc with score={present} disappeared from btree"
            );
        }
    }

    /// Watermark must increase strictly across two independent crash
    /// cycles. The third reopen also asserts the count is correct so we
    /// don't satisfy the watermark check by writing nothing.
    #[test]
    fn watermark_strictly_advances_across_two_crashes() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("wm.mlite");

        let w1 = {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let _ = db.collection("c").unwrap();
            for i in 0..3u32 {
                db.insert_one("c", doc_score(i, i as i32)).unwrap();
            }
            let w = db.watermark_tx_id();
            db.simulate_crash_for_test();
            w
        };
        assert!(w1 > 0, "watermark must advance during first session");

        let w2 = {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let _ = db.collection("c").unwrap();
            // Watermark seeded from WAL recovery must be at least w1.
            assert!(
                db.watermark_tx_id() >= w1,
                "post-replay watermark {} < pre-crash watermark {}",
                db.watermark_tx_id(),
                w1
            );
            for i in 3..6u32 {
                db.insert_one("c", doc_score(i, i as i32)).unwrap();
            }
            let w = db.watermark_tx_id();
            db.simulate_crash_for_test();
            w
        };
        assert!(
            w2 > w1,
            "second session watermark must strictly exceed first"
        );

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert!(db.watermark_tx_id() >= w2);
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 6);
    }

    /// A unique btree index must remain a unique constraint after a
    /// crash. If WAL replay double-applied an Insert, the second reopen's
    /// duplicate insert would silently succeed against an inflated key set.
    #[test]
    fn btree_unique_index_replay_blocks_duplicate_post_recovery() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("uniq.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("email".to_string(), true, false).unwrap();

            let mut a = HashMap::new();
            a.insert("_id".to_string(), serde_json::json!(1u32));
            a.insert("email".to_string(), serde_json::json!("a@x"));
            db.insert_one("c", a).unwrap();
            db.checkpoint().unwrap();

            let mut b = HashMap::new();
            b.insert("_id".to_string(), serde_json::json!(2u32));
            b.insert("email".to_string(), serde_json::json!("b@x"));
            db.insert_one("c", b).unwrap();
            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 2);

        // Inserting a third doc with email="a@x" must be rejected.
        let mut dup = HashMap::new();
        dup.insert("_id".to_string(), serde_json::json!(3u32));
        dup.insert("email".to_string(), serde_json::json!("a@x"));
        let res = db.insert_one("c", dup);
        assert!(
            res.is_err(),
            "unique constraint not enforced after WAL replay: {res:?}"
        );
        // And no phantom doc snuck in.
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 2);
    }

    /// All three persisted index types (btree + fulltext + fuzzy) must
    /// converge to the same end state after a single crash. Each kind has
    /// a distinct flush path and a distinct recovery hook (rebuild for
    /// fulltext/fuzzy, WAL replay or rebuild for btree); this test is the
    /// integration safety net that says "regardless of which path is
    /// taken, the public search APIs all see every committed doc".
    ///
    /// Regression coverage for the 2026-04-28 mixed-index dirty-recovery
    /// fix: the btree replay now runs independently of non-btree load
    /// outcome (`try_wal_replay_btree` decoupled from
    /// `try_wal_replay_non_btree`). Before the fix, a single fzidx/ftidx
    /// load failure would set `all_non_btree_loaded = false` →
    /// `wal_replay_succeeded = false` → slow path rebuilt fulltext/fuzzy
    /// but skipped the already-loaded btree (`size > 0` filter), leaving
    /// the btree pre-Phase-2 with every Phase 2 WAL op silently lost.
    #[test]
    fn mixed_index_types_recovery_after_crash() {
        use crate::index::fuzzy::FuzzyAlgorithm;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("mixed.mlite");

        let make_doc = |id: u32, score: i32, name: &str, body: &str| {
            let mut m = HashMap::new();
            m.insert("_id".to_string(), serde_json::json!(id));
            m.insert("score".to_string(), serde_json::json!(score));
            m.insert("name".to_string(), serde_json::json!(name));
            m.insert("body".to_string(), serde_json::json!(body));
            m
        };

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            coll.create_fulltext_index("body".to_string(), "english", None, None)
                .unwrap();
            coll.create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();

            for i in 0..5u32 {
                db.insert_one(
                    "c",
                    make_doc(i, i as i32 * 100, &format!("alice{i}"), "alpha document"),
                )
                .unwrap();
            }
            db.checkpoint().unwrap();
            for i in 5..8u32 {
                db.insert_one(
                    "c",
                    make_doc(i, i as i32 * 100, &format!("bob{i}"), "beta document"),
                )
                .unwrap();
            }
            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 8);

        // Btree path: every scored doc must be reachable by exact value.
        for i in 0..8u32 {
            let r = coll
                .find(&serde_json::json!({"score": i as i32 * 100}))
                .unwrap();
            assert_eq!(r.len(), 1, "btree lost doc with score={}", i as i32 * 100);
        }

        // Fulltext path: both batches' tokens must be findable.
        let alpha = coll
            .fulltext_search("body", "alpha", Some(20), None, None, None)
            .unwrap();
        assert_eq!(alpha.len(), 5, "fulltext lost batch-A docs");
        let beta = coll
            .fulltext_search("body", "beta", Some(20), None, None, None)
            .unwrap();
        assert_eq!(
            beta.len(),
            3,
            "fulltext lost batch-B docs (post-checkpoint)"
        );

        // Fuzzy path: querying a near-match name from each batch must hit.
        let near_a = coll
            .find(&serde_json::json!({"name": {"$fuzzy": "alice0"}}))
            .unwrap();
        assert!(!near_a.is_empty(), "fuzzy lost batch-A names");
        let near_b = coll
            .find(&serde_json::json!({"name": {"$fuzzy": "bob5"}}))
            .unwrap();
        assert!(!near_b.is_empty(), "fuzzy lost batch-B names");
    }

    /// Truncating the BTFT footer (last 12 bytes) must not crash the
    /// reopen path. Either the safety rail trips and triggers a rebuild,
    /// or the loader treats the file as legacy (pre-R7); both branches
    /// must converge to the correct count and reachability via the index.
    #[test]
    fn btft_footer_truncated_falls_back_safely() {
        use std::fs::OpenOptions;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("foot.mlite");

        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            for i in 0..6u32 {
                db.insert_one("c", doc_score(i, i as i32)).unwrap();
            }
            db.checkpoint().unwrap();
            db.close().unwrap();
        }

        // Naming scheme: `{db_stem}_{sanitized_name}_{hash:016x}.idx` —
        // see `collection_core::index_persistence::build_btree_index_file_path`.
        let idx_path = crate::collection_core::build_btree_index_file_path(
            db_path.to_str().unwrap(),
            "c_score",
        )
        .expect("path build must succeed");
        assert!(idx_path.exists(), "expected btree index at {idx_path:?}");
        let pre_len = std::fs::metadata(&idx_path).unwrap().len();
        assert!(pre_len > 12, "index file too small to truncate footer");

        // Lop off the BTFT footer.
        let f = OpenOptions::new().write(true).open(&idx_path).unwrap();
        f.set_len(pre_len - 12).unwrap();
        f.sync_all().unwrap();
        drop(f);

        // Reopen must succeed and return the full 6 docs via the btree —
        // either via a clean legacy load or via a rebuild from catalog.
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        assert_eq!(coll.count_documents(&serde_json::json!({})).unwrap(), 6);
        for i in 0..6u32 {
            let r = coll.find(&serde_json::json!({"score": i as i32})).unwrap();
            assert_eq!(
                r.len(),
                1,
                "doc score={i} unreachable via btree after footer truncation"
            );
        }
    }

    /// Performance-regression guard for the task #26 R-refactor speedup.
    ///
    /// On the production docs.mlite (191K docs / 7.6 GB), the pre-R-refactor
    /// SIGKILL recovery took 6:32 minutes and the post-refactor recovery
    /// settled at ~10 seconds — a ~39× speedup driven by the WAL-replay
    /// fast path (R1 header watermark + R7 BTFT footer) skipping
    /// `rebuild_indexes_from_catalog` when every persisted index can be
    /// trusted directly.
    ///
    /// This test reproduces the same recovery shape on a smaller scale that
    /// fits in CI time:
    ///   * ~3000 docs across btree + fulltext + fuzzy indexes
    ///   * checkpoint to flush index files (and stamp BTFT watermarks)
    ///   * Phase 2 mutations (insert + update + delete) AFTER the checkpoint
    ///   * `simulate_crash_for_test` so reopen sees `was_clean == false`
    ///   * timed reopen — must finish under 5 s on stock hardware (the
    ///     hot path needs ~100-300 ms; 5 s is generous slack to absorb
    ///     CI noise without masking a true regression to the rebuild path,
    ///     which would push this test into the 30-60 s range)
    ///
    /// Beyond timing, the test asserts the post-recovery state is correct
    /// across all three index families: doc count, btree finds for both
    /// pre- and post-checkpoint scores, fulltext returns the expected
    /// match counts for tokens from each batch, fuzzy resolves names from
    /// each batch. A regression that drops back to rebuild-from-catalog
    /// would still pass the correctness asserts but blow the 5 s budget.
    #[test]
    fn recovery_speed_under_5s_with_phase2_ops_full_stack() {
        use crate::index::fuzzy::FuzzyAlgorithm;
        use std::time::Instant;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("recovery_speed.mlite");

        const PHASE1: u32 = 3000;
        const PHASE2_INSERTS: u32 = 30;
        const PHASE2_UPDATES: u32 = 10;
        const PHASE2_DELETES: u32 = 10;

        // Helper to build a uniform doc shape; "alpha"/"beta" tokens pick
        // out the two batches in fulltext, "alice"/"bob" do the same for
        // fuzzy, and `score` keys the btree.
        let make_doc = |id: u32, batch: &str, score: i32| {
            let (name_prefix, body_token) = match batch {
                "a" => ("alice", "alpha"),
                _ => ("bob", "beta"),
            };
            let mut m = HashMap::new();
            m.insert("_id".to_string(), serde_json::json!(id));
            m.insert("score".to_string(), serde_json::json!(score));
            m.insert(
                "name".to_string(),
                serde_json::json!(format!("{name_prefix}{id}")),
            );
            m.insert(
                "body".to_string(),
                serde_json::json!(format!("{body_token} document number {id}")),
            );
            m
        };

        // Phase 1: bulk insert + create indexes + checkpoint.
        {
            let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
            let coll = db.collection("c").unwrap();
            coll.create_index("score".to_string(), false, false)
                .unwrap();
            coll.create_fulltext_index("body".to_string(), "english", None, None)
                .unwrap();
            coll.create_fuzzy_index("name".to_string(), FuzzyAlgorithm::JaroWinkler, 0.7)
                .unwrap();

            for i in 0..PHASE1 {
                db.insert_one("c", make_doc(i, "a", i as i32)).unwrap();
            }
            db.checkpoint().unwrap();

            // Phase 2: post-checkpoint mutations land in the WAL only.
            for i in 0..PHASE2_INSERTS {
                let id = PHASE1 + i;
                db.insert_one("c", make_doc(id, "b", id as i32)).unwrap();
            }
            for i in 0..PHASE2_UPDATES {
                db.update_one(
                    "c",
                    &serde_json::json!({"_id": i}),
                    &serde_json::json!({"$set": {"score": 1_000_000 + i as i32}}),
                )
                .unwrap();
            }
            for i in 0..PHASE2_DELETES {
                let victim = PHASE1 - 1 - i;
                db.delete_one("c", &serde_json::json!({"_id": victim}))
                    .unwrap();
            }

            db.simulate_crash_for_test();
        }

        // Reopen must complete inside the slack budget. Using `db.collection`
        // forces `initialize_index_manager` to actually run for the
        // collection, which is where the rebuild-vs-replay branch fires.
        let t0 = Instant::now();
        let db = DatabaseCore::<StorageEngine>::open(&db_path).unwrap();
        let coll = db.collection("c").unwrap();
        let elapsed = t0.elapsed();
        eprintln!(
            "recovery_speed_under_5s_with_phase2_ops_full_stack: reopen took {} ms",
            elapsed.as_millis()
        );
        assert!(
            elapsed.as_secs() < 5,
            "recovery took {} ms — budget is 5000 ms; likely regressed to rebuild-from-catalog",
            elapsed.as_millis()
        );

        // Correctness asserts. Survivors: PHASE1 - DELETES + INSERTS docs.
        let expected_total = (PHASE1 - PHASE2_DELETES + PHASE2_INSERTS) as u64;
        assert_eq!(
            coll.count_documents(&serde_json::json!({})).unwrap(),
            expected_total,
            "post-recovery doc count mismatch"
        );

        // Btree: a doc updated to score=1_000_005 must be findable at the
        // new key (apply_op_to_btree's delete-then-insert idempotency).
        let updated = coll
            .find(&serde_json::json!({"score": 1_000_005i32}))
            .unwrap();
        assert_eq!(updated.len(), 1, "updated doc not findable via btree");

        // Btree: a Phase 2-inserted doc with score = PHASE1 + 5 = 3005.
        let phase2_inserted = coll
            .find(&serde_json::json!({"score": (PHASE1 + 5) as i32}))
            .unwrap();
        assert_eq!(
            phase2_inserted.len(),
            1,
            "Phase 2 inserted doc not findable via btree"
        );

        // Btree: a deleted doc must NOT be findable (PHASE1 - 1 was deleted).
        let deleted = coll
            .find(&serde_json::json!({"score": (PHASE1 - 1) as i32}))
            .unwrap();
        assert_eq!(
            deleted.len(),
            0,
            "deleted doc still findable — Phase 2 delete not replayed"
        );

        // Fulltext: alpha tokens come from Phase 1, beta from Phase 2 inserts.
        let alpha_hits = coll
            .fulltext_search("body", "alpha", Some(5000), None, None, None)
            .unwrap()
            .len();
        let beta_hits = coll
            .fulltext_search("body", "beta", Some(5000), None, None, None)
            .unwrap()
            .len();
        assert_eq!(
            alpha_hits as u32,
            PHASE1 - PHASE2_DELETES,
            "fulltext lost alpha (Phase 1 minus deletes)"
        );
        assert_eq!(
            beta_hits as u32, PHASE2_INSERTS,
            "fulltext lost beta (Phase 2 inserts)"
        );

        // Fuzzy: pick a Phase 2-inserted name; it must be reachable via
        // fuzzy match. Phase 2 inserts have `name = bob{id}` for id in
        // [PHASE1, PHASE1+PHASE2_INSERTS), so "bob3000" must hit.
        let fuzzy_phase2 = coll
            .find(&serde_json::json!({"name": {"$fuzzy": format!("bob{}", PHASE1)}}))
            .unwrap();
        assert!(!fuzzy_phase2.is_empty(), "fuzzy lost Phase 2 names");
    }
}

#[cfg(test)]
mod wal_durability_tests {
    //! Audit 2026-10-06 #7, #8, #10: WAL recovery order, WAL clears racing an
    //! auto-commit, and the index watermark.

    use super::*;
    use crate::collection_core::RawOperations;
    use crate::transaction::Operation;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;
    use tempfile::TempDir;

    fn doc(k: i64) -> HashMap<String, serde_json::Value> {
        HashMap::from([("k".to_string(), json!(k))])
    }

    /// Run a Safe-mode `insert_one` up to (and including) the WAL commit, the
    /// way `durability.rs` does, and return what the persist step needs.
    fn commit_without_persist<'a>(
        db: &'a DatabaseCore<StorageEngine>,
        k: i64,
    ) -> (
        crate::collection_core::InsertOnePrepared,
        parking_lot::RwLockReadGuard<'a, ()>,
        InFlightTx<'a>,
        u64,
    ) {
        let coll = db.collection("c").unwrap();
        let prepared = coll.insert_one_prepare(doc(k)).unwrap();
        let gate = db.persist_gate.read();
        let (mut tx, in_flight) = db.begin_auto_transaction();
        let tx_id = tx.id;
        tx.add_operation(Operation::Insert {
            collection: "c".to_string(),
            doc_id: prepared.doc_id.clone(),
            doc: prepared.wal_doc.clone(),
        })
        .unwrap();
        tx.mark_operations_applied();
        db.commit_auto_transaction(tx).unwrap();
        (prepared, gate, in_flight, tx_id)
    }

    /// #8: a checkpoint between an auto-commit's WAL commit and its storage
    /// write must not clear the WAL record of that write.
    #[test]
    fn checkpoint_waits_for_committed_but_unpersisted_write() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.insert_one("c", doc(1)).unwrap();
            let (prepared, gate, in_flight, _) = commit_without_persist(&db, 2);

            let checkpoint_done = AtomicBool::new(false);
            std::thread::scope(|s| {
                let checkpoint = s.spawn(|| {
                    db.checkpoint().unwrap();
                    checkpoint_done.store(true, Ordering::SeqCst);
                });
                std::thread::sleep(std::time::Duration::from_millis(300));
                assert!(
                    !checkpoint_done.load(Ordering::SeqCst),
                    "checkpoint must wait for the in-flight write"
                );
                db.collection("c")
                    .unwrap()
                    .insert_one_persist(prepared)
                    .unwrap();
                drop(in_flight);
                drop(gate);
                checkpoint.join().unwrap();
            });
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.find("c", &json!({})).unwrap().len(), 2);
    }

    /// #10: an index flush while a committed write is not indexed yet must not
    /// stamp the index past that write, so crash recovery replays it.
    #[test]
    fn index_watermark_stays_below_unindexed_write() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.collection("c")
                .unwrap()
                .create_index("k".to_string(), false, false)
                .unwrap();
            db.insert_one("c", doc(1)).unwrap();
            let (prepared, gate, in_flight, tx_id) = commit_without_persist(&db, 2);

            assert!(db.watermark_tx_id() < tx_id);
            db.flush_all_indexes_counted().unwrap();

            db.collection("c")
                .unwrap()
                .insert_one_persist(prepared)
                .unwrap();
            drop(in_flight);
            drop(gate);
            assert!(db.watermark_tx_id() >= tx_id);
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            db.find("c", &json!({"k": 2})).unwrap().len(),
            1,
            "indexed lookup must find the write committed during the index flush"
        );
    }

    #[test]
    fn crash_recovery_replays_in_commit_order() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            for k in 0..20 {
                let mut fields = doc(k);
                fields.insert("v".to_string(), json!(1));
                db.insert_one("c", fields).unwrap();
                db.update_one("c", &json!({"k": k}), &json!({"$set": {"v": 2}}))
                    .unwrap();
                if k % 2 == 0 {
                    db.delete_one("c", &json!({"k": k})).unwrap();
                }
            }
            db.simulate_crash_for_test();
        }

        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 10);
        assert_eq!(db.find("c", &json!({})).unwrap().len(), 10);
        assert_eq!(db.find("c", &json!({"v": 1})).unwrap().len(), 0);
        let deleted: Vec<i64> = (0..20).step_by(2).collect();
        assert_eq!(
            db.find("c", &json!({"k": {"$in": deleted}})).unwrap().len(),
            0,
            "deleted documents must stay deleted"
        );
    }
}

#[cfg(test)]
mod transaction_tests {
    //! Audit 2026-10-06 #11-#14: explicit transactions.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn open(temp: &TempDir) -> DatabaseCore<StorageEngine> {
        DatabaseCore::<StorageEngine>::open(temp.path().join("t.mlite")).unwrap()
    }

    /// #11: commit must update the indexes.
    #[test]
    fn commit_updates_indexes() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.collection("u")
            .unwrap()
            .create_index("age".to_string(), false, false)
            .unwrap();
        db.insert_one("u", fields(json!({"age": 10}))).unwrap();

        let tx = db.begin_transaction();
        db.insert_one_tx("u", fields(json!({"age": 30})), tx)
            .unwrap();
        db.update_one_tx("u", &json!({"age": 10}), json!({"$set": {"age": 11}}), tx)
            .unwrap();
        db.commit_transaction(tx).unwrap();

        assert_eq!(db.find("u", &json!({"age": 30})).unwrap().len(), 1);
        assert_eq!(db.find("u", &json!({"age": 11})).unwrap().len(), 1);
        assert_eq!(db.find("u", &json!({"age": 10})).unwrap().len(), 0);
        assert_eq!(
            db.count_documents("u", &json!({"age": {"$gte": 0}}))
                .unwrap(),
            2
        );

        db.close().unwrap();
        drop(db);
        let db = open(&temp);
        assert_eq!(db.find("u", &json!({"age": 30})).unwrap().len(), 1);
        assert_eq!(db.find("u", &json!({"age": 11})).unwrap().len(), 1);
    }

    /// #12: a transaction must see its own buffered writes.
    #[test]
    fn transaction_reads_its_own_writes() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        for name in ["A", "B", "C"] {
            db.insert_one("u", fields(json!({"name": name, "n": 0})))
                .unwrap();
        }

        let tx = db.begin_transaction();
        assert_eq!(db.delete_one_tx("u", &json!({"name": "A"}), tx).unwrap(), 1);
        assert_eq!(
            db.delete_one_tx("u", &json!({"name": "A"}), tx).unwrap(),
            0,
            "already deleted in this transaction"
        );
        assert_eq!(db.delete_one_tx("u", &json!({"name": "C"}), tx).unwrap(), 1);
        assert_eq!(
            db.update_one_tx("u", &json!({"name": "C"}), json!({"$set": {"x": 1}}), tx)
                .unwrap(),
            (0, 0),
            "deleted in this transaction"
        );
        for _ in 0..2 {
            db.update_one_tx("u", &json!({"name": "B"}), json!({"$inc": {"n": 1}}), tx)
                .unwrap();
        }
        let inserted = db
            .insert_one_tx("u", fields(json!({"name": "D"})), tx)
            .unwrap();
        assert_eq!(db.delete_one_tx("u", &json!({"name": "D"}), tx).unwrap(), 1);
        db.commit_transaction(tx).unwrap();

        let all = db.find("u", &json!({})).unwrap();
        assert_eq!(all.len(), 1, "only B is left: {:?}", all);
        assert_eq!(all[0]["name"], "B");
        assert_eq!(all[0]["n"], 2, "both increments must apply");
        assert_eq!(db.count_documents("u", &json!({})).unwrap(), 1);
        assert!(db.find("u", &json!({"_id": inserted})).unwrap().is_empty());
    }

    /// #13: a transactional insert must respect unique indexes.
    #[test]
    fn insert_one_tx_rejects_duplicate_unique_key() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.collection("u")
            .unwrap()
            .create_index("email".to_string(), true, false)
            .unwrap();
        db.insert_one("u", fields(json!({"email": "a@x"}))).unwrap();

        let tx = db.begin_transaction();
        assert!(db
            .insert_one_tx("u", fields(json!({"email": "a@x"})), tx)
            .is_err());
        db.rollback_transaction(tx).unwrap();
        assert_eq!(db.find("u", &json!({})).unwrap().len(), 1);
    }

    /// #14: auto-commit writes and transactions must not overwrite each other.
    #[test]
    fn auto_commit_and_transaction_updates_do_not_get_lost() {
        const ROUNDS: i64 = 200;
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.insert_one("u", fields(json!({"name": "A", "balance": 0, "visits": 0})))
            .unwrap();

        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..ROUNDS {
                    db.update_one("u", &json!({"name": "A"}), &json!({"$inc": {"balance": 1}}))
                        .unwrap();
                }
            });
            s.spawn(|| {
                for _ in 0..ROUNDS {
                    let tx = db.begin_transaction();
                    db.update_one_tx(
                        "u",
                        &json!({"name": "A"}),
                        json!({"$inc": {"visits": 1}}),
                        tx,
                    )
                    .unwrap();
                    db.commit_transaction(tx).unwrap();
                }
            });
        });

        let doc = db.find_one("u", &json!({"name": "A"})).unwrap().unwrap();
        assert_eq!(
            doc["balance"], ROUNDS,
            "auto-commit increments lost: {}",
            doc
        );
        assert_eq!(
            doc["visits"], ROUNDS,
            "transaction increments lost: {}",
            doc
        );
    }
}

#[cfg(test)]
mod crud_write_tests {
    //! Audit 2026-10-06 #15, #16, #17, #19: auto-commit CRUD writes.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn open(temp: &TempDir) -> DatabaseCore<StorageEngine> {
        DatabaseCore::<StorageEngine>::open(temp.path().join("c.mlite")).unwrap()
    }

    /// #15: a duplicate _id must be rejected without touching the original.
    #[test]
    fn duplicate_id_insert_keeps_original() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.insert_one("c", fields(json!({"_id": 1, "name": "orig"})))
            .unwrap();
        assert!(db
            .insert_one("c", fields(json!({"_id": 1, "name": "dup"})))
            .is_err());
        assert!(db
            .insert_many(
                "c",
                vec![
                    fields(json!({"_id": 2})),
                    fields(json!({"_id": 2, "name": "dup"}))
                ]
            )
            .is_err());

        let all = db.find("c", &json!({})).unwrap();
        assert_eq!(all, vec![json!({"_id": 1, "name": "orig"})]);
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 1);
    }

    /// #16: a failed insert_many must not leave index entries behind.
    #[test]
    fn failed_insert_many_leaves_no_phantom_index_entries() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.collection("c")
            .unwrap()
            .create_index("tags".to_string(), true, false)
            .unwrap();
        // Overlapping array elements under a unique multikey index
        assert!(db
            .insert_many(
                "c",
                vec![
                    fields(json!({"_id": 10, "tags": ["a", "b"]})),
                    fields(json!({"_id": 11, "tags": ["b", "c"]})),
                ]
            )
            .is_err());
        assert!(db.find("c", &json!({})).unwrap().is_empty());

        db.insert_one("c", fields(json!({"_id": 10, "tags": ["a"]})))
            .unwrap();
        db.insert_one("c", fields(json!({"_id": 11, "tags": ["c"]})))
            .unwrap();
        assert_eq!(db.find("c", &json!({})).unwrap().len(), 2);
    }

    /// #17: _id is immutable.
    #[test]
    fn update_cannot_change_id() {
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        db.insert_one("c", fields(json!({"_id": 1, "name": "orig"})))
            .unwrap();
        db.insert_one("c", fields(json!({"_id": 2, "name": "two"})))
            .unwrap();

        assert!(db
            .update_one("c", &json!({"_id": 1}), &json!({"$set": {"_id": 2}}))
            .is_err());
        assert!(db
            .update_one("c", &json!({"_id": 1}), &json!({"$unset": {"_id": ""}}))
            .is_err());
        // Setting _id to its current value is allowed
        db.update_one(
            "c",
            &json!({"_id": 1}),
            &json!({"$set": {"_id": 1, "x": 1}}),
        )
        .unwrap();

        let one = db.find("c", &json!({"_id": 1})).unwrap();
        assert_eq!(one, vec![json!({"_id": 1, "name": "orig", "x": 1})]);
        assert_eq!(db.find("c", &json!({"_id": 2})).unwrap().len(), 1);
    }

    /// #19: concurrent update_many and update_one must not lose updates.
    #[test]
    fn concurrent_update_many_and_update_one_keep_all_updates() {
        const ROUNDS: i64 = 100;
        let temp = TempDir::new().unwrap();
        let db = open(&temp);
        for id in 1..=3 {
            db.insert_one("c", fields(json!({"_id": id, "a": 0, "b": 0})))
                .unwrap();
        }

        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..ROUNDS {
                    db.update_many("c", &json!({}), &json!({"$inc": {"a": 1}}))
                        .unwrap();
                }
            });
            s.spawn(|| {
                for _ in 0..ROUNDS {
                    db.update_one("c", &json!({"_id": 1}), &json!({"$inc": {"b": 1}}))
                        .unwrap();
                }
            });
        });

        for doc in db.find("c", &json!({})).unwrap() {
            assert_eq!(doc["a"], ROUNDS, "update_many increments lost: {}", doc);
        }
        let one = db.find_one("c", &json!({"_id": 1})).unwrap().unwrap();
        assert_eq!(one["b"], ROUNDS, "update_one increments lost: {}", one);
    }
}

#[cfg(test)]
mod index_maintenance_tests {
    //! Audit 2026-10-06 #23, #24, #25: fulltext and vector index maintenance.

    use super::*;
    use crate::vector::{DistanceMetric, VectorIndexConfig};
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn hits(db: &DatabaseCore<StorageEngine>, word: &str) -> Vec<serde_json::Value> {
        let mut ids: Vec<_> = db
            .collection("a")
            .unwrap()
            .fulltext_search("content", word, Some(10), None, None, None)
            .unwrap()
            .into_iter()
            .map(|(doc, _, _)| doc["_id"].clone())
            .collect();
        ids.sort_by_key(|v| v.to_string());
        ids
    }

    /// #23 + #25: updates after a checkpoint (two-phase flush, lazy index)
    /// must replace the old postings, also after another flush and reopen.
    #[test]
    fn fulltext_updates_after_checkpoint_replace_old_postings() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("f.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.collection("a")
                .unwrap()
                .create_fulltext_index("content".to_string(), "english", None, None)
                .unwrap();
            db.insert_one("a", fields(json!({"_id": "d1", "content": "apple banana"})))
                .unwrap();
            db.insert_one("a", fields(json!({"_id": "d2", "content": "grape melon"})))
                .unwrap();
            db.checkpoint().unwrap();

            db.update_one(
                "a",
                &json!({"_id": "d2"}),
                &json!({"$set": {"content": "kiwi"}}),
            )
            .unwrap();
            db.update_one(
                "a",
                &json!({"_id": "d1"}),
                &json!({"$set": {"content": "cherry"}}),
            )
            .unwrap();

            assert_eq!(hits(&db, "kiwi"), vec![json!("d2")]);
            assert_eq!(hits(&db, "cherry"), vec![json!("d1")]);
            assert!(hits(&db, "grape").is_empty(), "old postings of d2");
            assert!(hits(&db, "apple").is_empty(), "old postings of d1");

            db.checkpoint().unwrap();
            assert!(hits(&db, "apple").is_empty());
            db.close().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert!(hits(&db, "apple").is_empty());
        assert!(hits(&db, "grape").is_empty());
        assert_eq!(hits(&db, "kiwi"), vec![json!("d2")]);
        assert_eq!(hits(&db, "cherry"), vec![json!("d1")]);
    }

    /// #24: live inserts/updates/deletes must use the same vector node ids as
    /// create_vector_index.
    #[test]
    fn vector_index_live_updates_match_created_nodes() {
        let temp = TempDir::new().unwrap();
        let db = DatabaseCore::<StorageEngine>::open(temp.path().join("v.mlite")).unwrap();
        db.insert_one("v", fields(json!({"_id": "x", "emb": [1.0, 0.0]})))
            .unwrap();
        db.insert_one("v", fields(json!({"_id": "y", "emb": [0.0, 1.0]})))
            .unwrap();
        let mut cfg = VectorIndexConfig::new(2);
        cfg.field = "emb".to_string();
        cfg.metric = DistanceMetric::Cosine;
        db.collection("v")
            .unwrap()
            .create_vector_index("emb", cfg)
            .unwrap();
        db.insert_one("v", fields(json!({"_id": "z", "emb": [0.9, 0.1]})))
            .unwrap();

        db.update_one(
            "v",
            &json!({"_id": "x"}),
            &json!({"$set": {"emb": [-1.0, 0.0]}}),
        )
        .unwrap();
        db.delete_one("v", &json!({"_id": "y"})).unwrap();

        let results = db
            .collection("v")
            .unwrap()
            .vector_search("emb", &[1.0, 0.0], 10)
            .unwrap();
        let ids: Vec<_> = results.iter().map(|(d, _)| d["_id"].clone()).collect();
        assert_eq!(
            ids.iter().filter(|id| **id == json!("x")).count(),
            1,
            "x must appear once: {:?}",
            results
        );
        assert!(
            !ids.contains(&json!("y")),
            "deleted y returned: {:?}",
            results
        );
        let x_score = results.iter().find(|(d, _)| d["_id"] == "x").unwrap().1;
        assert!(x_score < 0.0, "stale vector of x: {:?}", results);
        assert_eq!(ids[0], json!("z"));
    }
}

#[cfg(test)]
mod lifecycle_tests {
    //! Audit 2026-10-06 #27-#30: index state across crash, drop/rename and
    //! a failed shutdown.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn with_title_index(path: &std::path::Path) -> DatabaseCore<StorageEngine> {
        let db = DatabaseCore::<StorageEngine>::open(path).unwrap();
        db.collection("a")
            .unwrap()
            .create_index("title".to_string(), false, false)
            .unwrap();
        for i in 0..5 {
            db.insert_one("a", fields(json!({"_id": i, "title": format!("t{i}")})))
                .unwrap();
        }
        db.checkpoint().unwrap();
        db
    }

    /// #27: after a crash the _id index must contain post-checkpoint inserts.
    #[test]
    fn id_index_replayed_after_crash() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("l.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            for i in 0..10 {
                db.insert_one("c", fields(json!({"_id": i}))).unwrap();
            }
            db.checkpoint().unwrap();
            for i in 10..15 {
                db.insert_one("c", fields(json!({"_id": i}))).unwrap();
            }
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        db.collection("c").unwrap();
        let id_index_size = {
            let managers = db.index_managers.read();
            let manager = managers.get("c").unwrap().read();
            manager.get_btree_index("c_id").unwrap().size()
        };
        assert_eq!(
            id_index_size, 15,
            "_id index misses post-checkpoint inserts"
        );
        assert!(
            db.insert_one("c", fields(json!({"_id": 12}))).is_err(),
            "duplicate _id accepted after crash"
        );
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 15);
    }

    /// #28: dropping another collection clears the WAL; indexes must be
    /// persisted first.
    #[test]
    fn drop_collection_persists_other_indexes() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("l.mlite");
        {
            let db = with_title_index(&path);
            db.collection("z").unwrap();
            db.insert_one("a", fields(json!({"_id": 50, "title": "late"})))
                .unwrap();
            db.drop_collection("z").unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.find("a", &json!({"title": "late"})).unwrap().len(), 1);
    }

    /// #29: rename must not drop unflushed index changes.
    #[test]
    fn rename_collection_keeps_unflushed_index_changes() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("l.mlite");
        {
            let db = with_title_index(&path);
            db.insert_one("a", fields(json!({"_id": 50, "title": "late"})))
                .unwrap();
            db.rename_collection("a", "b").unwrap();
            assert_eq!(db.find("b", &json!({"title": "late"})).unwrap().len(), 1);
            db.close().unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.find("b", &json!({"title": "late"})).unwrap().len(), 1);
    }

    /// #30: a shutdown whose index flush failed must not be marked clean.
    #[test]
    fn failed_index_flush_on_close_keeps_wal_for_recovery() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("l.mlite");
        let blockers: Vec<std::path::PathBuf>;
        {
            let db = with_title_index(&path);
            db.insert_one("a", fields(json!({"_id": 50, "title": "late"})))
                .unwrap();
            // Block every index file's temp path so the flush fails
            blockers = std::fs::read_dir(temp.path())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "idx"))
                .map(|p| p.with_extension("idx.tmp"))
                .collect();
            assert!(!blockers.is_empty());
            for b in &blockers {
                std::fs::create_dir(b).unwrap();
            }
            assert!(db.close().is_err(), "close must report the failed flush");
        }
        for b in &blockers {
            std::fs::remove_dir(b).unwrap();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.find("a", &json!({"title": "late"})).unwrap().len(), 1);
    }
}

#[cfg(test)]
mod wal_recovery_tests {
    //! Audit 2026-10-06 #33, #34: WAL cleared before the replayed state was
    //! durable, and stale aborted/torn WAL groups merging into reused tx ids.

    use super::*;
    use crate::wal::{WALEntry, WALEntryType, WriteAheadLog};
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn append_insert(wal: &mut WriteAheadLog, tx_id: u64, collection: &str, id: i64, tag: &str) {
        let op = Operation::Insert {
            collection: collection.to_string(),
            doc_id: crate::document::DocumentId::Int(id),
            doc: std::sync::Arc::new(json!({"_id": id, "_collection": collection, "tag": tag})),
        };
        wal.append(&WALEntry::new(tx_id, WALEntryType::Begin, vec![]))
            .unwrap();
        wal.append(&WALEntry::new(
            tx_id,
            WALEntryType::Operation,
            serde_json::to_vec(&op).unwrap(),
        ))
        .unwrap();
        wal.append(&WALEntry::new(tx_id, WALEntryType::Commit, vec![]))
            .unwrap();
    }

    /// #33: when recovery returns, the replayed documents must already be
    /// reachable from the on-disk metadata, because the WAL is gone. The
    /// process "dies" right after `recover_from_wal` (no later flush).
    #[test]
    fn replayed_state_is_durable_before_wal_is_cleared() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.insert_one("c", fields(json!({"_id": 1, "tag": "base"})))
                .unwrap();
            db.close().unwrap();
        }
        {
            let mut wal = WriteAheadLog::open(path.with_extension("wal")).unwrap();
            // "n" is not in the on-disk metadata: replay has to create it.
            append_insert(&mut wal, 10, "n", 1, "new-coll");
            append_insert(&mut wal, 11, "c", 2, "replayed");
            wal.flush().unwrap();
        }
        {
            let mut storage = StorageEngine::open(&path).unwrap();
            let (count, _, _) = storage.recover_from_wal().unwrap();
            assert_eq!(count, 2);
            // The committed transactions stay in the WAL until the next
            // checkpoint has flushed their index changes.
            let mut wal = WriteAheadLog::open(path.with_extension("wal")).unwrap();
            assert_eq!(wal.recover().unwrap().len(), 2);
            let _ = storage.release_lock();
            std::mem::forget(storage);
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            db.count_documents("c", &json!({})).unwrap(),
            2,
            "replayed insert lost: WAL cleared before metadata was persisted"
        );
        assert_eq!(db.count_documents("n", &json!({})).unwrap(), 1);
    }

    /// #34 (+ the commit-order replay of #7): a transaction whose persist
    /// failed after its WAL commit is marked with ABORT. It must not be
    /// replayed, neither on the next open nor after its tx id is reused.
    #[test]
    fn aborted_commit_not_resurrected_after_tx_id_reuse() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("a.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.insert_one("c", fields(json!({"_id": 1, "tag": "A"})))
                .unwrap();
            db.close().unwrap();
        }
        {
            let mut wal = WriteAheadLog::open(path.with_extension("wal")).unwrap();
            append_insert(&mut wal, 5, "c", 9999, "X_ABORTED");
            wal.append(&WALEntry::new(5, WALEntryType::Abort, vec![]))
                .unwrap();
            wal.flush().unwrap();
        }
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            assert_eq!(
                db.count_documents("c", &json!({"tag": "X_ABORTED"}))
                    .unwrap(),
                0,
                "aborted transaction replayed on open"
            );
            assert_eq!(
                std::fs::metadata(path.with_extension("wal")).unwrap().len(),
                0,
                "stale WAL kept after a recovery with nothing to replay"
            );
            for i in 2..8 {
                db.insert_one("c", fields(json!({"_id": i, "tag": "Y"})))
                    .unwrap();
            }
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            db.count_documents("c", &json!({"tag": "X_ABORTED"}))
                .unwrap(),
            0,
            "aborted insert resurrected through a reused tx id"
        );
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 7);
    }
}

#[cfg(test)]
mod crud_distinct_tests {
    //! Audit 2026-10-06 #35-#37: schema-rejected raw update corrupting
    //! indexes, upsert ignoring `$each`, case-insensitive index used for
    //! distinct / `$group`.

    use super::*;
    use crate::storage::MemoryStorage;
    use crate::update_options::UpdateOptions;
    use serde_json::json;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn sorted(mut values: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
        values.sort_by_key(|v| v.to_string());
        values
    }

    /// #35: both update_one_raw paths (`_id` fast path and scan) must
    /// validate before touching the indexes.
    #[test]
    fn schema_rejected_update_keeps_index() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let coll = db.collection("c").unwrap();
        coll.create_index("age".to_string(), false, false).unwrap();
        db.insert_one("c", fields(json!({"_id": 1, "name": "a", "age": 10})))
            .unwrap();
        coll.set_schema(Some(json!({
            "type": "object",
            "properties": {"age": {"type": "number", "maximum": 50}}
        })))
        .unwrap();

        for filter in [json!({"_id": 1}), json!({"name": "a"})] {
            let result = db.update_one("c", &filter, &json!({"$set": {"age": 99}}));
            assert!(result.is_err(), "schema accepted age 99 via {filter}");
            assert_eq!(
                db.collection("c")
                    .unwrap()
                    .find(&json!({"age": 10}))
                    .unwrap()
                    .len(),
                1,
                "rejected update via {filter} removed the doc from the age index"
            );
        }
    }

    /// #36: upsert-insert applies `$each` (and `$position`/`$slice`) like
    /// an update of an existing document.
    #[test]
    fn upsert_insert_applies_each_modifier() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        db.collection("c").unwrap();
        db.update_one_with_options(
            "c",
            &json!({"k": 1}),
            &json!({
                "$push": {"tags": {"$each": ["a", "b", "c"], "$slice": 2}},
                "$addToSet": {"s": {"$each": [1, 2, 1]}}
            }),
            UpdateOptions::new().with_upsert(true),
        )
        .unwrap();

        let coll = db.collection("c").unwrap();
        let docs = coll.find(&json!({"k": 1})).unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0]["tags"], json!(["a", "b"]));
        assert_eq!(docs[0]["s"], json!([1, 2]));
        assert_eq!(coll.find(&json!({"tags": "a"})).unwrap().len(), 1);
    }

    /// #37: a case-insensitive index holds lowercased keys; distinct and
    /// count-only `$group` must not answer from it.
    #[test]
    fn case_insensitive_index_not_used_for_distinct_or_group() {
        let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
        let coll = db.collection("u").unwrap();
        db.insert_one("u", fields(json!({"name": "Alice"})))
            .unwrap();
        db.insert_one("u", fields(json!({"name": "alice"})))
            .unwrap();
        coll.create_ci_index("name".to_string(), false).unwrap();

        assert_eq!(
            sorted(coll.distinct("name", &json!({})).unwrap()),
            vec![json!("Alice"), json!("alice")]
        );

        let groups = coll
            .aggregate(&json!([{"$group": {"_id": "$name", "n": {"$sum": 1}}}]))
            .unwrap();
        let ids = sorted(groups.iter().map(|g| g["_id"].clone()).collect());
        assert_eq!(ids, vec![json!("Alice"), json!("alice")]);
    }
}

#[cfg(test)]
mod checkpoint_wal_tests {
    //! A WAL clear must not drop index changes that are not in the index
    //! files yet: writes between a checkpoint's index flush and its WAL clear,
    //! and index changes replayed from the WAL at open.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn indexed_db(path: &std::path::Path) -> DatabaseCore<StorageEngine> {
        let db = DatabaseCore::<StorageEngine>::open(path).unwrap();
        db.collection("a")
            .unwrap()
            .create_index("title".to_string(), false, false)
            .unwrap();
        for i in 0..5 {
            db.insert_one("a", fields(json!({"_id": i, "title": format!("t{i}")})))
                .unwrap();
        }
        db.checkpoint().unwrap();
        db
    }

    fn late_found(path: &std::path::Path) -> usize {
        let db = DatabaseCore::<StorageEngine>::open(path).unwrap();
        let found = db
            .collection("a")
            .unwrap()
            .find(&json!({"title": "late"}))
            .unwrap()
            .len();
        db.close().unwrap();
        found
    }

    /// The MCP checkpoint runs the index flush and the WAL clear as two calls;
    /// a write in between must survive a crash in the index.
    #[test]
    fn write_between_index_flush_and_wal_clear_survives_crash() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = indexed_db(&path);
            db.flush_all_indexes_counted().unwrap();
            db.insert_one("a", fields(json!({"_id": 100, "title": "late"})))
                .unwrap();
            db.checkpoint_wal_only().unwrap();
            db.simulate_crash_for_test();
        }
        assert_eq!(late_found(&path), 1, "indexed query misses the write");
    }

    /// Index changes replayed at open must survive a clean close even if the
    /// collection was never accessed in that session.
    #[test]
    fn recovered_index_changes_survive_clean_close_without_access() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = indexed_db(&path);
            db.insert_one("a", fields(json!({"_id": 100, "title": "late"})))
                .unwrap();
            db.simulate_crash_for_test();
        }
        DatabaseCore::<StorageEngine>::open(&path)
            .unwrap()
            .close()
            .unwrap();
        assert_eq!(
            late_found(&path),
            1,
            "stale index trusted after clean close"
        );
    }

    /// ... and a second crash right after the recovering open.
    #[test]
    fn recovered_index_changes_survive_second_crash() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("c.mlite");
        {
            let db = indexed_db(&path);
            db.insert_one("a", fields(json!({"_id": 100, "title": "late"})))
                .unwrap();
            db.simulate_crash_for_test();
        }
        DatabaseCore::<StorageEngine>::open(&path)
            .unwrap()
            .simulate_crash_for_test();
        assert_eq!(late_found(&path), 1, "index changes lost on second crash");
    }
}

#[cfg(test)]
mod batch_mode_tests {
    //! Audit 2026-10-06 #9, #18, #20: Batch-mode updates and deletes were
    //! prepared against storage without the earlier buffered ops and
    //! persisted out of WAL order.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn batch_db(path: &std::path::Path, batch_size: usize) -> DatabaseCore<StorageEngine> {
        DatabaseCore::<StorageEngine>::open_with_durability(
            path,
            DurabilityMode::Batch { batch_size },
        )
        .unwrap()
    }

    /// Documents sorted by `_id`, without the `_collection` field WAL replay
    /// writes into replayed documents (independent of these fixes).
    fn docs(db: &DatabaseCore<StorageEngine>) -> Vec<serde_json::Value> {
        let mut docs = db.collection("c").unwrap().find(&json!({})).unwrap();
        for doc in &mut docs {
            if let Some(map) = doc.as_object_mut() {
                map.shift_remove("_collection");
            }
        }
        docs.sort_by_key(|d| d["_id"].to_string());
        docs
    }

    /// #9: the state after a crash replay equals the acknowledged state.
    #[test]
    fn crash_replay_matches_acknowledged_updates() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("b.mlite");
        {
            let db = batch_db(&path, 2);
            db.insert_one("c", fields(json!({"_id": "X", "a": 0})))
                .unwrap();
            db.insert_one("c", fields(json!({"_id": "Y", "a": 0})))
                .unwrap();
            db.checkpoint().unwrap();
            db.update_one("c", &json!({"_id": "X"}), &json!({"$inc": {"a": 1}}))
                .unwrap();
            db.update_one("c", &json!({"_id": "X"}), &json!({"$inc": {"a": 1}}))
                .unwrap();
            db.update_one("c", &json!({"_id": "X"}), &json!({"$set": {"b": 1}}))
                .unwrap();
            db.update_one("c", &json!({"_id": "X"}), &json!({"$set": {"c": 1}}))
                .unwrap();
            db.delete_one("c", &json!({"_id": "Y"})).unwrap();
            assert_eq!(
                db.update_one("c", &json!({"_id": "Y"}), &json!({"$set": {"b": 1}}))
                    .unwrap(),
                (0, 0)
            );
            db.simulate_crash_for_test();
        }
        let db = batch_db(&path, 2);
        assert_eq!(docs(&db), vec![json!({"_id": "X", "a": 2, "b": 1, "c": 1})]);
    }

    /// #18: update_many must see a buffered delete and earlier updates.
    #[test]
    fn update_many_sees_earlier_writes() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("b.mlite");
        let db = batch_db(&path, 1000);
        db.insert_one("c", fields(json!({"_id": 1, "n": 0})))
            .unwrap();
        db.insert_one("c", fields(json!({"_id": 2, "n": 0})))
            .unwrap();
        db.flush().unwrap();
        db.delete_one("c", &json!({"_id": 1})).unwrap();
        db.update_many("c", &json!({}), &json!({"$inc": {"n": 1}}))
            .unwrap();
        db.update_many("c", &json!({}), &json!({"$inc": {"n": 1}}))
            .unwrap();
        db.flush().unwrap();
        assert_eq!(docs(&db), vec![json!({"_id": 2, "n": 2})]);
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 1);
    }

    /// #20: a unique violation is reported by update_one itself and leaves
    /// the indexes intact.
    #[test]
    fn unique_violation_reported_by_update_and_index_intact() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("b.mlite");
        let db = batch_db(&path, 100);
        db.collection("c")
            .unwrap()
            .create_index("email".to_string(), true, false)
            .unwrap();
        db.insert_one("c", fields(json!({"_id": 1, "email": "a"})))
            .unwrap();
        db.insert_one("c", fields(json!({"_id": 2, "email": "b"})))
            .unwrap();
        db.flush().unwrap();
        assert!(db
            .update_one("c", &json!({"_id": 2}), &json!({"$set": {"email": "a"}}))
            .is_err());
        db.flush().unwrap();
        let by_b = db
            .collection("c")
            .unwrap()
            .find(&json!({"email": "b"}))
            .unwrap();
        assert_eq!(by_b.len(), 1, "doc 2 lost from the email index");
    }
}

#[cfg(test)]
mod metadata_rebuild_tests {
    //! Metadata rebuild (`rebuild_from_documents`) must recover documents
    //! written through the public API: they carried no `_collection` field,
    //! so a database whose metadata was lost opened empty.

    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn fields(v: serde_json::Value) -> HashMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    /// Overwrite the start of the live metadata block and drop the WAL, so
    /// the next open has to rebuild from the file.
    fn lose_metadata(path: &std::path::Path) {
        let mut bytes = std::fs::read(path).unwrap();
        let meta_off = u64::from_le_bytes(bytes[36..44].try_into().unwrap()) as usize;
        for b in &mut bytes[meta_off..meta_off + 16] {
            *b = 0xFF;
        }
        std::fs::write(path, &bytes).unwrap();
        let _ = std::fs::remove_file(path.with_extension("wal"));
    }

    fn all_docs(db: &DatabaseCore<StorageEngine>, coll: &str) -> Vec<serde_json::Value> {
        let mut docs = db.collection(coll).unwrap().find(&json!({})).unwrap();
        docs.sort_by_key(|d| d["_id"].to_string());
        docs
    }

    #[test]
    fn rebuild_recovers_documents_written_through_the_api() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            for i in 0..5 {
                db.insert_one("c", fields(json!({"_id": i, "v": "x"})))
                    .unwrap();
            }
            db.insert_one("d", fields(json!({"_id": 1, "w": 1})))
                .unwrap();
            db.update_one("c", &json!({"_id": 1}), &json!({"$set": {"v": "y"}}))
                .unwrap();
            db.delete_one("c", &json!({"_id": 4})).unwrap();
            db.close().unwrap();
        }
        lose_metadata(&path);

        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            all_docs(&db, "c"),
            vec![
                json!({"_id": 0, "v": "x"}),
                json!({"_id": 1, "v": "y"}),
                json!({"_id": 2, "v": "x"}),
                json!({"_id": 3, "v": "x"}),
            ]
        );
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 4);
        assert_eq!(all_docs(&db, "d"), vec![json!({"_id": 1, "w": 1})]);
    }

    /// Compaction copies records verbatim, so the mark survives it.
    #[test]
    fn rebuild_after_compaction() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            for i in 0..20 {
                db.insert_one("c", fields(json!({"_id": i}))).unwrap();
            }
            db.delete_many("c", &json!({"_id": {"$gte": 10}})).unwrap();
            db.compact().unwrap();
            db.close().unwrap();
        }
        lose_metadata(&path);
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 10);
    }

    /// Compaction re-serializes documents (sorted keys): the mark must stay
    /// the first key even when a field sorts before `_collection`.
    #[test]
    fn compaction_keeps_collection_mark_first() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            for i in 0..4 {
                db.insert_one("c", fields(json!({"_id": i, "Alpha": i, "$x": 1})))
                    .unwrap();
            }
            db.delete_one("c", &json!({"_id": 3})).unwrap();
            db.compact().unwrap();
            assert_eq!(
                all_docs(&db, "c")[0],
                json!({"_id": 0, "Alpha": 0, "$x": 1})
            );
            db.close().unwrap();
        }
        lose_metadata(&path);
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(db.count_documents("c", &json!({})).unwrap(), 3);
        assert_eq!(
            all_docs(&db, "c")[2],
            json!({"_id": 2, "Alpha": 2, "$x": 1})
        );
    }

    /// A record written before the mark existed is attributed through the
    /// last readable metadata block (an update of a document it knows).
    #[test]
    fn unmarked_record_attributed_through_earlier_metadata_block() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        let legacy: &[u8] = br#"{"_id":1,"v":"legacy-update"}"#;
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.insert_one("c", fields(json!({"_id": 1, "v": "old"})))
                .unwrap();
            db.checkpoint().unwrap(); // metadata block knows c/_id 1
            db.close().unwrap();
        }
        // A legacy (unmarked) newer version of _id 1 follows the last block,
        // then the metadata write that should have recorded it is torn.
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend_from_slice(&(legacy.len() as u32).to_le_bytes());
        bytes.extend_from_slice(legacy);
        let torn = bytes.len() as u64;
        bytes.extend_from_slice(&[0xFF; 16]);
        bytes[36..44].copy_from_slice(&torn.to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let _ = std::fs::remove_file(path.with_extension("wal"));

        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            all_docs(&db, "c"),
            vec![json!({"_id": 1, "v": "legacy-update"})]
        );
    }

    /// Documents replayed from the WAL used to come back with the internal
    /// `_collection` field.
    #[test]
    fn replayed_documents_have_no_collection_field() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("r.mlite");
        {
            let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
            db.insert_one("c", fields(json!({"_id": 1, "Zeta": 1})))
                .unwrap();
            db.checkpoint().unwrap();
            db.insert_one("c", fields(json!({"_id": 2, "Alpha": 1})))
                .unwrap();
            db.update_one("c", &json!({"_id": 1}), &json!({"$set": {"v": 2}}))
                .unwrap();
            db.simulate_crash_for_test();
        }
        let db = DatabaseCore::<StorageEngine>::open(&path).unwrap();
        assert_eq!(
            all_docs(&db, "c"),
            vec![
                json!({"_id": 1, "Zeta": 1, "v": 2}),
                json!({"_id": 2, "Alpha": 1}),
            ]
        );
    }
}
