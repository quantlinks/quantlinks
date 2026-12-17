//! Suite-tagged AES-256-GCM sealed record framing.

use zeroize::Zeroizing;

use crate::encoding::{ObjectKind, decode_tagged, encode_tagged};
use crate::error::Error;
use crate::provider::{AeadKey, CiphertextWithTag, Nonce, Provider};
use crate::suite::{AES_256_GCM_NONCE_LEN, Suite, SuiteId};

/// Minimum sealed record payload length: nonce plus authentication tag.
const MIN_SEALED_PAYLOAD_LEN: usize = AES_256_GCM_NONCE_LEN + crate::suite::AES_256_GCM_TAG_LEN;

/// Builds associated data that binds the suite id and record kind.
fn bound_aad(suite: &Suite, aad: &[u8]) -> Result<Vec<u8>, Error> {
    let capacity = aad
        .len()
        .checked_add(3)
        .ok_or(Error::InvalidEncoding("associated data too large"))?;
    let mut bound = Vec::with_capacity(capacity);
    bound.extend_from_slice(&suite.id().get().to_be_bytes());
    bound.push(ObjectKind::SealedRecord.to_u8());
    bound.extend_from_slice(aad);
    Ok(bound)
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
    let associated = bound_aad(suite, aad)?;
    let ciphertext = provider.aead_seal(suite, key, nonce, &associated, plaintext)?;
    let payload_len = AES_256_GCM_NONCE_LEN
        .checked_add(ciphertext.as_bytes().len())
        .ok_or(Error::InvalidEncoding("sealed record too large"))?;
    let mut payload = Vec::with_capacity(payload_len);
    payload.extend_from_slice(nonce.as_bytes());
    payload.extend_from_slice(ciphertext.as_bytes());
    encode_tagged(suite.id(), ObjectKind::SealedRecord, &payload)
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
    if object.suite() == SuiteId::from_u16(0) {
        return Err(Error::InvalidEncoding("sealed record has no suite"));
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
    let ciphertext = CiphertextWithTag::from_bytes(ciphertext_bytes)?;
    let associated = bound_aad(suite, aad)?;
    provider.aead_open(suite, key, &nonce, &associated, &ciphertext)
}
