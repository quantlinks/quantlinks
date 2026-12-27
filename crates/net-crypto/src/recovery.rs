// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shamir recovery shares and signed recovery-principal policies.

use core::fmt;

use zeroize::Zeroizing;

use crate::error::Error;
use crate::identity::{sign, verify};
use crate::provider::{Signature, SignatureKeyPair, VerifyingKey};

/// Domain separator for signed recovery policies.
const RECOVERY_DOMAIN: &[u8] = b"quantlinks.recovery.policy.v1";

/// Multiplies two elements in GF(2^8) with the AES reduction polynomial.
fn gf_mul(mut left: u8, mut right: u8) -> u8 {
    let mut product = 0_u8;
    for _ in 0..8 {
        if right & 1 != 0 {
            product ^= left;
        }
        let high = left & 0x80;
        left = left.wrapping_shl(1);
        if high != 0 {
            left ^= 0x1b;
        }
        right = right.wrapping_shr(1);
    }
    product
}

/// Multiplicative inverse in GF(2^8); returns zero for zero input.
fn gf_inv(value: u8) -> u8 {
    if value == 0 {
        return 0;
    }
    let mut result = 1_u8;
    let mut base = value;
    let mut exponent = 254_u8;
    while exponent != 0 {
        if exponent & 1 != 0 {
            result = gf_mul(result, base);
        }
        base = gf_mul(base, base);
        exponent = exponent.wrapping_shr(1);
    }
    result
}

/// Evaluates a polynomial with the given coefficients at `x` using Horner's rule.
fn evaluate(coefficients: &[u8], x: u8) -> u8 {
    let mut value = 0_u8;
    for coefficient in coefficients.iter().rev() {
        value = gf_mul(value, x) ^ *coefficient;
    }
    value
}

/// Fills a vector with cryptographically secure random bytes.
fn random_bytes(length: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = vec![0_u8; length];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| Error::CryptographicFailure)?;
    Ok(bytes)
}

/// A single Shamir share. The share payload is zeroized on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct ShamirShare {
    /// Non-zero x-coordinate (share index).
    index: u8,
    /// Share payload bytes.
    y: Zeroizing<Vec<u8>>,
}

impl ShamirShare {
    /// Constructs a share from an index and payload.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecovery`] if the index is zero or payload empty.
    pub fn new(index: u8, payload: &[u8]) -> Result<Self, Error> {
        if index == 0 {
            return Err(Error::InvalidRecovery("share index must be non-zero"));
        }
        if payload.is_empty() {
            return Err(Error::InvalidRecovery("share payload must not be empty"));
        }
        Ok(Self {
            index,
            y: Zeroizing::new(payload.to_vec()),
        })
    }

    /// Returns the non-zero x-coordinate.
    #[must_use]
    pub const fn index(&self) -> u8 {
        self.index
    }

    /// Borrows the share payload.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.y.as_slice()
    }
}

impl fmt::Debug for ShamirShare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShamirShare")
            .field("index", &self.index)
            .field("y", &"[redacted]")
            .finish()
    }
}

/// Splits `secret` into `share_count` Shamir shares with threshold `threshold`.
///
/// # Errors
///
/// Returns [`Error::InvalidRecovery`] for invalid thresholds/counts or an
/// empty secret, or [`Error::CryptographicFailure`] if randomness fails.
pub fn split_secret(
    secret: &[u8],
    threshold: u8,
    share_count: u8,
) -> Result<Vec<ShamirShare>, Error> {
    if secret.is_empty() {
        return Err(Error::InvalidRecovery("secret must not be empty"));
    }
    if threshold < 2 {
        return Err(Error::InvalidRecovery("threshold must be at least 2"));
    }
    if share_count < threshold {
        return Err(Error::InvalidRecovery(
            "share count must be at least threshold",
        ));
    }
    let available_indices = share_count;
    if available_indices == 0 {
        return Err(Error::InvalidRecovery("share count must be non-zero"));
    }
    let coefficient_count = usize::from(threshold).saturating_sub(1);
    let share_total = usize::from(share_count);
    let zero_payload = vec![0_u8; secret.len()];
    let mut shares: Vec<ShamirShare> = (1..=share_count)
        .map(|index| ShamirShare::new(index, &zero_payload))
        .collect::<Result<Vec<_>, _>>()?;
    for (position, secret_byte) in secret.iter().copied().enumerate() {
        let mut coefficients = Zeroizing::new(Vec::with_capacity(usize::from(threshold)));
        coefficients.push(secret_byte);
        coefficients.extend(random_bytes(coefficient_count)?);
        for share_number in 1..=share_total {
            let x = u8::try_from(share_number)
                .map_err(|_| Error::InvalidRecovery("invalid share index"))?;
            let value = evaluate(&coefficients, x);
            if let Some(share) = shares.get_mut(share_number.saturating_sub(1))
                && let Some(slot) = share.y.get_mut(position)
            {
                *slot = value;
            }
        }
    }
    Ok(shares)
}

/// Reconstructs a secret from at least `threshold` distinct Shamir shares.
///
/// # Errors
///
/// Returns [`Error::InvalidRecovery`] if shares are insufficient, duplicated,
/// or have inconsistent lengths.
pub fn combine_shares(shares: &[ShamirShare], threshold: u8) -> Result<Zeroizing<Vec<u8>>, Error> {
    if threshold < 2 {
        return Err(Error::InvalidRecovery("threshold must be at least 2"));
    }
    if shares.len() < usize::from(threshold) {
        return Err(Error::InvalidRecovery("not enough shares for threshold"));
    }
    let secret_len = shares
        .first()
        .map(ShamirShare::as_bytes)
        .map(<[u8]>::len)
        .ok_or(Error::InvalidRecovery("no shares provided"))?;
    if secret_len == 0 {
        return Err(Error::InvalidRecovery("share payload must not be empty"));
    }
    for (i, share) in shares.iter().enumerate() {
        if share.index() == 0 || share.as_bytes().len() != secret_len {
            return Err(Error::InvalidRecovery("inconsistent share"));
        }
        for other in shares.iter().skip(i.saturating_add(1)) {
            if other.index() == share.index() {
                return Err(Error::InvalidRecovery("duplicate share index"));
            }
        }
    }
    let mut secret = Zeroizing::new(vec![0_u8; secret_len]);
    for position in 0..secret_len {
        let mut accumulator = 0_u8;
        for (j, share_j) in shares.iter().enumerate() {
            let xj = share_j.index();
            let yj = *share_j
                .as_bytes()
                .get(position)
                .ok_or(Error::InvalidRecovery("inconsistent share"))?;
            if yj == 0 {
                continue;
            }
            let mut basis = 1_u8;
            for (m, share_m) in shares.iter().enumerate() {
                if m == j {
                    continue;
                }
                let xm = share_m.index();
                let denominator = xm ^ xj;
                if denominator == 0 {
                    return Err(Error::InvalidRecovery("duplicate share index"));
                }
                basis = gf_mul(basis, gf_mul(xm, gf_inv(denominator)));
            }
            accumulator ^= gf_mul(yj, basis);
        }
        if let Some(slot) = secret.get_mut(position) {
            *slot = accumulator;
        }
    }
    Ok(secret)
}

/// Policy delegating recovery authority to a named recovery principal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryPolicy {
    /// Named recovery principal public key.
    recovery_principal: VerifyingKey,
    /// Required share threshold.
    threshold: u8,
    /// Total number of shares.
    total_shares: u8,
}

impl RecoveryPolicy {
    /// Creates a recovery policy.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecovery`] if the threshold/count are invalid.
    pub fn new(
        recovery_principal: VerifyingKey,
        threshold: u8,
        total_shares: u8,
    ) -> Result<Self, Error> {
        if threshold < 2 {
            return Err(Error::InvalidRecovery("threshold must be at least 2"));
        }
        if total_shares < threshold {
            return Err(Error::InvalidRecovery(
                "share count must be at least threshold",
            ));
        }
        Ok(Self {
            recovery_principal,
            threshold,
            total_shares,
        })
    }

    /// Returns the named recovery principal.
    #[must_use]
    pub const fn recovery_principal(&self) -> &VerifyingKey {
        &self.recovery_principal
    }

    /// Returns the required share threshold.
    #[must_use]
    pub const fn threshold(&self) -> u8 {
        self.threshold
    }

    /// Returns the total number of shares.
    #[must_use]
    pub const fn total_shares(&self) -> u8 {
        self.total_shares
    }
}

/// Builds the signed payload for a recovery policy.
fn recovery_payload(policy: &RecoveryPolicy) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(RECOVERY_DOMAIN);
    payload.extend_from_slice(policy.recovery_principal.as_bytes());
    payload.push(policy.threshold);
    payload.push(policy.total_shares);
    payload
}

/// A recovery policy signed by the identity root key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedRecoveryPolicy {
    /// Recovery policy being signed.
    policy: RecoveryPolicy,
    /// Identity root signature over the policy payload.
    signature: Signature,
}

impl SignedRecoveryPolicy {
    /// Signs a recovery policy with the identity root key.
    ///
    /// # Errors
    ///
    /// Returns an error if signing fails.
    pub fn issue(identity: &SignatureKeyPair, policy: RecoveryPolicy) -> Result<Self, Error> {
        let payload = recovery_payload(&policy);
        let signature = sign(identity.secret_key(), &payload)?;
        Ok(Self { policy, signature })
    }

    /// Returns the signed policy.
    #[must_use]
    pub const fn policy(&self) -> &RecoveryPolicy {
        &self.policy
    }

    /// Verifies the policy signature against an identity root key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if the signature is invalid.
    pub fn verify(&self, identity_root: &VerifyingKey) -> Result<(), Error> {
        verify(
            identity_root,
            &recovery_payload(&self.policy),
            &self.signature,
        )
    }
}
