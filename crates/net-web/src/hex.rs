// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Lowercase hexadecimal encoding/decoding for hashes and CRDT table logs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::redundant_pub_crate,
    reason = "hex nibble and byte-pair indexing is bounded by validated even length; helpers are crate-internal"
)]

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::WebError;

/// Encodes bytes as lowercase hex.
#[must_use]
pub(crate) fn encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

/// Decodes lowercase or uppercase hex strictly.
///
/// # Errors
///
/// Returns [`WebError::InvalidEncoding`] for odd length or non-hex input.
pub(crate) fn decode(text: &str) -> Result<Vec<u8>, WebError> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(WebError::InvalidEncoding("hex string has odd length"));
    }
    let mut out = Vec::with_capacity(bytes.len().div_ceil(2));
    for pair in bytes.as_chunks::<2>().0 {
        let high = nibble(
            *pair
                .first()
                .ok_or(WebError::InvalidEncoding("truncated hex pair"))?,
        )?;
        let low = nibble(
            *pair
                .get(1)
                .ok_or(WebError::InvalidEncoding("truncated hex pair"))?,
        )?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

/// Decodes one hex nibble.
const fn nibble(byte: u8) -> Result<u8, WebError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(WebError::InvalidEncoding("non-hex character")),
    }
}
