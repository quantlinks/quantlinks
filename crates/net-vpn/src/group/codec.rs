// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identifiers, digests, and bounded byte framing for group events.

use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::GroupError;

/// Domain used for mesh endpoint identifiers, so a member id equals the
/// endpoint the mesh link authenticates.
const MEMBER_DOMAIN: &[u8] = b"quantlinks.mesh.endpoint.v1";

pub(crate) fn sha384(parts: &[&[u8]]) -> Result<[u8; 48], GroupError> {
    let mut input = Vec::with_capacity(parts.iter().map(|part| part.len()).sum());
    for part in parts {
        input.extend_from_slice(part);
    }
    net_crypto::hash::sha384(&input).map_err(|_| GroupError::Crypto)
}

fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

fn from_hex<const N: usize>(text: &str) -> Result<[u8; N], GroupError> {
    let raw = text.as_bytes();
    if raw.len() != N * 2 {
        return Err(GroupError::Malformed("identifier length"));
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        _ => Err(GroupError::Malformed("identifier encoding")),
    };
    let mut out = [0; N];
    for (slot, pair) in out.iter_mut().zip(raw.as_chunks::<2>().0) {
        *slot = (digit(pair[0])? << 4) | digit(pair[1])?;
    }
    Ok(out)
}

macro_rules! hex_id {
    ($(#[$doc:meta])* $name:ident, $len:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
        pub struct $name([u8; $len]);

        impl $name {
            /// Wraps raw bytes.
            #[must_use]
            pub const fn from_bytes(bytes: [u8; $len]) -> Self {
                Self(bytes)
            }

            /// Raw bytes.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; $len] {
                &self.0
            }

            pub(crate) fn digest(parts: &[&[u8]]) -> Result<Self, GroupError> {
                let full = sha384(parts)?;
                let mut out = [0; $len];
                out.copy_from_slice(&full[..$len]);
                Ok(Self(out))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&to_hex(&self.0))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&to_hex(&self.0))
            }
        }

        impl FromStr for $name {
            type Err = GroupError;
            fn from_str(text: &str) -> Result<Self, GroupError> {
                from_hex(text).map(Self)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&to_hex(&self.0))
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                from_hex(&text).map(Self).map_err(serde::de::Error::custom)
            }
        }
    };
}

hex_id!(
    /// 128-bit identifier of a member, network, or invitation.
    Id,
    16
);
hex_id!(
    /// 256-bit truncated SHA-384 digest naming one event.
    EventId,
    32
);

impl Id {
    /// Derives the member identifier of an ML-DSA-87 public key.
    pub fn of_key(public_key: &[u8]) -> Result<Self, GroupError> {
        Self::digest(&[MEMBER_DOMAIN, public_key])
    }
}

/// Bounds-checked reader.
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn take(&mut self, len: usize) -> Result<&'a [u8], GroupError> {
        if self.0.len() < len {
            return Err(GroupError::Malformed("truncated"));
        }
        let (head, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(head)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, GroupError> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u32(&mut self) -> Result<usize, GroupError> {
        let raw: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| GroupError::Malformed("truncated"))?;
        usize::try_from(u32::from_be_bytes(raw)).map_err(|_| GroupError::Malformed("length"))
    }
}

pub(crate) fn put_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_be_bytes());
}
