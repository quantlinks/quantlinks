// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Strict deterministic CBOR subset for site manifests and bundles.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::redundant_pub_crate,
    reason = "CBOR header offsets are bounds-checked against the input slice before reading; helpers are crate-internal"
)]

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::WebError;

/// Maximum nesting depth accepted by the CBOR reader.
const MAX_DEPTH: usize = 16;
/// Maximum array/map item count accepted from untrusted CBOR.
const MAX_ITEMS: usize = 4_096;
/// Maximum text/byte-string field length accepted from untrusted CBOR.
const MAX_FIELD_LEN: usize = 16 * 1024 * 1024;

/// Deterministic CBOR writer for the supported subset.
#[derive(Debug, Default)]
pub(crate) struct CborWriter {
    /// Output bytes.
    bytes: Vec<u8>,
}

impl CborWriter {
    /// Creates an empty writer.
    pub(crate) const fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    /// Consumes the writer and returns the encoded bytes.
    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }

    /// Writes a CBOR type header with canonical minimal integer encoding.
    fn write_type_value(&mut self, major: u8, value: u64) {
        let prefix = major << 5;
        if value < 24 {
            self.bytes.push(prefix | u8::try_from(value).unwrap_or(23));
        } else if let Ok(small) = u8::try_from(value) {
            self.bytes.push(prefix | 0x18);
            self.bytes.push(small);
        } else if let Ok(medium) = u16::try_from(value) {
            self.bytes.push(prefix | 0x19);
            self.bytes.extend_from_slice(&medium.to_be_bytes());
        } else if let Ok(large) = u32::try_from(value) {
            self.bytes.push(prefix | 0x1a);
            self.bytes.extend_from_slice(&large.to_be_bytes());
        } else {
            self.bytes.push(prefix | 0x1b);
            self.bytes.extend_from_slice(&value.to_be_bytes());
        }
    }

    /// Writes an unsigned integer.
    pub(crate) fn uint(&mut self, value: u64) {
        self.write_type_value(0, value);
    }

    /// Writes a byte string.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when the length exceeds the CBOR field cap.
    pub(crate) fn bytes(&mut self, value: &[u8]) -> Result<(), WebError> {
        if value.len() > MAX_FIELD_LEN {
            return Err(WebError::InvalidEncoding("CBOR byte string too long"));
        }
        let len = u64::try_from(value.len())
            .map_err(|_| WebError::InvalidEncoding("CBOR byte string length overflow"))?;
        self.write_type_value(2, len);
        self.bytes.extend_from_slice(value);
        Ok(())
    }

    /// Writes a UTF-8 text string.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when the length exceeds the CBOR field cap.
    pub(crate) fn text(&mut self, value: &str) -> Result<(), WebError> {
        if value.len() > MAX_FIELD_LEN {
            return Err(WebError::InvalidEncoding("CBOR text string too long"));
        }
        let len = u64::try_from(value.len())
            .map_err(|_| WebError::InvalidEncoding("CBOR text string length overflow"))?;
        self.write_type_value(3, len);
        self.bytes.extend_from_slice(value.as_bytes());
        Ok(())
    }

    /// Writes an array header.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when the array exceeds the item cap.
    pub(crate) fn array(&mut self, len: usize) -> Result<(), WebError> {
        if len > MAX_ITEMS {
            return Err(WebError::InvalidEncoding("CBOR array too long"));
        }
        let count = u64::try_from(len)
            .map_err(|_| WebError::InvalidEncoding("CBOR array length overflow"))?;
        self.write_type_value(4, count);
        Ok(())
    }

    /// Writes a map header.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when the map exceeds the item cap.
    pub(crate) fn map(&mut self, len: usize) -> Result<(), WebError> {
        if len > MAX_ITEMS {
            return Err(WebError::InvalidEncoding("CBOR map too long"));
        }
        let count = u64::try_from(len)
            .map_err(|_| WebError::InvalidEncoding("CBOR map length overflow"))?;
        self.write_type_value(5, count);
        Ok(())
    }

    /// Writes a boolean.
    pub(crate) fn bool(&mut self, value: bool) {
        self.bytes.push(if value { 0xf5 } else { 0xf4 });
    }
}

/// Strict canonical CBOR reader for the supported subset.
#[derive(Debug)]
pub(crate) struct CborReader<'a> {
    /// Input bytes.
    bytes: &'a [u8],
    /// Current byte offset.
    pos: usize,
    /// Current nesting depth.
    depth: usize,
}

impl<'a> CborReader<'a> {
    /// Creates a reader over untrusted bytes.
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            depth: 0,
        }
    }

    /// Reads one byte.
    fn read_byte(&mut self) -> Result<u8, WebError> {
        let byte = *self
            .bytes
            .get(self.pos)
            .ok_or(WebError::InvalidEncoding("truncated CBOR input"))?;
        self.pos += 1;
        Ok(byte)
    }

    /// Reads a big-endian fixed-width unsigned integer.
    fn read_be(&mut self, width: usize) -> Result<u64, WebError> {
        let end = self
            .pos
            .checked_add(width)
            .ok_or(WebError::InvalidEncoding("CBOR offset overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(WebError::InvalidEncoding("truncated CBOR integer"))?;
        self.pos = end;
        let mut value = 0_u64;
        for byte in slice {
            value = (value << 8) | u64::from(*byte);
        }
        Ok(value)
    }

    /// Reads a canonical type header and returns its argument.
    fn read_arg(&mut self, expected_major: u8) -> Result<u64, WebError> {
        let initial = self.read_byte()?;
        let major = initial >> 5;
        if major != expected_major {
            return Err(WebError::InvalidEncoding("unexpected CBOR major type"));
        }
        let additional = initial & 0x1f;
        match additional {
            0..=23 => Ok(u64::from(additional)),
            24 => {
                let value = self.read_be(1)?;
                if value < 24 {
                    return Err(WebError::InvalidEncoding("non-canonical CBOR integer"));
                }
                Ok(value)
            }
            25 => {
                let value = self.read_be(2)?;
                if u8::try_from(value).is_ok() {
                    return Err(WebError::InvalidEncoding("non-canonical CBOR integer"));
                }
                Ok(value)
            }
            26 => {
                let value = self.read_be(4)?;
                if u16::try_from(value).is_ok() {
                    return Err(WebError::InvalidEncoding("non-canonical CBOR integer"));
                }
                Ok(value)
            }
            27 => {
                let value = self.read_be(8)?;
                if u32::try_from(value).is_ok() {
                    return Err(WebError::InvalidEncoding("non-canonical CBOR integer"));
                }
                Ok(value)
            }
            _ => Err(WebError::InvalidEncoding(
                "indefinite or reserved CBOR additional info",
            )),
        }
    }

    /// Reads an unsigned integer.
    pub(crate) fn uint(&mut self) -> Result<u64, WebError> {
        self.read_arg(0)
    }

    /// Reads a byte string.
    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, WebError> {
        let len = usize::try_from(self.read_arg(2)?)
            .map_err(|_| WebError::InvalidEncoding("CBOR byte string length overflow"))?;
        if len > MAX_FIELD_LEN {
            return Err(WebError::InvalidEncoding("CBOR byte string too long"));
        }
        let end = self
            .pos
            .checked_add(len)
            .ok_or(WebError::InvalidEncoding("CBOR offset overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(WebError::InvalidEncoding("truncated CBOR byte string"))?;
        self.pos = end;
        Ok(slice.to_vec())
    }

    /// Reads a UTF-8 text string.
    pub(crate) fn text(&mut self) -> Result<String, WebError> {
        let len = usize::try_from(self.read_arg(3)?)
            .map_err(|_| WebError::InvalidEncoding("CBOR text length overflow"))?;
        if len > MAX_FIELD_LEN {
            return Err(WebError::InvalidEncoding("CBOR text string too long"));
        }
        let end = self
            .pos
            .checked_add(len)
            .ok_or(WebError::InvalidEncoding("CBOR offset overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(WebError::InvalidEncoding("truncated CBOR text string"))?;
        self.pos = end;
        String::from_utf8(slice.to_vec())
            .map_err(|_| WebError::InvalidEncoding("invalid UTF-8 in CBOR text"))
    }

    /// Enters a nested container, enforcing depth limits.
    const fn enter(&mut self) -> Result<(), WebError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(WebError::InvalidEncoding("CBOR nesting too deep"));
        }
        Ok(())
    }

    /// Leaves a nested container.
    const fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Reads an array header and returns its length.
    pub(crate) fn array(&mut self) -> Result<usize, WebError> {
        self.enter()?;
        let len = usize::try_from(self.read_arg(4)?)
            .map_err(|_| WebError::InvalidEncoding("CBOR array length overflow"))?;
        if len > MAX_ITEMS {
            return Err(WebError::InvalidEncoding("CBOR array too long"));
        }
        Ok(len)
    }

    /// Reads a map header and returns its length.
    pub(crate) fn map(&mut self) -> Result<usize, WebError> {
        self.enter()?;
        let len = usize::try_from(self.read_arg(5)?)
            .map_err(|_| WebError::InvalidEncoding("CBOR map length overflow"))?;
        if len > MAX_ITEMS {
            return Err(WebError::InvalidEncoding("CBOR map too long"));
        }
        Ok(len)
    }

    /// Finishes reading an array or map container.
    pub(crate) const fn leave_container(&mut self) {
        self.leave();
    }

    /// Reads a boolean.
    pub(crate) fn bool(&mut self) -> Result<bool, WebError> {
        match self.read_byte()? {
            0xf4 => Ok(false),
            0xf5 => Ok(true),
            _ => Err(WebError::InvalidEncoding("expected CBOR boolean")),
        }
    }

    /// Reads a text map key and requires it to match `expected`.
    pub(crate) fn expect_key(&mut self, expected: &str) -> Result<(), WebError> {
        let key = self.text()?;
        if key != expected {
            return Err(WebError::InvalidEncoding("unexpected CBOR map key"));
        }
        Ok(())
    }

    /// Ensures all input bytes were consumed.
    pub(crate) const fn finish(self) -> Result<(), WebError> {
        if self.pos == self.bytes.len() && self.depth == 0 {
            Ok(())
        } else {
            Err(WebError::InvalidEncoding("trailing or unbalanced CBOR"))
        }
    }
}
