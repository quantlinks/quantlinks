// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-envelope messaging with automatic E0 parcel fragmentation/reassembly
//! and E1–E3 direct stream framing.
//!
//! The module also provides store-and-forward scheduling over contact windows
//! and a deterministic virtual-time network simulator covering
//! Moon/E0-to-desktop/E3 and E0-to-E0 communication.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    clippy::missing_errors_doc,
    reason = "cross-envelope framing and virtual-time route arithmetic are bounded by validated message, contact, and quota limits"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use net_constrained::wire::{WireReader, put_bytes, put_u8, put_u16, put_u64};
use net_constrained::{Handle, MessageId, Parcel, ParcelEnvelope, ParcelPriority};
use net_envelope::{Envelope, PathProfile, select_path_envelope};

use crate::bundle::{BundleId, BundlePriority, MAX_BUNDLE_PAYLOAD};
use crate::error::DtnError;
use crate::time::TaiTime;

/// Maximum E0 parcel payload bytes that fit the 255-byte E0 frame budget
/// (255-byte MTU minus 24 bytes of parcel framing overhead).
pub const E0_MAX_PARCEL_PAYLOAD_BYTES: usize = 231;
/// Cross-envelope fragment header: message id, total, index, creation, expiry,
/// and priority.
pub const FRAGMENT_HEADER_BYTES: usize = 37;
/// Domain label used to derive cross-envelope message identifiers.
const MESSAGE_ID_LABEL: &str = "cross-envelope-message";
/// Domain separator for direct-stream message frames.
const MESSAGE_DOMAIN: &[u8] = b"quantlinks.cross-envelope.message.v1";
/// Domain separator for direct-stream frames that carry a unique message id.
const UNIQUE_MESSAGE_DOMAIN: &[u8] = b"quantlinks.cross-envelope.message.v2";
/// Domain label used to derive unique message identifiers.
const UNIQUE_MESSAGE_ID_LABEL: &str = "cross-envelope-unique-message";
/// Length of the sender-chosen nonce inside a unique message id.
pub const MESSAGE_NONCE_BYTES: usize = 8;
/// Maximum endpoint identifier bytes.
const MAX_ENDPOINT_ID_BYTES: usize = 256;
/// Domain label used to derive per-fragment parcel message ids.
const FRAGMENT_ID_LABEL: &str = "cross-envelope-fragment";
/// Maximum fragment TTL accepted by the E0 reassembler relative to now.
const MAX_E0_FRAGMENT_TTL_SECS: u64 = 30 * 24 * 60 * 60;
/// Maximum fragments accepted for one E0 message reassembly.
const MAX_FRAGMENTS_PER_MESSAGE: usize = 4_096;
/// Per-fragment metadata bytes charged against the reassembly quota.
const FRAGMENT_METADATA_BYTES: usize = 32;

/// Envelope chosen for a link/path.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportMode {
    /// E0 constrained links use parcel store-and-forward.
    StoreAndForwardParcels,
    /// E1–E3 links use direct stream/bundle framing.
    DirectStream,
}

/// Automatic envelope selection for one measured link/path.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportPlan {
    /// Selected operating envelope.
    pub envelope: Envelope,
    /// Selected transport mode.
    pub mode: TransportMode,
}

/// Selects the envelope and transport mode for a path automatically.
///
/// Links below 10 kbps are E0 store-and-forward parcels; links above that use
/// E1–E3 direct streams with hard cutoffs enforced.
///
/// # Errors
///
/// Returns a policy error when the path is rejected by hard cutoffs.
pub fn plan_transport(path: &PathProfile) -> Result<TransportPlan, DtnError> {
    let envelope = select_path_envelope(path)
        .map_err(|_| DtnError::PolicyRejected("path rejected by envelope hard cutoff"))?;
    let mode = match envelope {
        Envelope::E0 => TransportMode::StoreAndForwardParcels,
        _ => TransportMode::DirectStream,
    };
    Ok(TransportPlan { envelope, mode })
}

/// Unified application message that can travel over any envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeMessage {
    /// Message identifier derived from the body, or from the body and a nonce.
    pub id: BundleId,
    /// Source identity (DID or stable endpoint id).
    pub source: String,
    /// Destination identity (DID or stable endpoint id).
    pub destination: String,
    /// Creation TAI time.
    pub creation: TaiTime,
    /// Expiry TAI time.
    pub expiry: TaiTime,
    /// Scheduling priority.
    pub priority: BundlePriority,
    /// Message body.
    pub body: Vec<u8>,
}

impl EnvelopeMessage {
    /// Creates a validated cross-envelope message.
    ///
    /// # Errors
    ///
    /// Returns a bundle error for invalid creation/expiry order or oversized
    /// bodies.
    pub fn new(
        source: impl Into<String>,
        destination: impl Into<String>,
        creation: TaiTime,
        expiry: TaiTime,
        priority: BundlePriority,
        body: Vec<u8>,
    ) -> Result<Self, DtnError> {
        let source_text = source.into();
        let destination_text = destination.into();
        if source_text.is_empty()
            || destination_text.is_empty()
            || source_text.len() > MAX_ENDPOINT_ID_BYTES
            || destination_text.len() > MAX_ENDPOINT_ID_BYTES
            || source_text.chars().any(char::is_control)
            || destination_text.chars().any(char::is_control)
        {
            return Err(DtnError::BundleInvalid(
                "invalid message endpoint identifier",
            ));
        }
        if creation.secs() >= expiry.secs() {
            return Err(DtnError::BundleInvalid(
                "message creation must precede expiry",
            ));
        }
        if body.len() > MAX_BUNDLE_PAYLOAD {
            return Err(DtnError::BundleInvalid("message body exceeds limit"));
        }
        let id = BundleId::derive(MESSAGE_ID_LABEL, &body)?;
        Ok(Self {
            id,
            source: source_text,
            destination: destination_text,
            creation,
            expiry,
            priority,
            body,
        })
    }

    /// Creates a message whose expiry is `creation + ttl_secs`.
    ///
    /// # Errors
    ///
    /// Returns a bundle error for zero/overflowing TTL or invalid message data.
    pub fn with_ttl(
        source: impl Into<String>,
        destination: impl Into<String>,
        creation: TaiTime,
        ttl_secs: u64,
        priority: BundlePriority,
        body: Vec<u8>,
    ) -> Result<Self, DtnError> {
        if ttl_secs == 0 {
            return Err(DtnError::BundleInvalid("message TTL must be non-zero"));
        }
        let expiry = creation
            .secs()
            .checked_add(ttl_secs)
            .map(TaiTime::new)
            .ok_or(DtnError::BundleInvalid("message expiry overflow"))?;
        Self::new(source, destination, creation, expiry, priority, body)
    }

    /// Replaces the body-derived identifier with one that also covers `nonce`,
    /// so identical bodies sent separately stay distinct.
    ///
    /// # Errors
    ///
    /// Returns a bundle error if hashing fails.
    pub fn with_nonce(mut self, nonce: [u8; MESSAGE_NONCE_BYTES]) -> Result<Self, DtnError> {
        self.id = unique_message_id(&nonce, &self.body)?;
        Ok(self)
    }

    /// Restores a previously assigned identifier for this body.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when `id` does not match the body.
    pub fn with_id(mut self, id: BundleId) -> Result<Self, DtnError> {
        verify_message_id(id, &self.body)?;
        self.id = id;
        Ok(self)
    }

    /// Returns whether the message is expired at `now`.
    #[must_use]
    pub const fn is_expired_at(&self, now: TaiTime) -> bool {
        now.secs() >= self.expiry.secs()
    }

    /// Encodes the message as a canonical direct-stream frame.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, DtnError> {
        let mut out = Vec::new();
        if self.id == BundleId::derive(MESSAGE_ID_LABEL, &self.body)? {
            out.extend_from_slice(MESSAGE_DOMAIN);
        } else {
            verify_message_id(self.id, &self.body)?;
            out.extend_from_slice(UNIQUE_MESSAGE_DOMAIN);
            out.extend_from_slice(self.id.as_bytes());
        }
        put_bytes(&mut out, self.source.as_bytes())?;
        put_bytes(&mut out, self.destination.as_bytes())?;
        put_u64(&mut out, self.creation.secs());
        put_u64(&mut out, self.expiry.secs());
        put_u8(&mut out, self.priority.to_u8());
        put_bytes(&mut out, &self.body)?;
        Ok(out)
    }

    /// Decodes a direct-stream frame and verifies the message id.
    ///
    /// # Errors
    ///
    /// Returns decoding errors for malformed frames or mismatched identifiers.
    pub fn decode(bytes: &[u8]) -> Result<Self, DtnError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader
            .take(MESSAGE_DOMAIN.len())
            .map_err(|_| DtnError::InvalidEncoding("truncated cross-envelope frame"))?;
        let unique = if domain == UNIQUE_MESSAGE_DOMAIN {
            let raw: [u8; 16] = reader
                .take(16)
                .ok()
                .and_then(|raw| raw.try_into().ok())
                .ok_or(DtnError::InvalidEncoding("truncated message id"))?;
            Some(BundleId::from_bytes(raw))
        } else if domain == MESSAGE_DOMAIN {
            None
        } else {
            return Err(DtnError::InvalidEncoding(
                "invalid cross-envelope frame domain",
            ));
        };
        let source = decode_endpoint(&mut reader)?;
        let destination = decode_endpoint(&mut reader)?;
        let creation = TaiTime::new(
            reader
                .u64()
                .map_err(|_| DtnError::InvalidEncoding("truncated message creation"))?,
        );
        let expiry = TaiTime::new(
            reader
                .u64()
                .map_err(|_| DtnError::InvalidEncoding("truncated message expiry"))?,
        );
        let priority = BundlePriority::from_u8(
            reader
                .u8()
                .map_err(|_| DtnError::InvalidEncoding("truncated message priority"))?,
        )?;
        let body = reader
            .bytes()
            .map_err(|_| DtnError::InvalidEncoding("truncated message body"))?;
        reader
            .finish()
            .map_err(|_| DtnError::InvalidEncoding("trailing message frame bytes"))?;
        let message = Self::new(source, destination, creation, expiry, priority, body)?;
        match unique {
            Some(id) if id == message.id => {
                Err(DtnError::InvalidEncoding("non-canonical message id"))
            }
            Some(id) => message.with_id(id),
            None => Ok(message),
        }
    }
}

/// Builds a unique id: the nonce followed by a digest of nonce and body.
fn unique_message_id(nonce: &[u8], body: &[u8]) -> Result<BundleId, DtnError> {
    let mut input = Vec::with_capacity(nonce.len() + body.len());
    input.extend_from_slice(nonce);
    input.extend_from_slice(body);
    let digest = BundleId::derive(UNIQUE_MESSAGE_ID_LABEL, &input)?;
    let mut id = *digest.as_bytes();
    id[..MESSAGE_NONCE_BYTES].copy_from_slice(nonce);
    Ok(BundleId::from_bytes(id))
}

/// Checks that `id` commits to `body` in either identifier form.
fn verify_message_id(id: BundleId, body: &[u8]) -> Result<(), DtnError> {
    if id == BundleId::derive(MESSAGE_ID_LABEL, body)?
        || id == unique_message_id(&id.as_bytes()[..MESSAGE_NONCE_BYTES], body)?
    {
        Ok(())
    } else {
        Err(DtnError::InvalidEncoding("reassembled message id mismatch"))
    }
}

/// Decodes one UTF-8 endpoint identifier from a wire reader.
fn decode_endpoint(reader: &mut WireReader<'_>) -> Result<String, DtnError> {
    let bytes = reader
        .bytes()
        .map_err(|_| DtnError::InvalidEncoding("truncated message endpoint"))?;
    if bytes.is_empty() || bytes.len() > MAX_ENDPOINT_ID_BYTES {
        return Err(DtnError::InvalidEncoding("invalid message endpoint length"));
    }
    String::from_utf8(bytes).map_err(|_| DtnError::InvalidEncoding("message endpoint is not UTF-8"))
}

/// Returns the original cross-envelope message id carried by an E0 parcel.
///
/// # Errors
///
/// Returns decoding errors when the parcel payload is not a valid fragment.
pub fn fragment_message_id(parcel: &Parcel) -> Result<BundleId, DtnError> {
    let (header, _chunk) = decode_fragment_header(&parcel.payload)?;
    Ok(header.message_id)
}

/// Fragment header embedded in each E0 parcel payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FragmentHeader {
    /// Original message identifier.
    message_id: BundleId,
    /// Total fragment count (1-based count, >= 1).
    total: u16,
    /// Zero-based fragment index.
    index: u16,
    /// Original creation TAI seconds.
    creation_secs: u64,
    /// Original expiry TAI seconds.
    expiry_secs: u64,
    /// Original bundle priority wire tag.
    priority: BundlePriority,
}

/// Maps bundle priority to constrained parcel priority.
const fn to_parcel_priority(priority: BundlePriority) -> ParcelPriority {
    match priority {
        BundlePriority::Bulk => ParcelPriority::Bulk,
        BundlePriority::Low => ParcelPriority::Low,
        BundlePriority::Normal => ParcelPriority::Normal,
        BundlePriority::High => ParcelPriority::High,
        BundlePriority::Emergency => ParcelPriority::Emergency,
    }
}

/// Encodes a fragment header.
fn encode_fragment_header(header: &FragmentHeader, out: &mut Vec<u8>) {
    out.extend_from_slice(header.message_id.as_bytes());
    put_u16(out, header.total);
    put_u16(out, header.index);
    put_u64(out, header.creation_secs);
    put_u64(out, header.expiry_secs);
    put_u8(out, header.priority.to_u8());
}

/// Decodes and strictly validates a fragment header.
fn decode_fragment_header(bytes: &[u8]) -> Result<(FragmentHeader, Vec<u8>), DtnError> {
    if bytes.len() < FRAGMENT_HEADER_BYTES {
        return Err(DtnError::InvalidEncoding(
            "truncated cross-envelope fragment",
        ));
    }
    let header_bytes = bytes
        .get(..FRAGMENT_HEADER_BYTES)
        .ok_or(DtnError::InvalidEncoding(
            "truncated cross-envelope fragment",
        ))?;
    let mut reader = WireReader::new(header_bytes);
    let id_bytes = reader
        .take(16)
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment message id"))?;
    let id: [u8; 16] = id_bytes
        .try_into()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment message id"))?;
    let total = reader
        .u16()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment total"))?;
    let index = reader
        .u16()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment index"))?;
    let creation_secs = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment creation"))?;
    let expiry_secs = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment expiry"))?;
    let priority_tag = reader
        .u8()
        .map_err(|_| DtnError::InvalidEncoding("truncated fragment priority"))?;
    let priority = BundlePriority::from_u8(priority_tag)?;
    reader
        .finish()
        .map_err(|_| DtnError::InvalidEncoding("trailing fragment header bytes"))?;
    if total == 0 || index >= total {
        return Err(DtnError::InvalidEncoding("invalid fragment index/count"));
    }
    if creation_secs >= expiry_secs {
        return Err(DtnError::InvalidEncoding(
            "fragment creation must precede expiry",
        ));
    }
    let chunk = bytes
        .get(FRAGMENT_HEADER_BYTES..)
        .ok_or(DtnError::InvalidEncoding("truncated fragment body"))?
        .to_vec();
    if chunk.len().saturating_add(FRAGMENT_HEADER_BYTES) > E0_MAX_PARCEL_PAYLOAD_BYTES {
        return Err(DtnError::InvalidEncoding(
            "fragment exceeds E0 parcel payload budget",
        ));
    }
    Ok((
        FragmentHeader {
            message_id: BundleId::from_bytes(id),
            total,
            index,
            creation_secs,
            expiry_secs,
            priority,
        },
        chunk,
    ))
}

/// Fragments a message into E0 parcels that fit the 255-byte E0 frame budget.
///
/// `first_sequence` is the next per-source E0 sequence number; returned parcels
/// consume consecutive sequence numbers. Parcel expiry is the message expiry.
///
/// # Errors
///
/// Returns configuration/encoding errors for oversized fragments or sequence
/// overflow.
pub fn fragment_message_for_e0(
    message: &EnvelopeMessage,
    source_handle: Handle,
    destination_handle: Handle,
    first_sequence: u64,
) -> Result<Vec<Parcel>, DtnError> {
    let chunk_capacity = E0_MAX_PARCEL_PAYLOAD_BYTES.saturating_sub(FRAGMENT_HEADER_BYTES);
    if chunk_capacity == 0 {
        return Err(DtnError::InvalidConfig("E0 fragment capacity is zero"));
    }
    let total = if message.body.is_empty() {
        1
    } else {
        message.body.len().div_ceil(chunk_capacity)
    };
    let total_u16 = u16::try_from(total)
        .map_err(|_| DtnError::InvalidConfig("message requires too many E0 fragments"))?;
    let expiry_ms = message.expiry.secs().saturating_mul(1_000);
    let mut parcels = Vec::with_capacity(total);
    for index in 0..total {
        let start = index.saturating_mul(chunk_capacity);
        let end = start.saturating_add(chunk_capacity).min(message.body.len());
        let chunk = message.body.get(start..end).unwrap_or(&[]);
        let header = FragmentHeader {
            message_id: message.id,
            total: total_u16,
            index: u16::try_from(index)
                .map_err(|_| DtnError::InvalidConfig("fragment index overflow"))?,
            creation_secs: message.creation.secs(),
            expiry_secs: message.expiry.secs(),
            priority: message.priority,
        };
        let mut payload = Vec::with_capacity(FRAGMENT_HEADER_BYTES.saturating_add(chunk.len()));
        encode_fragment_header(&header, &mut payload);
        payload.extend_from_slice(chunk);
        let message_id = MessageId::derive(FRAGMENT_ID_LABEL, &payload)?;
        let sequence = first_sequence
            .checked_add(
                u64::try_from(index).map_err(|_| DtnError::InvalidConfig("index overflow"))?,
            )
            .ok_or(DtnError::InvalidConfig("parcel sequence overflow"))?;
        parcels.push(Parcel {
            envelope: ParcelEnvelope {
                message_id,
                source: source_handle,
                destination: destination_handle,
                expiry_ms,
                priority: to_parcel_priority(message.priority),
                custody: true,
                sequence,
            },
            payload,
        });
    }
    Ok(parcels)
}

/// A message reassembled from E0 fragments with short-handle addressing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReassembledMessage {
    /// Original message identifier.
    pub id: BundleId,
    /// Source short handle from the parcel envelope.
    pub source_handle: Handle,
    /// Destination short handle from the parcel envelope.
    pub destination_handle: Handle,
    /// Creation TAI time.
    pub creation: TaiTime,
    /// Expiry TAI time.
    pub expiry: TaiTime,
    /// Scheduling priority.
    pub priority: BundlePriority,
    /// Reassembled body.
    pub body: Vec<u8>,
}

impl ReassembledMessage {
    /// Converts to a unified message using resolved endpoint DIDs.
    ///
    /// # Errors
    ///
    /// Returns a bundle error when metadata is invalid.
    pub fn into_message(
        self,
        source: impl Into<String>,
        destination: impl Into<String>,
    ) -> Result<EnvelopeMessage, DtnError> {
        EnvelopeMessage::new(
            source,
            destination,
            self.creation,
            self.expiry,
            self.priority,
            self.body,
        )?
        .with_id(self.id)
    }
}

/// Composite key distinguishing partial messages by content id and metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PartialMessageKey {
    /// Original message identifier.
    message_id: BundleId,
    /// Source short handle.
    source_handle: Handle,
    /// Destination short handle.
    destination_handle: Handle,
    /// Creation TAI seconds.
    creation_secs: u64,
    /// Expiry TAI seconds.
    expiry_secs: u64,
    /// Priority.
    priority: BundlePriority,
}

/// Pending partial cross-envelope message.
#[derive(Debug)]
struct PartialMessage {
    /// Expected total fragment count.
    total: u16,
    /// Creation TAI seconds.
    creation_secs: u64,
    /// Expiry TAI seconds.
    expiry_secs: u64,
    /// Priority.
    priority: BundlePriority,
    /// Source short handle.
    source_handle: Handle,
    /// Destination short handle.
    destination_handle: Handle,
    /// Received fragment chunks keyed by index.
    fragments: BTreeMap<u16, Vec<u8>>,
    /// Total stored fragment bytes.
    bytes: usize,
}

/// Bounded E0 fragment reassembler with deduplication and expiry cleanup.
#[derive(Debug)]
pub struct E0Reassembler {
    /// Partial messages keyed by full fragment metadata tuple.
    pending: BTreeMap<PartialMessageKey, PartialMessage>,
    /// Maximum concurrent partial messages.
    max_messages: usize,
    /// Maximum total buffered bytes across partial messages.
    max_bytes: usize,
    /// Current buffered bytes.
    total_bytes: usize,
}

impl E0Reassembler {
    /// Creates a bounded reassembler.
    ///
    /// # Errors
    ///
    /// Returns a config error for zero limits.
    pub const fn new(max_messages: usize, max_bytes: usize) -> Result<Self, DtnError> {
        if max_messages == 0 || max_bytes == 0 {
            return Err(DtnError::InvalidConfig(
                "reassembly message/byte limits must be non-zero",
            ));
        }
        Ok(Self {
            pending: BTreeMap::new(),
            max_messages,
            max_bytes,
            total_bytes: 0,
        })
    }

    /// Returns the number of partial messages currently buffered.
    #[must_use]
    pub fn pending_messages(&self) -> usize {
        self.pending.len()
    }

    /// Returns buffered fragment bytes.
    #[must_use]
    pub const fn buffered_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Drops expired partial messages and returns how many were removed.
    pub fn expire(&mut self, now_ms: u64) -> usize {
        let expired: Vec<PartialMessageKey> = self
            .pending
            .iter()
            .filter(|(_, partial)| partial.expiry_secs.saturating_mul(1_000) <= now_ms)
            .map(|(key, _)| *key)
            .collect();
        let mut removed = 0_usize;
        for key in expired {
            if let Some(partial) = self.pending.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(partial.bytes);
                removed = removed.saturating_add(1);
            }
        }
        removed
    }

    /// Adds one E0 parcel fragment and returns the complete message when all
    /// fragments have arrived.
    ///
    /// # Errors
    ///
    /// Returns encoding, authentication, or quota errors for malformed or
    /// over-budget fragments.
    pub fn push(
        &mut self,
        parcel: &Parcel,
        now_ms: u64,
    ) -> Result<Option<ReassembledMessage>, DtnError> {
        let _expired = self.expire(now_ms);
        if parcel.envelope.expiry_ms <= now_ms {
            return Ok(None);
        }
        let (header, chunk) = decode_fragment_header(&parcel.payload)?;
        let total_fragments = usize::from(header.total);
        if total_fragments == 0
            || total_fragments > MAX_FRAGMENTS_PER_MESSAGE
            || usize::from(header.index) >= total_fragments
        {
            return Err(DtnError::PolicyRejected(
                "fragment count exceeds reassembly bound",
            ));
        }
        let accounted = chunk.len().saturating_add(FRAGMENT_METADATA_BYTES);
        let header_expiry_ms = header.expiry_secs.saturating_mul(1_000);
        if header_expiry_ms <= now_ms {
            return Ok(None);
        }
        let now_secs = now_ms / 1_000;
        if header.expiry_secs > now_secs.saturating_add(MAX_E0_FRAGMENT_TTL_SECS) {
            return Err(DtnError::PolicyRejected(
                "fragment expiry exceeds reassembly TTL bound",
            ));
        }
        if parcel.envelope.expiry_ms != header_expiry_ms {
            return Err(DtnError::InvalidEncoding(
                "inconsistent cross-envelope fragment expiry",
            ));
        }
        let key = PartialMessageKey {
            message_id: header.message_id,
            source_handle: parcel.envelope.source,
            destination_handle: parcel.envelope.destination,
            creation_secs: header.creation_secs,
            expiry_secs: header.expiry_secs,
            priority: header.priority,
        };
        if !self.pending.contains_key(&key) && self.pending.len() >= self.max_messages {
            // Reclaim the soonest-expiring partial so bounded quotas cannot
            // permanently pin all reassembly slots.
            let victim = self
                .pending
                .iter()
                .min_by_key(|(_, partial)| (partial.expiry_secs, partial.creation_secs))
                .map(|(pending_key, _)| *pending_key);
            if let Some(victim_key) = victim
                && let Some(removed) = self.pending.remove(&victim_key)
            {
                self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            }
        }
        let missing = !self.pending.contains_key(&key);
        if missing && self.total_bytes.saturating_add(accounted) > self.max_bytes {
            return Err(DtnError::PolicyRejected("reassembly byte quota exceeded"));
        }
        let pending_entry = self.pending.entry(key).or_insert_with(|| PartialMessage {
            total: header.total,
            creation_secs: header.creation_secs,
            expiry_secs: header.expiry_secs,
            priority: header.priority,
            source_handle: parcel.envelope.source,
            destination_handle: parcel.envelope.destination,
            fragments: BTreeMap::new(),
            bytes: 0,
        });
        if pending_entry.total != header.total {
            return Err(DtnError::InvalidEncoding(
                "inconsistent cross-envelope fragment metadata",
            ));
        }
        if pending_entry.fragments.contains_key(&header.index) {
            return Ok(None);
        }
        let previous_bytes = pending_entry.bytes;
        let delta = accounted;
        if self.total_bytes.saturating_add(delta) > self.max_bytes {
            return Err(DtnError::PolicyRejected("reassembly byte quota exceeded"));
        }
        pending_entry.fragments.insert(header.index, chunk);
        pending_entry.bytes = previous_bytes.saturating_add(delta);
        self.total_bytes = self.total_bytes.saturating_add(delta);
        let complete = pending_entry.total > 0
            && usize::from(pending_entry.total) == pending_entry.fragments.len();
        if !complete {
            return Ok(None);
        }
        let Some(completed) = self.pending.remove(&key) else {
            return Ok(None);
        };
        self.total_bytes = self.total_bytes.saturating_sub(completed.bytes);
        let mut body = Vec::new();
        for index in 0..completed.total {
            let fragment = completed
                .fragments
                .get(&index)
                .ok_or(DtnError::InvalidEncoding("missing reassembly fragment"))?;
            body.extend_from_slice(fragment);
        }
        if body.len() > MAX_BUNDLE_PAYLOAD {
            return Err(DtnError::InvalidEncoding(
                "reassembled message exceeds limit",
            ));
        }
        verify_message_id(header.message_id, &body)?;
        Ok(Some(ReassembledMessage {
            id: header.message_id,
            source_handle: completed.source_handle,
            destination_handle: completed.destination_handle,
            creation: TaiTime::new(completed.creation_secs),
            expiry: TaiTime::new(completed.expiry_secs),
            priority: completed.priority,
            body,
        }))
    }
}

/// Store-and-forward storage limits used by the cross-envelope simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreForwardLimits {
    /// Maximum bytes accepted for store-and-forward custody.
    pub max_bytes: u64,
    /// Maximum queued messages accepted for store-and-forward custody.
    pub max_entries: u32,
    /// Default message expiry in seconds.
    pub message_expiry_secs: u64,
}

impl StoreForwardLimits {
    /// Creates validated limits.
    ///
    /// # Errors
    ///
    /// Returns a config error for zero limits or zero message expiry.
    pub const fn new(
        max_bytes: u64,
        max_entries: u32,
        message_expiry_secs: u64,
    ) -> Result<Self, DtnError> {
        if max_bytes == 0 || max_entries == 0 || message_expiry_secs == 0 {
            return Err(DtnError::InvalidConfig(
                "store-and-forward limits must be non-zero",
            ));
        }
        Ok(Self {
            max_bytes,
            max_entries,
            message_expiry_secs,
        })
    }
}

impl Default for StoreForwardLimits {
    fn default() -> Self {
        Self {
            max_bytes: 64 * 1024 * 1024,
            max_entries: 4_096,
            message_expiry_secs: 30 * 24 * 60 * 60,
        }
    }
}

/// Endpoint node in the cross-envelope network simulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeNode {
    /// Full node identity (DID or stable endpoint id).
    pub id: String,
    /// Short E0 handle used in parcel envelopes.
    pub handle: Handle,
}

impl EnvelopeNode {
    /// Creates an endpoint node.
    #[must_use]
    pub fn new(id: impl Into<String>, handle: Handle) -> Self {
        Self {
            id: id.into(),
            handle,
        }
    }
}

/// Contact window for a directional link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactWindow {
    /// Window start TAI time.
    pub start: TaiTime,
    /// Window end TAI time.
    pub end: TaiTime,
}

impl ContactWindow {
    /// Creates a validated contact window.
    ///
    /// # Errors
    ///
    /// Returns a contact error when start is not before end.
    pub const fn new(start: TaiTime, end: TaiTime) -> Result<Self, DtnError> {
        if start.secs() >= end.secs() {
            return Err(DtnError::ContactInvalid("contact start must be before end"));
        }
        Ok(Self { start, end })
    }
}

/// Directional link between two endpoints with a measured path profile,
/// propagation delay, guard time, and scheduled contact windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeLink {
    /// Source endpoint identity.
    pub from: String,
    /// Destination endpoint identity.
    pub to: String,
    /// Measured path profile used for automatic envelope selection.
    pub profile: PathProfile,
    /// One-way propagation delay in milliseconds.
    pub delay_ms: u64,
    /// Guard time before/after each contact window in milliseconds.
    pub guard_ms: u64,
    /// Scheduled contact windows.
    pub windows: Vec<ContactWindow>,
}

impl EnvelopeLink {
    /// Creates a link with at least one contact window.
    ///
    /// # Errors
    ///
    /// Returns a contact/config error for empty windows or invalid profiles.
    pub fn new(
        from: impl Into<String>,
        to: impl Into<String>,
        profile: PathProfile,
        delay_ms: u64,
        guard_ms: u64,
        windows: Vec<ContactWindow>,
    ) -> Result<Self, DtnError> {
        if windows.is_empty() {
            return Err(DtnError::ContactInvalid(
                "link requires at least one contact window",
            ));
        }
        let _plan = plan_transport(&profile)?;
        Ok(Self {
            from: from.into(),
            to: to.into(),
            profile,
            delay_ms,
            guard_ms,
            windows,
        })
    }

    /// Returns the earliest feasible transmission start/finish for `tx_secs`
    /// at or after `now_secs` that arrives before `expiry_secs`.
    fn earliest_transfer(
        &self,
        now_secs: u64,
        tx_secs: u64,
        expiry_secs: u64,
    ) -> Option<(u64, u64)> {
        let guard_secs = self.guard_ms.div_ceil(1_000);
        let delay_secs = self.delay_ms.div_ceil(1_000);
        let mut ordered: Vec<&ContactWindow> = self.windows.iter().collect();
        ordered.sort_by_key(|window| window.start.secs());
        for window in ordered {
            let window_start = window.start.secs().saturating_add(guard_secs);
            let window_end = window.end.secs().saturating_sub(guard_secs);
            if window_start >= window_end {
                continue;
            }
            let start = now_secs.max(window_start);
            if start >= window_end {
                continue;
            }
            let finish = start.saturating_add(tx_secs);
            if finish > window_end {
                continue;
            }
            let arrival = finish.saturating_add(delay_secs);
            if arrival > expiry_secs {
                continue;
            }
            return Some((start, finish));
        }
        None
    }
}

/// Outcome of a cross-envelope send attempt.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageDeliveryStatus {
    /// Message was delivered to the destination.
    Delivered,
    /// Message expired before a feasible contact/route completed.
    Expired,
    /// No feasible route/contact existed for the destination.
    NoRoute,
    /// The message exceeded configured store-and-forward quota.
    QuotaExceeded,
}

/// Delivery report for one cross-envelope message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryReport {
    /// Message identifier.
    pub message_id: BundleId,
    /// Delivery status.
    pub status: MessageDeliveryStatus,
    /// Delivered message, present when status is `Delivered`.
    pub delivered: Option<EnvelopeMessage>,
    /// Final arrival TAI time, when delivered.
    pub arrived_at: Option<TaiTime>,
    /// Envelopes traversed in hop order.
    pub hop_envelopes: Vec<Envelope>,
    /// Endpoint identities traversed in path order (source, relays, destination).
    pub hops: Vec<String>,
    /// Number of E0 parcel fragments transmitted across the path.
    pub fragments_transmitted: usize,
    /// Total wire bytes transmitted across the path.
    pub bytes_transmitted: u64,
    /// Earliest time the message waited in store-and-forward custody, if any.
    pub queued_until: Option<TaiTime>,
}

/// One computed hop in a route.
#[derive(Debug, Clone)]
struct RouteHop {
    /// Destination node of this hop.
    to: String,
    /// Link index in the network.
    link_index: usize,
    /// Transmission start TAI seconds.
    start: u64,
    /// Arrival TAI seconds including propagation delay.
    arrival: u64,
    /// Selected envelope for this link.
    envelope: Envelope,
    /// Wire bytes for the message on this link.
    wire_bytes: u64,
}

/// Parent pointer recorded during earliest-arrival relaxation.
#[derive(Debug, Clone, Copy)]
struct RouteParent {
    /// Predecessor node index.
    from: usize,
    /// Traversed link index.
    link_index: usize,
    /// Transmission start TAI seconds.
    start: u64,
    /// Arrival TAI seconds including propagation delay.
    arrival: u64,
    /// Selected envelope for this link.
    envelope: Envelope,
    /// Wire bytes for the message on this link.
    wire_bytes: u64,
}

/// Deterministic virtual-time cross-envelope network simulator.
///
/// Links are selected automatically by measured path profile, messages are
/// fragmented/reassembled on E0 hops and stream-encoded on E1–E3 hops, and
/// closed contact windows exercise store-and-forward queueing and expiry.
#[derive(Debug, Clone)]
pub struct CrossEnvelopeNetwork {
    /// Known endpoint nodes keyed by DID string.
    nodes: BTreeMap<String, EnvelopeNode>,
    /// Directional links.
    links: Vec<EnvelopeLink>,
    /// Store-and-forward limits.
    limits: StoreForwardLimits,
}

impl CrossEnvelopeNetwork {
    /// Creates an empty network with store-and-forward limits.
    ///
    /// # Errors
    ///
    /// Returns a config error for invalid limits.
    pub fn new(limits: StoreForwardLimits) -> Result<Self, DtnError> {
        let _validated = StoreForwardLimits::new(
            limits.max_bytes,
            limits.max_entries,
            limits.message_expiry_secs,
        )?;
        Ok(Self {
            nodes: BTreeMap::new(),
            links: Vec::new(),
            limits,
        })
    }

    /// Registers an endpoint node.
    pub fn add_node(&mut self, node: EnvelopeNode) {
        let _previous = self.nodes.insert(node.id.clone(), node);
    }

    /// Adds a directional link.
    pub fn add_link(&mut self, link: EnvelopeLink) {
        self.links.push(link);
    }

    /// Returns the registered endpoint node for an identity.
    #[must_use]
    pub fn node(&self, id: &str) -> Option<&EnvelopeNode> {
        self.nodes.get(id)
    }

    /// Sends a message using the configured default message expiry.
    ///
    /// # Errors
    ///
    /// Returns config, encoding, routing, or quota errors.
    pub fn send(
        &self,
        source: &str,
        destination: &str,
        body: Vec<u8>,
        creation: TaiTime,
    ) -> Result<DeliveryReport, DtnError> {
        let expiry_secs = creation
            .secs()
            .checked_add(self.limits.message_expiry_secs)
            .ok_or(DtnError::InvalidConfig("message expiry overflow"))?;
        let message = EnvelopeMessage::new(
            source,
            destination,
            creation,
            TaiTime::new(expiry_secs),
            BundlePriority::Normal,
            body,
        )?;
        self.send_message(&message)
    }

    /// Sends a pre-built message with an explicit expiry.
    ///
    /// # Errors
    ///
    /// Returns config, encoding, routing, or quota errors.
    pub fn send_message(&self, message: &EnvelopeMessage) -> Result<DeliveryReport, DtnError> {
        let message_id = message.id;
        if !self.nodes.contains_key(&message.source)
            || !self.nodes.contains_key(&message.destination)
        {
            return Ok(DeliveryReport {
                message_id,
                status: MessageDeliveryStatus::NoRoute,
                delivered: None,
                arrived_at: None,
                hop_envelopes: Vec::new(),
                hops: Vec::new(),
                fragments_transmitted: 0,
                bytes_transmitted: 0,
                queued_until: None,
            });
        }
        let direct_size = u64::try_from(message.encode()?.len())
            .map_err(|_| DtnError::InvalidConfig("message size overflow"))?;
        let route = self.route(message, message.expiry.secs())?;
        let Some(route_hops) = route else {
            if direct_size > self.limits.max_bytes {
                return Ok(DeliveryReport {
                    message_id,
                    status: MessageDeliveryStatus::QuotaExceeded,
                    delivered: None,
                    arrived_at: None,
                    hop_envelopes: Vec::new(),
                    hops: Vec::new(),
                    fragments_transmitted: 0,
                    bytes_transmitted: 0,
                    queued_until: None,
                });
            }
            let status = if message.creation.secs() >= message.expiry.secs()
                || self.route(message, u64::MAX)?.is_some()
            {
                MessageDeliveryStatus::Expired
            } else {
                MessageDeliveryStatus::NoRoute
            };
            return Ok(DeliveryReport {
                message_id,
                status,
                delivered: None,
                arrived_at: None,
                hop_envelopes: Vec::new(),
                hops: Vec::new(),
                fragments_transmitted: 0,
                bytes_transmitted: 0,
                queued_until: None,
            });
        };
        let route_wire_bytes = route_hops
            .iter()
            .fold(0_u64, |total, hop| total.saturating_add(hop.wire_bytes));
        if route_wire_bytes > self.limits.max_bytes {
            return Ok(DeliveryReport {
                message_id,
                status: MessageDeliveryStatus::QuotaExceeded,
                delivered: None,
                arrived_at: None,
                hop_envelopes: Vec::new(),
                hops: Vec::new(),
                fragments_transmitted: 0,
                bytes_transmitted: 0,
                queued_until: None,
            });
        }
        let mut current = message.clone();
        let mut hop_envelopes = Vec::with_capacity(route_hops.len());
        let mut hops = Vec::with_capacity(route_hops.len().saturating_add(1));
        hops.push(current.source.clone());
        let mut fragments_transmitted = 0_usize;
        let mut bytes_transmitted = 0_u64;
        let mut queued_until: Option<TaiTime> = None;
        let mut previous_arrival = message.creation.secs();
        for hop in &route_hops {
            let link = self
                .links
                .get(hop.link_index)
                .ok_or(DtnError::InvalidConfig("route link missing"))?;
            let from_node = self.nodes.get(&link.from).ok_or(DtnError::NoRoute)?;
            let to_node = self.nodes.get(&link.to).ok_or(DtnError::NoRoute)?;
            hop_envelopes.push(hop.envelope);
            hops.push(hop.to.clone());
            bytes_transmitted = bytes_transmitted.saturating_add(hop.wire_bytes);
            if hop.start > previous_arrival && queued_until.is_none() {
                queued_until = Some(TaiTime::new(hop.start));
            }
            previous_arrival = hop.arrival;
            if hop.envelope == Envelope::E0 {
                let parcels =
                    fragment_message_for_e0(&current, from_node.handle, to_node.handle, 0)?;
                fragments_transmitted = fragments_transmitted.saturating_add(parcels.len());
                let mut assembler = E0Reassembler::new(
                    usize::try_from(self.limits.max_entries).unwrap_or(usize::MAX),
                    usize::try_from(self.limits.max_bytes).unwrap_or(usize::MAX),
                )?;
                let mut completed = None;
                let now_ms = hop.start.saturating_mul(1_000);
                for parcel in &parcels {
                    let encoded = parcel.encode()?;
                    let decoded = Parcel::decode(&encoded)?;
                    if let Some(done) = assembler.push(&decoded, now_ms)? {
                        completed = Some(done);
                    }
                }
                let done = completed
                    .ok_or(DtnError::InvalidEncoding("E0 fragments did not reassemble"))?;
                if done.body != current.body || done.id != current.id {
                    return Err(DtnError::InvalidEncoding("E0 reassembly body mismatch"));
                }
                current = done.into_message(current.source.clone(), current.destination.clone())?;
            } else {
                let encoded = current.encode()?;
                let decoded = EnvelopeMessage::decode(&encoded)?;
                if decoded != current {
                    return Err(DtnError::InvalidEncoding(
                        "direct stream roundtrip mismatch",
                    ));
                }
                current = decoded;
            }
        }
        let Some(last) = route_hops.last() else {
            return Ok(DeliveryReport {
                message_id,
                status: MessageDeliveryStatus::NoRoute,
                delivered: None,
                arrived_at: None,
                hop_envelopes,
                hops,
                fragments_transmitted,
                bytes_transmitted,
                queued_until,
            });
        };
        if last.arrival > message.expiry.secs() {
            return Ok(DeliveryReport {
                message_id,
                status: MessageDeliveryStatus::Expired,
                delivered: None,
                arrived_at: None,
                hop_envelopes,
                hops,
                fragments_transmitted,
                bytes_transmitted,
                queued_until,
            });
        }
        Ok(DeliveryReport {
            message_id,
            status: MessageDeliveryStatus::Delivered,
            delivered: Some(current),
            arrived_at: Some(TaiTime::new(last.arrival)),
            hop_envelopes,
            hops,
            fragments_transmitted,
            bytes_transmitted,
            queued_until,
        })
    }

    /// Computes an earliest-arrival route using per-link envelope selection.
    fn route(
        &self,
        message: &EnvelopeMessage,
        expiry: u64,
    ) -> Result<Option<Vec<RouteHop>>, DtnError> {
        let creation = message.creation.secs();
        if message.source == message.destination {
            return Ok(None);
        }
        let mut node_set: BTreeSet<&str> = BTreeSet::new();
        for link in &self.links {
            let _from_inserted = node_set.insert(link.from.as_str());
            let _to_inserted = node_set.insert(link.to.as_str());
        }
        if !node_set.contains(message.source.as_str())
            || !node_set.contains(message.destination.as_str())
        {
            return Ok(None);
        }
        let node_ids: Vec<&str> = node_set.into_iter().collect();
        let mut node_index: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, did) in node_ids.iter().enumerate() {
            let _previous = node_index.insert(*did, index);
        }
        let Some(&source_idx) = node_index.get(message.source.as_str()) else {
            return Ok(None);
        };
        let Some(&destination_idx) = node_index.get(message.destination.as_str()) else {
            return Ok(None);
        };
        let mut adjacency: Vec<Vec<(usize, usize)>> = Vec::with_capacity(node_ids.len());
        adjacency.resize_with(node_ids.len(), Vec::new);
        for (link_index, link) in self.links.iter().enumerate() {
            let Some(&from_idx) = node_index.get(link.from.as_str()) else {
                continue;
            };
            let Some(&to_idx) = node_index.get(link.to.as_str()) else {
                continue;
            };
            if let Some(edges) = adjacency.get_mut(from_idx) {
                edges.push((link_index, to_idx));
            }
        }
        let e0_wire_bytes = wire_bytes_for(Envelope::E0, message)?;
        let mut direct_wire_bytes: Option<u64> = None;
        let mut arrivals: Vec<Option<u64>> = vec![None; node_ids.len()];
        let mut parents: Vec<Option<RouteParent>> = vec![None; node_ids.len()];
        let mut visited: Vec<bool> = vec![false; node_ids.len()];
        if let Some(slot) = arrivals.get_mut(source_idx) {
            *slot = Some(creation);
        }
        loop {
            let mut next: Option<(usize, u64)> = None;
            for (index, candidate_arrival) in arrivals.iter().enumerate() {
                if visited.get(index).copied().unwrap_or(true) {
                    continue;
                }
                let Some(arrival) = *candidate_arrival else {
                    continue;
                };
                if next.is_none_or(|(_, best_arrival)| arrival < best_arrival) {
                    next = Some((index, arrival));
                }
            }
            let Some((current_idx, current_time)) = next else {
                break;
            };
            if let Some(slot) = visited.get_mut(current_idx) {
                *slot = true;
            }
            if current_idx == destination_idx {
                break;
            }
            let Some(edges) = adjacency.get(current_idx) else {
                continue;
            };
            for &(link_index, to_idx) in edges {
                if visited.get(to_idx).copied().unwrap_or(true) {
                    continue;
                }
                let Some(link) = self.links.get(link_index) else {
                    continue;
                };
                let plan = plan_transport(&link.profile)?;
                let wire_bytes = if plan.envelope == Envelope::E0 {
                    e0_wire_bytes
                } else if let Some(bytes) = direct_wire_bytes {
                    bytes
                } else {
                    let bytes = wire_bytes_for(plan.envelope, message)?;
                    direct_wire_bytes = Some(bytes);
                    bytes
                };
                let bits = wire_bytes.saturating_mul(8);
                let tx_secs = bits.div_ceil(link.profile.link_rate_bps);
                let Some((start, finish)) = link.earliest_transfer(current_time, tx_secs, expiry)
                else {
                    continue;
                };
                let delay_secs = link.delay_ms.div_ceil(1_000);
                let arrival = finish.saturating_add(delay_secs);
                let better = arrivals
                    .get(to_idx)
                    .copied()
                    .flatten()
                    .is_none_or(|existing| arrival < existing);
                if !better {
                    continue;
                }
                if let Some(slot) = arrivals.get_mut(to_idx) {
                    *slot = Some(arrival);
                }
                if let Some(slot) = parents.get_mut(to_idx) {
                    *slot = Some(RouteParent {
                        from: current_idx,
                        link_index,
                        start,
                        arrival,
                        envelope: plan.envelope,
                        wire_bytes,
                    });
                }
            }
        }
        let mut hops = Vec::new();
        let mut cursor = destination_idx;
        while let Some(parent) = parents.get_mut(cursor).and_then(Option::take) {
            let Some(link) = self.links.get(parent.link_index) else {
                return Err(DtnError::InvalidConfig("route link missing"));
            };
            hops.push(RouteHop {
                to: link.to.clone(),
                link_index: parent.link_index,
                start: parent.start,
                arrival: parent.arrival,
                envelope: parent.envelope,
                wire_bytes: parent.wire_bytes,
            });
            cursor = parent.from;
        }
        if hops.is_empty() {
            return Ok(None);
        }
        hops.reverse();
        Ok(Some(hops))
    }
}

/// Computes wire bytes for one hop under the selected envelope.
fn wire_bytes_for(envelope: Envelope, message: &EnvelopeMessage) -> Result<u64, DtnError> {
    match envelope {
        Envelope::E0 => {
            let chunk_capacity = E0_MAX_PARCEL_PAYLOAD_BYTES.saturating_sub(FRAGMENT_HEADER_BYTES);
            let fragments = if message.body.is_empty() {
                1
            } else {
                message.body.len().div_ceil(chunk_capacity)
            };
            let payload_bytes = message
                .body
                .len()
                .saturating_add(fragments.saturating_mul(FRAGMENT_HEADER_BYTES));
            let envelope_overhead = 50_usize;
            let length_prefix = 4_usize;
            let total = payload_bytes.saturating_add(
                fragments.saturating_mul(envelope_overhead.saturating_add(length_prefix)),
            );
            u64::try_from(total).map_err(|_| DtnError::InvalidConfig("wire size overflow"))
        }
        _ => u64::try_from(message.encode()?.len())
            .map_err(|_| DtnError::InvalidConfig("wire size overflow")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "cross-envelope regression tests assert deterministic framing and quota bounds"
    )]

    use alloc::vec;

    use super::*;
    use net_envelope::PathProfile;

    fn handle(byte: u8) -> Handle {
        Handle::from_bytes([byte; 8])
    }

    fn reassemble_all(
        reassembler: &mut E0Reassembler,
        parcels: &[Parcel],
        now_ms: u64,
    ) -> Option<ReassembledMessage> {
        let mut completed = None;
        for parcel in parcels {
            if let Some(done) = reassembler.push(parcel, now_ms).unwrap() {
                completed = Some(done);
            }
        }
        completed
    }

    #[test]
    fn unique_ids_roundtrip_and_commit_to_the_body() {
        let plain = EnvelopeMessage::new(
            "peer-a",
            "peer-b",
            TaiTime::new(10),
            TaiTime::new(1_000),
            BundlePriority::Normal,
            alloc::vec![5_u8; 500],
        )
        .unwrap();
        let first_nonce = core::array::from_fn(|index| u8::try_from(index % 2 + 1).unwrap());
        let second_nonce = core::array::from_fn(|index| u8::try_from(index % 3 + 2).unwrap());
        let first = plain.clone().with_nonce(first_nonce).unwrap();
        let second = plain.clone().with_nonce(second_nonce).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(
            EnvelopeMessage::decode(&first.encode().unwrap()).unwrap(),
            first
        );
        assert_eq!(
            EnvelopeMessage::decode(&plain.encode().unwrap()).unwrap(),
            plain
        );
        let mut tampered = first.encode().unwrap();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(EnvelopeMessage::decode(&tampered).is_err());
        let source = Handle::from_bytes(core::array::from_fn(|_| 1_u8));
        let destination = Handle::from_bytes(core::array::from_fn(|_| 2_u8));
        let parcels = fragment_message_for_e0(&first, source, destination, 0).unwrap();
        let mut reassembler = E0Reassembler::new(4, 10_000).unwrap();
        let done = reassemble_all(&mut reassembler, &parcels, 20_000).unwrap();
        assert_eq!(done.into_message("peer-a", "peer-b").unwrap(), first);
    }

    #[test]
    fn reassembler_rejects_unbounded_expiry_and_mismatched_parcel_expiry() {
        let hostile = EnvelopeMessage::new(
            "peer-a",
            "peer-b",
            TaiTime::new(1),
            TaiTime::new(u64::MAX),
            BundlePriority::Normal,
            vec![0xAB; 300],
        )
        .unwrap();
        let parcels = fragment_message_for_e0(&hostile, handle(1), handle(2), 0).unwrap();
        let mut reassembler = E0Reassembler::new(1, 64 * 1024).unwrap();
        assert!(matches!(
            reassembler.push(&parcels[0], 2_000),
            Err(DtnError::PolicyRejected(_))
        ));
        assert_eq!(reassembler.pending_messages(), 0);

        let normal = EnvelopeMessage::with_ttl(
            "peer-a",
            "peer-b",
            TaiTime::new(100),
            3_600,
            BundlePriority::Normal,
            vec![0xCD; 300],
        )
        .unwrap();
        let mut normal_parcels = fragment_message_for_e0(&normal, handle(1), handle(2), 0).unwrap();
        normal_parcels[0].envelope.expiry_ms =
            normal_parcels[0].envelope.expiry_ms.saturating_sub(1);
        assert!(matches!(
            reassembler.push(&normal_parcels[0], 100_000),
            Err(DtnError::InvalidEncoding(_))
        ));
    }

    #[test]
    fn reassembler_evicts_soonest_expiring_partial_when_message_quota_is_full() {
        let first = EnvelopeMessage::with_ttl(
            "peer-a",
            "peer-b",
            TaiTime::new(100),
            3_600,
            BundlePriority::Normal,
            vec![0x11; 300],
        )
        .unwrap();
        let second = EnvelopeMessage::with_ttl(
            "peer-c",
            "peer-d",
            TaiTime::new(100),
            7_200,
            BundlePriority::High,
            vec![0x22; 300],
        )
        .unwrap();
        let first_parcels = fragment_message_for_e0(&first, handle(1), handle(2), 0).unwrap();
        let second_parcels = fragment_message_for_e0(&second, handle(3), handle(4), 0).unwrap();
        let mut reassembler = E0Reassembler::new(1, 64 * 1024).unwrap();
        assert!(
            reassembler
                .push(&first_parcels[0], 100_000)
                .unwrap()
                .is_none()
        );
        assert_eq!(reassembler.pending_messages(), 1);
        // Quota is reclaimed by evicting the oldest/soonest-expiring partial.
        assert!(
            reassembler
                .push(&second_parcels[0], 100_000)
                .unwrap()
                .is_none()
        );
        assert_eq!(reassembler.pending_messages(), 1);
        let done = reassembler
            .push(&second_parcels[1], 100_000)
            .unwrap()
            .unwrap();
        assert_eq!(done.body, second.body);
        assert_eq!(done.source_handle, handle(3));
        assert_eq!(done.destination_handle, handle(4));
    }

    #[test]
    fn reassembler_keeps_same_body_messages_with_distinct_metadata_separate() {
        let body = vec![0x5A; 500];
        let first = EnvelopeMessage::new(
            "peer-a",
            "peer-b",
            TaiTime::new(100),
            TaiTime::new(3_700),
            BundlePriority::Normal,
            body.clone(),
        )
        .unwrap();
        let second = EnvelopeMessage::new(
            "peer-c",
            "peer-d",
            TaiTime::new(101),
            TaiTime::new(3_801),
            BundlePriority::High,
            body.clone(),
        )
        .unwrap();
        let first_parcels = fragment_message_for_e0(&first, handle(1), handle(2), 0).unwrap();
        let second_parcels = fragment_message_for_e0(&second, handle(3), handle(4), 0).unwrap();
        assert!(first_parcels.len() > 2);
        assert_eq!(first_parcels.len(), second_parcels.len());
        let mut reassembler = E0Reassembler::new(4, 64 * 1024).unwrap();
        assert!(
            reassembler
                .push(&first_parcels[0], 100_000)
                .unwrap()
                .is_none()
        );
        assert!(
            reassembler
                .push(&second_parcels[0], 100_000)
                .unwrap()
                .is_none()
        );
        assert_eq!(reassembler.pending_messages(), 2);
        let done_first = reassemble_all(&mut reassembler, &first_parcels[1..], 100_000).unwrap();
        assert_eq!(done_first.id, first.id);
        assert_eq!(done_first.body, body);
        assert_eq!(done_first.source_handle, handle(1));
        assert_eq!(done_first.priority, BundlePriority::Normal);
        let done_second = reassemble_all(&mut reassembler, &second_parcels[1..], 100_000).unwrap();
        assert_eq!(done_second.id, second.id);
        assert_eq!(done_second.body, body);
        assert_eq!(done_second.source_handle, handle(3));
        assert_eq!(done_second.priority, BundlePriority::High);
    }

    #[test]
    fn store_forward_quota_charges_selected_e0_wire_bytes() {
        let moon = String::from("peer-moon");
        let relay = String::from("peer-relay");
        let mut network =
            CrossEnvelopeNetwork::new(StoreForwardLimits::new(1_000, 100, 3_600).unwrap()).unwrap();
        network.add_node(EnvelopeNode::new(moon.clone(), handle(1)));
        network.add_node(EnvelopeNode::new(relay.clone(), handle(2)));
        let profile = PathProfile::new(5_000, 2_560, 255).unwrap();
        let window = vec![ContactWindow::new(TaiTime::new(0), TaiTime::new(100_000)).unwrap()];
        network.add_link(
            EnvelopeLink::new(moon.clone(), relay.clone(), profile, 0, 0, window).unwrap(),
        );

        let oversized = EnvelopeMessage::with_ttl(
            moon.clone(),
            relay.clone(),
            TaiTime::new(0),
            3_600,
            BundlePriority::Normal,
            vec![0x41; 900],
        )
        .unwrap();
        assert!(oversized.encode().unwrap().len() <= 1_000);
        let rejected = network.send_message(&oversized).unwrap();
        assert_eq!(rejected.status, MessageDeliveryStatus::QuotaExceeded);
        assert!(rejected.delivered.is_none());
        assert_eq!(rejected.bytes_transmitted, 0);

        let accepted = EnvelopeMessage::with_ttl(
            moon,
            relay,
            TaiTime::new(0),
            3_600,
            BundlePriority::Normal,
            vec![0x41; 500],
        )
        .unwrap();
        let report = network.send_message(&accepted).unwrap();
        assert_eq!(report.status, MessageDeliveryStatus::Delivered);
        assert_eq!(
            report.bytes_transmitted,
            wire_bytes_for(Envelope::E0, &accepted).unwrap()
        );
        assert!(
            report.bytes_transmitted > u64::try_from(accepted.encode().unwrap().len()).unwrap()
        );
    }

    #[test]
    fn reassembler_bounds_fragment_count_and_charges_metadata() {
        let message = EnvelopeMessage::with_ttl(
            "peer-a",
            "peer-b",
            TaiTime::new(100),
            3_600,
            BundlePriority::Normal,
            Vec::new(),
        )
        .unwrap();
        let mut reassembler = E0Reassembler::new(1, 64 * 1024).unwrap();
        let mut parcel = fragment_message_for_e0(&message, handle(1), handle(2), 0)
            .unwrap()
            .remove(0);
        let header = FragmentHeader {
            message_id: message.id,
            total: 2,
            index: 0,
            creation_secs: 100,
            expiry_secs: 3_700,
            priority: BundlePriority::Normal,
        };
        let mut payload = Vec::new();
        encode_fragment_header(&header, &mut payload);
        parcel.payload = payload;
        assert!(reassembler.push(&parcel, 100_000).unwrap().is_none());
        assert_eq!(reassembler.buffered_bytes(), FRAGMENT_METADATA_BYTES);
        assert!(reassembler.push(&parcel, 100_000).unwrap().is_none());

        let huge = FragmentHeader {
            total: 4_097,
            ..header
        };
        let mut huge_payload = Vec::new();
        encode_fragment_header(&huge, &mut huge_payload);
        parcel.payload = huge_payload;
        assert!(matches!(
            reassembler.push(&parcel, 100_000),
            Err(DtnError::PolicyRejected(_))
        ));
    }
}
