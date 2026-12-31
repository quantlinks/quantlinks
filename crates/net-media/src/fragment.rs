#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::shadow_unrelated,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    reason = "bounded fragment headers are checked before indexing and counters are bounded"
)]
// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fragmentation of encoded media payloads into bounded frame payloads.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::error::MediaError;
use crate::frame::MAX_MEDIA_FRAME_PAYLOAD;

/// Largest fragment body carried in one media frame payload.
pub const MAX_FRAGMENT_PAYLOAD: usize = MAX_MEDIA_FRAME_PAYLOAD - 104;
const FRAGMENT_HEADER: usize = 4;
const MAX_FRAGMENTS: usize = 255;

/// Splits an encoded payload into canonical fragments that fit one frame.
///
/// # Errors
///
/// Returns [`MediaError::InvalidConfig`] for empty input and
/// [`MediaError::FrameTooLarge`] when more than 255 fragments are needed.
pub fn fragment_payload(payload: &[u8]) -> Result<Vec<Vec<u8>>, MediaError> {
    if payload.is_empty() {
        return Err(MediaError::InvalidConfig("media payload must be non-empty"));
    }
    let count = payload.len().div_ceil(MAX_FRAGMENT_PAYLOAD);
    if count > MAX_FRAGMENTS {
        return Err(MediaError::FrameTooLarge);
    }
    let total = u16::try_from(payload.len()).map_err(|_| MediaError::FrameTooLarge)?;
    let mut out = Vec::with_capacity(count);
    for (index, chunk) in payload.chunks(MAX_FRAGMENT_PAYLOAD).enumerate() {
        let mut fragment = Vec::with_capacity(FRAGMENT_HEADER + chunk.len());
        fragment.extend_from_slice(&total.to_be_bytes());
        fragment.push(u8::try_from(index).map_err(|_| MediaError::FrameTooLarge)?);
        fragment.push(u8::try_from(count).map_err(|_| MediaError::FrameTooLarge)?);
        fragment.extend_from_slice(chunk);
        out.push(fragment);
    }
    Ok(out)
}

/// Reassembles fragmented encoded payloads with bounded memory.
#[derive(Debug, Clone, Default)]
pub struct FragmentAssembler {
    partial: BTreeMap<u32, Partial>,
}

#[derive(Debug, Clone)]
struct Partial {
    count: u8,
    total: u16,
    parts: Vec<Option<Vec<u8>>>,
    received: usize,
}

impl FragmentAssembler {
    /// Feeds one fragment under a message sequence number.
    ///
    /// Returns the complete payload once every fragment arrived.
    /// Inconsistent fragments discard the partial message.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::InvalidEncoding`] for malformed fragments.
    pub fn push(
        &mut self,
        message_sequence: u32,
        fragment: &[u8],
    ) -> Result<Option<Vec<u8>>, MediaError> {
        let bad = || MediaError::InvalidEncoding("malformed media fragment");
        if fragment.len() <= FRAGMENT_HEADER || fragment.len() > MAX_MEDIA_FRAME_PAYLOAD {
            return Err(bad());
        }
        let total = u16::from_be_bytes([fragment[0], fragment[1]]);
        let index = usize::from(fragment[2]);
        let count = fragment[3];
        if count == 0 || usize::from(count) > MAX_FRAGMENTS || index >= usize::from(count) {
            return Err(bad());
        }
        if total == 0 {
            return Err(bad());
        }
        let expected = if index + 1 == usize::from(count) {
            usize::from(total) - index * MAX_FRAGMENT_PAYLOAD
        } else {
            MAX_FRAGMENT_PAYLOAD
        };
        if fragment.len() - FRAGMENT_HEADER != expected {
            return Err(bad());
        }
        if usize::from(total) > usize::from(count) * MAX_FRAGMENT_PAYLOAD
            || (usize::from(count) - 1) * MAX_FRAGMENT_PAYLOAD >= usize::from(total)
        {
            return Err(bad());
        }
        let entry = self
            .partial
            .entry(message_sequence)
            .or_insert_with(|| Partial {
                count,
                total,
                parts: vec![None; usize::from(count)],
                received: 0,
            });
        if entry.count != count || entry.total != total {
            self.partial.remove(&message_sequence);
            return Err(bad());
        }
        if entry.parts[index].is_some() {
            return Ok(None);
        }
        entry.parts[index] = Some(fragment[FRAGMENT_HEADER..].to_vec());
        entry.received += 1;
        if entry.received != usize::from(entry.count) {
            return Ok(None);
        }
        let Some(entry) = self.partial.remove(&message_sequence) else {
            return Ok(None);
        };
        let mut out = Vec::with_capacity(usize::from(entry.total));
        for part in entry.parts.into_iter().flatten() {
            out.extend_from_slice(&part);
        }
        if out.len() != usize::from(entry.total) {
            return Err(bad());
        }
        Ok(Some(out))
    }

    /// Number of incomplete messages held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.partial.len()
    }

    /// Whether no incomplete messages are held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.partial.is_empty()
    }
}
