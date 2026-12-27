// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! LMS and XMSS release-signature verification wrappers routed through
//! `net-crypto` so provider crates stay behind the cryptographic boundary.

use alloc::string::String;

use serde::{Deserialize, Serialize};

use crate::error::UpdateError;

/// Stateful hash-based release-signature scheme.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatefulScheme {
    /// LMS/HSS with SHA-256 (RFC 8554 / NIST SP 800-208).
    LmsSha256,
    /// XMSS with SHA-256, tree height 10 (RFC 8391 / NIST SP 800-208).
    XmssSha256H10,
}

impl StatefulScheme {
    /// Returns the stable scheme name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LmsSha256 => "lms_sha256",
            Self::XmssSha256H10 => "xmss_sha256_h10",
        }
    }
}

/// Verifies an LMS/HSS signature over `message` against a public key.
///
/// # Errors
///
/// Returns [`UpdateError::InvalidSignature`] if malformed or not valid.
pub fn verify_lms_signature(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    net_crypto::verify_lms_sha256(public_key, message, signature).map_err(|_error| {
        UpdateError::InvalidSignature(String::from("LMS/HSS verification failed"))
    })
}

/// Verifies an XMSS-SHA2_10_256 detached signature over `message`.
///
/// # Errors
///
/// Returns [`UpdateError::InvalidSignature`] if malformed or not valid.
pub fn verify_xmss_signature(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    net_crypto::verify_xmss_sha256_h10(public_key, message, signature)
        .map_err(|_error| UpdateError::InvalidSignature(String::from("XMSS verification failed")))
}

/// Dispatches stateful signature verification by scheme.
///
/// # Errors
///
/// Returns [`UpdateError::InvalidSignature`] for unsupported schemes or
/// failed verification.
pub fn verify_stateful_signature(
    scheme: StatefulScheme,
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    match scheme {
        StatefulScheme::LmsSha256 => verify_lms_signature(public_key, message, signature),
        StatefulScheme::XmssSha256H10 => verify_xmss_signature(public_key, message, signature),
    }
}
