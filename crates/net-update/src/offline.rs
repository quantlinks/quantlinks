// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Offline release-signing tool interface.
//!
//! One-time LMS/XMSS key indices and HSM/offline key custody live in the
//! external [`OfflineManifestSigner`] implementation. The daemon never stores,
//! advances, or imports stateful signing key state; it only verifies signed
//! manifests against pinned public keys.

use crate::error::UpdateError;
use crate::manifest::{ReleaseManifest, SignedReleaseManifest, StatefulSignature};
use crate::signature::StatefulScheme;

/// External offline/HSM signing interface.
///
/// Implementations are expected to keep one-time key indices in HSM/offline
/// storage and advance them atomically with each signature. The returned
/// manifest contains only public signatures, never secret key state.
pub trait OfflineManifestSigner {
    /// Returns the stateful scheme owned by the offline signer.
    fn stateful_scheme(&self) -> StatefulScheme;
    /// Signs canonical manifest bytes with the offline ML-DSA-87 key.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::OfflineSigner`] on HSM/offline signing failure.
    fn sign_ml_dsa(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError>;
    /// Signs canonical manifest bytes with the stateful LMS/XMSS key,
    /// consuming exactly one one-time key index externally.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::OfflineSigner`] on HSM/offline signing failure
    /// or key exhaustion.
    fn sign_stateful(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError>;
}

/// Produces a signed release manifest using an external offline signer.
///
/// # Errors
///
/// Returns manifest validation, canonicalization, or offline-signer errors.
pub fn sign_manifest_offline(
    manifest: ReleaseManifest,
    signer: &mut dyn OfflineManifestSigner,
) -> Result<SignedReleaseManifest, UpdateError> {
    manifest.validate()?;
    let payload = manifest.encode_signing_bytes()?;
    let ml_dsa_signature = signer.sign_ml_dsa(&payload)?;
    let stateful_signature = signer.sign_stateful(&payload)?;
    Ok(SignedReleaseManifest {
        manifest,
        ml_dsa_signature,
        stateful: StatefulSignature {
            scheme: signer.stateful_scheme(),
            signature: stateful_signature,
        },
    })
}
