// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Canonical bounded binary helpers for untrusted constrained-plane input.

use alloc::vec::Vec;

use crate::error::ConstrainedError;

/// Maximum generic byte field accepted from untrusted input.
pub const MAX_WIRE_FIELD_LEN: usize = 64 * 1024;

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

/// Appends a length-prefixed byte field.
///
/// # Errors
///
/// Returns [`ConstrainedError::InvalidEncoding`] when the field exceeds the limit.
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), ConstrainedError> {
    if bytes.len() > MAX_WIRE_FIELD_LEN {
        return Err(ConstrainedError::InvalidEncoding(
            "wire field exceeds limit",
        ));
    }
    let len = u32::try_from(bytes.len())
        .map_err(|_| ConstrainedError::InvalidEncoding("wire field length overflow"))?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Bounds-checked reader over untrusted bytes.
#[derive(Debug, Clone, Copy)]
pub struct WireReader<'a> {
    /// Remaining bytes.
    bytes: &'a [u8],
}

impl<'a> WireReader<'a> {
    /// Creates a reader over `bytes`.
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
    /// Returns [`ConstrainedError::InvalidEncoding`] when truncated.
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], ConstrainedError> {
        let (head, tail) = self
            .bytes
            .split_at_checked(len)
            .ok_or(ConstrainedError::InvalidEncoding("truncated wire input"))?;
        self.bytes = tail;
        Ok(head)
    }

    /// Reads a `u8`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u8(&mut self) -> Result<u8, ConstrainedError> {
        self.take(1)?
            .first()
            .copied()
            .ok_or(ConstrainedError::InvalidEncoding("truncated u8"))
    }

    /// Reads a big-endian `u16`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u16(&mut self) -> Result<u16, ConstrainedError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated u16"))?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u32`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u32(&mut self) -> Result<u32, ConstrainedError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated u32"))?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Reads a big-endian `u64`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub fn u64(&mut self) -> Result<u64, ConstrainedError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated u64"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// Reads a length-prefixed byte field.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated or oversized.
    pub fn bytes(&mut self) -> Result<Vec<u8>, ConstrainedError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| ConstrainedError::InvalidEncoding("field length overflow"))?;
        if len > MAX_WIRE_FIELD_LEN {
            return Err(ConstrainedError::InvalidEncoding(
                "wire field exceeds limit",
            ));
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Ensures no trailing bytes remain.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for trailing bytes.
    pub const fn finish(self) -> Result<(), ConstrainedError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(ConstrainedError::InvalidEncoding("trailing wire bytes"))
        }
    }
}
