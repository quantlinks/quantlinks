// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-sync`: CRDT backend adapters (Loro primary, Automerge and Yrs
//! adapters), signed append-only event logs, local relational projection,
//! binary delta sync, snapshots/compaction, E0 batched envelopes with
//! ML-DSA-87 checkpoints, attachment offload handles, and delivery receipts.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; capability structs are intentional"
)]

extern crate alloc;

pub mod crdt;
pub mod error;
pub mod folder;
pub mod log;
pub mod projection;
pub mod receipt;
pub mod room;
pub mod store;
pub mod wire;

pub use crdt::{
    AutomergeBackend, Backend, CrdtBackend, CrdtBackendKind, DocumentType, LoroBackend,
    SyncDocumentOp, YrsBackend,
};
pub use error::SyncError;
pub use log::{
    EventLog, MAX_EVENT_BYTES, MAX_LOG_EVENTS, SignedEvent, SyncEvent, verify_event_chain,
};
pub use projection::{
    AttachmentHandle, AttachmentRow, DocumentRow, EventRow, RelationalProjection,
};
pub use receipt::{DeliveryReceipt, ReceiptState};
pub use room::{
    Checkpoint, CompactionPolicy, CompactionResult, DeltaMessage, DocumentSnapshot, E0LogBatch,
    SignedCheckpoint, SnapshotPolicy, SyncDocument, SyncRoom,
};
pub use store::PersistentSyncRoom;
