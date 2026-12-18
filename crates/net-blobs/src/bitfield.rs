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
        let end = start
            .checked_add(count)
            .ok_or(BlobError::BitfieldOutOfRange)?;
        if end > self.chunk_count {
            return Err(BlobError::BitfieldOutOfRange);
        }
        for index in start..end {
            let _changed = self.set(index)?;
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
        let mut count = 0_u32;
        for index in 0..self.chunk_count {
            if self.contains(index)? {
                count = count.saturating_add(1);
            }
        }
        Ok(count)
    }

    /// Returns whether all chunks are present.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent bitfield storage.
    pub fn is_complete(&self) -> Result<bool, BlobError> {
        Ok(self.present_count()? == self.chunk_count)
    }

    /// Returns the first chunk index not yet present.
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent bitfield storage.
    pub fn first_missing(&self) -> Result<Option<u32>, BlobError> {
        for index in 0..self.chunk_count {
            if !self.contains(index)? {
                return Ok(Some(index));
            }
        }
        Ok(None)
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
