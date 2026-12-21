//! The session's transaction (`transaction_*` tools) and its modal
//!
//! While a transaction is open, the browser's document writes (insert, edit,
//! delete) go into it; the server stores them at the commit. The server has
//! one write lock for the whole database: a transaction takes it at its first
//! write, and every other write (any client's) waits for it until the commit
//! or rollback.

use ironbase_mcp_types::responses::TransactionStatusResponse;
use std::time::{Duration, Instant};

/// A write of the open transaction
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionWriteKind {
    Insert,
    Update,
    Delete,
}

/// A write done in the open transaction: what, where, which document
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionWrite {
    pub kind: TransactionWriteKind,
    pub collection: String,
    /// The document's `_id` as shown
    pub id: String,
}

/// The session's open transaction
#[derive(Debug, Clone)]
pub struct Transaction {
    /// The id the server gave (`transaction_begin`)
    pub id: String,
    /// Its writes, in order
    pub writes: Vec<TransactionWrite>,
    pub started: Instant,
}

impl Transaction {
    pub fn new(id: String) -> Self {
        Self {
            id,
            writes: Vec::new(),
            started: Instant::now(),
        }
    }

    pub fn record(&mut self, kind: TransactionWriteKind, collection: &str, id: String) {
        self.writes.push(TransactionWrite {
            kind,
            collection: collection.to_string(),
            id,
        });
    }

    /// How long it has been open, in whole seconds
    pub fn age(&self) -> Duration {
        Duration::from_secs(self.started.elapsed().as_secs())
    }
}

/// The transaction modal's outcome line
#[derive(Debug, Clone, PartialEq)]
pub enum TransactionNotice {
    Done(String),
    Failed(String),
}

/// Transaction modal state: the server's write lock, the last outcome
#[derive(Debug, Clone, Default)]
pub struct TransactionState {
    /// `transaction_status`, as last asked for
    pub status: Option<TransactionStatusResponse>,
    pub notice: Option<TransactionNotice>,
}
