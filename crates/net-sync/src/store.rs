//! Crash-safe persistent sync room storage with signed log and checkpoint
//! verification on reload.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "persistence framing is bounded by explicit maximum file and record counts"
)]

use alloc::vec::Vec;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_crypto::SignatureKeyPair;

use crate::error::SyncError;
use crate::log::EventLog;
use crate::receipt::DeliveryReceipt;
use crate::room::{
    CompactionPolicy, CompactionResult, DocumentSnapshot, E0LogBatch, SignedCheckpoint, SyncRoom,
    snapshot_root_hash,
};
use crate::wire::{SyncReader, put_bytes, put_str, put_u8, put_u32, put_u64};

/// Persistence file magic.
const STORE_MAGIC: [u8; 4] = *b"QLSR";
/// Persistence format version.
const STORE_VERSION: u8 = 1;
/// Maximum accepted persisted room file bytes.
pub const MAX_PERSISTED_ROOM_BYTES: usize = 64 * 1024 * 1024;
/// Maximum stored receipts per room file.
const MAX_PERSISTED_RECEIPTS: usize = 4_096;

/// A durable `net-sync` room that verifies and persists its state atomically.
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
            return Ok(Self {
                path: path.to_path_buf(),
                peer_id,
                room: loaded.room,
                receipts: loaded.receipts,
                checkpoint: loaded.checkpoint,
            });
        }
        let room = SyncRoom::new(room_id)?;
        let mut persisted = Self {
            path: path.to_path_buf(),
            peer_id,
            room,
            receipts: Vec::new(),
            checkpoint: None,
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
    pub fn events(&self) -> &[crate::log::SignedEvent] {
        self.room.log().events()
    }

    /// Adds a document and persists the room.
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
        self.persist()
    }

    /// Applies a local operation, appends its signed event, and persists.
    ///
    /// # Errors
    ///
    /// Returns CRDT, signing, chain, projection, or I/O errors.
    pub fn apply_local_op(
        &mut self,
        document_id: &str,
        op: crate::crdt::SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<crate::log::SignedEvent, SyncError> {
        let event = self.room.apply_local_op(document_id, op, author_key)?;
        self.persist()?;
        Ok(event)
    }

    /// Applies a remote signed event and persists the resulting room.
    ///
    /// # Errors
    ///
    /// Returns chain, signature, projection, or I/O errors.
    pub fn apply_remote_event(&mut self, signed: crate::log::SignedEvent) -> Result<(), SyncError> {
        let result = self.room.apply_remote_event(signed);
        match result {
            Ok(()) => self.persist(),
            Err(error) => Err(error),
        }
    }

    /// Applies a binary delta message and persists the room.
    ///
    /// # Errors
    ///
    /// Returns decoding/backend/I/O errors.
    pub fn apply_delta_message(&mut self, bytes: &[u8]) -> Result<(), SyncError> {
        let result = self.room.apply_delta_message(bytes);
        match result {
            Ok(()) => self.persist(),
            Err(error) => Err(error),
        }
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

    /// Records a signed attachment handle and persists its offload event.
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
        self.persist()?;
        Ok(handle)
    }

    /// Verifies/records a delivery receipt and persists it.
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
            self.persist()?;
        }
        Ok(recorded)
    }

    /// Creates and stores a signed checkpoint and document snapshots.
    ///
    /// # Errors
    ///
    /// Returns snapshot, signing, or I/O errors.
    pub fn checkpoint(
        &mut self,
        key: &SignatureKeyPair,
    ) -> Result<(Vec<DocumentSnapshot>, SignedCheckpoint), SyncError> {
        let (snapshots, checkpoint) = self.room.checkpoint(key)?;
        self.checkpoint = Some(checkpoint.clone());
        self.persist()?;
        Ok((snapshots, checkpoint))
    }

    /// Runs compaction when the policy requests it and persists.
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
            self.checkpoint = Some(result.checkpoint.clone());
            self.persist()?;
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

    /// Persists the current room state atomically.
    ///
    /// # Errors
    ///
    /// Returns encoding or file I/O errors.
    pub fn persist(&mut self) -> Result<(), SyncError> {
        let snapshots = self.room.document_snapshots()?;
        if let Some(signed) = &self.checkpoint {
            let snapshot_root = snapshot_root_hash(self.room.room_id(), &snapshots)?;
            let event_count = u64::try_from(self.room.log().events().len()).unwrap_or(u64::MAX);
            if signed.checkpoint.snapshot_root != snapshot_root
                || signed.checkpoint.event_count != event_count
                || signed.checkpoint.head_hash != self.room.log().head_hash()
            {
                self.checkpoint = None;
            }
        }
        let bytes = encode_room(
            &self.room,
            &snapshots,
            self.peer_id,
            &self.receipts,
            self.checkpoint.as_ref(),
        )?;
        if bytes.len() > MAX_PERSISTED_ROOM_BYTES {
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
            file.write_all(&bytes)
                .map_err(|_| SyncError::Io("cannot write sync room temp file"))?;
            file.sync_all()
                .map_err(|_| SyncError::Io("cannot sync sync room temp file"))?;
        }
        replace_file(&temp, &self.path)?;
        Ok(())
    }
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

/// Decoded persisted room record.
struct DecodedRoom {
    /// Reconstructed sync room.
    room: SyncRoom,
    /// Verified receipts.
    receipts: Vec<DeliveryReceipt>,
    /// Verified checkpoint.
    checkpoint: Option<SignedCheckpoint>,
}

/// Encodes a room state into the persistence format.
fn encode_room(
    room: &SyncRoom,
    snapshots: &[DocumentSnapshot],
    peer_id: u64,
    receipts: &[DeliveryReceipt],
    checkpoint: Option<&SignedCheckpoint>,
) -> Result<Vec<u8>, SyncError> {
    let mut out = Vec::new();
    out.extend_from_slice(&STORE_MAGIC);
    put_u8(&mut out, STORE_VERSION);
    put_str(&mut out, room.room_id())?;
    put_u64(&mut out, peer_id);
    let log_bytes = room.log().encode()?;
    put_bytes(&mut out, &log_bytes)?;
    put_u32(
        &mut out,
        u32::try_from(snapshots.len())
            .map_err(|_| SyncError::InvalidEncoding("snapshot count overflow"))?,
    );
    for snapshot in snapshots {
        put_bytes(&mut out, &snapshot.encode()?)?;
    }
    put_u32(
        &mut out,
        u32::try_from(receipts.len())
            .map_err(|_| SyncError::InvalidEncoding("receipt count overflow"))?,
    );
    for receipt in receipts {
        put_bytes(&mut out, &receipt.encode()?)?;
    }
    match checkpoint {
        Some(signed) => {
            put_u8(&mut out, 1);
            put_bytes(&mut out, &signed.encode()?)?;
        }
        None => put_u8(&mut out, 0),
    }
    Ok(out)
}

/// Decodes and verifies a persisted room file.
fn decode_room(bytes: &[u8]) -> Result<DecodedRoom, SyncError> {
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
    let room_id = reader.string()?;
    let _peer_id = reader.u64()?;
    let log_bytes = reader.bytes()?;
    let log = EventLog::decode(&log_bytes)?;
    if log.room_id() != room_id {
        return Err(SyncError::InvalidEncoding("log room id mismatch"));
    }
    let doc_count = reader.u32()?;
    let mut snapshots = Vec::new();
    for _ in 0..doc_count {
        let snapshot_bytes = reader.bytes()?;
        snapshots.push(DocumentSnapshot::decode(&snapshot_bytes)?);
    }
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
    let events = log.events().to_vec();
    let mut room = SyncRoom::from_parts(&room_id, &snapshots, events)?;
    for receipt in &receipts {
        let _recorded = room.record_receipt(receipt)?;
    }
    Ok(DecodedRoom {
        room,
        receipts,
        checkpoint,
    })
}
