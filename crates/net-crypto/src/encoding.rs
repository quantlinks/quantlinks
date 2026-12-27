// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Length-prefixed, suite-tagged encoding for cryptographic objects.

use crate::error::Error;
use crate::suite::SuiteId;

/// Length of the tagged object header in bytes: suite id (2), kind (1),
/// reserved flags (1), payload length (4).
pub const HEADER_LEN: usize = 8;

/// Maximum accepted payload length for untrusted wire objects (`16 MiB`).
pub const MAX_PAYLOAD_LEN: usize = 16 * 1024 * 1024;

/// Kind of suite-tagged cryptographic object.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    /// ML-DSA verifying key bytes.
    VerifyingKey,
    /// ML-DSA signature bytes.
    Signature,
    /// ML-KEM encapsulation key bytes.
    KemPublicKey,
    /// ML-KEM ciphertext bytes.
    KemCiphertext,
    /// AEAD sealed record: nonce || ciphertext || tag.
    SealedRecord,
}

impl ObjectKind {
    /// Returns the wire tag value.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::VerifyingKey => 1,
            Self::Signature => 2,
            Self::KemPublicKey => 3,
            Self::KemCiphertext => 4,
            Self::SealedRecord => 5,
        }
    }

    /// Parses a wire tag value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownObjectKind`] for an unrecognized tag.
    pub const fn from_u8(value: u8) -> Result<Self, Error> {
        match value {
            1 => Ok(Self::VerifyingKey),
            2 => Ok(Self::Signature),
            3 => Ok(Self::KemPublicKey),
            4 => Ok(Self::KemCiphertext),
            5 => Ok(Self::SealedRecord),
            other => Err(Error::UnknownObjectKind(other)),
        }
    }
}

/// A decoded, borrowed view of a suite-tagged object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaggedObject<'a> {
    /// Suite identifier from the object header.
    suite: SuiteId,
    /// Object kind tag from the object header.
    kind: ObjectKind,
    /// Borrowed payload bytes.
    payload: &'a [u8],
}

impl<'a> TaggedObject<'a> {
    /// Returns the suite identifier.
    #[must_use]
    pub const fn suite(&self) -> SuiteId {
        self.suite
    }

    /// Returns the object kind.
    #[must_use]
    pub const fn kind(&self) -> ObjectKind {
        self.kind
    }

    /// Returns the borrowed payload bytes.
    #[must_use]
    pub const fn payload(&self) -> &'a [u8] {
        self.payload
    }
}

/// Encodes a suite-tagged, length-prefixed object.
///
/// # Errors
///
/// Returns [`Error::PayloadTooLarge`] if `payload` exceeds
/// [`MAX_PAYLOAD_LEN`].
pub fn encode_tagged(suite: SuiteId, kind: ObjectKind, payload: &[u8]) -> Result<Vec<u8>, Error> {
    if payload.len() > MAX_PAYLOAD_LEN {
        return Err(Error::PayloadTooLarge {
            maximum: MAX_PAYLOAD_LEN,
            actual: payload.len(),
        });
    }
    let payload_len = u32::try_from(payload.len()).map_err(|_| Error::PayloadTooLarge {
        maximum: MAX_PAYLOAD_LEN,
        actual: payload.len(),
    })?;
    let capacity = HEADER_LEN
        .checked_add(payload.len())
        .ok_or(Error::PayloadTooLarge {
            maximum: MAX_PAYLOAD_LEN,
            actual: payload.len(),
        })?;
    let mut encoded = Vec::with_capacity(capacity);
    encoded.extend_from_slice(&suite.get().to_be_bytes());
    encoded.push(kind.to_u8());
    encoded.push(0);
    encoded.extend_from_slice(&payload_len.to_be_bytes());
    encoded.extend_from_slice(payload);
    Ok(encoded)
}

/// Decodes and validates a suite-tagged, length-prefixed object.
///
/// # Errors
///
/// Returns an [`Error::InvalidEncoding`] variant when the input is truncated,
/// has non-zero reserved flags, has trailing bytes, or exceeds
/// [`MAX_PAYLOAD_LEN`]. Unknown kinds return [`Error::UnknownObjectKind`].
pub fn decode_tagged(bytes: &[u8]) -> Result<TaggedObject<'_>, Error> {
    let header = bytes
        .get(..HEADER_LEN)
        .ok_or(Error::InvalidEncoding("truncated header"))?;
    let suite_bytes: [u8; 2] = header
        .get(..2)
        .ok_or(Error::InvalidEncoding("missing suite id"))?
        .try_into()
        .map_err(|_| Error::InvalidEncoding("missing suite id"))?;
    let suite = SuiteId::from_u16(u16::from_be_bytes(suite_bytes));
    let kind_byte = header
        .get(2)
        .copied()
        .ok_or(Error::InvalidEncoding("missing object kind"))?;
    let kind = ObjectKind::from_u8(kind_byte)?;
    let flags = header
        .get(3)
        .copied()
        .ok_or(Error::InvalidEncoding("missing flags"))?;
    if flags != 0 {
        return Err(Error::InvalidEncoding("non-zero reserved flags"));
    }
    let len_bytes: [u8; 4] = header
        .get(4..8)
        .ok_or(Error::InvalidEncoding("missing payload length"))?
        .try_into()
        .map_err(|_| Error::InvalidEncoding("missing payload length"))?;
    let declared_len =
        usize::try_from(u32::from_be_bytes(len_bytes)).map_err(|_| Error::PayloadTooLarge {
            maximum: MAX_PAYLOAD_LEN,
            actual: usize::MAX,
        })?;
    if declared_len > MAX_PAYLOAD_LEN {
        return Err(Error::PayloadTooLarge {
            maximum: MAX_PAYLOAD_LEN,
            actual: declared_len,
        });
    }
    let payload = bytes
        .get(HEADER_LEN..)
        .ok_or(Error::InvalidEncoding("missing payload"))?;
    if payload.len() != declared_len {
        return Err(Error::InvalidEncoding(
            "declared payload length does not match input length",
        ));
    }
    Ok(TaggedObject {
        suite,
        kind,
        payload,
    })
}
