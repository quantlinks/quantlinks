// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Chunk presence bitfield for resumable verified-streaming downloads.

use alloc::vec::Vec;

use crate::error::BlobError;
use crate::wire::WireReader;

/// Chunk-presence bitfield with one bit per 16 KiB chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkBitfield {
    /// Total number of chunks represented by the bitfield.
    chunk_count: u32,
    /// Packed bits, least-significant bit first per byte.
    bits: Vec<u8>,
}

impl ChunkBitfield {
    /// Creates an empty bitfield for `chunk_count` chunks.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidConfig`] when the bitfield would exceed the
    /// maximum supported chunk count.
    pub fn new(chunk_count: u32) -> Result<Self, BlobError> {
        if chunk_count > crate::merkle::MAX_CHUNKS {
            return Err(BlobError::InvalidConfig("chunk count exceeds limit"));
        }
        let byte_len = usize::try_from(chunk_count.div_ceil(8))
            .map_err(|_| BlobError::InvalidConfig("bitfield size overflow"))?;
        Ok(Self {
            chunk_count,
            bits: vec![0_u8; byte_len],
        })
    }

    /// Returns the number of chunks represented.
    #[must_use]
    pub const fn chunk_count(&self) -> u32 {
        self.chunk_count
    }

    /// Returns whether chunk `index` is marked present.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BitfieldOutOfRange`] when out of range.
    pub fn contains(&self, index: u32) -> Result<bool, BlobError> {
        if index >= self.chunk_count {
            return Err(BlobError::BitfieldOutOfRange);
        }
        let mask = bit_mask(index)?;
        let byte = self
            .bits
            .get(byte_index(index))
            .ok_or(BlobError::BitfieldOutOfRange)?;
        Ok((*byte & mask) != 0)
    }

    /// Marks chunk `index` present, returning whether it changed.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BitfieldOutOfRange`] when out of range.
    pub fn set(&mut self, index: u32) -> Result<bool, BlobError> {
        if index >= self.chunk_count {
            return Err(BlobError::BitfieldOutOfRange);
        }
        let mask = bit_mask(index)?;
        let byte = self
            .bits
            .get_mut(byte_index(index))
            .ok_or(BlobError::BitfieldOutOfRange)?;
        let was_set = (*byte & mask) != 0;
        *byte |= mask;
        Ok(!was_set)
    }

    /// Clears chunk `index`, returning whether it changed.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BitfieldOutOfRange`] when out of range.
    pub fn clear(&mut self, index: u32) -> Result<bool, BlobError> {
        if index >= self.chunk_count {
            return Err(BlobError::BitfieldOutOfRange);
        }
        let mask = bit_mask(index)?;
        let byte = self
            .bits
            .get_mut(byte_index(index))
            .ok_or(BlobError::BitfieldOutOfRange)?;
        let was_set = (*byte & mask) != 0;
        *byte &= !mask;
        Ok(was_set)
    }

    /// Marks a contiguous range present.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BitfieldOutOfRange`] if the range exceeds bounds.
    pub fn set_range(&mut self, start: u32, count: u32) -> Result<(), BlobError> {
        if count == 0 {
            if start > self.chunk_count {
                return Err(BlobError::BitfieldOutOfRange);
            }
            return Ok(());
        }
        let end = start
            .checked_add(count)
            .ok_or(BlobError::BitfieldOutOfRange)?;
        if end > self.chunk_count {
            return Err(BlobError::BitfieldOutOfRange);
        }
        let last_index = end.saturating_sub(1);
        let start_byte = usize::try_from(start >> 3)
            .map_err(|_| BlobError::InvalidEncoding("bitfield index overflow"))?;
        let end_byte = usize::try_from(last_index >> 3)
            .map_err(|_| BlobError::InvalidEncoding("bitfield index overflow"))?;
        let first_bit = u8::try_from(start & 7)
            .map_err(|_| BlobError::InvalidEncoding("bitfield shift overflow"))?;
        let last_bit = u8::try_from(last_index & 7)
            .map_err(|_| BlobError::InvalidEncoding("bitfield shift overflow"))?;
        let first_mask = u8::MAX << first_bit;
        let last_mask = u8::MAX >> 7_u8.saturating_sub(last_bit);
        for byte_index in start_byte..=end_byte {
            let mut mask = u8::MAX;
            if byte_index == start_byte {
                mask &= first_mask;
            }
            if byte_index == end_byte {
                mask &= last_mask;
            }
            let byte = self
                .bits
                .get_mut(byte_index)
                .ok_or(BlobError::BitfieldOutOfRange)?;
            *byte |= mask;
        }
        Ok(())
    }

    /// Merges another bitfield of the same chunk count monotonically (union).
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidConfig`] if chunk counts differ.
    pub fn union_with(&mut self, other: &Self) -> Result<(), BlobError> {
        if self.chunk_count != other.chunk_count {
            return Err(BlobError::InvalidConfig("bitfield chunk count mismatch"));
        }
        for (left, right) in self.bits.iter_mut().zip(other.bits.iter()) {
            *left |= *right;
        }
        Ok(())
    }

    /// Returns the number of chunks marked present.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] if bitfield storage is inconsistent.
    pub fn present_count(&self) -> Result<u32, BlobError> {
        self.check_storage_len()?;
        let mut count = 0_u32;
        for (byte_index, byte) in self.bits.iter().enumerate() {
            let base = u32::try_from(byte_index)
                .map_err(|_| BlobError::InvalidEncoding("bitfield size overflow"))?
                .saturating_mul(8);
            let remaining = self.chunk_count.saturating_sub(base);
            if remaining == 0 {
                break;
            }
            let mut value = *byte;
            if remaining < 8 {
                let allowed_shift = u8::try_from(remaining)
                    .map_err(|_| BlobError::InvalidEncoding("bitfield mask overflow"))?;
                let allowed = u8::MAX >> 8_u8.saturating_sub(allowed_shift);
                value &= allowed;
            }
            count = count.saturating_add(value.count_ones());
        }
        Ok(count)
    }

    /// Returns whether all chunks are present.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent bitfield storage.
    pub fn is_complete(&self) -> Result<bool, BlobError> {
        self.check_storage_len()?;
        let full_len = usize::try_from(self.chunk_count >> 3)
            .map_err(|_| BlobError::InvalidEncoding("bitfield size overflow"))?;
        let Some((full, trailing)) = self.bits.split_at_checked(full_len) else {
            return Err(BlobError::BitfieldOutOfRange);
        };
        if !full.iter().all(|byte| *byte == u8::MAX) {
            return Ok(false);
        }
        let remainder = self.chunk_count & 7;
        if remainder == 0 {
            return Ok(true);
        }
        let Some(last) = trailing.first() else {
            return Err(BlobError::BitfieldOutOfRange);
        };
        let shift = u8::try_from(remainder)
            .map_err(|_| BlobError::InvalidEncoding("bitfield mask overflow"))?;
        let allowed = u8::MAX >> 8_u8.saturating_sub(shift);
        Ok((*last & allowed) == allowed)
    }

    /// Returns the first chunk index not yet present.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent bitfield storage.
    pub fn first_missing(&self) -> Result<Option<u32>, BlobError> {
        self.check_storage_len()?;
        for (byte_index, byte) in self.bits.iter().enumerate() {
            if *byte == u8::MAX {
                continue;
            }
            let missing_bit = (!*byte).trailing_zeros();
            let base = u32::try_from(byte_index)
                .map_err(|_| BlobError::InvalidEncoding("bitfield size overflow"))?
                .saturating_mul(8);
            let candidate = base.saturating_add(missing_bit);
            if candidate < self.chunk_count {
                return Ok(Some(candidate));
            }
            return Ok(None);
        }
        Ok(None)
    }

    /// Verifies the packed storage length matches the declared chunk count.
    fn check_storage_len(&self) -> Result<(), BlobError> {
        let expected = usize::try_from(self.chunk_count.div_ceil(8))
            .map_err(|_| BlobError::InvalidEncoding("bitfield size overflow"))?;
        if self.bits.len() != expected {
            return Err(BlobError::BitfieldOutOfRange);
        }
        Ok(())
    }

    /// Encodes the bitfield with a chunk-count header.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bits.len().saturating_add(4));
        out.extend_from_slice(&self.chunk_count.to_be_bytes());
        out.extend_from_slice(&self.bits);
        out
    }

    /// Decodes and validates a bitfield, rejecting non-zero padding bits.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] for malformed or padded bitfields.
    pub fn decode(bytes: &[u8]) -> Result<Self, BlobError> {
        let mut reader = WireReader::new(bytes);
        let chunk_count = reader.u32()?;
        if chunk_count > crate::merkle::MAX_CHUNKS {
            return Err(BlobError::InvalidEncoding(
                "bitfield chunk count exceeds limit",
            ));
        }
        let expected_len = usize::try_from(chunk_count.div_ceil(8))
            .map_err(|_| BlobError::InvalidEncoding("bitfield size overflow"))?;
        let bits = reader.take(expected_len)?.to_vec();
        reader.finish()?;
        let remainder = chunk_count & 7;
        if remainder != 0 {
            let Some(last) = bits.last().copied() else {
                return Err(BlobError::InvalidEncoding("missing bitfield byte"));
            };
            let remainder_u8 = u8::try_from(remainder).unwrap_or(0);
            let allowed = u8::MAX >> (8_u8.saturating_sub(remainder_u8));
            if last & !allowed != 0 {
                return Err(BlobError::InvalidEncoding("non-zero bitfield padding bits"));
            }
        }
        Ok(Self { chunk_count, bits })
    }
}

/// Returns the byte index for chunk `index`.
fn byte_index(index: u32) -> usize {
    usize::try_from(index >> 3).unwrap_or(usize::MAX)
}

/// Returns the bit mask for chunk `index`.
fn bit_mask(index: u32) -> Result<u8, BlobError> {
    let shift = index & 7;
    let mask_shift = u8::try_from(shift).map_err(|_| BlobError::BitfieldOutOfRange)?;
    Ok(1_u8 << mask_shift)
}
