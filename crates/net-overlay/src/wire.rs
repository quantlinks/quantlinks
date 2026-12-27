// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Canonical binary helpers for DHT records and mesh beacons.
#![allow(
    clippy::redundant_pub_crate,
    reason = "helpers are crate-internal after narrowing the wire module"
)]

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::OverlayError;

/// Maximum field length accepted from untrusted overlay input.
pub(crate) const MAX_OVERLAY_FIELD_LEN: usize = 128 * 1024;

/// Appends a `u8`.
pub(crate) fn put_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

/// Appends a `u16`.
pub(crate) fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a `u32`.
pub(crate) fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a `u64`.
pub(crate) fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a 48-byte key/hash.
pub(crate) fn put_key(out: &mut Vec<u8>, key: &[u8; 48]) {
    out.extend_from_slice(key);
}

/// Appends a length-prefixed byte field.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] when the field exceeds limits.
pub(crate) fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), OverlayError> {
    if bytes.len() > MAX_OVERLAY_FIELD_LEN {
        return Err(OverlayError::InvalidEncoding("field exceeds limit"));
    }
    let len = u32::try_from(bytes.len())
        .map_err(|_| OverlayError::InvalidEncoding("field length overflow"))?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Appends a length-prefixed UTF-8 string.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] when the string exceeds limits.
pub(crate) fn put_str(out: &mut Vec<u8>, value: &str) -> Result<(), OverlayError> {
    put_bytes(out, value.as_bytes())
}

/// Bounds-checked reader over untrusted overlay bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OverlayReader<'a> {
    /// Remaining bytes.
    bytes: &'a [u8],
}

impl<'a> OverlayReader<'a> {
    /// Creates a reader over `bytes`.
    #[must_use]
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Reads exactly `len` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] when truncated.
    pub(crate) fn take(&mut self, len: usize) -> Result<&'a [u8], OverlayError> {
        let (head, tail) = self
            .bytes
            .split_at_checked(len)
            .ok_or(OverlayError::InvalidEncoding("truncated overlay input"))?;
        self.bytes = tail;
        Ok(head)
    }

    /// Reads a `u8`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub(crate) fn u8(&mut self) -> Result<u8, OverlayError> {
        self.take(1)?
            .first()
            .copied()
            .ok_or(OverlayError::InvalidEncoding("truncated u8"))
    }

    /// Reads a `u16`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub(crate) fn u16(&mut self) -> Result<u16, OverlayError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated u16"))?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Reads a `u32`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub(crate) fn u32(&mut self) -> Result<u32, OverlayError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated u32"))?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Reads a `u64`.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub(crate) fn u64(&mut self) -> Result<u64, OverlayError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated u64"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// Reads a 48-byte key/hash.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated.
    pub(crate) fn key(&mut self) -> Result<[u8; 48], OverlayError> {
        self.take(48)?
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated key"))
    }

    /// Reads a length-prefixed byte field.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when truncated or oversized.
    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, OverlayError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| OverlayError::InvalidEncoding("field length overflow"))?;
        if len > MAX_OVERLAY_FIELD_LEN {
            return Err(OverlayError::InvalidEncoding("field exceeds limit"));
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Reads a length-prefixed UTF-8 string.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for truncated/oversized/invalid UTF-8 input.
    pub(crate) fn string(&mut self) -> Result<String, OverlayError> {
        let bytes = self.bytes()?;
        String::from_utf8(bytes).map_err(|_| OverlayError::InvalidEncoding("invalid utf-8"))
    }

    /// Ensures no trailing bytes remain.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for trailing bytes.
    pub(crate) const fn finish(self) -> Result<(), OverlayError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(OverlayError::InvalidEncoding("trailing overlay bytes"))
        }
    }
}
