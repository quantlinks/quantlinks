// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Stateful release-signature adapters (LMS/HSS and XMSS) for NIST SP 800-208
//! software release signing. Runtime session cryptography remains on the
//! Suite v1 KEM/signature provider boundary.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::panic::AssertUnwindSafe;

/// Error returned by stateful release-signature adapters.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseSignatureError {
    /// Invalid public key, seed, or signature encoding.
    InvalidEncoding(String),
    /// Signature verification failed.
    InvalidSignature,
    /// Stateful key generation or signing failed (including exhaustion).
    SigningFailed(String),
}

impl fmt::Display for ReleaseSignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => write!(f, "invalid release key/signature: {reason}"),
            Self::InvalidSignature => f.write_str("release signature verification failed"),
            Self::SigningFailed(reason) => write!(f, "release signing failed: {reason}"),
        }
    }
}

impl core::error::Error for ReleaseSignatureError {}

/// Verifies an LMS/HSS SHA-256 signature (RFC 8554 / NIST SP 800-208).
///
/// # Errors
///
/// Returns [`ReleaseSignatureError::InvalidSignature`] for malformed keys or
/// signatures or failed verification. Malformed inputs are contained so a
/// verifier panic cannot escape into the control plane.
pub fn verify_lms_sha256(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), ReleaseSignatureError> {
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        hbs_lms::verify::<hbs_lms::Sha256_256>(message, signature, public_key)
    }));
    match outcome {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_error)) => Err(ReleaseSignatureError::InvalidSignature),
        Err(_panic) => Err(ReleaseSignatureError::InvalidSignature),
    }
}

/// Verifies an XMSS-SHA2_10_256 detached signature (RFC 8391 / NIST SP 800-208).
///
/// # Errors
///
/// Returns [`ReleaseSignatureError::InvalidEncoding`] for malformed keys or
/// signatures and [`ReleaseSignatureError::InvalidSignature`] on mismatch.
pub fn verify_xmss_sha256_h10(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), ReleaseSignatureError> {
    type Params = pq_xmss::XmssSha2_256<pq_xmss::H10>;
    let key = pq_xmss::VerifyingKey::<Params>::try_from(public_key)
        .map_err(|_| ReleaseSignatureError::InvalidEncoding(String::from("XMSS public key")))?;
    let sig = pq_xmss::DetachedSignature::<Params>::try_from(signature)
        .map_err(|_| ReleaseSignatureError::InvalidEncoding(String::from("XMSS signature")))?;
    key.verify_detached(&sig, message)
        .map_err(|_| ReleaseSignatureError::InvalidSignature)
}

/// Stateful XMSS-SHA2_10_256 keypair adapter for offline release-signing tools.
///
/// The wrapper is intentionally redacted from `Debug` and does not serialize
/// key state; offline tools own persistence and atomic index advancement.
pub struct XmssSha256H10KeyPair {
    /// Underlying stateful keypair.
    inner: pq_xmss::KeyPair<pq_xmss::XmssSha2_256<pq_xmss::H10>>,
}

impl fmt::Debug for XmssSha256H10KeyPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XmssSha256H10KeyPair")
            .field("parameter_set", &"XMSS-SHA2_10_256")
            .field("key_state", &"[redacted]")
            .finish()
    }
}

impl XmssSha256H10KeyPair {
    /// Creates an offline XMSS keypair from a 96-byte seed (`SK_SEED ||
    /// SK_PRF || PUB_SEED`).
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseSignatureError::SigningFailed`] for malformed seeds or
    /// backend failure.
    pub fn from_seed(seed: &[u8]) -> Result<Self, ReleaseSignatureError> {
        let inner = pq_xmss::KeyPair::<pq_xmss::XmssSha2_256<pq_xmss::H10>>::from_seed(seed)
            .map_err(|_error| ReleaseSignatureError::SigningFailed(String::from("XMSS keygen")))?;
        Ok(Self { inner })
    }

    /// Returns the encoded XMSS public key bytes.
    #[must_use]
    pub fn verifying_key_bytes(&self) -> Vec<u8> {
        self.inner.verifying_key().as_ref().to_vec()
    }

    /// Signs `message`, advancing the one-time leaf index.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseSignatureError::SigningFailed`] if the key is
    /// exhausted or signing fails.
    pub fn sign_detached(&mut self, message: &[u8]) -> Result<Vec<u8>, ReleaseSignatureError> {
        self.inner
            .signing_key()
            .sign_detached(message)
            .map(|signature| signature.as_ref().to_vec())
            .map_err(|_error| ReleaseSignatureError::SigningFailed(String::from("XMSS signing")))
    }
}
