// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed revocation-epoch bundles for offline and partitioned operation.

use alloc::collections::BTreeSet;

use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, verify};

use crate::codec::{Reader, put_bytes, put_str, put_u64};
use crate::did::DidKey;
use crate::error::AuthError;
use crate::time::TimeConfidence;
use crate::token::TokenId;

/// Domain separator for revocation bundle signatures.
const REVOCATION_DOMAIN: &[u8] = b"quantlinks.revocation.bundle.v1";
/// Maximum accepted age of a revocation bundle before it is stale (90 days).
pub const MAX_REVOCATION_BUNDLE_AGE_SECS: u64 = 90 * 24 * 60 * 60;

/// A signed revocation epoch bundle carrying revoked token IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationBundle {
    /// Monotonic revocation epoch.
    epoch: u64,
    /// Time the bundle was issued (Unix seconds).
    issued_at: u64,
    /// Revoked token identifiers, sorted and deduplicated.
    revoked: Vec<TokenId>,
    /// Authority that signed the bundle.
    issuer: DidKey,
    /// Authority signature over the canonical payload.
    signature: Signature,
}

impl RevocationBundle {
    /// Issues a signed revocation bundle.
    ///
    /// # Errors
    ///
    /// Returns an error if `epoch`/`issued_at` are zero, or signing fails.
    pub fn issue(
        issuer_key: &SignatureKeyPair,
        epoch: u64,
        issued_at: u64,
        mut revoked: Vec<TokenId>,
    ) -> Result<Self, AuthError> {
        if epoch == 0 {
            return Err(AuthError::InvalidEncoding(
                "revocation epoch must be positive",
            ));
        }
        if issued_at == 0 {
            return Err(AuthError::InvalidEncoding("issued_at must be positive"));
        }
        let issuer = DidKey::from_verifying_key(issuer_key.public_key().clone());
        revoked.sort_unstable();
        revoked.dedup();
        let payload = revocation_payload(epoch, issued_at, &revoked, &issuer)?;
        let signature = net_crypto::sign(issuer_key.secret_key(), &payload)
            .map_err(|_| AuthError::CryptographicFailure)?;
        Ok(Self {
            epoch,
            issued_at,
            revoked,
            issuer,
            signature,
        })
    }

    /// Returns the revocation epoch.
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Returns the issue time.
    #[must_use]
    pub const fn issued_at(&self) -> u64 {
        self.issued_at
    }

    /// Returns the revoked token IDs.
    #[must_use]
    pub fn revoked(&self) -> &[TokenId] {
        &self.revoked
    }

    /// Returns the authority that signed this bundle.
    #[must_use]
    pub const fn issuer(&self) -> &DidKey {
        &self.issuer
    }

    /// Verifies the issuer signature over the bundle.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidSignature`] if verification fails.
    pub fn verify(&self) -> Result<(), AuthError> {
        let payload = revocation_payload(self.epoch, self.issued_at, &self.revoked, &self.issuer)?;
        verify(self.issuer.verifying_key(), &payload, &self.signature)
            .map_err(|_| AuthError::InvalidSignature)
    }

    /// Verifies the bundle lease against injected time confidence.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::RevocationLeaseInvalid`] if issued in the future or
    /// older than [`MAX_REVOCATION_BUNDLE_AGE_SECS`].
    pub const fn check_time(&self, time: &TimeConfidence) -> Result<(), AuthError> {
        if self.issued_at > time.latest() {
            return Err(AuthError::RevocationLeaseInvalid("bundle issued in future"));
        }
        let stale_floor = time
            .earliest()
            .saturating_sub(MAX_REVOCATION_BUNDLE_AGE_SECS);
        if self.issued_at < stale_floor {
            return Err(AuthError::RevocationLeaseInvalid("bundle is stale"));
        }
        Ok(())
    }

    /// Encodes the bundle canonically.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, AuthError> {
        let mut out = Vec::new();
        out.push(1);
        put_u64(&mut out, self.epoch);
        put_u64(&mut out, self.issued_at);
        let count = u32::try_from(self.revoked.len())
            .map_err(|_| AuthError::InvalidEncoding("too many revocations"))?;
        out.extend_from_slice(&count.to_be_bytes());
        for id in &self.revoked {
            out.extend_from_slice(id.as_bytes());
        }
        put_str(&mut out, &self.issuer.to_did_string())?;
        put_bytes(&mut out, self.signature.as_bytes())?;
        Ok(out)
    }

    /// Decodes and structurally validates a revocation bundle.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, AuthError> {
        let mut reader = Reader::new(bytes);
        if reader.u8()? != 1 {
            return Err(AuthError::InvalidEncoding(
                "unsupported revocation bundle version",
            ));
        }
        let epoch = reader.u64()?;
        let issued_at = reader.u64()?;
        let count = usize::try_from(reader.u32()?)
            .map_err(|_| AuthError::InvalidEncoding("revocation count overflow"))?;
        if count > 65_536 {
            return Err(AuthError::InvalidEncoding("too many revocations"));
        }
        let mut revoked = Vec::with_capacity(count);
        for _ in 0..count {
            let raw: [u8; 48] = reader
                .take(48)?
                .try_into()
                .map_err(|_| AuthError::InvalidEncoding("truncated token id"))?;
            revoked.push(TokenId::from_bytes(raw));
        }
        let issuer = DidKey::parse(&reader.string()?)?;
        let signature = Signature::from_bytes(&reader.bytes()?)
            .map_err(|_| AuthError::InvalidEncoding("invalid signature encoding"))?;
        reader.finish()?;
        Ok(Self {
            epoch,
            issued_at,
            revoked,
            issuer,
            signature,
        })
    }
}

/// Builds the signed payload for a revocation bundle.
fn revocation_payload(
    epoch: u64,
    issued_at: u64,
    revoked: &[TokenId],
    issuer: &DidKey,
) -> Result<Vec<u8>, AuthError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(REVOCATION_DOMAIN);
    put_u64(&mut payload, epoch);
    put_u64(&mut payload, issued_at);
    put_str(&mut payload, &issuer.to_did_string())?;
    let count = u32::try_from(revoked.len())
        .map_err(|_| AuthError::InvalidEncoding("too many revocations"))?;
    payload.extend_from_slice(&count.to_be_bytes());
    for id in revoked {
        payload.extend_from_slice(id.as_bytes());
    }
    Ok(payload)
}

/// Active revocation state with monotonic epoch tracking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RevocationState {
    /// Highest applied revocation epoch.
    epoch: u64,
    /// Revoked token identifiers from the latest epoch.
    revoked: BTreeSet<TokenId>,
}

impl RevocationState {
    /// Creates an empty revocation state at epoch zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current revocation epoch.
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Applies a signed revocation bundle from a trusted issuer.
    ///
    /// # Errors
    ///
    /// Rejects untrusted issuers, invalid signatures, stale/future bundles, and
    /// epochs that are not strictly newer than the current epoch.
    pub fn apply_bundle(
        &mut self,
        bundle: &RevocationBundle,
        trusted_issuer: &DidKey,
        time: &TimeConfidence,
    ) -> Result<(), AuthError> {
        if bundle.issuer != *trusted_issuer {
            return Err(AuthError::UntrustedRevocationIssuer);
        }
        bundle.verify()?;
        bundle.check_time(time)?;
        if bundle.epoch <= self.epoch {
            return Err(AuthError::RevocationReplay);
        }
        self.epoch = bundle.epoch;
        self.revoked = bundle.revoked.iter().copied().collect();
        Ok(())
    }

    /// Returns whether a token ID is revoked.
    #[must_use]
    pub fn is_revoked(&self, id: &TokenId) -> bool {
        self.revoked.contains(id)
    }
}

/// Computes a token ID helper used by revocation tests and callers.
///
/// # Errors
///
/// Returns an error if the input cannot be hashed.
pub fn token_id_from_bytes(bytes: &[u8]) -> Result<TokenId, AuthError> {
    let digest = sha384(bytes).map_err(|_| AuthError::CryptographicFailure)?;
    Ok(TokenId::from_bytes(digest))
}
