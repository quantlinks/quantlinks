// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `did:key` principals bound to ML-DSA-87 verification keys.

use core::fmt;
use core::hash::{Hash, Hasher};
use core::str::FromStr;

use net_crypto::VerifyingKey;

use crate::error::AuthError;

/// Multicodec varint for ML-DSA-87 public keys (`0x1212`).
const ML_DSA_87_MULTICODEC: [u8; 2] = [0x92, 0x24];
/// Prefix for base58btc (`z`) did:key identifiers.
const DID_KEY_PREFIX: &str = "did:key:z";

/// A `did:key` principal wrapping an ML-DSA-87 verification key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DidKey {
    /// Verification key encoded by this DID.
    key: VerifyingKey,
}

impl DidKey {
    /// Creates a `did:key` principal from a verification key.
    #[must_use]
    pub const fn from_verifying_key(key: VerifyingKey) -> Self {
        Self { key }
    }

    /// Returns the verification key.
    #[must_use]
    pub const fn verifying_key(&self) -> &VerifyingKey {
        &self.key
    }

    /// Formats the DID as `did:key:z...`.
    #[must_use]
    pub fn to_did_string(&self) -> String {
        let mut raw = Vec::with_capacity(
            ML_DSA_87_MULTICODEC
                .len()
                .saturating_add(self.key.as_bytes().len()),
        );
        raw.extend_from_slice(&ML_DSA_87_MULTICODEC);
        raw.extend_from_slice(self.key.as_bytes());
        format!("{DID_KEY_PREFIX}{}", bs58::encode(raw).into_string())
    }

    /// Parses a `did:key:z...` string and verifies the multicodec/key shape.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidDid`] for a malformed prefix, invalid
    /// base58btc data, wrong multicodec, or wrong key length.
    pub fn parse(text: &str) -> Result<Self, AuthError> {
        let encoded = text
            .strip_prefix(DID_KEY_PREFIX)
            .ok_or(AuthError::InvalidDid("expected did:key:z prefix"))?;
        if encoded.is_empty() {
            return Err(AuthError::InvalidDid("empty method-specific id"));
        }
        let raw = bs58::decode(encoded)
            .into_vec()
            .map_err(|_| AuthError::InvalidDid("invalid base58btc"))?;
        let (prefix, key_bytes) = raw
            .split_at_checked(ML_DSA_87_MULTICODEC.len())
            .ok_or(AuthError::InvalidDid("truncated multicodec"))?;
        if prefix != ML_DSA_87_MULTICODEC {
            return Err(AuthError::InvalidDid("unsupported multicodec"));
        }
        let key = VerifyingKey::from_bytes(key_bytes)
            .map_err(|_| AuthError::InvalidDid("invalid ML-DSA-87 public key length"))?;
        Ok(Self { key })
    }
}

impl fmt::Display for DidKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_did_string())
    }
}

impl FromStr for DidKey {
    type Err = AuthError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Hash for DidKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.as_bytes().hash(state);
    }
}
