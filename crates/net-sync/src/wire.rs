// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Canonical binary reader/writer helpers for signed sync objects.

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::SyncError;

/// Maximum accepted field length from untrusted input.
pub const MAX_SYNC_FIELD_LEN: usize = 4 * 1024 * 1024;

/// Appends a `u8`.
pub fn put_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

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

/// Appends a 48-byte hash.
pub fn put_hash(out: &mut Vec<u8>, hash: &[u8; 48]) {
    out.extend_from_slice(hash);
}

/// Appends a length-prefixed byte slice.
///
/// # Errors
///
/// Returns [`SyncError::InvalidEncoding`] when the slice is too long.
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), SyncError> {
    if bytes.len() > MAX_SYNC_FIELD_LEN {
        return Err(SyncError::InvalidEncoding("field exceeds limit"));
    }
    let len =
        u32::try_from(bytes.len()).map_err(|_| SyncError::InvalidEncoding("field too long"))?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Appends a length-prefixed UTF-8 string.
///
/// # Errors
///
/// Returns [`SyncError::InvalidEncoding`] when the string is too long.
pub fn put_str(out: &mut Vec<u8>, value: &str) -> Result<(), SyncError> {
    put_bytes(out, value.as_bytes())
}

/// Bounds-checked reader over untrusted sync bytes.
#[derive(Debug, Clone, Copy)]
pub struct SyncReader<'a> {
    /// Remaining bytes.
    bytes: &'a [u8],
}

impl<'a> SyncReader<'a> {
    /// Creates a reader leading at `bytes`.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns whether all bytes were consumed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Reads exactly `len` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] when truncated.
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], SyncError> {
        let (head, tail) = self
            .bytes
            .split_at_checked(len)
            .ok_or(SyncError::InvalidEncoding("truncated sync input"))?;
        self.bytes = tail;
        Ok(head)
    }

    /// Reads a `u8`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u8(&mut self) -> Result<u8, SyncError> {
        self.take(1)?
            .first()
            .copied()
            .ok_or(SyncError::InvalidEncoding("truncated u8"))
    }

    /// Reads a big-endian `u16`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u16(&mut self) -> Result<u16, SyncError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated u16"))?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u32`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u32(&mut self) -> Result<u32, SyncError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated u32"))?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u64`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u64(&mut self) -> Result<u64, SyncError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated u64"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// Reads a 48-byte hash.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn hash(&mut self) -> Result<[u8; 48], SyncError> {
        self.take(48)?
            .try_into()
            .map_err(|_| SyncError::InvalidEncoding("truncated hash"))
    }

    /// Reads a length-prefixed byte field.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated or oversized.
    pub fn bytes(&mut self) -> Result<Vec<u8>, SyncError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| SyncError::InvalidEncoding("field length overflow"))?;
        if len > MAX_SYNC_FIELD_LEN {
            return Err(SyncError::InvalidEncoding("field exceeds limit"));
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Reads a length-prefixed UTF-8 string.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for truncated/oversized/invalid UTF-8 input.
    pub fn string(&mut self) -> Result<String, SyncError> {
        let bytes = self.bytes()?;
        String::from_utf8(bytes).map_err(|_| SyncError::InvalidEncoding("invalid utf-8"))
    }

    /// Ensures no trailing bytes remain.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for trailing bytes.
    pub const fn finish(self) -> Result<(), SyncError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(SyncError::InvalidEncoding("trailing sync bytes"))
        }
    }
}
