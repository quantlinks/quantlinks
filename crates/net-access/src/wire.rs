// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Compact binary encodings: unpadded base64url inside JSON, and canonical
//! JSON for signed documents.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::integer_division_remainder_used,
    reason = "base64 arithmetic is bounded by six-bit indices into a 64-entry table"
)]

use core::fmt;

use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserializer, Serialize, Serializer};

use crate::error::AccessError;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Encodes bytes as unpadded URL-safe base64 (RFC 4648 section 5).
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let a = u32::from(group[0]);
        let b = u32::from(group.get(1).copied().unwrap_or(0));
        let c = u32::from(group.get(2).copied().unwrap_or(0));
        let value = (a << 16) | (b << 8) | c;
        for index in 0..=group.len() {
            let sextet = (value >> (18 - 6 * index)) & 63;
            output.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    output
}

fn sextet(symbol: u8) -> Option<u32> {
    let value = match symbol {
        b'A'..=b'Z' => symbol - b'A',
        b'a'..=b'z' => symbol - b'a' + 26,
        b'0'..=b'9' => symbol - b'0' + 52,
        b'-' => 62,
        b'_' => 63,
        _ => return None,
    };
    Some(u32::from(value))
}

/// Decodes canonical unpadded URL-safe base64. Padding, whitespace, and
/// non-zero trailing bits are rejected so every value has one encoding.
///
/// # Errors
///
/// Returns [`AccessError::Encoding`] for non-canonical input.
pub fn decode_base64(text: &str) -> Result<Vec<u8>, AccessError> {
    let invalid = || AccessError::Encoding("invalid base64 value".into());
    let input = text.as_bytes();
    if input.len() % 4 == 1 {
        return Err(invalid());
    }
    let mut output = Vec::with_capacity(input.len() / 4 * 3 + 2);
    for group in input.chunks(4) {
        let mut value = 0_u32;
        for (index, symbol) in group.iter().enumerate() {
            value |= sextet(*symbol).ok_or_else(invalid)? << (18 - 6 * index);
        }
        let produced = group.len() - 1;
        let unused = value & ((1 << (24 - 8 * produced)) - 1);
        if unused != 0 {
            return Err(invalid());
        }
        output.extend_from_slice(&value.to_be_bytes()[1..=produced]);
    }
    Ok(output)
}

/// Serde adapter encoding a byte vector as base64. The legacy number-array
/// form is still accepted on input so stored pre-release records can load.
pub mod bytes {
    use super::{Deserializer, SeqAccess, Serializer, Visitor, de, fmt};

    /// Serializes bytes as base64 text.
    ///
    /// # Errors
    ///
    /// Returns the serializer's failure.
    pub fn serialize<S: Serializer>(value: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&super::encode_base64(value))
    }

    /// Deserializes bytes from base64 text.
    ///
    /// # Errors
    ///
    /// Returns a decoding failure.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        struct BytesVisitor;
        impl<'de> Visitor<'de> for BytesVisitor {
            type Value = Vec<u8>;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("base64url text")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Vec<u8>, E> {
                super::decode_base64(text).map_err(E::custom)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Vec<u8>, A::Error> {
                let mut output = Vec::new();
                while let Some(byte) = sequence.next_element::<u8>()? {
                    output.push(byte);
                }
                Ok(output)
            }
        }
        deserializer.deserialize_any(BytesVisitor)
    }
}

/// Serde adapter encoding a [`crate::PublicKey`] as base64 inside an object
/// header.
pub mod public_key {
    use serde::{Deserializer, Serializer, de};

    /// Serializes a public key as base64 text.
    ///
    /// # Errors
    ///
    /// Returns the serializer's failure.
    pub fn serialize<S: Serializer>(
        value: &crate::PublicKey,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        super::bytes::serialize(value.as_bytes(), serializer)
    }

    /// Deserializes and validates a base64 public key.
    ///
    /// # Errors
    ///
    /// Returns a decoding or key validation failure.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<crate::PublicKey, D::Error> {
        crate::PublicKey::new(super::bytes::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

macro_rules! compact {
    ($module:ident, $kind:ty, |$bytes:ident| $build:expr) => {
        /// Serde adapter encoding this key material as base64.
        pub mod $module {
            use serde::{Deserializer, Serializer};

            /// Serializes as base64 text.
            pub fn serialize<S: Serializer>(
                value: &$kind,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                super::bytes::serialize(value.as_bytes(), serializer)
            }

            /// Deserializes from base64 text.
            pub fn deserialize<'de, D: Deserializer<'de>>(
                deserializer: D,
            ) -> Result<$kind, D::Error> {
                let $bytes = super::bytes::deserialize(deserializer)?;
                let built: Result<$kind, crate::AccessError> = $build;
                built.map_err(<D::Error as serde::de::Error>::custom)
            }
        }
    };
}

compact!(signature, crate::SignatureBytes, |raw| Ok(
    crate::SignatureBytes::from_bytes(raw)
));
compact!(encryption_key, crate::EncryptionKey, |raw| {
    crate::EncryptionKey::new(raw)
});

/// Returns `domain` followed by the canonical compact JSON encoding.
pub(crate) fn domain_bytes<T: Serialize>(domain: &[u8], value: &T) -> Result<Vec<u8>, AccessError> {
    let mut output = domain.to_vec();
    serde_json::to_writer(&mut output, value)?;
    Ok(output)
}

/// Decodes a signed JSON document, accepting only its canonical encoding so
/// the signed bytes are exactly the transmitted bytes.
pub(crate) fn decode_canonical<T: Serialize + de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<T, AccessError> {
    let value: T = serde_json::from_slice(bytes)?;
    if serde_json::to_vec(&value)? != bytes {
        return Err(AccessError::Encoding(
            "signed document is not canonically encoded".into(),
        ));
    }
    Ok(value)
}
