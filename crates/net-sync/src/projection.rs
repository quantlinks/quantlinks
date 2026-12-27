// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local relational state projection over signed append-only sync logs.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_blobs::MerkleTree;
use net_crypto::hash::sha384;

use crate::crdt::SyncDocumentOp;
use crate::error::SyncError;
use crate::log::{EventLog, SignedEvent};

/// Attachment offload handle referencing a `net-blobs` root hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentHandle {
    /// Blob root hash in `net-blobs`.
    pub root_hash: [u8; 48],
    /// Plaintext attachment size.
    pub size: u64,
}

impl AttachmentHandle {
    /// Creates a handle from attachment plaintext.
    ///
    /// # Errors
    ///
    /// Returns backend errors if hashing fails.
    pub fn from_plaintext(data: &[u8]) -> Result<Self, SyncError> {
        let tree = MerkleTree::from_data(data)
            .map_err(|_| SyncError::CrdtBackend("attachment merkle failed"))?;
        Ok(Self {
            root_hash: tree.root_hash(),
            size: u64::try_from(data.len()).unwrap_or(0),
        })
    }

    /// Verifies attachment plaintext against this handle.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::AttachmentMismatch`] on size or root mismatch.
    pub fn verify_plaintext(&self, data: &[u8]) -> Result<(), SyncError> {
        if u64::try_from(data.len()).unwrap_or(0) != self.size {
            return Err(SyncError::AttachmentMismatch);
        }
        let tree = MerkleTree::from_data(data)
            .map_err(|_| SyncError::CrdtBackend("attachment merkle failed"))?;
        if tree.root_hash() == self.root_hash {
            Ok(())
        } else {
            Err(SyncError::AttachmentMismatch)
        }
    }
}

/// Projected event row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRow {
    /// Log sequence number.
    pub seq: u64,
    /// Document identifier.
    pub document_id: String,
    /// Author DID string.
    pub author: String,
    /// Operation payload.
    pub op: SyncDocumentOp,
    /// Chained event hash.
    pub event_hash: [u8; 48],
}

/// Projected document row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRow {
    /// Room identifier.
    pub room_id: String,
    /// Document identifier.
    pub document_id: String,
    /// Number of log events applying to this document.
    pub event_count: u64,
    /// Last event sequence applying to this document.
    pub last_seq: Option<u64>,
    /// Last author DID string.
    pub last_author: Option<String>,
}

/// Projected attachment row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRow {
    /// Room identifier.
    pub room_id: String,
    /// Document identifier.
    pub document_id: String,
    /// Offload handle.
    pub handle: AttachmentHandle,
    /// Event sequence that announced the attachment.
    pub seq: u64,
}

/// Deterministic local relational projection of one room's event log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationalProjection {
    /// Room identifier.
    room_id: String,
    /// Expected next sequence.
    next_seq: u64,
    /// Current chain head hash.
    head_hash: Option<[u8; 48]>,
    /// Projected event rows.
    events: Vec<EventRow>,
    /// Projected document rows keyed by document ID.
    documents: BTreeMap<String, DocumentRow>,
    /// Projected attachment rows keyed by root hash.
    attachments: BTreeMap<[u8; 48], AttachmentRow>,
}

impl RelationalProjection {
    /// Creates an empty projection for a room.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidConfig`] for an empty room ID.
    pub fn new(room_id: &str) -> Result<Self, SyncError> {
        if room_id.is_empty() {
            return Err(SyncError::InvalidConfig("room id must be non-empty"));
        }
        Ok(Self {
            room_id: String::from(room_id),
            next_seq: 0,
            head_hash: None,
            events: Vec::new(),
            documents: BTreeMap::new(),
            attachments: BTreeMap::new(),
        })
    }

    /// Builds a projection by replaying an entire verified log.
    ///
    /// # Errors
    ///
    /// Returns room, chain, or signature errors.
    pub fn from_log(log: &EventLog) -> Result<Self, SyncError> {
        let mut projection = Self::new(log.room_id())?;
        for signed in log.events() {
            projection.apply_event(signed)?;
        }
        Ok(projection)
    }

    /// Builds a projection by replaying a log whose events were already
    /// signature-verified or checkpoint-authenticated by the caller.
    ///
    /// # Errors
    ///
    /// Returns room or chain errors.
    pub(crate) fn from_log_trusted(log: &EventLog) -> Result<Self, SyncError> {
        let mut projection = Self::new(log.room_id())?;
        for signed in log.events() {
            projection.apply_verified_event(signed)?;
        }
        Ok(projection)
    }

    /// Returns projected event rows.
    #[must_use]
    pub fn events(&self) -> &[EventRow] {
        &self.events
    }

    /// Returns projected document rows.
    #[must_use]
    pub const fn documents(&self) -> &BTreeMap<String, DocumentRow> {
        &self.documents
    }

    /// Returns projected attachment rows.
    #[must_use]
    pub const fn attachments(&self) -> &BTreeMap<[u8; 48], AttachmentRow> {
        &self.attachments
    }

    /// Returns the projected chain head.
    #[must_use]
    pub const fn head_hash(&self) -> Option<[u8; 48]> {
        self.head_hash
    }

    /// Verifies and applies one signed event to the projection.
    ///
    /// # Errors
    ///
    /// Returns chain, sequence, room, signature, or document errors.
    pub fn apply_event(&mut self, signed: &SignedEvent) -> Result<(), SyncError> {
        signed.verify_signature()?;
        self.apply_checked_event(signed, None)
    }

    /// Applies one event whose signature was already verified or authenticated
    /// by a checkpoint.
    ///
    /// # Errors
    ///
    /// Returns chain, sequence, room, or document errors.
    pub(crate) fn apply_verified_event(&mut self, signed: &SignedEvent) -> Result<(), SyncError> {
        self.apply_checked_event(signed, None)
    }

    /// Applies one pre-verified event with a precomputed entry hash.
    ///
    /// # Errors
    ///
    /// Returns chain, sequence, room, or document errors.
    pub(crate) fn apply_prehashed_event(
        &mut self,
        signed: &SignedEvent,
        event_hash: [u8; 48],
    ) -> Result<(), SyncError> {
        self.apply_checked_event(signed, Some(event_hash))
    }

    /// Applies one event after checking its chain position.
    fn apply_checked_event(
        &mut self,
        signed: &SignedEvent,
        precomputed_hash: Option<[u8; 48]>,
    ) -> Result<(), SyncError> {
        if signed.event.room_id != self.room_id {
            return Err(SyncError::InvalidChain("event room mismatch"));
        }
        if signed.event.seq != self.next_seq {
            return Err(SyncError::InvalidChain("projection sequence mismatch"));
        }
        if signed.event.prev_hash != self.head_hash.unwrap_or([0_u8; 48]) {
            return Err(SyncError::InvalidChain("projection prev_hash mismatch"));
        }
        if signed.event.document_id.is_empty() {
            return Err(SyncError::InvalidChain("event document id empty"));
        }
        let event_hash = match precomputed_hash {
            Some(hash) => hash,
            None => signed.entry_hash()?,
        };
        let author = signed.author.to_did_string();
        let document_id = signed.event.document_id.clone();
        match &signed.event.op {
            SyncDocumentOp::AttachBlob { root_hash, size } => {
                self.attachments.insert(
                    *root_hash,
                    AttachmentRow {
                        room_id: self.room_id.clone(),
                        document_id: document_id.clone(),
                        handle: AttachmentHandle {
                            root_hash: *root_hash,
                            size: *size,
                        },
                        seq: signed.event.seq,
                    },
                );
            }
            SyncDocumentOp::InsertText { .. } | SyncDocumentOp::DeleteText { .. } => {}
        }
        let room_id = self.room_id.clone();
        let row = self
            .documents
            .entry(document_id.clone())
            .or_insert_with(|| DocumentRow {
                room_id,
                document_id: document_id.clone(),
                event_count: 0,
                last_seq: None,
                last_author: None,
            });
        row.event_count = row.event_count.saturating_add(1);
        row.last_seq = Some(signed.event.seq);
        row.last_author = Some(author.clone());
        self.events.push(EventRow {
            seq: signed.event.seq,
            document_id,
            author,
            op: signed.event.op.clone(),
            event_hash,
        });
        self.head_hash = Some(event_hash);
        self.next_seq = self.next_seq.saturating_add(1);
        Ok(())
    }

    /// Computes a deterministic root hash over projected table rows.
    ///
    /// # Errors
    ///
    /// Returns backend errors if hashing fails.
    pub fn state_root(&self) -> Result<[u8; 48], SyncError> {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"quantlinks.sync.projection.v1");
        payload.extend_from_slice(&self.next_seq.to_be_bytes());
        payload.extend_from_slice(&self.head_hash.unwrap_or([0_u8; 48]));
        for row in &self.events {
            payload.extend_from_slice(&row.seq.to_be_bytes());
            payload.extend_from_slice(
                &u32::try_from(row.document_id.len())
                    .unwrap_or(u32::MAX)
                    .to_be_bytes(),
            );
            payload.extend_from_slice(row.document_id.as_bytes());
            payload.extend_from_slice(
                &u32::try_from(row.author.len())
                    .unwrap_or(u32::MAX)
                    .to_be_bytes(),
            );
            payload.extend_from_slice(row.author.as_bytes());
            payload.extend_from_slice(&row.event_hash);
        }
        sha384(&payload).map_err(|_| SyncError::CrdtBackend("projection hash failed"))
    }
}
