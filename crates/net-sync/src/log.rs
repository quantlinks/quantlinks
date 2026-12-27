// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed append-only sync event logs.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};

use crate::crdt::SyncDocumentOp;
use crate::error::SyncError;
use crate::wire::{SyncReader, put_bytes, put_hash, put_str, put_u64};

/// Domain separator for signed sync events.
const EVENT_DOMAIN: &[u8] = b"quantlinks.sync.event.v1";
/// Domain separator for event log entry hashes.
const ENTRY_DOMAIN: &[u8] = b"quantlinks.sync.entry.v1";
/// Maximum events accepted in one decoded log batch.
pub const MAX_LOG_EVENTS: usize = 16_384;
/// Maximum encoded event size accepted from untrusted input.
pub const MAX_EVENT_BYTES: usize = 1_048_576;

/// Unsigned append-only event body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEvent {
    /// Room identifier.
    pub room_id: String,
    /// Document identifier.
    pub document_id: String,
    /// Monotonic sequence number starting at zero.
    pub seq: u64,
    /// Previous event hash, or all-zero for the genesis event.
    pub prev_hash: [u8; 48],
    /// CRDT text operation payload.
    pub op: SyncDocumentOp,
}

impl SyncEvent {
    /// Encodes the event body canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_str(&mut out, &self.room_id)?;
        put_str(&mut out, &self.document_id)?;
        put_u64(&mut out, self.seq);
        put_hash(&mut out, &self.prev_hash);
        let op = self.op.encode()?;
        put_bytes(&mut out, &op)?;
        Ok(out)
    }

    /// Decodes an event body strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        if bytes.len() > MAX_EVENT_BYTES {
            return Err(SyncError::InvalidEncoding("event exceeds size limit"));
        }
        let mut reader = SyncReader::new(bytes);
        let room_id = reader.string()?;
        let document_id = reader.string()?;
        let seq = reader.u64()?;
        let prev_hash = reader.hash()?;
        let op_bytes = reader.bytes()?;
        let op = SyncDocumentOp::decode(&op_bytes)?;
        reader.finish()?;
        Ok(Self {
            room_id,
            document_id,
            seq,
            prev_hash,
            op,
        })
    }
}

/// ML-DSA-87-signed append-only event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedEvent {
    /// Event body.
    pub event: SyncEvent,
    /// Author principal.
    pub author: DidKey,
    /// ML-DSA-87 signature over domain || event body.
    pub signature: Vec<u8>,
}

impl SignedEvent {
    /// Signs an event with an author key.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding errors.
    pub fn sign(event: SyncEvent, key: &SignatureKeyPair) -> Result<Self, SyncError> {
        let author = DidKey::from_verifying_key(key.public_key().clone());
        let signature = sign_event_body(&event, key)?;
        Ok(Self {
            event,
            author,
            signature,
        })
    }

    /// Verifies the author signature over the event body.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::SignatureInvalid`] or encoding errors.
    pub fn verify_signature(&self) -> Result<(), SyncError> {
        let payload = signed_payload(&self.event)?;
        let signature =
            Signature::from_bytes(&self.signature).map_err(|_| SyncError::SignatureInvalid)?;
        verify(self.author.verifying_key(), &payload, &signature)
            .map_err(|_| SyncError::SignatureInvalid)
    }

    /// Computes the hash chaining this event into the log.
    ///
    /// # Errors
    ///
    /// Returns encoding or backend errors.
    pub fn entry_hash(&self) -> Result<[u8; 48], SyncError> {
        let mut payload = Vec::new();
        payload.extend_from_slice(ENTRY_DOMAIN);
        put_bytes(&mut payload, &self.event.encode()?)?;
        put_str(&mut payload, &self.author.to_did_string())?;
        put_bytes(&mut payload, &self.signature)?;
        sha384(&payload).map_err(|_| SyncError::CrdtBackend("entry hash failed"))
    }

    /// Encodes the signed event canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_bytes(&mut out, &self.event.encode()?)?;
        put_str(&mut out, &self.author.to_did_string())?;
        put_bytes(&mut out, &self.signature)?;
        Ok(out)
    }

    /// Decodes a signed event strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        if bytes.len() > MAX_EVENT_BYTES {
            return Err(SyncError::InvalidEncoding(
                "signed event exceeds size limit",
            ));
        }
        let mut reader = SyncReader::new(bytes);
        let event_bytes = reader.bytes()?;
        let event = SyncEvent::decode(&event_bytes)?;
        let author_text = reader.string()?;
        let author = DidKey::parse(&author_text)
            .map_err(|_| SyncError::InvalidEncoding("invalid event author did"))?;
        let signature = reader.bytes()?;
        reader.finish()?;
        Ok(Self {
            event,
            author,
            signature,
        })
    }
}

/// Verifies an ordered slice of signed events as an append-only room log.
///
/// # Errors
///
/// Returns chain, sequence, room, signature, or encoding errors.
pub fn verify_event_chain(
    events: &[SignedEvent],
    room_id: &str,
) -> Result<Option<[u8; 48]>, SyncError> {
    let mut head: Option<[u8; 48]> = None;
    for (index, signed) in events.iter().enumerate() {
        signed.verify_signature()?;
        if signed.event.room_id != room_id {
            return Err(SyncError::InvalidChain("event room does not match log"));
        }
        let expected_seq =
            u64::try_from(index).map_err(|_| SyncError::InvalidChain("sequence overflow"))?;
        if signed.event.seq != expected_seq {
            return Err(SyncError::InvalidChain("non-contiguous event sequence"));
        }
        let expected_prev = head.unwrap_or([0_u8; 48]);
        if signed.event.prev_hash != expected_prev {
            return Err(SyncError::InvalidChain("event prev_hash mismatch"));
        }
        head = Some(signed.entry_hash()?);
    }
    Ok(head)
}

/// Append-only signed event log for one room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventLog {
    /// Room identifier.
    room_id: String,
    /// Ordered verified events.
    events: Vec<SignedEvent>,
    /// Hash of the latest event.
    head_hash: Option<[u8; 48]>,
}

impl EventLog {
    /// Creates an empty log for a room.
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
            events: Vec::new(),
            head_hash: None,
        })
    }

    /// Loads and verifies an existing event vector.
    ///
    /// # Errors
    ///
    /// Returns chain validation errors.
    pub fn from_events(room_id: &str, events: Vec<SignedEvent>) -> Result<Self, SyncError> {
        let head_hash = verify_event_chain(&events, room_id)?;
        Ok(Self {
            room_id: String::from(room_id),
            events,
            head_hash,
        })
    }

    /// Loads a log trusting a signed-checkpointed prefix and verifying only the
    /// untrusted tail events.
    ///
    /// The trusted prefix still validates room, sequence, and hash chaining by
    /// recomputing entry hashes and comparing the prefix head with
    /// `trusted_prefix_head`; individual ML-DSA signatures are skipped because
    /// the checkpoint already authenticates the chain head.
    ///
    /// # Errors
    ///
    /// Returns checkpoint coverage, chain, sequence, room, signature, or
    /// encoding errors.
    pub(crate) fn from_events_trusted_prefix(
        room_id: &str,
        events: Vec<SignedEvent>,
        trusted_prefix_len: usize,
        trusted_prefix_head: Option<[u8; 48]>,
    ) -> Result<Self, SyncError> {
        if trusted_prefix_len > events.len() {
            return Err(SyncError::SnapshotInvalid(
                "checkpoint covers more events than stored log",
            ));
        }
        if trusted_prefix_len == 0 && trusted_prefix_head.is_some() {
            return Err(SyncError::SnapshotInvalid("checkpoint head hash mismatch"));
        }
        let mut head: Option<[u8; 48]> = None;
        for (index, signed) in events.iter().enumerate() {
            if index >= trusted_prefix_len {
                signed.verify_signature()?;
            }
            if signed.event.room_id != room_id {
                return Err(SyncError::InvalidChain("event room does not match log"));
            }
            let expected_seq =
                u64::try_from(index).map_err(|_| SyncError::InvalidChain("sequence overflow"))?;
            if signed.event.seq != expected_seq {
                return Err(SyncError::InvalidChain("non-contiguous event sequence"));
            }
            let expected_prev = head.unwrap_or([0_u8; 48]);
            if signed.event.prev_hash != expected_prev {
                return Err(SyncError::InvalidChain("event prev_hash mismatch"));
            }
            let entry_hash = signed.entry_hash()?;
            head = Some(entry_hash);
            if index.saturating_add(1) == trusted_prefix_len
                && Some(entry_hash) != trusted_prefix_head
            {
                return Err(SyncError::SnapshotInvalid("checkpoint head hash mismatch"));
            }
        }
        Ok(Self {
            room_id: String::from(room_id),
            events,
            head_hash: head,
        })
    }

    /// Returns the room ID.
    #[must_use]
    pub const fn room_id(&self) -> &str {
        self.room_id.as_str()
    }

    /// Returns the ordered events.
    #[must_use]
    pub fn events(&self) -> &[SignedEvent] {
        &self.events
    }

    /// Returns the current chain head hash.
    #[must_use]
    pub const fn head_hash(&self) -> Option<[u8; 48]> {
        self.head_hash
    }

    /// Signs and appends a new event.
    ///
    /// # Errors
    ///
    /// Returns signing, encoding, or chain errors.
    pub fn append(
        &mut self,
        document_id: &str,
        op: SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<SignedEvent, SyncError> {
        let signed = self.sign_next_owned(document_id, op, author_key)?;
        let hash = self.validate_next_event(&signed)?;
        self.events.push(signed.clone());
        self.head_hash = Some(hash);
        Ok(signed)
    }

    /// Signs the next event without mutating the log.
    ///
    /// # Errors
    ///
    /// Returns configuration, sequence, encoding, or signing errors.
    pub(crate) fn prepare_append(
        &self,
        document_id: &str,
        op: &SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<SignedEvent, SyncError> {
        self.sign_next_owned(document_id, op.clone(), author_key)
    }

    /// Signs an event body for the next sequence without mutating the log.
    fn sign_next_owned(
        &self,
        document_id: &str,
        op: SyncDocumentOp,
        author_key: &SignatureKeyPair,
    ) -> Result<SignedEvent, SyncError> {
        if document_id.is_empty() {
            return Err(SyncError::InvalidConfig("document id must be non-empty"));
        }
        let seq = u64::try_from(self.events.len())
            .map_err(|_| SyncError::InvalidChain("sequence overflow"))?;
        let event = SyncEvent {
            room_id: self.room_id.clone(),
            document_id: String::from(document_id),
            seq,
            prev_hash: self.head_hash.unwrap_or([0_u8; 48]),
            op,
        };
        SignedEvent::sign(event, author_key)
    }

    /// Validates that an event is the next chain element and returns its hash.
    ///
    /// Signature verification is deliberately left to the caller so locally
    /// signed events and already-verified remote events are not verified twice.
    ///
    /// # Errors
    ///
    /// Returns chain, sequence, room, or encoding errors.
    pub(crate) fn validate_next_event(&self, signed: &SignedEvent) -> Result<[u8; 48], SyncError> {
        if signed.event.room_id != self.room_id {
            return Err(SyncError::InvalidChain("event room does not match log"));
        }
        let expected_seq = u64::try_from(self.events.len())
            .map_err(|_| SyncError::InvalidChain("sequence overflow"))?;
        if signed.event.seq != expected_seq {
            return Err(SyncError::InvalidChain("non-contiguous event sequence"));
        }
        if signed.event.prev_hash != self.head_hash.unwrap_or([0_u8; 48]) {
            return Err(SyncError::InvalidChain("event prev_hash mismatch"));
        }
        signed.entry_hash()
    }

    /// Appends an event whose chain position and signature were already
    /// validated by the caller.
    pub(crate) fn push_prevalidated(&mut self, signed: SignedEvent, hash: [u8; 48]) {
        self.events.push(signed);
        self.head_hash = Some(hash);
    }

    /// Verifies and appends an externally signed event.
    ///
    /// # Errors
    ///
    /// Returns chain, sequence, room, signature, or encoding errors.
    pub fn append_signed(&mut self, signed: SignedEvent) -> Result<(), SyncError> {
        signed.verify_signature()?;
        let hash = self.validate_next_event(&signed)?;
        self.events.push(signed);
        self.head_hash = Some(hash);
        Ok(())
    }

    /// Encodes the entire log.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if the log exceeds field/batch limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        if self.events.len() > MAX_LOG_EVENTS {
            return Err(SyncError::InvalidEncoding("log batch too large"));
        }
        let mut out = Vec::new();
        put_str(&mut out, &self.room_id)?;
        let count = u32::try_from(self.events.len())
            .map_err(|_| SyncError::InvalidEncoding("event count overflow"))?;
        out.extend_from_slice(&count.to_be_bytes());
        for signed in &self.events {
            put_bytes(&mut out, &signed.encode()?)?;
        }
        Ok(out)
    }

    /// Decodes and verifies a full encoded log.
    ///
    /// # Errors
    ///
    /// Returns decoding or chain validation errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let room_id = reader.string()?;
        let count = reader.u32()?;
        if usize::try_from(count).unwrap_or(usize::MAX) > MAX_LOG_EVENTS {
            return Err(SyncError::InvalidEncoding("event count exceeds limit"));
        }
        let mut events = Vec::new();
        for _ in 0..count {
            let event_bytes = reader.bytes()?;
            events.push(SignedEvent::decode(&event_bytes)?);
        }
        reader.finish()?;
        Self::from_events(&room_id, events)
    }
}

/// Builds the domain-separated signing payload for an event.
fn signed_payload(event: &SyncEvent) -> Result<Vec<u8>, SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(EVENT_DOMAIN);
    payload.extend_from_slice(&event.encode()?);
    Ok(payload)
}

/// Signs an event body with ML-DSA-87.
fn sign_event_body(event: &SyncEvent, key: &SignatureKeyPair) -> Result<Vec<u8>, SyncError> {
    let payload = signed_payload(event)?;
    let signature = sign(key.secret_key(), &payload)
        .map_err(|_| SyncError::CrdtBackend("event signing failed"))?;
    Ok(signature.as_bytes().to_vec())
}
