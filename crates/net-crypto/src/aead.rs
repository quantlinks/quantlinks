// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Suite-tagged AES-256-GCM sealed record framing.

use zeroize::Zeroizing;

use crate::encoding::{HEADER_LEN, MAX_PAYLOAD_LEN, ObjectKind, decode_tagged};
use crate::error::Error;
use crate::provider::{AeadKey, Nonce, Provider};
use crate::suite::{AES_256_GCM_NONCE_LEN, AES_256_GCM_TAG_LEN, Suite};

/// Minimum sealed record payload length: nonce plus authentication tag.
const MIN_SEALED_PAYLOAD_LEN: usize = AES_256_GCM_NONCE_LEN + AES_256_GCM_TAG_LEN;
/// Stack capacity for suite-bound AAD before falling back to the heap.
const BOUND_AAD_STACK_CAPACITY: usize = 128;

/// Suite-bound AAD stored inline for common small headers, heap-backed otherwise.
struct BoundAad {
    /// Inline storage holding `[suite_id (2), kind (1), aad...]`.
    inline: [u8; BOUND_AAD_STACK_CAPACITY],
    /// Active length of `inline` when no overflow buffer is used.
    inline_len: usize,
    /// Heap fallback used only for oversized associated data.
    overflow: Option<Vec<u8>>,
}

impl BoundAad {
    /// Builds associated data that binds the suite id, record kind, and `aad`.
    fn new(suite: &Suite, aad: &[u8]) -> Result<Self, Error> {
        let total = aad
            .len()
            .checked_add(3)
            .ok_or(Error::InvalidEncoding("associated data too large"))?;
        let mut header = [0_u8; 3];
        header
            .get_mut(..2)
            .ok_or(Error::InvalidEncoding("associated data too large"))?
            .copy_from_slice(&suite.id().get().to_be_bytes());
        if let Some(slot) = header.get_mut(2) {
            *slot = ObjectKind::SealedRecord.to_u8();
        }
        if total <= BOUND_AAD_STACK_CAPACITY {
            let mut inline = [0_u8; BOUND_AAD_STACK_CAPACITY];
            let Some(prefix) = inline.get_mut(..3) else {
                return Err(Error::InvalidEncoding("associated data too large"));
            };
            prefix.copy_from_slice(&header);
            let Some(rest) = inline.get_mut(3..total) else {
                return Err(Error::InvalidEncoding("associated data too large"));
            };
            rest.copy_from_slice(aad);
            Ok(Self {
                inline,
                inline_len: total,
                overflow: None,
            })
        } else {
            let mut bound = Vec::with_capacity(total);
            bound.extend_from_slice(&header);
            bound.extend_from_slice(aad);
            Ok(Self {
                inline: [0_u8; BOUND_AAD_STACK_CAPACITY],
                inline_len: 0,
                overflow: Some(bound),
            })
        }
    }

    /// Borrows the suite-bound associated data.
    fn as_slice(&self) -> &[u8] {
        self.overflow.as_deref().unwrap_or_else(|| {
            self.inline
                .get(..self.inline_len)
                .unwrap_or(self.inline.as_slice())
        })
    }
}

/// Appends a suite-tagged, length-prefixed sealed record to `out` without an
/// intermediate ciphertext allocation.
///
/// # Errors
///
/// Returns [`Error::UnsupportedSuite`], [`Error::CryptographicFailure`], or an
/// encoding error if the payload exceeds the maximum object size.
pub fn seal_record_into(
    provider: &dyn Provider,
    suite: &Suite,
    key: &AeadKey,
    nonce: &Nonce,
    aad: &[u8],
    plaintext: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), Error> {
    let start_len = out.len();
    let result = (|| -> Result<(), Error> {
        let associated = BoundAad::new(suite, aad)?;
        let payload_len = AES_256_GCM_NONCE_LEN
            .checked_add(plaintext.len())
            .and_then(|value| value.checked_add(AES_256_GCM_TAG_LEN))
            .ok_or(Error::InvalidEncoding("sealed record too large"))?;
        if payload_len > MAX_PAYLOAD_LEN {
            return Err(Error::PayloadTooLarge {
                maximum: MAX_PAYLOAD_LEN,
                actual: payload_len,
            });
        }
        let payload_len_u32 = u32::try_from(payload_len).map_err(|_| Error::PayloadTooLarge {
            maximum: MAX_PAYLOAD_LEN,
            actual: payload_len,
        })?;
        let total_len = HEADER_LEN
            .checked_add(payload_len)
            .ok_or(Error::InvalidEncoding("sealed record too large"))?;
        out.reserve(total_len);
        out.extend_from_slice(&suite.id().get().to_be_bytes());
        out.push(ObjectKind::SealedRecord.to_u8());
        out.push(0);
        out.extend_from_slice(&payload_len_u32.to_be_bytes());
        out.extend_from_slice(nonce.as_bytes());
        provider.aead_seal_into(suite, key, nonce, associated.as_slice(), plaintext, out)?;
        Ok(())
    })();
    if result.is_err() {
        out.truncate(start_len);
    }
    result
}

/// Seals `plaintext` into a suite-tagged, length-prefixed sealed record.
///
/// The record layout is a tagged object whose payload is
/// `nonce (12 bytes) || ciphertext || tag (16 bytes)`. Associated data is
/// bound to the suite identifier and object kind in addition to `aad`.
///
/// # Errors
///
/// Returns [`Error::UnsupportedSuite`], [`Error::CryptographicFailure`], or an
/// encoding error if the payload exceeds the maximum object size.
pub fn seal_record(
    provider: &dyn Provider,
    suite: &Suite,
    key: &AeadKey,
    nonce: &Nonce,
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut encoded = Vec::new();
    seal_record_into(provider, suite, key, nonce, aad, plaintext, &mut encoded)?;
    Ok(encoded)
}

/// Opens a suite-tagged sealed record and returns the plaintext.
///
/// # Errors
///
/// Returns [`Error::UnsupportedSuite`] if the record's embedded suite differs
/// from `suite`, [`Error::InvalidEncoding`] if the record is malformed or is
/// not a sealed record, and [`Error::AuthenticationFailed`] if authentication
/// fails.
pub fn open_record(
    provider: &dyn Provider,
    suite: &Suite,
    key: &AeadKey,
    aad: &[u8],
    encoded: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let object = decode_tagged(encoded)?;
    if object.suite() != suite.id() {
        return Err(Error::UnsupportedSuite(object.suite().get()));
    }
    if object.kind() != ObjectKind::SealedRecord {
        return Err(Error::InvalidEncoding("object is not a sealed record"));
    }
    let payload = object.payload();
    if payload.len() < MIN_SEALED_PAYLOAD_LEN {
        return Err(Error::InvalidEncoding("sealed record too short"));
    }
    let nonce_bytes = payload
        .get(..AES_256_GCM_NONCE_LEN)
        .ok_or(Error::InvalidEncoding("sealed record missing nonce"))?;
    let nonce = Nonce::from_bytes(nonce_bytes)?;
    let ciphertext_bytes = payload
        .get(AES_256_GCM_NONCE_LEN..)
        .ok_or(Error::InvalidEncoding("sealed record missing ciphertext"))?;
    if ciphertext_bytes.len() < AES_256_GCM_TAG_LEN {
        return Err(Error::InvalidCiphertextLength {
            minimum: AES_256_GCM_TAG_LEN,
            actual: ciphertext_bytes.len(),
        });
    }
    let associated = BoundAad::new(suite, aad)?;
    provider.aead_open_bytes(suite, key, &nonce, associated.as_slice(), ciphertext_bytes)
}
