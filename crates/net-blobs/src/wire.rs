// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Canonical binary reader/writer helpers with explicit untrusted-input caps.

use alloc::vec::Vec;

use crate::error::BlobError;

/// Maximum field length accepted by the generic wire reader.
pub const MAX_WIRE_FIELD_LEN: usize = 16 * 1024 * 1024;

/// Appends a big-endian `u16`.
pub fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a big-endian `u32`.
pub fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a big-endian `u64`.
pub fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a 48-byte SHA-384 hash.
pub fn put_hash(out: &mut Vec<u8>, hash: &[u8; 48]) {
    out.extend_from_slice(hash);
}

/// Appends a length-prefixed byte field capped at [`MAX_WIRE_FIELD_LEN`].
///
/// # Errors
///
/// Returns [`BlobError::InvalidEncoding`] if `bytes` is too long.
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), BlobError> {
    if bytes.len() > MAX_WIRE_FIELD_LEN {
        return Err(BlobError::InvalidEncoding("field exceeds wire limit"));
    }
    let len = u32::try_from(bytes.len())
        .map_err(|_| BlobError::InvalidEncoding("field length exceeds u32"))?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Bounds-checked reader over untrusted bytes.
#[derive(Debug, Clone, Copy)]
pub struct WireReader<'a> {
    /// Remaining input bytes.
    bytes: &'a [u8],
}

impl<'a> WireReader<'a> {
    /// Creates a reader over `bytes`.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns whether all input bytes were consumed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Returns the number of unread input bytes.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.bytes.len()
    }

    /// Reads exactly `len` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] when truncated.
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], BlobError> {
        let (head, tail) = self
            .bytes
            .split_at_checked(len)
            .ok_or(BlobError::InvalidEncoding("truncated input"))?;
        self.bytes = tail;
        Ok(head)
    }

    /// Reads a `u8`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u8(&mut self) -> Result<u8, BlobError> {
        self.take(1)?
            .first()
            .copied()
            .ok_or(BlobError::InvalidEncoding("truncated byte"))
    }

    /// Reads a big-endian `u16`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u16(&mut self) -> Result<u16, BlobError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| BlobError::InvalidEncoding("truncated u16"))?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u32`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u32(&mut self) -> Result<u32, BlobError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| BlobError::InvalidEncoding("truncated u32"))?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u64`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u64(&mut self) -> Result<u64, BlobError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| BlobError::InvalidEncoding("truncated u64"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// Reads a 48-byte hash.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn hash(&mut self) -> Result<[u8; 48], BlobError> {
        self.take(48)?
            .try_into()
            .map_err(|_| BlobError::InvalidEncoding("truncated hash"))
    }

    /// Reads a length-prefixed byte field capped at [`MAX_WIRE_FIELD_LEN`].
    ///
    /// # Errors
    ///
    /// Returns an encoding error for truncated or oversized fields.
    pub fn bytes(&mut self) -> Result<Vec<u8>, BlobError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| BlobError::InvalidEncoding("field length overflow"))?;
        if len > MAX_WIRE_FIELD_LEN {
            return Err(BlobError::InvalidEncoding("field exceeds wire limit"));
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Ensures no trailing bytes remain.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] when trailing bytes are present.
    pub const fn finish(self) -> Result<(), BlobError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(BlobError::InvalidEncoding("trailing bytes"))
        }
    }
}
