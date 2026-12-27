// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fragmentation to envelope MTU with FEC hooks owned by resilience (Phase 12).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    reason = "fragment offsets are bounded by validated MTU and maximum fragment limits"
)]

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use net_constrained::wire::{WireReader, put_u32};

use crate::error::AirError;

/// Fragment header length: index (4B) + total (4B).
pub const FRAGMENT_HEADER_LEN: usize = 8;
/// Maximum fragments per payload.
pub const MAX_FRAGMENTS: usize = 1_024;
/// Maximum fragments per payload as u32.
const MAX_FRAGMENTS_U32: u32 = 1_024;
/// Maximum single fragment payload bytes.
pub const MAX_FRAGMENT_PAYLOAD: usize = 4_096;
/// Maximum reassembled payload bytes.
pub const MAX_REASSEMBLED_BYTES: usize = 1024 * 1024;

/// FEC hook interface owned by the resilience layer (Phase 12).
pub trait FecHook {
    /// Encodes one fragment payload.
    ///
    /// # Errors
    ///
    /// Returns an air error when encoding fails.
    fn encode(&mut self, fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError>;

    /// Decodes one fragment payload.
    ///
    /// # Errors
    ///
    /// Returns an air error when decoding fails.
    fn decode(&mut self, fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError>;
}

/// No-op FEC hook (Phase 12 owns actual FEC algorithms).
#[derive(Debug, Clone, Copy, Default)]
pub struct PassthroughFec;

impl FecHook for PassthroughFec {
    fn encode(&mut self, _fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        Ok(payload.to_vec())
    }

    fn decode(&mut self, _fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        Ok(payload.to_vec())
    }
}

/// One fragment carrying index, total count, and payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    /// Zero-based fragment index.
    pub index: u32,
    /// Total fragment count.
    pub total: u32,
    /// Fragment payload (possibly FEC-encoded).
    pub payload: Vec<u8>,
}

impl Fragment {
    /// Encodes a fragment.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::FragmentInvalid`] for invalid index/total or payload bounds.
    pub fn encode(&self) -> Result<Vec<u8>, AirError> {
        if self.total == 0 || self.index >= self.total || self.total > MAX_FRAGMENTS_U32 {
            return Err(AirError::FragmentInvalid("invalid fragment index/total"));
        }
        if self.payload.len() > MAX_FRAGMENT_PAYLOAD {
            return Err(AirError::FragmentInvalid("fragment payload exceeds limit"));
        }
        let mut out = Vec::with_capacity(FRAGMENT_HEADER_LEN + self.payload.len());
        put_u32(&mut out, self.index);
        put_u32(&mut out, self.total);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a fragment strictly.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, AirError> {
        if bytes.len() < FRAGMENT_HEADER_LEN {
            return Err(AirError::InvalidEncoding("truncated fragment header"));
        }
        let mut reader = WireReader::new(bytes);
        let index = reader
            .u32()
            .map_err(|_| AirError::InvalidEncoding("truncated fragment index"))?;
        let total = reader
            .u32()
            .map_err(|_| AirError::InvalidEncoding("truncated fragment total"))?;
        if total == 0 || index >= total || total > MAX_FRAGMENTS_U32 {
            return Err(AirError::FragmentInvalid("invalid fragment index/total"));
        }
        let payload_len = bytes.len().saturating_sub(FRAGMENT_HEADER_LEN);
        if payload_len > MAX_FRAGMENT_PAYLOAD {
            return Err(AirError::FragmentInvalid("fragment payload exceeds limit"));
        }
        let payload = reader
            .take(payload_len)
            .map_err(|_| AirError::InvalidEncoding("truncated fragment payload"))?
            .to_vec();
        reader
            .finish()
            .map_err(|_| AirError::InvalidEncoding("trailing fragment bytes"))?;
        Ok(Self {
            index,
            total,
            payload,
        })
    }
}

/// Fragments a payload to fit within `mtu`, invoking the FEC hook per fragment.
///
/// # Errors
///
/// Returns config/fragment errors for invalid MTU, fragment count, or FEC expansion.
pub fn fragment_payload(
    payload: &[u8],
    mtu: usize,
    fec: &mut impl FecHook,
) -> Result<Vec<Vec<u8>>, AirError> {
    if mtu <= FRAGMENT_HEADER_LEN {
        return Err(AirError::InvalidConfig("MTU must exceed fragment header"));
    }
    let max_chunk = mtu.saturating_sub(FRAGMENT_HEADER_LEN);
    if max_chunk == 0 || max_chunk > MAX_FRAGMENT_PAYLOAD {
        return Err(AirError::InvalidConfig(
            "MTU yields invalid fragment payload size",
        ));
    }
    let total = if payload.is_empty() {
        1
    } else {
        payload.len().div_ceil(max_chunk)
    };
    if total > MAX_FRAGMENTS {
        return Err(AirError::FragmentInvalid("too many fragments"));
    }
    let total_u32 =
        u32::try_from(total).map_err(|_| AirError::FragmentInvalid("fragment count overflow"))?;
    let mut out = Vec::with_capacity(total);
    for index in 0..total {
        let start = index.saturating_mul(max_chunk);
        let end = start.saturating_add(max_chunk).min(payload.len());
        let chunk = if payload.is_empty() {
            &[][..]
        } else {
            payload
                .get(start..end)
                .ok_or(AirError::FragmentInvalid("fragment range out of bounds"))?
        };
        let index_u32 = u32::try_from(index)
            .map_err(|_| AirError::FragmentInvalid("fragment index overflow"))?;
        let encoded_payload = fec.encode(index_u32, chunk)?;
        let fragment = Fragment {
            index: index_u32,
            total: total_u32,
            payload: encoded_payload,
        };
        let wire = fragment.encode()?;
        if wire.len() > mtu {
            return Err(AirError::FragmentInvalid("FEC fragment exceeds MTU"));
        }
        out.push(wire);
    }
    Ok(out)
}

/// Out-of-order fragment reassembler with duplicate rejection.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FragmentReassembler {
    /// Expected total fragment count.
    total: Option<u32>,
    /// Received fragment payloads keyed by index.
    parts: BTreeMap<u32, Vec<u8>>,
}

impl FragmentReassembler {
    /// Creates an empty reassembler.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            total: None,
            parts: BTreeMap::new(),
        }
    }

    /// Adds one encoded fragment and returns the reassembled payload once complete.
    ///
    /// # Errors
    ///
    /// Returns fragment errors for inconsistent totals, duplicates, or FEC decode failures.
    pub fn add(
        &mut self,
        wire: &[u8],
        fec: &mut impl FecHook,
    ) -> Result<Option<Vec<u8>>, AirError> {
        let fragment = Fragment::decode(wire)?;
        if let Some(existing_total) = self.total {
            if existing_total != fragment.total {
                return Err(AirError::FragmentInvalid("inconsistent fragment total"));
            }
        } else {
            self.total = Some(fragment.total);
        }
        if self.parts.contains_key(&fragment.index) {
            return Err(AirError::FragmentInvalid("duplicate fragment"));
        }
        let decoded = fec.decode(fragment.index, &fragment.payload)?;
        let _inserted = self.parts.insert(fragment.index, decoded);
        let total = self
            .total
            .ok_or(AirError::FragmentInvalid("missing total"))?;
        if u32::try_from(self.parts.len()).unwrap_or(u32::MAX) < total {
            return Ok(None);
        }
        let mut out = Vec::new();
        for index in 0..total {
            let part = self
                .parts
                .get(&index)
                .ok_or(AirError::FragmentInvalid("missing fragment"))?;
            if out.len().saturating_add(part.len()) > MAX_REASSEMBLED_BYTES {
                return Err(AirError::FragmentInvalid(
                    "reassembled payload exceeds limit",
                ));
            }
            out.extend_from_slice(part);
        }
        Ok(Some(out))
    }
}
