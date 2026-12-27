// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Rooms, documents, binary delta sync, snapshots/compaction, E0 batches,
//! and signed checkpoints.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};
use net_envelope::Envelope;

use crate::crdt::{Backend, CrdtBackend, CrdtBackendKind, DocumentType, SyncDocumentOp};
use crate::error::SyncError;
use crate::log::{EventLog, SignedEvent, verify_event_chain};
use crate::projection::{AttachmentHandle, RelationalProjection};
use crate::receipt::{DeliveryReceipt, ReceiptState};
use crate::wire::{SyncReader, put_bytes, put_hash, put_str, put_u8, put_u32, put_u64};

/// Domain separator for delta messages.
const DELTA_MAGIC: [u8; 4] = *b"QLDS";
/// Domain separator for signed checkpoints.
const CHECKPOINT_DOMAIN: &[u8] = b"quantlinks.sync.checkpoint.v1";

/// One CRDT document inside a sync room.
#[derive(Debug)]
pub struct SyncDocument {
    /// Document identifier.
    document_id: String,
    /// Document type.
    document_type: DocumentType,
    /// CRDT backend adapter.
    backend: Backend,
}

impl SyncDocument {
    /// Creates a new document with its default backend and peer ID.
    ///
    /// # Errors
    ///
    /// Returns backend initialization errors.
    pub fn new(
        document_id: &str,
        document_type: DocumentType,
        peer: u64,
    ) -> Result<Self, SyncError> {
        if document_id.is_empty() {
            return Err(SyncError::InvalidConfig("document id must be non-empty"));
        }
        let backend = Backend::for_document_type(document_type, peer)?;
        Ok(Self {
            document_id: String::from(document_id),
            document_type,
            backend,
        })
    }

    /// Restores a document from a saved snapshot.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot(
        document_id: &str,
        document_type: DocumentType,
        backend_kind: CrdtBackendKind,
        snapshot: &[u8],
    ) -> Result<Self, SyncError> {
        let backend = Backend::from_snapshot(backend_kind, snapshot)?;
        Ok(Self {
            document_id: String::from(document_id),
            document_type,
            backend,
        })
    }

    /// Returns the document identifier.
    #[must_use]
    pub const fn document_id(&self) -> &str {
        self.document_id.as_str()
    }

    /// Returns the document type.
    #[must_use]
    pub const fn document_type(&self) -> DocumentType {
        self.document_type
    }

    /// Returns the CRDT backend kind.
    #[must_use]
    pub const fn backend_kind(&self) -> CrdtBackendKind {
        self.backend.kind()
    }

    /// Applies a document operation to the backend.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError> {
        self.backend.apply(op)
    }

    /// Exports a full backend snapshot.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn snapshot(&mut self) -> Result<Vec<u8>, SyncError> {
        self.backend.snapshot()
    }

    /// Exports the backend state vector.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn state_vector(&mut self) -> Result<Vec<u8>, SyncError> {
        self.backend.state_vector()
    }

    /// Exports a delta since a peer state vector.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError> {
        self.backend.delta_since(state_vector)
    }

    /// Applies a binary delta.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError> {
        self.backend.apply_delta(delta)
    }

    /// Merges a backend snapshot into the current document without replacing it.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub(crate) fn merge_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError> {
        self.backend.import_snapshot(snapshot)
    }

    /// Returns the converged document text.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn text(&self) -> Result<String, SyncError> {
        self.backend.text()
    }
}

/// Binary delta message for one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaMessage {
    /// Document identifier.
    pub document_id: String,
    /// Binary backend delta/update.
    pub delta: Vec<u8>,
}

impl DeltaMessage {
    /// Encodes a delta message canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        out.extend_from_slice(&DELTA_MAGIC);
        put_str(&mut out, &self.document_id)?;
        put_bytes(&mut out, &self.delta)?;
        Ok(out)
    }

    /// Decodes a delta message strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let magic = reader.take(4)?;
        if magic != DELTA_MAGIC {
            return Err(SyncError::InvalidEncoding("invalid delta magic"));
        }
        let document_id = reader.string()?;
        let delta = reader.bytes()?;
        reader.finish()?;
        Ok(Self { document_id, delta })
    }
}

/// Compaction policy hook deciding when to snapshot a room.
pub trait CompactionPolicy {
    /// Returns whether a snapshot should be produced for the current room state.
    fn should_snapshot(&self, event_count: u64, document_count: usize) -> bool;
}

/// Simple event-count/document-count snapshot policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotPolicy {
    /// Minimum log events before snapshotting.
    pub min_events: u64,
    /// Minimum documents required before snapshotting.
    pub min_documents: usize,
}

impl Default for SnapshotPolicy {
    fn default() -> Self {
        Self {
            min_events: 16,
            min_documents: 1,
        }
    }
}

impl CompactionPolicy for SnapshotPolicy {
    fn should_snapshot(&self, event_count: u64, document_count: usize) -> bool {
        event_count >= self.min_events && document_count >= self.min_documents
    }
}

/// Serialized snapshot of one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSnapshot {
    /// Document identifier.
    pub document_id: String,
    /// Document type.
    pub document_type: DocumentType,
    /// Backend kind.
    pub backend_kind: CrdtBackendKind,
    /// Backend snapshot bytes.
    pub snapshot: Vec<u8>,
    /// Backend state vector bytes.
    pub state_vector: Vec<u8>,
}

impl DocumentSnapshot {
    /// Encodes a document snapshot.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_str(&mut out, &self.document_id)?;
        put_u8(&mut out, doc_type_tag(self.document_type));
        put_u8(&mut out, backend_tag(self.backend_kind));
        put_bytes(&mut out, &self.snapshot)?;
        put_bytes(&mut out, &self.state_vector)?;
        Ok(out)
    }

    /// Decodes a document snapshot strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let document_id = reader.string()?;
        let document_type = doc_type_from_tag(reader.u8()?)?;
        let backend_kind = backend_from_tag(reader.u8()?)?;
        let snapshot = reader.bytes()?;
        let state_vector = reader.bytes()?;
        reader.finish()?;
        Ok(Self {
            document_id,
            document_type,
            backend_kind,
            snapshot,
            state_vector,
        })
    }
}

/// ML-DSA-87-signed room checkpoint over log head and snapshot root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    /// Room identifier.
    pub room_id: String,
    /// Number of log events covered.
    pub event_count: u64,
    /// Log chain head hash covered.
    pub head_hash: Option<[u8; 48]>,
    /// Root hash over document snapshots.
    pub snapshot_root: [u8; 48],
}

impl Checkpoint {
    /// Encodes a checkpoint canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_str(&mut out, &self.room_id)?;
        put_u64(&mut out, self.event_count);
        match &self.head_hash {
            Some(hash) => {
                put_u8(&mut out, 1);
                put_hash(&mut out, hash);
            }
            None => put_u8(&mut out, 0),
        }
        put_hash(&mut out, &self.snapshot_root);
        Ok(out)
    }

    /// Decodes a checkpoint strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let room_id = reader.string()?;
        let event_count = reader.u64()?;
        let head_hash = match reader.u8()? {
            0 => None,
            1 => Some(reader.hash()?),
            _ => return Err(SyncError::InvalidEncoding("invalid checkpoint head flag")),
        };
        let snapshot_root = reader.hash()?;
        reader.finish()?;
        Ok(Self {
            room_id,
            event_count,
            head_hash,
            snapshot_root,
        })
    }
}

/// Signed checkpoint with signer principal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedCheckpoint {
    /// Checkpoint payload.
    pub checkpoint: Checkpoint,
    /// Signer principal.
    pub signer: DidKey,
    /// ML-DSA-87 signature over domain || checkpoint encoding.
    pub signature: Vec<u8>,
}

impl SignedCheckpoint {
    /// Signs a checkpoint.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding errors.
    pub fn sign(checkpoint: Checkpoint, key: &SignatureKeyPair) -> Result<Self, SyncError> {
        let signer = DidKey::from_verifying_key(key.public_key().clone());
        let payload = checkpoint_payload(&checkpoint)?;
        let signature = sign(key.secret_key(), &payload)
            .map_err(|_| SyncError::CrdtBackend("checkpoint signing failed"))?;
        Ok(Self {
            checkpoint,
            signer,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies the checkpoint signature.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::SignatureInvalid`] or encoding errors.
    pub fn verify_signature(&self) -> Result<(), SyncError> {
        let payload = checkpoint_payload(&self.checkpoint)?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SyncError::SnapshotInvalid("bad checkpoint signature"))?;
        verify(self.signer.verifying_key(), &payload, &signature)
            .map_err(|_| SyncError::SignatureInvalid)
    }

    /// Encodes the signed checkpoint.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_bytes(&mut out, &self.checkpoint.encode()?)?;
        put_str(&mut out, &self.signer.to_did_string())?;
        put_bytes(&mut out, &self.signature)?;
        Ok(out)
    }

    /// Decodes a signed checkpoint strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let checkpoint_bytes = reader.bytes()?;
        let checkpoint = Checkpoint::decode(&checkpoint_bytes)?;
        let signer_text = reader.string()?;
        let signer = DidKey::parse(&signer_text)
            .map_err(|_| SyncError::InvalidEncoding("invalid checkpoint signer did"))?;
        let signature = reader.bytes()?;
        reader.finish()?;
        Ok(Self {
            checkpoint,
            signer,
            signature,
        })
    }
}

/// E0 batched signed log envelope with optional checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct E0LogBatch {
    /// Envelope (always E0).
    pub envelope: Envelope,
    /// Room identifier.
    pub room_id: String,
    /// Signed events in chain order.
    pub events: Vec<SignedEvent>,
    /// Optional signed checkpoint.
    pub checkpoint: Option<SignedCheckpoint>,
}

impl E0LogBatch {
    /// Creates an E0 batched log envelope after verifying the event chain.
    ///
    /// # Errors
    ///
    /// Returns chain or room validation errors.
    pub fn new(room_id: &str, events: Vec<SignedEvent>) -> Result<Self, SyncError> {
        if room_id.is_empty() {
            return Err(SyncError::InvalidConfig("room id must be non-empty"));
        }
        let _head = verify_event_chain(&events, room_id)?;
        Ok(Self {
            envelope: Envelope::E0,
            room_id: String::from(room_id),
            events,
            checkpoint: None,
        })
    }

    /// Attaches a signed checkpoint, verifying it covers the same room/count.
    ///
    /// # Errors
    ///
    /// Returns checkpoint validation or signature errors.
    pub fn with_checkpoint(mut self, checkpoint: SignedCheckpoint) -> Result<Self, SyncError> {
        checkpoint.verify_signature()?;
        if checkpoint.checkpoint.room_id != self.room_id {
            return Err(SyncError::SnapshotInvalid("checkpoint room mismatch"));
        }
        if checkpoint.checkpoint.event_count != u64::try_from(self.events.len()).unwrap_or(u64::MAX)
        {
            return Err(SyncError::SnapshotInvalid(
                "checkpoint event count mismatch",
            ));
        }
        let head = verify_event_chain(&self.events, &self.room_id)?;
        if checkpoint.checkpoint.head_hash != head {
            return Err(SyncError::SnapshotInvalid("checkpoint head hash mismatch"));
        }
        self.checkpoint = Some(checkpoint);
        Ok(self)
    }

    /// Encodes the E0 batch canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        if self.envelope != Envelope::E0 {
            return Err(SyncError::InvalidConfig("E0LogBatch requires E0 envelope"));
        }
        let mut out = Vec::new();
        put_u8(&mut out, 0);
        put_str(&mut out, &self.room_id)?;
        put_u32(
            &mut out,
            u32::try_from(self.events.len())
                .map_err(|_| SyncError::InvalidEncoding("too many batch events"))?,
        );
        for event in &self.events {
            put_bytes(&mut out, &event.encode()?)?;
        }
        match &self.checkpoint {
            Some(checkpoint) => {
                put_u8(&mut out, 1);
                put_bytes(&mut out, &checkpoint.encode()?)?;
            }
            None => put_u8(&mut out, 0),
        }
        Ok(out)
    }

    /// Decodes an E0 batch and validates its chain/checkpoint.
    ///
    /// # Errors
    ///
    /// Returns decoding, chain, or checkpoint errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let envelope_tag = reader.u8()?;
        if envelope_tag != 0 {
            return Err(SyncError::InvalidEncoding("invalid E0 batch envelope tag"));
        }
        let room_id = reader.string()?;
        let count = reader.u32()?;
        if usize::try_from(count).unwrap_or(usize::MAX) > crate::log::MAX_LOG_EVENTS {
            return Err(SyncError::InvalidEncoding("E0 batch too large"));
        }
        let mut events = Vec::new();
        for _ in 0..count {
            let event_bytes = reader.bytes()?;
            events.push(SignedEvent::decode(&event_bytes)?);
        }
        let checkpoint = match reader.u8()? {
            0 => None,
            1 => {
                let checkpoint_bytes = reader.bytes()?;
                Some(SignedCheckpoint::decode(&checkpoint_bytes)?)
            }
            _ => return Err(SyncError::InvalidEncoding("invalid checkpoint flag")),
        };
        reader.finish()?;
        let without_checkpoint = Self {
            envelope: Envelope::E0,
            room_id,
            events,
            checkpoint: None,
        };
        let decoded = match checkpoint {
            Some(signed_checkpoint) => without_checkpoint.with_checkpoint(signed_checkpoint)?,
            None => without_checkpoint,
        };
        let _head = verify_event_chain(&decoded.events, &decoded.room_id)?;
        Ok(decoded)
    }
}

/// Result of a compaction/snapshot action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionResult {
    /// Per-document snapshots.
    pub snapshots: Vec<DocumentSnapshot>,
    /// Signed checkpoint covering the snapshots and log head.
    pub checkpoint: SignedCheckpoint,
}

/// One sync room with documents, signed log, projection, and receipt state.
#[derive(Debug)]
pub struct SyncRoom {
    /// Room identifier.
    room_id: String,
    /// Documents keyed by document ID.
    documents: BTreeMap<String, SyncDocument>,
    /// Signed append-only event log.
    log: EventLog,
    /// Local relational projection of the log.
    projection: RelationalProjection,
    /// Delivery receipt state.
    receipts: ReceiptState,
}

impl SyncRoom {
    /// Creates an empty room.
    ///
    /// # Errors
    ///
    /// Returns configuration errors for empty room IDs.
    pub fn new(room_id: &str) -> Result<Self, SyncError> {
        let log = EventLog::new(room_id)?;
        let projection = RelationalProjection::new(room_id)?;
        Ok(Self {
            room_id: String::from(room_id),
            documents: BTreeMap::new(),
            log,
            projection,
            receipts: ReceiptState::new(),
        })
    }

    /// Returns the room ID.
    #[must_use]
    pub const fn room_id(&self) -> &str {
        self.room_id.as_str()
    }

    /// Adds a document to the room.
    ///
    /// # Errors
    ///
    /// Returns configuration/backend errors or duplicate document errors.
    pub fn add_document(
        &mut self,
        document_id: &str,
        document_type: DocumentType,
        peer: u64,
    ) -> Result<(), SyncError> {
        if self.documents.contains_key(document_id) {
            return Err(SyncError::InvalidConfig("document already exists"));
        }
        let doc = SyncDocument::new(document_id, document_type, peer)?;
        self.documents.insert(String::from(document_id), doc);
        Ok(())
    }

    /// Restores a document from a snapshot record.
    ///
    /// # Errors
    ///
    /// Returns backend decoding errors.
    pub fn restore_document(&mut self, snapshot: &DocumentSnapshot) -> Result<(), SyncError> {
        let doc = SyncDocument::from_snapshot(
            &snapshot.document_id,
            snapshot.document_type,
            snapshot.backend_kind,
            &snapshot.snapshot,
        )?;
        let _previous = self.documents.insert(snapshot.document_id.clone(), doc);
        Ok(())
    }

    /// Restores a document from a persisted snapshot after validating its
    /// backend state vector matches the recorded snapshot metadata.
    ///
    /// # Errors
    ///
    /// Returns backend decoding or state-vector mismatch errors.
    pub(crate) fn restore_verified_document(
        &mut self,
        snapshot: &DocumentSnapshot,
    ) -> Result<(), SyncError> {
        let mut doc = SyncDocument::from_snapshot(
            &snapshot.document_id,
            snapshot.document_type,
            snapshot.backend_kind,
            &snapshot.snapshot,
        )?;
        let state_vector = doc.state_vector()?;
        if state_vector != snapshot.state_vector {
            return Err(SyncError::SnapshotInvalid(
                "document state vector differs from snapshot record",
            ));
        }
        let _previous = self.documents.insert(snapshot.document_id.clone(), doc);
        Ok(())
    }

    /// Applies a journaled document snapshot without dropping verified log state.
    ///
    /// Missing documents are restored. Existing documents merge the snapshot so
    /// signed operations already applied from the log cannot be rolled back.
    ///
    /// # Errors
    ///
    /// Returns backend decoding or state-vector mismatch errors.
    pub(crate) fn apply_journal_document(
        &mut self,
        snapshot: &DocumentSnapshot,
    ) -> Result<(), SyncError> {
        if !self.documents.contains_key(&snapshot.document_id) {
            return self.restore_verified_document(snapshot);
        }
        {
            let mut decoded = SyncDocument::from_snapshot(
                &snapshot.document_id,
                snapshot.document_type,
                snapshot.backend_kind,
                &snapshot.snapshot,
            )?;
            let state_vector = decoded.state_vector()?;
            if state_vector != snapshot.state_vector {
                return Err(SyncError::SnapshotInvalid(
                    "document state vector differs from snapshot record",
                ));
            }
        }
        let doc = self
            .documents
            .get_mut(&snapshot.document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        if doc.document_type() != snapshot.document_type
            || doc.backend_kind() != snapshot.backend_kind
        {
            return Err(SyncError::SnapshotInvalid(
                "journal document type differs from live document",
            ));
        }
        doc.merge_snapshot(&snapshot.snapshot)
    }

    /// Returns a document's current converged text.
    ///
    /// # Errors
    ///
    /// Returns not-found or backend errors.
    pub fn document_text(&self, document_id: &str) -> Result<String, SyncError> {
        let doc = self
            .documents
            .get(document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        doc.text()
    }

    /// Returns a document's state vector.
    ///
    /// # Errors
    ///
    /// Returns not-found or backend errors.
    pub fn document_state_vector(&mut self, document_id: &str) -> Result<Vec<u8>, SyncError> {
        let doc = self
            .documents
            .get_mut(document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        doc.state_vector()
    }

    /// Produces a delta message for peer state vector.
    ///
    /// # Errors
    ///
    /// Returns not-found, backend, or encoding errors.
    pub fn delta_message(
        &mut self,
        document_id: &str,
        peer_state_vector: &[u8],
    ) -> Result<Vec<u8>, SyncError> {
        let doc = self
            .documents
            .get_mut(document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        let delta = doc.delta_since(peer_state_vector)?;
        DeltaMessage {
            document_id: String::from(document_id),
            delta,
        }
        .encode()
    }

    /// Applies a binary delta message to the named document.
    ///
    /// # Errors
    ///
    /// Returns decoding, not-found, or backend errors.
    pub fn apply_delta_message(&mut self, bytes: &[u8]) -> Result<(), SyncError> {
        let _document_id = self.apply_delta_message_to_document(bytes)?;
        Ok(())
    }

    /// Applies a binary delta message and returns the affected document ID.
    ///
    /// # Errors
    ///
    /// Returns decoding, not-found, or backend errors.
    pub(crate) fn apply_delta_message_to_document(
        &mut self,
        bytes: &[u8],
    ) -> Result<String, SyncError> {
        let message = DeltaMessage::decode(bytes)?;
        let doc = self
            .documents
            .get_mut(&message.document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        doc.apply_delta(&message.delta)?;
        Ok(message.document_id)
    }

    /// Applies a local operation, appends a signed event, and updates projection.
    ///
    /// The signed event is prepared before mutating the document, so failures
    /// during event construction leave the document untouched without capturing
    /// a full CRDT snapshot.
    ///
    /// # Errors
    ///
    /// Returns backend, signing, chain, or projection errors.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "public API accepts owned operations and pre-signing clones the operation instead of snapshotting the document"
    )]
    pub fn apply_local_op(
        &mut self,
        document_id: &str,
        op: SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<SignedEvent, SyncError> {
        if !self.documents.contains_key(document_id) {
            return Err(SyncError::InvalidConfig("document not found"));
        }
        let signed = self.log.prepare_append(document_id, &op, author_key)?;
        let event_hash = self.log.validate_next_event(&signed)?;
        {
            let doc = self
                .documents
                .get_mut(document_id)
                .ok_or(SyncError::InvalidConfig("document not found"))?;
            doc.apply(&op)?;
        }
        self.projection.apply_prehashed_event(&signed, event_hash)?;
        self.log.push_prevalidated(signed.clone(), event_hash);
        Ok(signed)
    }

    /// Applies a remote signed event to its document, log, and projection.
    ///
    /// # Errors
    ///
    /// Returns signature, chain, not-found, backend, or projection errors.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "remote events are applied by ownership so they can be forwarded to callers"
    )]
    pub fn apply_remote_event(&mut self, signed: SignedEvent) -> Result<(), SyncError> {
        signed.verify_signature()?;
        let event_hash = self.log.validate_next_event(&signed)?;
        let document_id = signed.event.document_id.as_str();
        {
            let doc = self
                .documents
                .get_mut(document_id)
                .ok_or(SyncError::InvalidConfig("document not found"))?;
            doc.apply(&signed.event.op)?;
        }
        self.projection.apply_prehashed_event(&signed, event_hash)?;
        self.log.push_prevalidated(signed, event_hash);
        Ok(())
    }

    /// Computes an attachment handle and appends an offload event.
    ///
    /// # Errors
    ///
    /// Returns Merkle, not-found, backend, or signing errors.
    pub fn attach_blob(
        &mut self,
        document_id: &str,
        plaintext: &[u8],
        author_key: &SignatureKeyPair,
    ) -> Result<AttachmentHandle, SyncError> {
        let handle = AttachmentHandle::from_plaintext(plaintext)?;
        let op = SyncDocumentOp::AttachBlob {
            root_hash: handle.root_hash,
            size: handle.size,
        };
        let _event = self.apply_local_op(document_id, op, author_key)?;
        Ok(handle)
    }

    /// Returns the signed event log.
    #[must_use]
    pub const fn log(&self) -> &EventLog {
        &self.log
    }

    /// Returns the current document identifiers.
    #[must_use]
    pub fn document_ids(&self) -> Vec<String> {
        self.documents.keys().cloned().collect()
    }

    /// Restores a room from validated document snapshots and signed log events.
    ///
    /// # Errors
    ///
    /// Returns chain, snapshot, backend, or projection replay errors.
    pub fn from_parts(
        room_id: &str,
        snapshots: &[DocumentSnapshot],
        events: Vec<SignedEvent>,
    ) -> Result<Self, SyncError> {
        let log = EventLog::from_events(room_id, events)?;
        Self::from_log_and_snapshots(room_id, snapshots, log)
    }

    /// Restores a room from snapshots and a log that was already verified by
    /// the caller (including a checkpoint-authenticated prefix).
    ///
    /// # Errors
    ///
    /// Returns snapshot, backend, or projection replay errors.
    pub(crate) fn from_verified_parts(
        room_id: &str,
        snapshots: &[DocumentSnapshot],
        log: EventLog,
    ) -> Result<Self, SyncError> {
        Self::from_log_and_snapshots(room_id, snapshots, log)
    }

    /// Builds a room from a validated log and document snapshots.
    fn from_log_and_snapshots(
        room_id: &str,
        snapshots: &[DocumentSnapshot],
        log: EventLog,
    ) -> Result<Self, SyncError> {
        let projection = RelationalProjection::from_log_trusted(&log)?;
        let mut documents = BTreeMap::new();
        for snapshot in snapshots {
            let mut doc = SyncDocument::from_snapshot(
                &snapshot.document_id,
                snapshot.document_type,
                snapshot.backend_kind,
                &snapshot.snapshot,
            )?;
            let state_vector = doc.state_vector()?;
            if state_vector != snapshot.state_vector {
                return Err(SyncError::SnapshotInvalid(
                    "document state vector differs from snapshot record",
                ));
            }
            let _previous = documents.insert(snapshot.document_id.clone(), doc);
        }
        Ok(Self {
            room_id: String::from(room_id),
            documents,
            log,
            projection,
            receipts: ReceiptState::new(),
        })
    }

    /// Snapshots all documents for persistence or checkpointing.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn document_snapshots(&mut self) -> Result<Vec<DocumentSnapshot>, SyncError> {
        let mut snapshots = Vec::with_capacity(self.documents.len());
        for (document_id, document) in &mut self.documents {
            let snapshot = document.snapshot()?;
            let state_vector = document.state_vector()?;
            snapshots.push(DocumentSnapshot {
                document_id: document_id.clone(),
                document_type: document.document_type(),
                backend_kind: document.backend_kind(),
                snapshot,
                state_vector,
            });
        }
        Ok(snapshots)
    }

    /// Snapshots a single named document for incremental persistence.
    ///
    /// # Errors
    ///
    /// Returns not-found or backend errors.
    pub(crate) fn document_snapshot_one(
        &mut self,
        document_id: &str,
    ) -> Result<DocumentSnapshot, SyncError> {
        let document = self
            .documents
            .get_mut(document_id)
            .ok_or(SyncError::InvalidConfig("document not found"))?;
        let snapshot = document.snapshot()?;
        let state_vector = document.state_vector()?;
        Ok(DocumentSnapshot {
            document_id: String::from(document_id),
            document_type: document.document_type(),
            backend_kind: document.backend_kind(),
            snapshot,
            state_vector,
        })
    }

    /// Returns the relational projection.
    #[must_use]
    pub const fn projection(&self) -> &RelationalProjection {
        &self.projection
    }

    /// Records a delivery receipt for this room.
    ///
    /// # Errors
    ///
    /// Returns verification, room, or monotonicity errors.
    pub fn record_receipt(&mut self, receipt: &DeliveryReceipt) -> Result<bool, SyncError> {
        if receipt.room_id != self.room_id {
            return Err(SyncError::ReceiptInvalid("receipt room mismatch"));
        }
        self.receipts.record(receipt)
    }

    /// Records a persisted receipt whose signature was already verified or
    /// checkpoint-authenticated.
    ///
    /// # Errors
    ///
    /// Returns room or monotonicity errors.
    pub(crate) fn record_restored_receipt(
        &mut self,
        receipt: &DeliveryReceipt,
    ) -> Result<bool, SyncError> {
        if receipt.room_id != self.room_id {
            return Err(SyncError::ReceiptInvalid("receipt room mismatch"));
        }
        self.receipts.record_verified(receipt)
    }

    /// Returns the highest delivered sequence for a recipient/document.
    #[must_use]
    pub fn delivered_seq(&self, document_id: &str, recipient: &DidKey) -> Option<u64> {
        self.receipts
            .delivered_seq(&self.room_id, document_id, recipient)
    }

    /// Returns the current receipt state.
    #[must_use]
    pub const fn receipts(&self) -> &ReceiptState {
        &self.receipts
    }

    /// Produces a signed checkpoint over the current log and document snapshots.
    ///
    /// # Errors
    ///
    /// Returns backend, encoding, or signing errors.
    pub fn checkpoint(
        &mut self,
        key: &SignatureKeyPair,
    ) -> Result<(Vec<DocumentSnapshot>, SignedCheckpoint), SyncError> {
        let mut snapshots = Vec::with_capacity(self.documents.len());
        for (document_id, document) in &mut self.documents {
            let snapshot = document.snapshot()?;
            let state_vector = document.state_vector()?;
            snapshots.push(DocumentSnapshot {
                document_id: document_id.clone(),
                document_type: document.document_type(),
                backend_kind: document.backend_kind(),
                snapshot,
                state_vector,
            });
        }
        let snapshot_root = snapshot_root_hash(&self.room_id, &snapshots)?;
        let checkpoint = Checkpoint {
            room_id: self.room_id.clone(),
            event_count: u64::try_from(self.log.events().len()).unwrap_or(u64::MAX),
            head_hash: self.log.head_hash(),
            snapshot_root,
        };
        let signed = SignedCheckpoint::sign(checkpoint, key)?;
        Ok((snapshots, signed))
    }

    /// Runs compaction if the policy requests a snapshot.
    ///
    /// # Errors
    ///
    /// Returns backend, encoding, or signing errors.
    pub fn maybe_compact<P: CompactionPolicy>(
        &mut self,
        policy: &P,
        key: &SignatureKeyPair,
    ) -> Result<Option<CompactionResult>, SyncError> {
        let event_count = u64::try_from(self.log.events().len()).unwrap_or(u64::MAX);
        if !policy.should_snapshot(event_count, self.documents.len()) {
            return Ok(None);
        }
        let (snapshots, checkpoint) = self.checkpoint(key)?;
        Ok(Some(CompactionResult {
            snapshots,
            checkpoint,
        }))
    }

    /// Builds an E0 batched log envelope from current events with optional checkpoint.
    ///
    /// # Errors
    ///
    /// Returns chain, checkpoint, or signing errors.
    pub fn e0_batch(&mut self, key: &SignatureKeyPair) -> Result<E0LogBatch, SyncError> {
        let snapshots = self.document_snapshots()?;
        let snapshot_root = snapshot_root_hash(&self.room_id, &snapshots)?;
        let batch = E0LogBatch::new(&self.room_id, self.log.events().to_vec())?;
        let checkpoint = Checkpoint {
            room_id: self.room_id.clone(),
            event_count: u64::try_from(self.log.events().len()).unwrap_or(u64::MAX),
            head_hash: self.log.head_hash(),
            snapshot_root,
        };
        let signed = SignedCheckpoint::sign(checkpoint, key)?;
        batch.with_checkpoint(signed)
    }
}

/// Hashes all document snapshots deterministically.
pub(crate) fn snapshot_root_hash(
    room_id: &str,
    snapshots: &[DocumentSnapshot],
) -> Result<[u8; 48], SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(b"quantlinks.sync.snapshot-root.v1");
    put_str(&mut payload, room_id)?;
    for snapshot in snapshots {
        put_bytes(&mut payload, &snapshot.encode()?)?;
    }
    sha384(&payload).map_err(|_| SyncError::CrdtBackend("snapshot root hash failed"))
}

/// Builds the signing payload for a checkpoint.
fn checkpoint_payload(checkpoint: &Checkpoint) -> Result<Vec<u8>, SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(CHECKPOINT_DOMAIN);
    payload.extend_from_slice(&checkpoint.encode()?);
    Ok(payload)
}

/// Encodes a document type tag.
const fn doc_type_tag(document_type: DocumentType) -> u8 {
    match document_type {
        DocumentType::ChatLog => 1,
        DocumentType::WikiPage => 2,
        DocumentType::Structured => 3,
    }
}

/// Decodes a document type tag.
const fn doc_type_from_tag(tag: u8) -> Result<DocumentType, SyncError> {
    match tag {
        1 => Ok(DocumentType::ChatLog),
        2 => Ok(DocumentType::WikiPage),
        3 => Ok(DocumentType::Structured),
        _ => Err(SyncError::InvalidEncoding("unknown document type tag")),
    }
}

/// Encodes a backend kind tag.
const fn backend_tag(kind: CrdtBackendKind) -> u8 {
    match kind {
        CrdtBackendKind::Loro => 1,
        CrdtBackendKind::Automerge => 2,
        CrdtBackendKind::Yrs => 3,
    }
}

/// Decodes a backend kind tag.
const fn backend_from_tag(tag: u8) -> Result<CrdtBackendKind, SyncError> {
    match tag {
        1 => Ok(CrdtBackendKind::Loro),
        2 => Ok(CrdtBackendKind::Automerge),
        3 => Ok(CrdtBackendKind::Yrs),
        _ => Err(SyncError::InvalidEncoding("unknown backend kind tag")),
    }
}
