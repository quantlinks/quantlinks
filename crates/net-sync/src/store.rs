// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Crash-safe persistent sync room storage with append-only incremental
//! event/receipt/document records, periodic atomic checkpoints, and signed log
//! verification on reload.
#![allow(
    clippy::too_many_lines,
    reason = "persistence framing, verification, and migration share bounded binary codecs"
)]

use alloc::string::String;
use alloc::vec::Vec;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};

use crate::error::SyncError;
use crate::log::{EventLog, MAX_LOG_EVENTS, SignedEvent};
use crate::receipt::DeliveryReceipt;
use crate::room::{
    CompactionPolicy, CompactionResult, DocumentSnapshot, E0LogBatch, SignedCheckpoint, SyncRoom,
    snapshot_root_hash,
};
use crate::wire::{SyncReader, put_bytes, put_hash, put_str, put_u8, put_u32, put_u64};

/// Persistence file magic.
const STORE_MAGIC: [u8; 4] = *b"QLSR";
/// Legacy full-snapshot persistence format version.
const STORE_VERSION_V1: u8 = 1;
/// Incremental base-plus-journal persistence format version.
const STORE_VERSION: u8 = 2;
/// Maximum accepted persisted room file bytes.
pub const MAX_PERSISTED_ROOM_BYTES: usize = 64 * 1024 * 1024;
/// Maximum stored receipts per room file.
const MAX_PERSISTED_RECEIPTS: usize = 4_096;
/// Magic prefix for each append-only journal record.
const RECORD_MAGIC: [u8; 4] = *b"QLJR";
/// Journal record kind for a signed event.
const RECORD_KIND_EVENT: u8 = 1;
/// Journal record kind for a signed delivery receipt.
const RECORD_KIND_RECEIPT: u8 = 2;
/// Journal record kind for a document snapshot mutation.
const RECORD_KIND_DOCUMENT: u8 = 3;
/// Journal record kind for a document snapshot bound to the verified log head.
const RECORD_KIND_DOCUMENT_BOUND: u8 = 4;
/// Fixed journal record header: magic, kind, payload length.
const RECORD_HEADER_BYTES: usize = 9;
/// Checksum trailer length for each journal record.
const RECORD_CHECKSUM_BYTES: usize = 48;
/// Fixed overhead of a journal record excluding its payload.
const RECORD_OVERHEAD_BYTES: usize = 57;
/// Fixed v2 container header length.
const STORE_V2_HEADER_BYTES: usize = 57;
/// Maximum journal records before an automatic atomic base checkpoint.
const MAX_JOURNAL_RECORDS: usize = 256;
/// Maximum journal bytes before an automatic atomic base checkpoint.
const MAX_JOURNAL_BYTES: usize = 4 * 1024 * 1024;
/// Domain separator for journal record checksums.
const RECORD_DOMAIN: &[u8] = b"quantlinks.sync.store-record.v1";
/// Domain separator for the v2 base checksum.
const BASE_DOMAIN: &[u8] = b"quantlinks.sync.store-base.v1";
/// Domain separator for store-level checkpoint signatures.
const STORE_CHECKPOINT_DOMAIN: &[u8] = b"quantlinks.sync.store-checkpoint.v1";
/// Domain separator for receipt commitment roots.
const RECEIPT_ROOT_DOMAIN: &[u8] = b"quantlinks.sync.store-receipts.v1";

/// A durable `net-sync` room that verifies and persists its state with an
/// append-only journal and periodic atomic checkpoints.
#[derive(Debug)]
pub struct PersistentSyncRoom {
    /// Destination file path.
    path: PathBuf,
    /// Peer identifier used for newly created documents.
    peer_id: u64,
    /// In-memory room state.
    room: SyncRoom,
    /// Verified delivery receipts retained for replay.
    receipts: Vec<DeliveryReceipt>,
    /// Last signed checkpoint, if any.
    checkpoint: Option<SignedCheckpoint>,
    /// Document snapshots captured at the signed checkpoint event count.
    checkpoint_snapshots: Option<Vec<DocumentSnapshot>>,
    /// Store-level signed commitment to checkpoint receipts.
    store_checkpoint: Option<StoreCheckpoint>,
    /// File length of the latest atomic base before journal records.
    base_bytes: usize,
    /// Total bytes of journal records appended after the base.
    journal_bytes: usize,
    /// Number of journal records appended after the base.
    journal_records: usize,
}

/// Signed persistence-level commitment over a room checkpoint and receipts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoreCheckpoint {
    /// Room identifier.
    room_id: String,
    /// SHA-384 of the canonical encoded room checkpoint.
    checkpoint_hash: [u8; 48],
    /// Number of room receipts covered by `receipt_root`.
    receipt_count: u64,
    /// Root hash over canonical receipt encodings.
    receipt_root: [u8; 48],
    /// Signer principal.
    signer: DidKey,
    /// ML-DSA-87 signature over the store checkpoint payload.
    signature: Vec<u8>,
}

impl StoreCheckpoint {
    /// Signs a store checkpoint over the room checkpoint and receipts.
    fn sign(
        room_id: &str,
        checkpoint: &SignedCheckpoint,
        receipts: &[DeliveryReceipt],
        key: &SignatureKeyPair,
    ) -> Result<Self, SyncError> {
        let checkpoint_bytes = checkpoint.encode()?;
        let checkpoint_hash = sha384(&checkpoint_bytes)
            .map_err(|_| SyncError::CrdtBackend("store checkpoint hash failed"))?;
        let receipt_count = u64::try_from(receipts.len())
            .map_err(|_| SyncError::InvalidEncoding("receipt count overflow"))?;
        let receipt_root = receipt_root(room_id, receipts)?;
        let payload =
            store_checkpoint_payload(room_id, &checkpoint_hash, receipt_count, &receipt_root)?;
        let signer = DidKey::from_verifying_key(key.public_key().clone());
        let signature = sign(key.secret_key(), &payload)
            .map_err(|_| SyncError::CrdtBackend("store checkpoint signing failed"))?;
        Ok(Self {
            room_id: String::from(room_id),
            checkpoint_hash,
            receipt_count,
            receipt_root,
            signer,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies the store checkpoint signature.
    fn verify_signature(&self) -> Result<(), SyncError> {
        let payload = store_checkpoint_payload(
            &self.room_id,
            &self.checkpoint_hash,
            self.receipt_count,
            &self.receipt_root,
        )?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SyncError::SnapshotInvalid("bad store checkpoint signature"))?;
        verify(self.signer.verifying_key(), &payload, &signature)
            .map_err(|_| SyncError::SignatureInvalid)
    }

    /// Encodes the store checkpoint canonically.
    fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_str(&mut out, &self.room_id)?;
        put_hash(&mut out, &self.checkpoint_hash);
        put_u64(&mut out, self.receipt_count);
        put_hash(&mut out, &self.receipt_root);
        put_str(&mut out, &self.signer.to_did_string())?;
        put_bytes(&mut out, &self.signature)?;
        Ok(out)
    }

    /// Decodes a store checkpoint strictly.
    fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let room_id = reader.string()?;
        let checkpoint_hash = reader.hash()?;
        let receipt_count = reader.u64()?;
        let receipt_root = reader.hash()?;
        let signer_text = reader.string()?;
        let signer = DidKey::parse(&signer_text)
            .map_err(|_| SyncError::InvalidEncoding("invalid store checkpoint signer did"))?;
        let signature = reader.bytes()?;
        reader.finish()?;
        Ok(Self {
            room_id,
            checkpoint_hash,
            receipt_count,
            receipt_root,
            signer,
            signature,
        })
    }
}

/// Decoded v2 base payload contents.
struct DecodedBase {
    /// Room identifier.
    room_id: String,
    /// Ordered signed events in the base log.
    events: Vec<SignedEvent>,
    /// Document snapshots at the base point.
    snapshots: Vec<DocumentSnapshot>,
    /// Delivery receipts at the base point.
    receipts: Vec<DeliveryReceipt>,
    /// Optional checkpoint block.
    checkpoint: Option<DecodedCheckpoint>,
}

/// Verified checkpoint block and trusted state counts.
struct VerifiedCheckpoint {
    /// Verified signed room checkpoint.
    signed: SignedCheckpoint,
    /// Snapshots anchored by the checkpoint.
    snapshots: Vec<DocumentSnapshot>,
    /// Optional verified store checkpoint.
    store_checkpoint: Option<StoreCheckpoint>,
    /// Number of checkpoint-authenticated events at the log prefix.
    trusted_event_count: usize,
    /// Checkpoint head hash at the trusted prefix boundary.
    trusted_event_head: Option<[u8; 48]>,
    /// Number of checkpoint-authenticated receipts at the receipt prefix.
    trusted_receipt_count: usize,
}

/// Decoded base checkpoint block from a v2 container.
struct DecodedCheckpoint {
    /// Signed room checkpoint.
    signed: SignedCheckpoint,
    /// Explicit anchor snapshots when they differ from the base snapshots.
    anchor_snapshots: Option<Vec<DocumentSnapshot>>,
    /// Optional store-level checkpoint commitment.
    store_checkpoint: Option<StoreCheckpoint>,
}

/// One decoded append-only journal record.
enum JournalRecord {
    /// Signed log event.
    Event(SignedEvent),
    /// Signed delivery receipt.
    Receipt(DeliveryReceipt),
    /// Full document snapshot mutation (document add or delta merge).
    Document {
        /// Snapshot payload.
        snapshot: DocumentSnapshot,
        /// Verified log length this snapshot was bound to, when present.
        event_count: Option<u64>,
        /// Verified log head hash this snapshot was bound to, when present.
        head_hash: Option<[u8; 48]>,
    },
}

/// Decoded persisted room state.
struct DecodedRoom {
    /// Reconstructed sync room.
    room: SyncRoom,
    /// Verified receipts.
    receipts: Vec<DeliveryReceipt>,
    /// Verified checkpoint.
    checkpoint: Option<SignedCheckpoint>,
    /// Snapshots anchored by the checkpoint, when a checkpoint exists.
    checkpoint_snapshots: Option<Vec<DocumentSnapshot>>,
    /// Store-level checkpoint commitment, when present.
    store_checkpoint: Option<StoreCheckpoint>,
    /// Length of the atomic base in the persisted file.
    base_bytes: usize,
    /// Length of valid journal records after the base.
    journal_bytes: usize,
    /// Number of valid journal records after the base.
    journal_records: usize,
    /// Valid prefix length of the persisted file.
    valid_len: usize,
    /// Whether the loaded file was the legacy v1 format.
    legacy_v1: bool,
}

impl PersistentSyncRoom {
    /// Opens an existing persisted room or creates a new empty room file.
    ///
    /// # Errors
    ///
    /// Returns I/O, encoding, log chain, snapshot, checkpoint, or receipt errors.
    pub fn open(path: &Path, room_id: &str, peer_id: u64) -> Result<Self, SyncError> {
        if path.is_file() {
            let bytes = fs::read(path).map_err(|_| SyncError::Io("cannot read sync room file"))?;
            if bytes.len() > MAX_PERSISTED_ROOM_BYTES {
                return Err(SyncError::InvalidEncoding("sync room file exceeds limit"));
            }
            let loaded = decode_room(&bytes)?;
            if loaded.room.room_id() != room_id {
                return Err(SyncError::InvalidConfig(
                    "persisted room id does not match requested room",
                ));
            }
            if loaded.valid_len < bytes.len() {
                truncate_file(path, loaded.valid_len)?;
            }
            let mut persisted = Self {
                path: path.to_path_buf(),
                peer_id,
                room: loaded.room,
                receipts: loaded.receipts,
                checkpoint: loaded.checkpoint,
                checkpoint_snapshots: loaded.checkpoint_snapshots,
                store_checkpoint: loaded.store_checkpoint,
                base_bytes: loaded.base_bytes,
                journal_bytes: loaded.journal_bytes,
                journal_records: loaded.journal_records,
            };
            if loaded.legacy_v1 {
                persisted.persist()?;
            }
            return Ok(persisted);
        }
        let room = SyncRoom::new(room_id)?;
        let mut persisted = Self {
            path: path.to_path_buf(),
            peer_id,
            room,
            receipts: Vec::new(),
            checkpoint: None,
            checkpoint_snapshots: None,
            store_checkpoint: None,
            base_bytes: 0,
            journal_bytes: 0,
            journal_records: 0,
        };
        persisted.persist()?;
        Ok(persisted)
    }

    /// Returns the persistence path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the configured peer identifier.
    #[must_use]
    pub const fn peer_id(&self) -> u64 {
        self.peer_id
    }

    /// Returns the in-memory room.
    #[must_use]
    pub const fn room(&self) -> &SyncRoom {
        &self.room
    }

    /// Returns retained signed receipts.
    #[must_use]
    pub fn receipts(&self) -> &[DeliveryReceipt] {
        &self.receipts
    }

    /// Returns the last signed checkpoint, if present.
    #[must_use]
    pub const fn stored_checkpoint(&self) -> Option<&SignedCheckpoint> {
        self.checkpoint.as_ref()
    }

    /// Returns a document's state vector for delta exchange.
    ///
    /// # Errors
    ///
    /// Returns not-found or backend errors.
    pub fn document_state_vector(&mut self, document_id: &str) -> Result<Vec<u8>, SyncError> {
        self.room.document_state_vector(document_id)
    }

    /// Returns a document's converged text.
    ///
    /// # Errors
    ///
    /// Returns not-found or backend errors.
    pub fn document_text(&self, document_id: &str) -> Result<String, SyncError> {
        self.room.document_text(document_id)
    }

    /// Returns the ordered signed events persisted in this room.
    #[must_use]
    pub fn events(&self) -> &[SignedEvent] {
        self.room.log().events()
    }

    /// Adds a document and appends its snapshot record.
    ///
    /// # Errors
    ///
    /// Returns duplicate/backend/I/O errors.
    pub fn add_document(
        &mut self,
        document_id: &str,
        document_type: crate::crdt::DocumentType,
    ) -> Result<(), SyncError> {
        self.room
            .add_document(document_id, document_type, self.peer_id)?;
        let snapshot = self.room.document_snapshot_one(document_id)?;
        self.append_document_snapshot(&snapshot)
    }

    /// Applies a local operation, appends its signed event, and journals it.
    ///
    /// # Errors
    ///
    /// Returns CRDT, signing, chain, projection, or I/O errors.
    pub fn apply_local_op(
        &mut self,
        document_id: &str,
        op: crate::crdt::SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<SignedEvent, SyncError> {
        let event = self.room.apply_local_op(document_id, op, author_key)?;
        self.append_event(&event)?;
        Ok(event)
    }

    /// Applies a remote signed event and journals the resulting log event.
    ///
    /// # Errors
    ///
    /// Returns chain, signature, projection, or I/O errors.
    pub fn apply_remote_event(&mut self, signed: SignedEvent) -> Result<(), SyncError> {
        self.room.apply_remote_event(signed)?;
        self.append_last_event()
    }

    /// Applies a binary delta message and journals the affected document.
    ///
    /// # Errors
    ///
    /// Returns decoding/backend/I/O errors.
    pub fn apply_delta_message(&mut self, bytes: &[u8]) -> Result<(), SyncError> {
        let document_id = self.room.apply_delta_message_to_document(bytes)?;
        let snapshot = self.room.document_snapshot_one(&document_id)?;
        self.append_document_snapshot(&snapshot)
    }

    /// Produces a delta message for a peer state vector.
    ///
    /// # Errors
    ///
    /// Returns document/backend/encoding errors.
    pub fn delta_message(
        &mut self,
        document_id: &str,
        peer_state_vector: &[u8],
    ) -> Result<Vec<u8>, SyncError> {
        self.room.delta_message(document_id, peer_state_vector)
    }

    /// Records a signed attachment handle and journals its offload event.
    ///
    /// # Errors
    ///
    /// Returns hash, CRDT, signing, or I/O errors.
    pub fn attach_blob(
        &mut self,
        document_id: &str,
        plaintext: &[u8],
        author_key: &SignatureKeyPair,
    ) -> Result<crate::projection::AttachmentHandle, SyncError> {
        let handle = self.room.attach_blob(document_id, plaintext, author_key)?;
        self.append_last_event()?;
        Ok(handle)
    }

    /// Verifies/records a delivery receipt and journals it when new.
    ///
    /// # Errors
    ///
    /// Returns signature, monotonicity, quota, or I/O errors.
    pub fn record_receipt(&mut self, receipt: &DeliveryReceipt) -> Result<bool, SyncError> {
        if self.receipts.len() >= MAX_PERSISTED_RECEIPTS {
            return Err(SyncError::ReceiptInvalid("receipt quota exceeded"));
        }
        let recorded = self.room.record_receipt(receipt)?;
        if recorded {
            self.receipts.push(receipt.clone());
            self.append_receipt(receipt)?;
        }
        Ok(recorded)
    }

    /// Creates and stores a signed checkpoint, atomically rewriting the base.
    ///
    /// # Errors
    ///
    /// Returns snapshot, signing, or I/O errors.
    pub fn checkpoint(
        &mut self,
        key: &SignatureKeyPair,
    ) -> Result<(Vec<DocumentSnapshot>, SignedCheckpoint), SyncError> {
        let (snapshots, checkpoint) = self.room.checkpoint(key)?;
        let store_checkpoint =
            StoreCheckpoint::sign(self.room.room_id(), &checkpoint, &self.receipts, key)?;
        self.checkpoint = Some(checkpoint.clone());
        self.checkpoint_snapshots = Some(snapshots.clone());
        self.store_checkpoint = Some(store_checkpoint);
        self.write_base(&snapshots)?;
        Ok((snapshots, checkpoint))
    }

    /// Runs compaction when the policy requests it and atomically rewrites the base.
    ///
    /// # Errors
    ///
    /// Returns snapshot, signing, or I/O errors.
    pub fn maybe_compact<P: CompactionPolicy>(
        &mut self,
        policy: &P,
        key: &SignatureKeyPair,
    ) -> Result<Option<CompactionResult>, SyncError> {
        let compacted = self.room.maybe_compact(policy, key)?;
        if let Some(result) = &compacted {
            let store_checkpoint = StoreCheckpoint::sign(
                self.room.room_id(),
                &result.checkpoint,
                &self.receipts,
                key,
            )?;
            self.checkpoint = Some(result.checkpoint.clone());
            self.checkpoint_snapshots = Some(result.snapshots.clone());
            self.store_checkpoint = Some(store_checkpoint);
            self.write_base(&result.snapshots)?;
        }
        Ok(compacted)
    }

    /// Builds an E0 signed log batch for the current room.
    ///
    /// # Errors
    ///
    /// Returns chain, checkpoint, or signing errors.
    pub fn e0_batch(&mut self, key: &SignatureKeyPair) -> Result<E0LogBatch, SyncError> {
        self.room.e0_batch(key)
    }

    /// Persists the current room state as a new atomic base checkpoint.
    ///
    /// # Errors
    ///
    /// Returns encoding or file I/O errors.
    pub fn persist(&mut self) -> Result<(), SyncError> {
        let snapshots = self.room.document_snapshots()?;
        self.write_base(&snapshots)
    }

    /// Writes a complete v2 base atomically and resets journal accounting.
    fn write_base(&mut self, snapshots: &[DocumentSnapshot]) -> Result<(), SyncError> {
        self.reconcile_checkpoint(snapshots);
        let base = encode_base(
            &self.room,
            snapshots,
            self.peer_id,
            &self.receipts,
            self.checkpoint.as_ref(),
            self.checkpoint_snapshots.as_deref(),
            self.store_checkpoint.as_ref(),
        )?;
        let full = encode_container(&base)?;
        if full.len() > MAX_PERSISTED_ROOM_BYTES {
            return Err(SyncError::InvalidEncoding("sync room file exceeds limit"));
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| SyncError::Io("cannot create sync room directory"))?;
        }
        let temp = self.path.with_extension("tmp");
        {
            let mut file = File::create(&temp)
                .map_err(|_| SyncError::Io("cannot write sync room temp file"))?;
            file.write_all(&full)
                .map_err(|_| SyncError::Io("cannot write sync room temp file"))?;
            file.sync_all()
                .map_err(|_| SyncError::Io("cannot sync sync room temp file"))?;
        }
        replace_file(&temp, &self.path)?;
        self.base_bytes = full.len();
        self.journal_bytes = 0;
        self.journal_records = 0;
        Ok(())
    }

    /// Drops a checkpoint whose anchor no longer matches the stored snapshots
    /// or log coverage.
    fn reconcile_checkpoint(&mut self, snapshots: &[DocumentSnapshot]) {
        let Some(signed) = &self.checkpoint else {
            self.checkpoint_snapshots = None;
            self.store_checkpoint = None;
            return;
        };
        let anchor = self.checkpoint_snapshots.as_deref().unwrap_or(snapshots);
        let root_matches = snapshot_root_hash(self.room.room_id(), anchor)
            .is_ok_and(|root| root == signed.checkpoint.snapshot_root);
        let log_len = u64::try_from(self.room.log().events().len()).unwrap_or(u64::MAX);
        if !root_matches || signed.checkpoint.event_count > log_len {
            self.checkpoint = None;
            self.checkpoint_snapshots = None;
            self.store_checkpoint = None;
        }
    }

    /// Appends one signed event record to the journal.
    fn append_event(&mut self, event: &SignedEvent) -> Result<(), SyncError> {
        self.ensure_event_quota()?;
        let payload = event.encode()?;
        self.append_record(RECORD_KIND_EVENT, &payload)
    }

    /// Appends the last room log event to the journal without cloning it.
    fn append_last_event(&mut self) -> Result<(), SyncError> {
        self.ensure_event_quota()?;
        let payload = {
            let events = self.room.log().events();
            let event = events
                .last()
                .ok_or(SyncError::Io("missing persisted sync event"))?;
            event.encode()?
        };
        self.append_record(RECORD_KIND_EVENT, &payload)
    }

    /// Rejects event logs beyond the encoded log capacity.
    fn ensure_event_quota(&self) -> Result<(), SyncError> {
        if self.room.log().events().len() > MAX_LOG_EVENTS {
            return Err(SyncError::InvalidEncoding("log batch too large"));
        }
        Ok(())
    }

    /// Appends one delivery receipt record to the journal.
    fn append_receipt(&mut self, receipt: &DeliveryReceipt) -> Result<(), SyncError> {
        let payload = receipt.encode()?;
        self.append_record(RECORD_KIND_RECEIPT, &payload)
    }

    /// Appends one document snapshot mutation record bound to the verified log.
    fn append_document_snapshot(&mut self, snapshot: &DocumentSnapshot) -> Result<(), SyncError> {
        let mut payload = Vec::new();
        let event_count = u64::try_from(self.room.log().events().len())
            .map_err(|_| SyncError::InvalidEncoding("event count overflow"))?;
        put_u64(&mut payload, event_count);
        match self.room.log().head_hash() {
            Some(head) => {
                put_u8(&mut payload, 1);
                put_hash(&mut payload, &head);
            }
            None => put_u8(&mut payload, 0),
        }
        put_bytes(&mut payload, &snapshot.encode()?)?;
        self.append_record(RECORD_KIND_DOCUMENT_BOUND, &payload)
    }

    /// Appends a framed, checksummed record and periodically checkpoints.
    fn append_record(&mut self, kind: u8, payload: &[u8]) -> Result<(), SyncError> {
        let record = encode_record(kind, payload)?;
        let projected = self
            .base_bytes
            .saturating_add(self.journal_bytes)
            .saturating_add(record.len());
        if projected > MAX_PERSISTED_ROOM_BYTES {
            // The in-memory state already includes the mutation, so an atomic
            // base rewrite persists it without appending a duplicate record.
            self.persist()?;
            return Ok(());
        }
        let mut file = OpenOptions::new()
            .append(true)
            .open(&self.path)
            .map_err(|_| SyncError::Io("cannot open sync room journal"))?;
        file.write_all(&record)
            .map_err(|_| SyncError::Io("cannot append sync room record"))?;
        file.sync_data()
            .map_err(|_| SyncError::Io("cannot sync sync room journal"))?;
        self.journal_bytes = self.journal_bytes.saturating_add(record.len());
        self.journal_records = self.journal_records.saturating_add(1);
        if self.journal_records >= MAX_JOURNAL_RECORDS || self.journal_bytes >= MAX_JOURNAL_BYTES {
            self.persist()?;
        }
        Ok(())
    }
}

/// Truncates an uncommitted torn tail left by an interrupted journal append.
fn truncate_file(path: &Path, valid_len: usize) -> Result<(), SyncError> {
    let len = u64::try_from(valid_len)
        .map_err(|_| SyncError::InvalidEncoding("sync room length overflow"))?;
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|_| SyncError::Io("cannot repair sync room journal"))?;
    file.set_len(len)
        .map_err(|_| SyncError::Io("cannot truncate sync room journal"))?;
    file.sync_all()
        .map_err(|_| SyncError::Io("cannot sync repaired sync room journal"))
}

/// Replaces `dest` with `temp` without deleting the live file first.
fn replace_file(temp: &Path, dest: &Path) -> Result<(), SyncError> {
    match fs::rename(temp, dest) {
        Ok(()) => Ok(()),
        Err(_) if dest.exists() => {
            let backup = dest.with_extension("bak");
            fs::rename(dest, &backup)
                .map_err(|_| SyncError::Io("cannot stage sync room replacement"))?;
            if fs::rename(temp, dest).is_ok() {
                let _ignored = fs::remove_file(&backup);
                Ok(())
            } else {
                let _ignored = fs::rename(&backup, dest);
                Err(SyncError::Io("cannot replace sync room file"))
            }
        }
        Err(_) => Err(SyncError::Io("cannot replace sync room file")),
    }
}

/// Computes the canonical receipt commitment root.
fn receipt_root(room_id: &str, receipts: &[DeliveryReceipt]) -> Result<[u8; 48], SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(RECEIPT_ROOT_DOMAIN);
    put_str(&mut payload, room_id)?;
    let count = u64::try_from(receipts.len())
        .map_err(|_| SyncError::InvalidEncoding("receipt count overflow"))?;
    put_u64(&mut payload, count);
    for receipt in receipts {
        put_bytes(&mut payload, &receipt.encode()?)?;
    }
    sha384(&payload).map_err(|_| SyncError::CrdtBackend("receipt root hash failed"))
}

/// Builds the signed store checkpoint payload.
fn store_checkpoint_payload(
    room_id: &str,
    checkpoint_hash: &[u8; 48],
    receipt_count: u64,
    receipt_root: &[u8; 48],
) -> Result<Vec<u8>, SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(STORE_CHECKPOINT_DOMAIN);
    put_str(&mut payload, room_id)?;
    put_hash(&mut payload, checkpoint_hash);
    put_u64(&mut payload, receipt_count);
    put_hash(&mut payload, receipt_root);
    Ok(payload)
}

/// Computes the checksum for a journal record kind and payload.
fn record_checksum(kind: u8, payload: &[u8]) -> Result<[u8; 48], SyncError> {
    let mut data = Vec::new();
    data.extend_from_slice(RECORD_DOMAIN);
    put_u8(&mut data, kind);
    data.extend_from_slice(payload);
    sha384(&data).map_err(|_| SyncError::CrdtBackend("store record checksum failed"))
}

/// Encodes one framed, checksummed journal record.
fn encode_record(kind: u8, payload: &[u8]) -> Result<Vec<u8>, SyncError> {
    if payload.len() > MAX_PERSISTED_ROOM_BYTES {
        return Err(SyncError::InvalidEncoding("sync room record exceeds limit"));
    }
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| SyncError::InvalidEncoding("sync room record too large"))?;
    let checksum = record_checksum(kind, payload)?;
    let mut out = Vec::new();
    out.extend_from_slice(&RECORD_MAGIC);
    put_u8(&mut out, kind);
    put_u32(&mut out, payload_len);
    out.extend_from_slice(payload);
    out.extend_from_slice(&checksum);
    Ok(out)
}

/// Decodes all complete journal records and returns the consumed byte length.
fn decode_records(rest: &[u8]) -> Result<(Vec<JournalRecord>, usize), SyncError> {
    let mut records = Vec::new();
    let mut pos = 0_usize;
    while pos < rest.len() {
        let remaining = rest.len().saturating_sub(pos);
        let slice = rest
            .get(pos..)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
        if remaining < RECORD_HEADER_BYTES {
            let prefix_len = remaining.min(RECORD_MAGIC.len());
            let prefix = slice
                .get(..prefix_len)
                .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
            let magic_prefix = RECORD_MAGIC
                .as_slice()
                .get(..prefix_len)
                .ok_or(SyncError::InvalidEncoding("invalid sync room record magic"))?;
            if prefix != magic_prefix {
                return Err(SyncError::InvalidEncoding("invalid sync room record magic"));
            }
            break;
        }
        let magic = slice
            .get(..4)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
        if magic != RECORD_MAGIC.as_slice() {
            return Err(SyncError::InvalidEncoding("invalid sync room record magic"));
        }
        let kind = *slice
            .get(4)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
        let len_bytes: [u8; 4] = slice
            .get(5..9)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated sync room record"))?;
        let payload_len = usize::try_from(u32::from_be_bytes(len_bytes))
            .map_err(|_| SyncError::InvalidEncoding("record length overflow"))?;
        if payload_len > MAX_PERSISTED_ROOM_BYTES {
            return Err(SyncError::InvalidEncoding("sync room record exceeds limit"));
        }
        let total = RECORD_OVERHEAD_BYTES
            .checked_add(payload_len)
            .ok_or(SyncError::InvalidEncoding("record length overflow"))?;
        if remaining < total {
            break;
        }
        let payload_end = RECORD_HEADER_BYTES
            .checked_add(payload_len)
            .ok_or(SyncError::InvalidEncoding("record length overflow"))?;
        let checksum_end = payload_end
            .checked_add(RECORD_CHECKSUM_BYTES)
            .ok_or(SyncError::InvalidEncoding("record length overflow"))?;
        let payload = slice
            .get(RECORD_HEADER_BYTES..payload_end)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
        let checksum_slice = slice
            .get(payload_end..checksum_end)
            .ok_or(SyncError::InvalidEncoding("truncated sync room record"))?;
        let checksum: [u8; 48] = checksum_slice
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated sync room checksum"))?;
        if checksum != record_checksum(kind, payload)? {
            return Err(SyncError::InvalidEncoding(
                "sync room record checksum mismatch",
            ));
        }
        let record = match kind {
            RECORD_KIND_EVENT => JournalRecord::Event(SignedEvent::decode(payload)?),
            RECORD_KIND_RECEIPT => JournalRecord::Receipt(DeliveryReceipt::decode(payload)?),
            RECORD_KIND_DOCUMENT => JournalRecord::Document {
                snapshot: DocumentSnapshot::decode(payload)?,
                event_count: None,
                head_hash: None,
            },
            RECORD_KIND_DOCUMENT_BOUND => {
                let mut reader = SyncReader::new(payload);
                let event_count = reader.u64()?;
                let head_hash = match reader.u8()? {
                    0 => None,
                    1 => Some(reader.hash()?),
                    _ => {
                        return Err(SyncError::InvalidEncoding(
                            "invalid document journal head flag",
                        ));
                    }
                };
                let snapshot_bytes = reader.bytes()?;
                reader.finish()?;
                JournalRecord::Document {
                    snapshot: DocumentSnapshot::decode(&snapshot_bytes)?,
                    event_count: Some(event_count),
                    head_hash,
                }
            }
            _ => return Err(SyncError::InvalidEncoding("unknown sync room record kind")),
        };
        records.push(record);
        pos = pos
            .checked_add(total)
            .ok_or(SyncError::InvalidEncoding("record length overflow"))?;
    }
    Ok((records, pos))
}

/// Computes the SHA-384 checksum over the v2 base payload.
fn base_hash(base: &[u8]) -> Result<[u8; 48], SyncError> {
    let mut data = Vec::new();
    data.extend_from_slice(BASE_DOMAIN);
    data.extend_from_slice(base);
    sha384(&data).map_err(|_| SyncError::CrdtBackend("store base hash failed"))
}

/// Wraps a v2 base payload in the container header.
fn encode_container(base: &[u8]) -> Result<Vec<u8>, SyncError> {
    let base_len = u32::try_from(base.len())
        .map_err(|_| SyncError::InvalidEncoding("sync room base too large"))?;
    let hash = base_hash(base)?;
    let mut out = Vec::new();
    out.extend_from_slice(&STORE_MAGIC);
    put_u8(&mut out, STORE_VERSION);
    put_u32(&mut out, base_len);
    put_hash(&mut out, &hash);
    out.extend_from_slice(base);
    Ok(out)
}

/// Encodes a list of document snapshots.
fn put_snapshots(out: &mut Vec<u8>, snapshots: &[DocumentSnapshot]) -> Result<(), SyncError> {
    let count = u32::try_from(snapshots.len())
        .map_err(|_| SyncError::InvalidEncoding("snapshot count overflow"))?;
    put_u32(out, count);
    for snapshot in snapshots {
        put_bytes(out, &snapshot.encode()?)?;
    }
    Ok(())
}

/// Decodes a list of document snapshots.
fn read_snapshots(reader: &mut SyncReader<'_>) -> Result<Vec<DocumentSnapshot>, SyncError> {
    let count = reader.u32()?;
    let mut snapshots = Vec::new();
    for _ in 0..count {
        let snapshot_bytes = reader.bytes()?;
        snapshots.push(DocumentSnapshot::decode(&snapshot_bytes)?);
    }
    Ok(snapshots)
}

/// Encodes the v2 base payload.
fn encode_base(
    room: &SyncRoom,
    snapshots: &[DocumentSnapshot],
    peer_id: u64,
    receipts: &[DeliveryReceipt],
    checkpoint: Option<&SignedCheckpoint>,
    checkpoint_snapshots: Option<&[DocumentSnapshot]>,
    store_checkpoint: Option<&StoreCheckpoint>,
) -> Result<Vec<u8>, SyncError> {
    let events = room.log().events();
    if events.len() > MAX_LOG_EVENTS {
        return Err(SyncError::InvalidEncoding("log batch too large"));
    }
    let mut out = Vec::new();
    put_str(&mut out, room.room_id())?;
    put_u64(&mut out, peer_id);
    let event_count = u32::try_from(events.len())
        .map_err(|_| SyncError::InvalidEncoding("event count overflow"))?;
    put_u32(&mut out, event_count);
    for event in events {
        put_bytes(&mut out, &event.encode()?)?;
    }
    put_snapshots(&mut out, snapshots)?;
    let receipt_count = u32::try_from(receipts.len())
        .map_err(|_| SyncError::InvalidEncoding("receipt count overflow"))?;
    put_u32(&mut out, receipt_count);
    for receipt in receipts {
        put_bytes(&mut out, &receipt.encode()?)?;
    }
    match checkpoint {
        Some(signed) => {
            put_u8(&mut out, 1);
            put_bytes(&mut out, &signed.encode()?)?;
            let anchor = checkpoint_snapshots.unwrap_or(snapshots);
            if anchor == snapshots {
                put_u8(&mut out, 0);
            } else {
                put_u8(&mut out, 1);
                put_snapshots(&mut out, anchor)?;
            }
            match store_checkpoint {
                Some(store) => {
                    put_u8(&mut out, 1);
                    put_bytes(&mut out, &store.encode()?)?;
                }
                None => put_u8(&mut out, 0),
            }
        }
        None => put_u8(&mut out, 0),
    }
    Ok(out)
}

/// Decodes a v2 base payload.
fn decode_base(base_bytes: &[u8]) -> Result<DecodedBase, SyncError> {
    let mut reader = SyncReader::new(base_bytes);
    let room_id = reader.string()?;
    let _peer_id = reader.u64()?;
    let event_count = reader.u32()?;
    if usize::try_from(event_count).unwrap_or(usize::MAX) > MAX_LOG_EVENTS {
        return Err(SyncError::InvalidEncoding("log batch too large"));
    }
    let mut events = Vec::new();
    for _ in 0..event_count {
        let event_bytes = reader.bytes()?;
        events.push(SignedEvent::decode(&event_bytes)?);
    }
    let snapshots = read_snapshots(&mut reader)?;
    let receipt_count = reader.u32()?;
    if usize::try_from(receipt_count).unwrap_or(usize::MAX) > MAX_PERSISTED_RECEIPTS {
        return Err(SyncError::InvalidEncoding("receipt count exceeds limit"));
    }
    let mut receipts = Vec::new();
    for _ in 0..receipt_count {
        let receipt_bytes = reader.bytes()?;
        receipts.push(DeliveryReceipt::decode(&receipt_bytes)?);
    }
    let checkpoint = match reader.u8()? {
        0 => None,
        1 => {
            let checkpoint_bytes = reader.bytes()?;
            let signed = SignedCheckpoint::decode(&checkpoint_bytes)?;
            let anchor_snapshots = match reader.u8()? {
                0 => None,
                1 => Some(read_snapshots(&mut reader)?),
                _ => return Err(SyncError::InvalidEncoding("invalid checkpoint anchor flag")),
            };
            let store_checkpoint = match reader.u8()? {
                0 => None,
                1 => {
                    let store_bytes = reader.bytes()?;
                    Some(StoreCheckpoint::decode(&store_bytes)?)
                }
                _ => return Err(SyncError::InvalidEncoding("invalid store checkpoint flag")),
            };
            Some(DecodedCheckpoint {
                signed,
                anchor_snapshots,
                store_checkpoint,
            })
        }
        _ => return Err(SyncError::InvalidEncoding("invalid checkpoint flag")),
    };
    reader.finish()?;
    Ok(DecodedBase {
        room_id,
        events,
        snapshots,
        receipts,
        checkpoint,
    })
}

/// Verifies a decoded checkpoint block and its trusted prefix counts.
fn verify_checkpoint_block(
    room_id: &str,
    event_count: usize,
    snapshots: &[DocumentSnapshot],
    base_receipts: &[DeliveryReceipt],
    block: DecodedCheckpoint,
) -> Result<VerifiedCheckpoint, SyncError> {
    block.signed.verify_signature()?;
    if block.signed.checkpoint.room_id != room_id {
        return Err(SyncError::SnapshotInvalid("checkpoint room mismatch"));
    }
    let cp_event_count = usize::try_from(block.signed.checkpoint.event_count)
        .map_err(|_| SyncError::InvalidEncoding("checkpoint event count overflow"))?;
    if cp_event_count > event_count {
        return Err(SyncError::SnapshotInvalid(
            "checkpoint covers more events than stored log",
        ));
    }
    let anchor_slice = block
        .anchor_snapshots
        .as_ref()
        .map_or(snapshots, Vec::as_slice);
    let recomputed_root = snapshot_root_hash(room_id, anchor_slice)?;
    if block.signed.checkpoint.snapshot_root != recomputed_root {
        return Err(SyncError::SnapshotInvalid(
            "checkpoint snapshot root mismatch",
        ));
    }
    let trusted_receipt_count = if let Some(store) = &block.store_checkpoint {
        store.verify_signature()?;
        if store.room_id != room_id {
            return Err(SyncError::SnapshotInvalid("store checkpoint room mismatch"));
        }
        let signed_bytes = block.signed.encode()?;
        let signed_hash = sha384(&signed_bytes)
            .map_err(|_| SyncError::CrdtBackend("store checkpoint hash failed"))?;
        if store.checkpoint_hash != signed_hash {
            return Err(SyncError::SnapshotInvalid("store checkpoint hash mismatch"));
        }
        let receipt_count = usize::try_from(store.receipt_count)
            .map_err(|_| SyncError::InvalidEncoding("receipt count overflow"))?;
        let covered = base_receipts
            .get(..receipt_count)
            .ok_or(SyncError::SnapshotInvalid(
                "store checkpoint covers more receipts than stored",
            ))?;
        if receipt_root(room_id, covered)? != store.receipt_root {
            return Err(SyncError::SnapshotInvalid(
                "store checkpoint receipt root mismatch",
            ));
        }
        receipt_count
    } else {
        0
    };
    let trusted_event_head = block.signed.checkpoint.head_hash;
    let anchor_snapshots = block.anchor_snapshots.unwrap_or_else(|| snapshots.to_vec());
    Ok(VerifiedCheckpoint {
        signed: block.signed,
        snapshots: anchor_snapshots,
        store_checkpoint: block.store_checkpoint,
        trusted_event_count: cp_event_count,
        trusted_event_head,
        trusted_receipt_count,
    })
}

/// Decodes and verifies a persisted room file (v1 or v2).
fn decode_room(bytes: &[u8]) -> Result<DecodedRoom, SyncError> {
    let mut reader = SyncReader::new(bytes);
    let magic = reader.take(4)?;
    if magic != STORE_MAGIC {
        return Err(SyncError::InvalidEncoding("invalid sync room file magic"));
    }
    let version = reader.u8()?;
    match version {
        STORE_VERSION_V1 => decode_room_v1(bytes),
        STORE_VERSION => decode_room_v2(bytes),
        _ => Err(SyncError::InvalidEncoding(
            "unsupported sync room file version",
        )),
    }
}

/// Decodes a v2 base-plus-journal room file.
fn decode_room_v2(bytes: &[u8]) -> Result<DecodedRoom, SyncError> {
    let mut reader = SyncReader::new(bytes);
    let magic = reader.take(4)?;
    if magic != STORE_MAGIC {
        return Err(SyncError::InvalidEncoding("invalid sync room file magic"));
    }
    let version = reader.u8()?;
    if version != STORE_VERSION {
        return Err(SyncError::InvalidEncoding(
            "unsupported sync room file version",
        ));
    }
    let base_len = usize::try_from(reader.u32()?)
        .map_err(|_| SyncError::InvalidEncoding("sync room base length overflow"))?;
    let stored_hash = reader.hash()?;
    let base_bytes = reader.take(base_len)?;
    let base_end = STORE_V2_HEADER_BYTES
        .checked_add(base_len)
        .ok_or(SyncError::InvalidEncoding("sync room base length overflow"))?;
    let rest = bytes
        .get(base_end..)
        .ok_or(SyncError::InvalidEncoding("truncated sync room file"))?;
    if stored_hash != base_hash(base_bytes)? {
        return Err(SyncError::InvalidEncoding(
            "sync room base checksum mismatch",
        ));
    }
    let base = decode_base(base_bytes)?;
    let room_id = base.room_id;
    let events = base.events;
    let snapshots = base.snapshots;
    let base_receipts = base.receipts;
    let checkpoint_block = base.checkpoint;
    let (records, consumed) = decode_records(rest)?;
    let valid_len = base_end
        .checked_add(consumed)
        .ok_or(SyncError::InvalidEncoding("sync room length overflow"))?;
    let verified = match checkpoint_block {
        Some(block) => Some(verify_checkpoint_block(
            &room_id,
            events.len(),
            &snapshots,
            &base_receipts,
            block,
        )?),
        None => None,
    };
    let (
        trusted_event_count,
        trusted_event_head,
        trusted_receipt_count,
        checkpoint,
        checkpoint_snapshots,
        store_checkpoint,
    ) = match verified {
        Some(state) => (
            state.trusted_event_count,
            state.trusted_event_head,
            state.trusted_receipt_count,
            Some(state.signed),
            Some(state.snapshots),
            state.store_checkpoint,
        ),
        None => (0, None, 0, None, None, None),
    };
    let log = EventLog::from_events_trusted_prefix(
        &room_id,
        events,
        trusted_event_count,
        trusted_event_head,
    )?;
    let mut room = SyncRoom::from_verified_parts(&room_id, &snapshots, log)?;
    let mut receipts = Vec::new();
    for (index, receipt) in base_receipts.into_iter().enumerate() {
        if index >= trusted_receipt_count {
            receipt.verify_signature()?;
        }
        let _recorded = room.record_restored_receipt(&receipt)?;
        receipts.push(receipt);
    }
    let journal_records = records.len();
    for record in records {
        match record {
            JournalRecord::Event(signed) => {
                if room.log().events().len() >= MAX_LOG_EVENTS {
                    return Err(SyncError::InvalidEncoding("log batch too large"));
                }
                room.apply_remote_event(signed)?;
            }
            JournalRecord::Receipt(receipt) => {
                if receipts.len() >= MAX_PERSISTED_RECEIPTS {
                    return Err(SyncError::ReceiptInvalid("receipt quota exceeded"));
                }
                let _recorded = room.record_receipt(&receipt)?;
                receipts.push(receipt);
            }
            JournalRecord::Document {
                snapshot,
                event_count,
                head_hash,
            } => {
                if let Some(bound_count) = event_count {
                    let current_count = u64::try_from(room.log().events().len())
                        .map_err(|_| SyncError::InvalidEncoding("event count overflow"))?;
                    if bound_count != current_count || head_hash != room.log().head_hash() {
                        return Err(SyncError::SnapshotInvalid(
                            "journal document is not bound to the verified log head",
                        ));
                    }
                }
                room.apply_journal_document(&snapshot)?;
            }
        }
    }
    Ok(DecodedRoom {
        room,
        receipts,
        checkpoint,
        checkpoint_snapshots,
        store_checkpoint,
        base_bytes: base_end,
        journal_bytes: consumed,
        journal_records,
        valid_len,
        legacy_v1: false,
    })
}

/// Decodes a legacy v1 full-snapshot room file.
fn decode_room_v1(bytes: &[u8]) -> Result<DecodedRoom, SyncError> {
    let mut reader = SyncReader::new(bytes);
    let magic = reader.take(4)?;
    if magic != STORE_MAGIC {
        return Err(SyncError::InvalidEncoding("invalid sync room file magic"));
    }
    let version = reader.u8()?;
    if version != STORE_VERSION_V1 {
        return Err(SyncError::InvalidEncoding(
            "unsupported sync room file version",
        ));
    }
    let room_id = reader.string()?;
    let _peer_id = reader.u64()?;
    let log_bytes = reader.bytes()?;
    let log = EventLog::decode(&log_bytes)?;
    if log.room_id() != room_id {
        return Err(SyncError::InvalidEncoding("log room id mismatch"));
    }
    let snapshots = read_snapshots(&mut reader)?;
    let receipt_count = reader.u32()?;
    if usize::try_from(receipt_count).unwrap_or(usize::MAX) > MAX_PERSISTED_RECEIPTS {
        return Err(SyncError::InvalidEncoding("receipt count exceeds limit"));
    }
    let mut receipts = Vec::new();
    for _ in 0..receipt_count {
        let receipt_bytes = reader.bytes()?;
        let receipt = DeliveryReceipt::decode(&receipt_bytes)?;
        receipt.verify_signature()?;
        receipts.push(receipt);
    }
    let checkpoint = match reader.u8()? {
        0 => None,
        1 => {
            let checkpoint_bytes = reader.bytes()?;
            let signed = SignedCheckpoint::decode(&checkpoint_bytes)?;
            signed.verify_signature()?;
            Some(signed)
        }
        _ => return Err(SyncError::InvalidEncoding("invalid checkpoint flag")),
    };
    reader.finish()?;
    if let Some(signed) = &checkpoint {
        if signed.checkpoint.room_id != room_id {
            return Err(SyncError::SnapshotInvalid("checkpoint room mismatch"));
        }
        let event_count = u64::try_from(log.events().len()).unwrap_or(u64::MAX);
        if signed.checkpoint.event_count > event_count {
            return Err(SyncError::SnapshotInvalid(
                "checkpoint covers more events than stored log",
            ));
        }
        if signed.checkpoint.event_count == event_count
            && signed.checkpoint.head_hash != log.head_hash()
        {
            return Err(SyncError::SnapshotInvalid("checkpoint head hash mismatch"));
        }
        let recomputed_snapshot_root = snapshot_root_hash(&room_id, &snapshots)?;
        if signed.checkpoint.snapshot_root != recomputed_snapshot_root {
            return Err(SyncError::SnapshotInvalid(
                "checkpoint snapshot root mismatch",
            ));
        }
    }
    let mut room = SyncRoom::from_verified_parts(&room_id, &snapshots, log)?;
    for receipt in &receipts {
        let _recorded = room.record_restored_receipt(receipt)?;
    }
    Ok(DecodedRoom {
        room,
        receipts,
        checkpoint_snapshots: if checkpoint.is_some() {
            Some(snapshots)
        } else {
            None
        },
        checkpoint,
        store_checkpoint: None,
        base_bytes: bytes.len(),
        journal_bytes: 0,
        journal_records: 0,
        valid_len: bytes.len(),
        legacy_v1: true,
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "store journal tests assert deterministic persistence fixtures"
    )]

    use super::*;
    use crate::crdt::{DocumentType, SyncDocumentOp};
    use net_crypto::identity_from_seed;

    #[test]
    fn journal_document_cannot_override_verified_log_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bound.bin");
        let author = identity_from_seed(&[51_u8; 32]).unwrap();
        let mut room = PersistentSyncRoom::open(&path, "bound-room", 51).unwrap();
        room.add_document("doc", DocumentType::Structured).unwrap();
        room.apply_local_op(
            "doc",
            SyncDocumentOp::InsertText {
                index: 0,
                text: String::from("hello"),
            },
            &author,
        )
        .unwrap();
        assert_eq!(room.document_text("doc").unwrap(), "hello");
        let event_count = u64::try_from(room.events().len()).unwrap();
        let head = room.room().log().head_hash();

        let empty_path = dir.path().join("empty.bin");
        let mut empty = PersistentSyncRoom::open(&empty_path, "empty-room", 52).unwrap();
        empty.add_document("doc", DocumentType::Structured).unwrap();
        let (snapshots, _) = empty.checkpoint(&author).unwrap();
        let snapshot = snapshots.into_iter().next().unwrap();

        let mut unbound = Vec::new();
        put_u64(&mut unbound, event_count.saturating_add(1));
        match head {
            Some(hash) => {
                put_u8(&mut unbound, 1);
                put_hash(&mut unbound, &hash);
            }
            None => put_u8(&mut unbound, 0),
        }
        put_bytes(&mut unbound, &snapshot.encode().unwrap()).unwrap();
        let bad_record = encode_record(RECORD_KIND_DOCUMENT_BOUND, &unbound).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend_from_slice(&bad_record);
        fs::write(&path, &bytes).unwrap();
        assert!(PersistentSyncRoom::open(&path, "bound-room", 53).is_err());

        let mut bound = Vec::new();
        put_u64(&mut bound, event_count);
        match head {
            Some(hash) => {
                put_u8(&mut bound, 1);
                put_hash(&mut bound, &hash);
            }
            None => put_u8(&mut bound, 0),
        }
        put_bytes(&mut bound, &snapshot.encode().unwrap()).unwrap();
        let good_record = encode_record(RECORD_KIND_DOCUMENT_BOUND, &bound).unwrap();
        let mut restored = fs::read(&path).unwrap();
        restored.truncate(restored.len().saturating_sub(bad_record.len()));
        restored.extend_from_slice(&good_record);
        fs::write(&path, restored).unwrap();
        let reopened = PersistentSyncRoom::open(&path, "bound-room", 54).unwrap();
        assert_eq!(reopened.document_text("doc").unwrap(), "hello");
    }
}
