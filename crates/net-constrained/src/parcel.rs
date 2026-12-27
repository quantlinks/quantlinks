// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Parcel envelope, dedupe/sequence windows, per-source sequence vectors, and
//! E0 fountain-profile symbol framing with object-hash verification.
//!
//! This is a non-interoperable constrained profile, not RFC 6330 RaptorQ (ADR 0014).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    reason = "sequence-window bit math and fountain matrix rows are bounded by fixed window and symbol limits"
)]

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::vec::Vec;

use net_crypto::hash::sha384;
use net_crypto::provider::Sha384Hasher;

use crate::address::Handle;
use crate::error::ConstrainedError;
use crate::wire::{WireReader, put_bytes, put_u8, put_u16, put_u32, put_u64};

/// Length of a parcel message identifier.
pub const MESSAGE_ID_LEN: usize = 16;
/// Maximum parcel payload carried in a custody envelope.
pub const MAX_PARCEL_PAYLOAD: usize = 4096;
/// Sequence window width in entries.
pub const SEQUENCE_WINDOW_BITS: u64 = 128;
/// Minimum E0 fountain-profile symbol payload length.
pub const MIN_FOUNTAIN_SYMBOL_LEN: usize = 128;
/// Maximum E0 fountain-profile symbol payload length.
pub const MAX_FOUNTAIN_SYMBOL_LEN: usize = 256;
/// Fountain symbol identifier length (4 bytes, no per-symbol MAC).
pub const FOUNTAIN_SYMBOL_ID_LEN: usize = 4;
/// Maximum source symbols supported by the deterministic fountain codec.
pub const MAX_FOUNTAIN_SOURCE_SYMBOLS: usize = 256;

/// 16-byte parcel message identifier used for dedupe and custody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageId([u8; MESSAGE_ID_LEN]);

impl MessageId {
    /// Creates a message id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; MESSAGE_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Derives a message id from a domain label and payload hash.
    ///
    /// # Errors
    ///
    /// Returns a crypto error if hashing fails.
    pub fn derive(label: &str, payload: &[u8]) -> Result<Self, ConstrainedError> {
        let mut hasher = Sha384Hasher::new();
        hasher.update(b"quantlinks.e0.message-id.v1");
        hasher.update(label.as_bytes());
        hasher.update(&[0_u8]);
        hasher.update(payload);
        let digest = hasher
            .finalize()
            .map_err(|_| ConstrainedError::Crypto("message id hash failed"))?;
        let bytes: [u8; MESSAGE_ID_LEN] = digest
            .get(..MESSAGE_ID_LEN)
            .ok_or(ConstrainedError::Crypto("message id digest too short"))?
            .try_into()
            .map_err(|_| ConstrainedError::Crypto("message id digest length mismatch"))?;
        Ok(Self(bytes))
    }

    /// Borrows the raw message id bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; MESSAGE_ID_LEN] {
        &self.0
    }
}

/// Parcel scheduling priority.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParcelPriority {
    /// Bulk/background traffic.
    Bulk = 0,
    /// Low priority.
    Low = 1,
    /// Normal priority.
    Normal = 2,
    /// High priority.
    High = 3,
    /// Emergency traffic.
    Emergency = 4,
}

impl ParcelPriority {
    /// Returns the wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Bulk => 0,
            Self::Low => 1,
            Self::Normal => 2,
            Self::High => 3,
            Self::Emergency => 4,
        }
    }

    /// Parses a wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for unknown tags.
    pub const fn from_u8(tag: u8) -> Result<Self, ConstrainedError> {
        match tag {
            0 => Ok(Self::Bulk),
            1 => Ok(Self::Low),
            2 => Ok(Self::Normal),
            3 => Ok(Self::High),
            4 => Ok(Self::Emergency),
            _ => Err(ConstrainedError::InvalidEncoding("unknown parcel priority")),
        }
    }
}

/// Parcel envelope header carried in custody and store-and-forward flows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParcelEnvelope {
    /// Message identifier for dedupe.
    pub message_id: MessageId,
    /// Source short handle.
    pub source: Handle,
    /// Destination short handle.
    pub destination: Handle,
    /// Expiry time in virtual milliseconds.
    pub expiry_ms: u64,
    /// Scheduling priority.
    pub priority: ParcelPriority,
    /// Custody requested flag.
    pub custody: bool,
    /// Per-source monotonic sequence number.
    pub sequence: u64,
}

impl ParcelEnvelope {
    /// Encodes the envelope canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if lengths overflow.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(self.message_id.as_bytes());
        out.extend_from_slice(self.source.as_bytes());
        out.extend_from_slice(self.destination.as_bytes());
        put_u64(&mut out, self.expiry_ms);
        put_u8(&mut out, self.priority.to_u8());
        put_u8(&mut out, u8::from(self.custody));
        put_u64(&mut out, self.sequence);
        Ok(out)
    }

    /// Decodes an envelope strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let id: [u8; MESSAGE_ID_LEN] = reader
            .take(MESSAGE_ID_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated message id"))?;
        let source: [u8; 8] = reader
            .take(8)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated source handle"))?;
        let destination: [u8; 8] = reader
            .take(8)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated destination handle"))?;
        let expiry_ms = reader.u64()?;
        let priority = ParcelPriority::from_u8(reader.u8()?)?;
        let custody_byte = reader.u8()?;
        let custody = match custody_byte {
            0 => false,
            1 => true,
            _ => {
                return Err(ConstrainedError::InvalidEncoding(
                    "invalid parcel custody flag",
                ));
            }
        };
        let sequence = reader.u64()?;
        reader.finish()?;
        Ok(Self {
            message_id: MessageId::from_bytes(id),
            source: Handle::from_bytes(source),
            destination: Handle::from_bytes(destination),
            expiry_ms,
            priority,
            custody,
            sequence,
        })
    }
}

/// Complete parcel for custody store-and-forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parcel {
    /// Envelope metadata.
    pub envelope: ParcelEnvelope,
    /// Application payload.
    pub payload: Vec<u8>,
}

impl Parcel {
    /// Encodes the parcel canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when payload exceeds limits.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        if self.payload.len() > MAX_PARCEL_PAYLOAD {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel payload exceeds limit",
            ));
        }
        let mut out = Vec::new();
        out.extend_from_slice(&self.envelope.encode()?);
        put_bytes(&mut out, &self.payload)?;
        Ok(out)
    }

    /// Decodes a parcel strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed or oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if bytes.len() > MAX_PARCEL_PAYLOAD.saturating_add(128) {
            return Err(ConstrainedError::InvalidEncoding("parcel exceeds limit"));
        }
        let envelope_len = MESSAGE_ID_LEN + 8 + 8 + 8 + 1 + 1 + 8;
        let envelope_bytes = bytes
            .get(..envelope_len)
            .ok_or(ConstrainedError::InvalidEncoding(
                "truncated parcel envelope",
            ))?;
        let envelope = ParcelEnvelope::decode(envelope_bytes)?;
        let rest = bytes
            .get(envelope_len..)
            .ok_or(ConstrainedError::InvalidEncoding("truncated parcel body"))?;
        let mut reader = WireReader::new(rest);
        let payload = reader.bytes()?;
        reader.finish()?;
        if payload.len() > MAX_PARCEL_PAYLOAD {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel payload exceeds limit",
            ));
        }
        Ok(Self { envelope, payload })
    }

    /// Returns the parcel byte size for quota accounting.
    #[must_use]
    pub const fn byte_len(&self) -> usize {
        self.payload.len().saturating_add(128)
    }
}

/// Maximum number of distinct sources tracked in one sequence vector.
pub const MAX_SEQUENCE_VECTOR_SOURCES: usize = 1024;

/// Sliding 128-entry per-source sequence window and duplicate detector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceWindow {
    /// Highest accepted sequence.
    highest: u64,
    /// Bit 0 is `highest`; bit offset is `highest - seq`.
    bitmap: u128,
    /// Whether any sequence has been accepted.
    initialized: bool,
}

impl Default for SequenceWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl SequenceWindow {
    /// Creates an empty sequence window.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest: 0,
            bitmap: 0,
            initialized: false,
        }
    }

    /// Returns the highest accepted sequence, if any.
    #[must_use]
    pub const fn highest(&self) -> Option<u64> {
        if self.initialized {
            Some(self.highest)
        } else {
            None
        }
    }

    /// Returns the raw 128-bit window bitmap.
    #[must_use]
    pub const fn bitmap(&self) -> u128 {
        self.bitmap
    }

    /// Accepts a sequence number if new and within the window.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::SequenceRejected`] for duplicates or
    /// sequences older than the 128-entry window.
    pub fn accept(&mut self, sequence: u64) -> Result<(), ConstrainedError> {
        if !self.initialized {
            self.initialized = true;
            self.highest = sequence;
            self.bitmap = 1;
            return Ok(());
        }
        if sequence > self.highest {
            let shift = sequence.saturating_sub(self.highest);
            if shift >= SEQUENCE_WINDOW_BITS {
                self.bitmap = 1;
            } else {
                let shift_u32 = u32::try_from(shift)
                    .map_err(|_| ConstrainedError::SequenceRejected("window shift overflow"))?;
                self.bitmap = self.bitmap.wrapping_shl(shift_u32) | 1;
            }
            self.highest = sequence;
            return Ok(());
        }
        let offset = self.highest.saturating_sub(sequence);
        if offset >= SEQUENCE_WINDOW_BITS {
            return Err(ConstrainedError::SequenceRejected(
                "sequence older than replay window",
            ));
        }
        let offset_u32 = u32::try_from(offset)
            .map_err(|_| ConstrainedError::SequenceRejected("window offset overflow"))?;
        let mask = 1_u128
            .checked_shl(offset_u32)
            .ok_or(ConstrainedError::SequenceRejected("window bit overflow"))?;
        if self.bitmap & mask != 0 {
            return Err(ConstrainedError::SequenceRejected("duplicate sequence"));
        }
        self.bitmap |= mask;
        Ok(())
    }

    /// Encodes the window as 8-byte highest + 16-byte bitmap + initialized byte.
    #[must_use]
    pub fn encode(&self) -> [u8; 25] {
        let mut out = [0_u8; 25];
        out[..8].copy_from_slice(&self.highest.to_be_bytes());
        out[8..24].copy_from_slice(&self.bitmap.to_be_bytes());
        out[24] = u8::from(self.initialized);
        out
    }

    /// Decodes a sequence window.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for wrong length or invalid flag.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if bytes.len() != 25 {
            return Err(ConstrainedError::InvalidEncoding(
                "sequence window must be 25 bytes",
            ));
        }
        let mut reader = WireReader::new(bytes);
        let highest = reader.u64()?;
        let bitmap_bytes: [u8; 16] = reader
            .take(16)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated sequence bitmap"))?;
        let bitmap = u128::from_be_bytes(bitmap_bytes);
        let init = reader.u8()?;
        let initialized = match init {
            0 => false,
            1 => true,
            _ => {
                return Err(ConstrainedError::InvalidEncoding(
                    "invalid sequence window init flag",
                ));
            }
        };
        if !initialized && (highest != 0 || bitmap != 0) {
            return Err(ConstrainedError::InvalidEncoding(
                "uninitialized sequence window has state",
            ));
        }
        Ok(Self {
            highest,
            bitmap,
            initialized,
        })
    }
}

/// Dedupe set keyed by message id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessageDedupe {
    /// Seen message ids.
    seen: BTreeSet<MessageId>,
    /// Insertion order used for FIFO eviction.
    order: VecDeque<MessageId>,
    /// Maximum retained ids.
    capacity: usize,
}

impl MessageDedupe {
    /// Creates a bounded dedupe set.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero capacity.
    pub const fn new(capacity: usize) -> Result<Self, ConstrainedError> {
        if capacity == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "dedupe capacity must be non-zero",
            ));
        }
        Ok(Self {
            seen: BTreeSet::new(),
            order: VecDeque::new(),
            capacity,
        })
    }

    /// Records a message id, rejecting duplicates.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::SequenceRejected`] when already seen.
    pub fn observe(&mut self, id: MessageId) -> Result<(), ConstrainedError> {
        if self.seen.contains(&id) {
            return Err(ConstrainedError::SequenceRejected("duplicate message id"));
        }
        if self.seen.len() >= self.capacity
            && let Some(oldest) = self.order.pop_front()
        {
            let _removed = self.seen.remove(&oldest);
        }
        let _inserted = self.seen.insert(id);
        self.order.push_back(id);
        Ok(())
    }

    /// Returns whether a message id has been seen.
    #[must_use]
    pub fn contains(&self, id: &MessageId) -> bool {
        self.seen.contains(id)
    }

    /// Returns the number of retained ids.
    #[must_use]
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Returns whether the dedupe set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

/// Per-source sequence vector for synchronization without Bloom filters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SequenceVector {
    /// Per-source sequence windows.
    entries: BTreeMap<Handle, SequenceWindow>,
}

impl SequenceVector {
    /// Creates an empty sequence vector.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Returns the window for a source, if present.
    #[must_use]
    pub fn window(&self, source: &Handle) -> Option<&SequenceWindow> {
        self.entries.get(source)
    }

    /// Observes and validates a source sequence.
    ///
    /// # Errors
    ///
    /// Returns sequence errors for duplicate/old sequence numbers.
    pub fn observe(&mut self, source: Handle, sequence: u64) -> Result<(), ConstrainedError> {
        if !self.entries.contains_key(&source) && self.entries.len() >= MAX_SEQUENCE_VECTOR_SOURCES
        {
            return Err(ConstrainedError::PolicyRejected(
                "sequence vector source limit reached",
            ));
        }
        self.entries.entry(source).or_default().accept(sequence)
    }

    /// Merges another sequence vector using highest-sequence-wins/unions.
    pub fn merge(&mut self, other: &Self) {
        for (source, window) in &other.entries {
            if !self.entries.contains_key(source)
                && self.entries.len() >= MAX_SEQUENCE_VECTOR_SOURCES
            {
                continue;
            }
            let entry = self.entries.entry(*source).or_default();
            if let Some(other_highest) = window.highest() {
                match entry.highest() {
                    Some(existing) if existing >= other_highest => {
                        let shift = existing.saturating_sub(other_highest);
                        if shift < SEQUENCE_WINDOW_BITS {
                            let shift_u32 = u32::try_from(shift).unwrap_or(0);
                            entry.bitmap |= window.bitmap.wrapping_shl(shift_u32);
                        }
                    }
                    Some(_) => {
                        let shift =
                            other_highest.saturating_sub(entry.highest().unwrap_or(other_highest));
                        if shift < SEQUENCE_WINDOW_BITS {
                            let shift_u32 = u32::try_from(shift).unwrap_or(0);
                            entry.bitmap = entry.bitmap.wrapping_shl(shift_u32);
                        } else {
                            entry.bitmap = 0;
                        }
                        entry.highest = other_highest;
                        entry.initialized = true;
                        entry.bitmap |= window.bitmap;
                    }
                    None => {
                        *entry = window.clone();
                    }
                }
            }
        }
    }

    /// Returns sources present in `other` whose window has newer sequences.
    #[must_use]
    pub fn missing_newer(&self, other: &Self) -> Vec<Handle> {
        let mut missing = Vec::new();
        for (source, window) in &other.entries {
            match (
                window.highest(),
                self.entries.get(source).and_then(SequenceWindow::highest),
            ) {
                (Some(other_highest), Some(existing)) if other_highest <= existing => {}
                (Some(_), _) => missing.push(*source),
                (None, _) => {}
            }
        }
        missing
    }

    /// Returns the number of tracked sources.
    #[must_use]
    pub fn source_count(&self) -> usize {
        self.entries.len()
    }

    /// Encodes the sequence vector with deterministic source ordering.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if the source count overflows.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        if self.entries.len() > MAX_SEQUENCE_VECTOR_SOURCES {
            return Err(ConstrainedError::InvalidEncoding(
                "sequence vector source count exceeds limit",
            ));
        }
        let mut out = Vec::new();
        let count = u16::try_from(self.entries.len())
            .map_err(|_| ConstrainedError::InvalidEncoding("too many sequence sources"))?;
        put_u16(&mut out, count);
        for (source, window) in &self.entries {
            out.extend_from_slice(source.as_bytes());
            out.extend_from_slice(&window.encode());
        }
        Ok(out)
    }

    /// Decodes a sequence vector strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed/truncated input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let count = usize::from(reader.u16()?);
        if count > MAX_SEQUENCE_VECTOR_SOURCES {
            return Err(ConstrainedError::InvalidEncoding(
                "sequence vector source count exceeds limit",
            ));
        }
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let handle_bytes: [u8; 8] = reader
                .take(8)?
                .try_into()
                .map_err(|_| ConstrainedError::InvalidEncoding("truncated source handle"))?;
            let window_bytes = reader.take(25)?;
            let window = SequenceWindow::decode(window_bytes)?;
            let _previous = entries.insert(Handle::from_bytes(handle_bytes), window);
        }
        reader.finish()?;
        Ok(Self { entries })
    }
}

/// E0 fountain-profile symbol: 4-byte symbol id + 128..=256-byte payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FountainSymbol {
    /// Four-byte symbol identifier.
    pub symbol_id: u32,
    /// Symbol payload (128..=256 bytes).
    pub payload: Vec<u8>,
}

impl FountainSymbol {
    /// Encodes the symbol (4-byte id prefix, no per-symbol MAC).
    ///
    /// # Errors
    ///
    /// Returns encoding errors if payload length is outside 128..=256.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        if !(MIN_FOUNTAIN_SYMBOL_LEN..=MAX_FOUNTAIN_SYMBOL_LEN).contains(&self.payload.len()) {
            return Err(ConstrainedError::InvalidEncoding(
                "fountain symbol payload length out of bounds",
            ));
        }
        let mut out = Vec::with_capacity(FOUNTAIN_SYMBOL_ID_LEN + self.payload.len());
        put_u32(&mut out, self.symbol_id);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a symbol strictly from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for invalid lengths or symbol ids.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let min_len = FOUNTAIN_SYMBOL_ID_LEN + MIN_FOUNTAIN_SYMBOL_LEN;
        let max_len = FOUNTAIN_SYMBOL_ID_LEN + MAX_FOUNTAIN_SYMBOL_LEN;
        if !(min_len..=max_len).contains(&bytes.len()) {
            return Err(ConstrainedError::InvalidEncoding(
                "fountain symbol frame length out of bounds",
            ));
        }
        let mut reader = WireReader::new(bytes);
        let symbol_id = reader.u32()?;
        let payload = reader
            .take(bytes.len().saturating_sub(FOUNTAIN_SYMBOL_ID_LEN))?
            .to_vec();
        reader.finish()?;
        Ok(Self { symbol_id, payload })
    }
}

/// Deterministic Cauchy coefficients over GF(256) for a parity symbol.
fn parity_coefficients(
    source_count: usize,
    parity_index: usize,
) -> Result<Vec<u8>, ConstrainedError> {
    if source_count == 0 || source_count > MAX_FOUNTAIN_SOURCE_SYMBOLS {
        return Err(ConstrainedError::InvalidConfig(
            "fountain source count out of bounds",
        ));
    }
    let x = source_count
        .checked_add(parity_index)
        .ok_or(ConstrainedError::InvalidConfig(
            "fountain parity index overflow",
        ))?;
    if x >= 256 {
        return Err(ConstrainedError::InvalidConfig(
            "fountain parity index exceeds GF(256) limit",
        ));
    }
    let x_u8 = u8::try_from(x)
        .map_err(|_| ConstrainedError::InvalidConfig("fountain parity x overflow"))?;
    let mut coeffs = Vec::with_capacity(source_count);
    for source in 0..source_count {
        let y_u8 = u8::try_from(source)
            .map_err(|_| ConstrainedError::InvalidConfig("fountain source index overflow"))?;
        let denominator = x_u8 ^ y_u8;
        coeffs.push(gf_inv(denominator)?);
    }
    Ok(coeffs)
}

/// GF(256) multiplication with AES polynomial 0x11b (Russian peasant).
fn gf_mul(mut left: u8, mut right: u8) -> u8 {
    let mut result = 0_u8;
    for _ in 0..8 {
        if right & 1 != 0 {
            result ^= left;
        }
        let high = left & 0x80;
        left = left.wrapping_shl(1);
        if high != 0 {
            left ^= 0x1b;
        }
        right = right.wrapping_shr(1);
    }
    result
}

/// GF(256) multiplicative inverse via exponentiation.
fn gf_inv(value: u8) -> Result<u8, ConstrainedError> {
    if value == 0 {
        return Err(ConstrainedError::InvalidEncoding("zero GF(256) inverse"));
    }
    let mut result = 1_u8;
    let mut base = value;
    let mut exponent = 254_u8;
    while exponent > 0 {
        if exponent & 1 != 0 {
            result = gf_mul(result, base);
        }
        base = gf_mul(base, base);
        exponent >>= 1;
    }
    Ok(result)
}

/// Adds `factor * source` into `target` over GF(256).
fn add_scaled(target: &mut [u8], source: &[u8], factor: u8) {
    if factor == 0 {
        return;
    }
    for (target_byte, source_byte) in target.iter_mut().zip(source.iter()) {
        *target_byte ^= gf_mul(factor, *source_byte);
    }
}

/// Scales a slice by a GF(256) factor in place.
fn scale_slice(slice: &mut [u8], factor: u8) {
    for value in slice.iter_mut() {
        *value = gf_mul(*value, factor);
    }
}

/// Encodes objects into systematic + Cauchy-parity fountain symbols.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FountainEncoder {
    /// Padded source blocks.
    sources: Vec<Vec<u8>>,
    /// Symbol payload length (128..=256).
    symbol_size: usize,
    /// Original object length.
    total_len: usize,
    /// SHA-384 object hash.
    object_hash: [u8; 48],
}

impl FountainEncoder {
    /// Creates an encoder for an object and symbol size.
    ///
    /// # Errors
    ///
    /// Returns config or hashing errors for invalid sizes/overflow.
    pub fn new(payload: &[u8], symbol_size: usize) -> Result<Self, ConstrainedError> {
        if !(MIN_FOUNTAIN_SYMBOL_LEN..=MAX_FOUNTAIN_SYMBOL_LEN).contains(&symbol_size) {
            return Err(ConstrainedError::InvalidConfig(
                "fountain symbol size must be 128..=256",
            ));
        }
        if payload.is_empty() {
            return Err(ConstrainedError::InvalidConfig(
                "fountain object must be non-empty",
            ));
        }
        let source_count = payload.len().div_ceil(symbol_size);
        if source_count > MAX_FOUNTAIN_SOURCE_SYMBOLS {
            return Err(ConstrainedError::InvalidConfig(
                "fountain object exceeds source symbol limit",
            ));
        }
        let object_hash =
            sha384(payload).map_err(|_| ConstrainedError::Crypto("fountain object hash failed"))?;
        let mut sources = Vec::with_capacity(source_count);
        for index in 0..source_count {
            let start = index.saturating_mul(symbol_size);
            let end = start.saturating_add(symbol_size).min(payload.len());
            let mut block = vec![0_u8; symbol_size];
            if let (Some(dest), Some(src)) = (block.get_mut(..end - start), payload.get(start..end))
            {
                dest.copy_from_slice(src);
            }
            sources.push(block);
        }
        Ok(Self {
            sources,
            symbol_size,
            total_len: payload.len(),
            object_hash,
        })
    }

    /// Returns the object hash used for final verification.
    #[must_use]
    pub const fn object_hash(&self) -> [u8; 48] {
        self.object_hash
    }

    /// Returns the number of source symbols.
    #[must_use]
    pub const fn source_symbol_count(&self) -> usize {
        self.sources.len()
    }

    /// Returns symbol `symbol_id` (1-based; ids above the source count are parity).
    ///
    /// # Errors
    ///
    /// Returns config errors for symbol id 0, oversized output, or parity ids
    /// exceeding the GF(256) Cauchy matrix bound.
    pub fn symbol(&self, symbol_id: u32) -> Result<FountainSymbol, ConstrainedError> {
        if symbol_id == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "fountain symbol ids are 1-based",
            ));
        }
        let id_usize = usize::try_from(symbol_id)
            .map_err(|_| ConstrainedError::InvalidConfig("symbol id overflow"))?;
        let mut payload = vec![0_u8; self.symbol_size];
        if id_usize <= self.sources.len() {
            if let Some(source) = self.sources.get(id_usize.saturating_sub(1)) {
                payload.copy_from_slice(source);
            }
        } else {
            let parity_index = id_usize
                .saturating_sub(self.sources.len())
                .saturating_sub(1);
            let coeffs = parity_coefficients(self.sources.len(), parity_index)?;
            for (source_index, source) in self.sources.iter().enumerate() {
                let coeff = coeffs.get(source_index).copied().unwrap_or(0);
                add_scaled(&mut payload, source, coeff);
            }
        }
        Ok(FountainSymbol { symbol_id, payload })
    }
}

/// Incremental fountain decoder using GF(256) Cauchy elimination and object-hash verify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FountainDecoder {
    /// Expected SHA-384 object hash.
    object_hash: [u8; 48],
    /// Original object length.
    total_len: usize,
    /// Symbol payload size.
    symbol_size: usize,
    /// Source symbol count.
    source_count: usize,
    /// Row-echelon equations keyed by pivot index.
    rows: Vec<Option<(Vec<u8>, Vec<u8>)>>,
}

impl FountainDecoder {
    /// Creates a decoder for an object.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid object/symbol sizes.
    pub fn new(
        object_hash: [u8; 48],
        total_len: usize,
        symbol_size: usize,
    ) -> Result<Self, ConstrainedError> {
        if !(MIN_FOUNTAIN_SYMBOL_LEN..=MAX_FOUNTAIN_SYMBOL_LEN).contains(&symbol_size) {
            return Err(ConstrainedError::InvalidConfig(
                "fountain symbol size must be 128..=256",
            ));
        }
        if total_len == 0 || total_len > MAX_FOUNTAIN_SOURCE_SYMBOLS.saturating_mul(symbol_size) {
            return Err(ConstrainedError::InvalidConfig(
                "fountain object length out of bounds",
            ));
        }
        let source_count = total_len.div_ceil(symbol_size);
        Ok(Self {
            object_hash,
            total_len,
            symbol_size,
            source_count,
            rows: vec![None; source_count],
        })
    }

    /// Adds a received symbol and returns the verified object once solvable.
    ///
    /// # Errors
    ///
    /// Returns encoding or hash/auth errors for malformed/inconsistent input.
    pub fn add_symbol(
        &mut self,
        symbol: &FountainSymbol,
    ) -> Result<Option<Vec<u8>>, ConstrainedError> {
        if symbol.payload.len() != self.symbol_size {
            return Err(ConstrainedError::InvalidEncoding(
                "fountain symbol size mismatch",
            ));
        }
        if symbol.symbol_id == 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "fountain symbol id 0 is invalid",
            ));
        }
        let id_usize = usize::try_from(symbol.symbol_id)
            .map_err(|_| ConstrainedError::InvalidEncoding("symbol id overflow"))?;
        let coeffs = if id_usize <= self.source_count {
            let mut row = vec![0_u8; self.source_count];
            let index = id_usize.saturating_sub(1);
            if let Some(slot) = row.get_mut(index) {
                *slot = 1;
            }
            row
        } else {
            let parity_index = id_usize.saturating_sub(self.source_count).saturating_sub(1);
            parity_coefficients(self.source_count, parity_index)?
        };
        let _inserted = self.insert_equation(coeffs, symbol.payload.clone())?;
        self.try_solve()
    }

    /// Inserts one GF(256) equation into the normalized row-echelon matrix.
    fn insert_equation(
        &mut self,
        mut coeffs: Vec<u8>,
        mut data: Vec<u8>,
    ) -> Result<bool, ConstrainedError> {
        loop {
            let Some(pivot) = coeffs.iter().position(|value| *value != 0) else {
                if data.iter().all(|byte| *byte == 0) {
                    return Ok(false);
                }
                return Err(ConstrainedError::AuthenticationFailed);
            };
            if pivot >= self.source_count {
                return Err(ConstrainedError::InvalidEncoding(
                    "fountain equation pivot out of bounds",
                ));
            }
            if let Some(existing) = self.rows.get_mut(pivot).and_then(Option::as_mut) {
                let factor = coeffs.get(pivot).copied().unwrap_or(0);
                add_scaled(&mut coeffs, &existing.0, factor);
                add_scaled(&mut data, &existing.1, factor);
            } else {
                let pivot_value = coeffs.get(pivot).copied().unwrap_or(0);
                let inverse = gf_inv(pivot_value)?;
                scale_slice(&mut coeffs, inverse);
                scale_slice(&mut data, inverse);
                if let Some(slot) = self.rows.get_mut(pivot) {
                    *slot = Some((coeffs, data));
                }
                return Ok(true);
            }
        }
    }

    /// Back-substitutes once full rank is reached and verifies the object hash.
    fn try_solve(&self) -> Result<Option<Vec<u8>>, ConstrainedError> {
        if self.rows.iter().any(Option::is_none) {
            return Ok(None);
        }
        let mut solved: Vec<Option<Vec<u8>>> = vec![None; self.source_count];
        for pivot in (0..self.source_count).rev() {
            let Some((coeffs, data)) = self.rows.get(pivot).and_then(Option::as_ref) else {
                return Ok(None);
            };
            let mut value = data.clone();
            for other in pivot.saturating_add(1)..self.source_count {
                let factor = coeffs.get(other).copied().unwrap_or(0);
                if factor != 0
                    && let Some(other_value) = solved.get(other).and_then(Option::as_ref)
                {
                    add_scaled(&mut value, other_value, factor);
                }
            }
            if let Some(slot) = solved.get_mut(pivot) {
                *slot = Some(value);
            }
        }
        let mut object = Vec::with_capacity(self.total_len);
        for block in solved.iter().flatten() {
            object.extend_from_slice(block);
        }
        if object.len() < self.total_len {
            return Err(ConstrainedError::InvalidEncoding(
                "fountain object shorter than declared length",
            ));
        }
        object.truncate(self.total_len);
        let digest =
            sha384(&object).map_err(|_| ConstrainedError::Crypto("fountain verify hash failed"))?;
        if digest != self.object_hash {
            return Err(ConstrainedError::AuthenticationFailed);
        }
        Ok(Some(object))
    }
}
