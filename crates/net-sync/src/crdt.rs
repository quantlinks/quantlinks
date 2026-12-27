// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CRDT backend trait with Loro primary and Automerge/Yrs document adapters.

use alloc::string::String;
use alloc::vec::Vec;

use automerge::transaction::Transactable;
use automerge::{ActorId, AutoCommit, ChangeHash, ObjId, ObjType, ROOT, ReadDoc, Value};
use loro::{ExportMode, LoroDoc, VersionVector};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

use crate::error::SyncError;
use crate::wire::{SyncReader, put_str, put_u8, put_u32};

/// Document type selecting the default CRDT backend adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentType {
    /// Chat/room log document (Automerge adapter).
    ChatLog,
    /// Collaborative text/wiki page (Yrs adapter).
    WikiPage,
    /// Structured workspace document (Loro primary backend).
    Structured,
}

impl DocumentType {
    /// Returns the default backend for this document type.
    #[must_use]
    pub const fn default_backend(self) -> CrdtBackendKind {
        match self {
            Self::ChatLog => CrdtBackendKind::Automerge,
            Self::WikiPage => CrdtBackendKind::Yrs,
            Self::Structured => CrdtBackendKind::Loro,
        }
    }
}

/// Supported CRDT backend implementations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrdtBackendKind {
    /// Loro (primary; Fugue/DAG history).
    Loro,
    /// Automerge adapter.
    Automerge,
    /// Yrs/Yjs adapter.
    Yrs,
}

impl CrdtBackendKind {
    /// Returns the backend name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Loro => "loro",
            Self::Automerge => "automerge",
            Self::Yrs => "yrs",
        }
    }
}

/// Document operation replicated by CRDT backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncDocumentOp {
    /// Insert UTF-8 text at a character index.
    InsertText {
        /// Character index at which to insert.
        index: u32,
        /// Text to insert.
        text: String,
    },
    /// Delete characters at a character index.
    DeleteText {
        /// Character index to delete from.
        index: u32,
        /// Number of characters to delete.
        len: u32,
    },
    /// Offload an attachment handle to `net-blobs`.
    AttachBlob {
        /// Blob root hash.
        root_hash: [u8; 48],
        /// Plaintext attachment size.
        size: u64,
    },
}

impl SyncDocumentOp {
    /// Encodes an operation canonically.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when text exceeds the field cap.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        match self {
            Self::InsertText { index, text } => {
                put_u8(&mut out, 1);
                put_u32(&mut out, *index);
                put_str(&mut out, text)?;
            }
            Self::DeleteText { index, len } => {
                put_u8(&mut out, 2);
                put_u32(&mut out, *index);
                put_u32(&mut out, *len);
            }
            Self::AttachBlob { root_hash, size } => {
                put_u8(&mut out, 3);
                crate::wire::put_hash(&mut out, root_hash);
                crate::wire::put_u64(&mut out, *size);
            }
        }
        Ok(out)
    }

    /// Decodes an operation strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let tag = reader.u8()?;
        let op = match tag {
            1 => {
                let index = reader.u32()?;
                let text = reader.string()?;
                Self::InsertText { index, text }
            }
            2 => {
                let index = reader.u32()?;
                let len = reader.u32()?;
                Self::DeleteText { index, len }
            }
            3 => {
                let root_hash = reader.hash()?;
                let size = reader.u64()?;
                Self::AttachBlob { root_hash, size }
            }
            _ => return Err(SyncError::InvalidEncoding("unknown sync op tag")),
        };
        reader.finish()?;
        Ok(op)
    }
}

/// Backend-agnostic CRDT document interface.
pub trait CrdtBackend: core::fmt::Debug {
    /// Returns the backend kind.
    fn kind(&self) -> CrdtBackendKind;

    /// Applies a local text operation.
    ///
    /// # Errors
    ///
    /// Returns backend or invalid-input errors.
    fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError>;

    /// Exports a full snapshot.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn snapshot(&mut self) -> Result<Vec<u8>, SyncError>;

    /// Merges a snapshot/update into this document.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    fn import_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError>;

    /// Exports the backend state vector.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn state_vector(&mut self) -> Result<Vec<u8>, SyncError>;

    /// Exports a delta since a peer state vector.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError>;

    /// Applies a binary delta/update.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError>;

    /// Reads the current document text.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn text(&self) -> Result<String, SyncError>;
}

/// Dynamic backend wrapper.
#[allow(
    clippy::large_enum_variant,
    variant_size_differences,
    reason = "backend wrappers differ in size and are stored per document; boxing would change the public enum API"
)]
#[derive(Debug)]
pub enum Backend {
    /// Loro primary backend.
    Loro(LoroBackend),
    /// Automerge adapter.
    Automerge(AutomergeBackend),
    /// Yrs adapter.
    Yrs(YrsBackend),
}

impl Backend {
    /// Creates a fresh backend with a deterministic peer/client identifier.
    ///
    /// # Errors
    ///
    /// Returns backend initialization errors.
    pub fn new(kind: CrdtBackendKind, peer: u64) -> Result<Self, SyncError> {
        match kind {
            CrdtBackendKind::Loro => Ok(Self::Loro(LoroBackend::with_peer(peer)?)),
            CrdtBackendKind::Automerge => Ok(Self::Automerge(AutomergeBackend::new()?)),
            CrdtBackendKind::Yrs => Ok(Self::Yrs(YrsBackend::with_client_id(peer))),
        }
    }

    /// Creates a backend for a document type using its default adapter.
    ///
    /// # Errors
    ///
    /// Returns backend initialization errors.
    pub fn for_document_type(document_type: DocumentType, peer: u64) -> Result<Self, SyncError> {
        Self::new(document_type.default_backend(), peer)
    }

    /// Loads a backend from a snapshot.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot(kind: CrdtBackendKind, snapshot: &[u8]) -> Result<Self, SyncError> {
        match kind {
            CrdtBackendKind::Loro => Ok(Self::Loro(LoroBackend::from_snapshot(snapshot)?)),
            CrdtBackendKind::Automerge => {
                Ok(Self::Automerge(AutomergeBackend::from_snapshot(snapshot)?))
            }
            CrdtBackendKind::Yrs => Ok(Self::Yrs(YrsBackend::from_snapshot(snapshot)?)),
        }
    }

    /// Loads a backend from a snapshot with an explicit replica peer ID.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot_with_peer(
        kind: CrdtBackendKind,
        snapshot: &[u8],
        peer: u64,
    ) -> Result<Self, SyncError> {
        match kind {
            CrdtBackendKind::Loro => Ok(Self::Loro(LoroBackend::from_snapshot_with_peer(
                snapshot, peer,
            )?)),
            CrdtBackendKind::Automerge => Ok(Self::Automerge(
                AutomergeBackend::from_snapshot_with_peer(snapshot, peer)?,
            )),
            CrdtBackendKind::Yrs => Ok(Self::Yrs(YrsBackend::from_snapshot_with_peer(
                snapshot, peer,
            )?)),
        }
    }

    /// Returns the backend kind.
    #[must_use]
    pub const fn kind(&self) -> CrdtBackendKind {
        match self {
            Self::Loro(_) => CrdtBackendKind::Loro,
            Self::Automerge(_) => CrdtBackendKind::Automerge,
            Self::Yrs(_) => CrdtBackendKind::Yrs,
        }
    }

    /// Returns the mutable dynamic backend trait object.
    fn inner_mut(&mut self) -> &mut dyn CrdtBackend {
        match self {
            Self::Loro(backend) => backend,
            Self::Automerge(backend) => backend,
            Self::Yrs(backend) => backend,
        }
    }

    /// Returns the shared dynamic backend trait object.
    fn inner(&self) -> &dyn CrdtBackend {
        match self {
            Self::Loro(backend) => backend,
            Self::Automerge(backend) => backend,
            Self::Yrs(backend) => backend,
        }
    }
}

impl CrdtBackend for Backend {
    fn kind(&self) -> CrdtBackendKind {
        Self::kind(self)
    }

    fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError> {
        self.inner_mut().apply(op)
    }

    fn snapshot(&mut self) -> Result<Vec<u8>, SyncError> {
        self.inner_mut().snapshot()
    }

    fn import_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError> {
        self.inner_mut().import_snapshot(snapshot)
    }

    fn state_vector(&mut self) -> Result<Vec<u8>, SyncError> {
        self.inner_mut().state_vector()
    }

    fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError> {
        self.inner_mut().delta_since(state_vector)
    }

    fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError> {
        self.inner_mut().apply_delta(delta)
    }

    fn text(&self) -> Result<String, SyncError> {
        self.inner().text()
    }
}

/// Loro primary backend using the Fugue/DAG text CRDT.
#[derive(Debug)]
pub struct LoroBackend {
    /// Underlying Loro document.
    doc: LoroDoc,
}

/// Name of the shared root text container in every backend.
const TEXT_CONTAINER: &str = "text";

impl LoroBackend {
    /// Creates a new Loro backend with a random peer ID.
    #[must_use]
    pub fn new() -> Self {
        Self {
            doc: LoroDoc::new(),
        }
    }

    /// Creates a new Loro backend with an explicit peer ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the peer ID cannot be assigned.
    pub fn with_peer(peer_id: u64) -> Result<Self, SyncError> {
        let doc = LoroDoc::new();
        doc.set_peer_id(peer_id)
            .map_err(|_| SyncError::CrdtBackend("loro peer id assignment failed"))?;
        Ok(Self { doc })
    }

    /// Loads a Loro backend from a snapshot/update.
    ///
    /// # Errors
    ///
    /// Returns decoding errors for invalid snapshots.
    pub fn from_snapshot(snapshot: &[u8]) -> Result<Self, SyncError> {
        let backend = Self::new();
        backend
            .doc
            .import(snapshot)
            .map_err(|_| SyncError::CrdtBackend("loro import failed"))?;
        Ok(backend)
    }

    /// Loads a Loro backend from a snapshot and assigns a replica peer ID.
    ///
    /// # Errors
    ///
    /// Returns decoding or peer-ID errors.
    pub fn from_snapshot_with_peer(snapshot: &[u8], peer: u64) -> Result<Self, SyncError> {
        let backend = Self::from_snapshot(snapshot)?;
        backend
            .doc
            .set_peer_id(peer)
            .map_err(|_| SyncError::CrdtBackend("loro peer id assignment failed"))?;
        Ok(backend)
    }
}

impl Default for LoroBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CrdtBackend for LoroBackend {
    fn kind(&self) -> CrdtBackendKind {
        CrdtBackendKind::Loro
    }

    fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError> {
        let text = self.doc.get_text(TEXT_CONTAINER);
        match op {
            SyncDocumentOp::InsertText { index, text: value } => {
                let position = usize::try_from(*index)
                    .map_err(|_| SyncError::InvalidEncoding("insert index overflow"))?;
                text.insert(position, value)
                    .map_err(|_| SyncError::CrdtBackend("loro insert failed"))?;
            }
            SyncDocumentOp::DeleteText { index, len } => {
                let position = usize::try_from(*index)
                    .map_err(|_| SyncError::InvalidEncoding("delete index overflow"))?;
                let length = usize::try_from(*len)
                    .map_err(|_| SyncError::InvalidEncoding("delete length overflow"))?;
                text.delete(position, length)
                    .map_err(|_| SyncError::CrdtBackend("loro delete failed"))?;
            }
            SyncDocumentOp::AttachBlob { .. } => {}
        }
        self.doc.commit();
        Ok(())
    }

    fn snapshot(&mut self) -> Result<Vec<u8>, SyncError> {
        self.doc
            .export(ExportMode::Snapshot)
            .map_err(|_| SyncError::CrdtBackend("loro snapshot export failed"))
    }

    fn import_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError> {
        self.doc
            .import(snapshot)
            .map_err(|_| SyncError::CrdtBackend("loro snapshot import failed"))?;
        Ok(())
    }

    fn state_vector(&mut self) -> Result<Vec<u8>, SyncError> {
        Ok(self.doc.state_vv().encode())
    }

    fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError> {
        let vv = VersionVector::decode(state_vector)
            .map_err(|_| SyncError::InvalidEncoding("loro state vector decode failed"))?;
        self.doc
            .export(ExportMode::updates(&vv))
            .map_err(|_| SyncError::CrdtBackend("loro delta export failed"))
    }

    fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError> {
        self.doc
            .import(delta)
            .map_err(|_| SyncError::CrdtBackend("loro delta import failed"))?;
        Ok(())
    }

    fn text(&self) -> Result<String, SyncError> {
        Ok(self.doc.get_text(TEXT_CONTAINER).to_string())
    }
}

/// Automerge adapter document with an auto-commit transaction wrapper.
#[derive(Debug, Clone)]
pub struct AutomergeBackend {
    /// Underlying automerge document.
    doc: AutoCommit,
    /// Root text object identifier.
    text_id: ObjId,
}

impl AutomergeBackend {
    /// Creates an Automerge backend with a shared root text object.
    ///
    /// # Errors
    ///
    /// Returns backend errors if object creation fails.
    pub fn new() -> Result<Self, SyncError> {
        let mut doc = AutoCommit::new();
        let text_id = ensure_text(&mut doc)?;
        Ok(Self { doc, text_id })
    }

    /// Loads an Automerge backend from a saved snapshot.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot(snapshot: &[u8]) -> Result<Self, SyncError> {
        let mut doc = AutoCommit::load(snapshot)
            .map_err(|_| SyncError::CrdtBackend("automerge load failed"))?;
        let text_id = ensure_text(&mut doc)?;
        Ok(Self { doc, text_id })
    }

    /// Loads an Automerge backend with an explicit deterministic actor ID.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot_with_peer(snapshot: &[u8], peer: u64) -> Result<Self, SyncError> {
        let doc = AutoCommit::load(snapshot)
            .map_err(|_| SyncError::CrdtBackend("automerge load failed"))?;
        let mut actor_doc = doc.with_actor(ActorId::from(peer.to_be_bytes()));
        let text_id = ensure_text(&mut actor_doc)?;
        Ok(Self {
            doc: actor_doc,
            text_id,
        })
    }
}

/// Ensures the shared `"text"` text object exists in an Automerge doc.
fn ensure_text(doc: &mut AutoCommit) -> Result<ObjId, SyncError> {
    let existing = doc
        .get(ROOT, "text")
        .map_err(|_| SyncError::CrdtBackend("automerge get text failed"))?;
    if let Some((Value::Object(ObjType::Text), id)) = existing {
        return Ok(id);
    }
    doc.put_object(ROOT, "text", ObjType::Text)
        .map_err(|_| SyncError::CrdtBackend("automerge text object create failed"))
}

impl CrdtBackend for AutomergeBackend {
    fn kind(&self) -> CrdtBackendKind {
        CrdtBackendKind::Automerge
    }

    fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError> {
        match op {
            SyncDocumentOp::InsertText { index, text } => {
                let position = usize::try_from(*index)
                    .map_err(|_| SyncError::InvalidEncoding("insert index overflow"))?;
                self.doc
                    .splice_text(&self.text_id, position, 0, text)
                    .map_err(|_| SyncError::CrdtBackend("automerge insert failed"))?;
            }
            SyncDocumentOp::DeleteText { index, len } => {
                let position = usize::try_from(*index)
                    .map_err(|_| SyncError::InvalidEncoding("delete index overflow"))?;
                let del = isize::try_from(*len)
                    .map_err(|_| SyncError::InvalidEncoding("delete length overflow"))?;
                self.doc
                    .splice_text(&self.text_id, position, del, "")
                    .map_err(|_| SyncError::CrdtBackend("automerge delete failed"))?;
            }
            SyncDocumentOp::AttachBlob { .. } => {}
        }
        Ok(())
    }

    fn snapshot(&mut self) -> Result<Vec<u8>, SyncError> {
        Ok(self.doc.save())
    }

    fn import_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError> {
        let _loaded = self
            .doc
            .load_incremental(snapshot)
            .map_err(|_| SyncError::CrdtBackend("automerge import failed"))?;
        Ok(())
    }

    fn state_vector(&mut self) -> Result<Vec<u8>, SyncError> {
        let heads = self.doc.get_heads();
        let mut out = Vec::with_capacity(4_usize.saturating_add(heads.len().saturating_mul(32)));
        put_u32(
            &mut out,
            u32::try_from(heads.len()).map_err(|_| SyncError::InvalidEncoding("too many heads"))?,
        );
        for head in heads {
            out.extend_from_slice(&head.0);
        }
        Ok(out)
    }

    fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError> {
        let heads = decode_heads(state_vector)?;
        Ok(self.doc.save_after(&heads))
    }

    fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError> {
        let _loaded = self
            .doc
            .load_incremental(delta)
            .map_err(|_| SyncError::CrdtBackend("automerge delta apply failed"))?;
        Ok(())
    }

    fn text(&self) -> Result<String, SyncError> {
        self.doc
            .text(&self.text_id)
            .map_err(|_| SyncError::CrdtBackend("automerge text read failed"))
    }
}

/// Decodes Automerge heads from the state-vector encoding.
fn decode_heads(bytes: &[u8]) -> Result<Vec<ChangeHash>, SyncError> {
    let mut reader = SyncReader::new(bytes);
    let count = usize::try_from(reader.u32()?)
        .map_err(|_| SyncError::InvalidEncoding("head count overflow"))?;
    if count > 1024 {
        return Err(SyncError::InvalidEncoding("too many automerge heads"));
    }
    let mut heads = Vec::with_capacity(count);
    for _ in 0..count {
        let raw = reader.take(32)?;
        heads.push(
            ChangeHash::try_from(raw)
                .map_err(|_| SyncError::InvalidEncoding("invalid automerge head"))?,
        );
    }
    reader.finish()?;
    Ok(heads)
}

/// Yrs/Yjs adapter backend.
#[derive(Debug)]
pub struct YrsBackend {
    /// Underlying Yrs document.
    doc: Doc,
}

impl YrsBackend {
    /// Creates a new Yrs backend with a random client ID.
    #[must_use]
    pub fn new() -> Self {
        Self { doc: Doc::new() }
    }

    /// Creates a new Yrs backend with an explicit client ID.
    #[must_use]
    pub fn with_client_id(client_id: u64) -> Self {
        Self {
            doc: Doc::with_client_id(client_id),
        }
    }

    /// Loads a Yrs backend from an update snapshot.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot(snapshot: &[u8]) -> Result<Self, SyncError> {
        let backend = Self::new();
        let update = Update::decode_v1(snapshot)
            .map_err(|_| SyncError::InvalidEncoding("yrs snapshot decode failed"))?;
        {
            let mut txn = backend.doc.transact_mut();
            txn.apply_update(update)
                .map_err(|_| SyncError::CrdtBackend("yrs snapshot apply failed"))?;
        }
        Ok(backend)
    }

    /// Loads a Yrs backend from a snapshot with an explicit client ID.
    ///
    /// # Errors
    ///
    /// Returns decoding or backend errors.
    pub fn from_snapshot_with_peer(snapshot: &[u8], peer: u64) -> Result<Self, SyncError> {
        let backend = Self::with_client_id(peer);
        let update = Update::decode_v1(snapshot)
            .map_err(|_| SyncError::InvalidEncoding("yrs snapshot decode failed"))?;
        {
            let mut txn = backend.doc.transact_mut();
            txn.apply_update(update)
                .map_err(|_| SyncError::CrdtBackend("yrs snapshot apply failed"))?;
        }
        Ok(backend)
    }
}

impl Default for YrsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CrdtBackend for YrsBackend {
    fn kind(&self) -> CrdtBackendKind {
        CrdtBackendKind::Yrs
    }

    fn apply(&mut self, op: &SyncDocumentOp) -> Result<(), SyncError> {
        let text = self.doc.get_or_insert_text(TEXT_CONTAINER);
        let mut txn = self.doc.transact_mut();
        match op {
            SyncDocumentOp::InsertText { index, text: value } => {
                text.insert(&mut txn, *index, value);
            }
            SyncDocumentOp::DeleteText { index, len } => {
                text.remove_range(&mut txn, *index, *len);
            }
            SyncDocumentOp::AttachBlob { .. } => {}
        }
        Ok(())
    }

    fn snapshot(&mut self) -> Result<Vec<u8>, SyncError> {
        let result = {
            let txn = self.doc.transact();
            txn.encode_state_as_update_v1(&StateVector::default())
        };
        Ok(result)
    }

    fn import_snapshot(&mut self, snapshot: &[u8]) -> Result<(), SyncError> {
        let update = Update::decode_v1(snapshot)
            .map_err(|_| SyncError::InvalidEncoding("yrs snapshot decode failed"))?;
        {
            let mut txn = self.doc.transact_mut();
            txn.apply_update(update)
                .map_err(|_| SyncError::CrdtBackend("yrs snapshot apply failed"))?;
        }
        Ok(())
    }

    fn state_vector(&mut self) -> Result<Vec<u8>, SyncError> {
        let result = {
            let txn = self.doc.transact();
            txn.state_vector().encode_v1()
        };
        Ok(result)
    }

    fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, SyncError> {
        let sv = StateVector::decode_v1(state_vector)
            .map_err(|_| SyncError::InvalidEncoding("yrs state vector decode failed"))?;
        let result = {
            let txn = self.doc.transact();
            txn.encode_diff_v1(&sv)
        };
        Ok(result)
    }

    fn apply_delta(&mut self, delta: &[u8]) -> Result<(), SyncError> {
        let update = Update::decode_v1(delta)
            .map_err(|_| SyncError::InvalidEncoding("yrs delta decode failed"))?;
        {
            let mut txn = self.doc.transact_mut();
            txn.apply_update(update)
                .map_err(|_| SyncError::CrdtBackend("yrs delta apply failed"))?;
        }
        Ok(())
    }

    fn text(&self) -> Result<String, SyncError> {
        let text = self.doc.get_or_insert_text(TEXT_CONTAINER);
        let txn = self.doc.transact();
        Ok(text.get_string(&txn))
    }
}
