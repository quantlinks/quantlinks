// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Canonical release manifests, channels, ML-DSA-87 + stateful signatures, and
//! trust roots.

use alloc::string::String;
use alloc::vec::Vec;

use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};
use serde::{Deserialize, Serialize};

use crate::error::UpdateError;
use crate::signature::{StatefulScheme, verify_stateful_signature};

/// Current release manifest schema version.
pub const RELEASE_MANIFEST_VERSION: u32 = 1;
/// SHA-384 digest length.
pub const DIGEST_LEN: usize = 48;
/// Domain separator for manifest signatures.
const MANIFEST_SIGNING_DOMAIN: &[u8] = b"quantlinks.update.manifest.v1\n";

/// Supported release channels.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    /// Stable production releases.
    Stable,
    /// Beta releases.
    Beta,
    /// Nightly/development builds.
    Nightly,
}

impl UpdateChannel {
    /// Returns the stable channel name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Nightly => "nightly",
        }
    }
}

/// Delta descriptor binding a delta to its installed base and target full release.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeltaDescriptor {
    /// SHA-384 of the installed full release base.
    pub base_full_release_hash: Vec<u8>,
    /// SHA-384 of the delta instruction/artifact payload.
    pub delta_sha384: Vec<u8>,
    /// SHA-384 of the reconstructed full target release.
    pub target_full_release_hash: Vec<u8>,
}

impl DeltaDescriptor {
    /// Creates a delta descriptor.
    #[must_use]
    pub const fn new(
        base_full_release_hash: Vec<u8>,
        delta_sha384: Vec<u8>,
        target_full_release_hash: Vec<u8>,
    ) -> Self {
        Self {
            base_full_release_hash,
            delta_sha384,
            target_full_release_hash,
        }
    }
}

/// Signed release manifest contents.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseManifest {
    /// Manifest schema version.
    pub schema_version: u32,
    /// Operator-visible release identifier.
    pub release_id: String,
    /// Monotonic anti-rollback release counter.
    pub counter: u64,
    /// Release channel.
    pub channel: UpdateChannel,
    /// SHA-384 digest of the downloadable artifact (full artifact or delta payload).
    pub artifact_sha384: Vec<u8>,
    /// SHA-384 hash identifying the complete release payload.
    pub full_release_hash: Vec<u8>,
    /// Optional delta descriptor.
    pub delta: Option<DeltaDescriptor>,
    /// Optional `CycloneDX` SBOM digest attached by the SBOM hook.
    pub sbom_sha384: Option<Vec<u8>>,
}

impl ReleaseManifest {
    /// Builds a validated full-release manifest.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::InvalidManifest`] for invalid fields/digests.
    pub fn new_full(
        release_id: &str,
        counter: u64,
        channel: UpdateChannel,
        artifact_sha384: Vec<u8>,
        sbom_sha384: Option<Vec<u8>>,
    ) -> Result<Self, UpdateError> {
        let manifest = Self {
            schema_version: RELEASE_MANIFEST_VERSION,
            release_id: String::from(release_id),
            counter,
            channel,
            artifact_sha384: artifact_sha384.clone(),
            full_release_hash: artifact_sha384,
            delta: None,
            sbom_sha384,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Builds a validated delta-release manifest.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::InvalidManifest`] or [`UpdateError::DeltaMismatch`]
    /// for invalid fields/digests.
    #[allow(
        clippy::too_many_arguments,
        reason = "delta manifest constructor mirrors manifest fields"
    )]
    pub fn new_delta(
        release_id: &str,
        counter: u64,
        channel: UpdateChannel,
        delta_sha384: Vec<u8>,
        base_full_release_hash: Vec<u8>,
        target_full_release_hash: Vec<u8>,
        sbom_sha384: Option<Vec<u8>>,
    ) -> Result<Self, UpdateError> {
        let manifest = Self {
            schema_version: RELEASE_MANIFEST_VERSION,
            release_id: String::from(release_id),
            counter,
            channel,
            artifact_sha384: delta_sha384.clone(),
            full_release_hash: target_full_release_hash.clone(),
            delta: Some(DeltaDescriptor::new(
                base_full_release_hash,
                delta_sha384,
                target_full_release_hash,
            )),
            sbom_sha384,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validates structural invariants and digest lengths.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::InvalidManifest`] when invalid.
    pub fn validate(&self) -> Result<(), UpdateError> {
        if self.schema_version != RELEASE_MANIFEST_VERSION {
            return Err(UpdateError::InvalidManifest(String::from(
                "unsupported manifest schema version",
            )));
        }
        if self.release_id.is_empty()
            || self.release_id.len() > 128
            || self
                .release_id
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(UpdateError::InvalidManifest(String::from(
                "release_id must be 1-128 non-whitespace printable chars",
            )));
        }
        validate_digest(&self.artifact_sha384, "artifact_sha384")?;
        validate_digest(&self.full_release_hash, "full_release_hash")?;
        if let Some(sbom) = &self.sbom_sha384 {
            validate_digest(sbom, "sbom_sha384")?;
        }
        if let Some(delta) = &self.delta {
            validate_digest(
                &delta.base_full_release_hash,
                "delta.base_full_release_hash",
            )?;
            validate_digest(&delta.delta_sha384, "delta.delta_sha384")?;
            validate_digest(
                &delta.target_full_release_hash,
                "delta.target_full_release_hash",
            )?;
            if delta.target_full_release_hash != self.full_release_hash {
                return Err(UpdateError::DeltaMismatch(String::from(
                    "delta target full-release hash does not match manifest full_release_hash",
                )));
            }
        } else if self.full_release_hash != self.artifact_sha384 {
            return Err(UpdateError::InvalidManifest(String::from(
                "full release hash must equal artifact hash for full releases",
            )));
        }
        Ok(())
    }

    /// Returns canonical bytes covered by release signatures.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Serialization`] if serialization fails.
    pub fn signing_bytes(&self) -> Result<Vec<u8>, UpdateError> {
        self.validate()?;
        self.encode_signing_bytes()
    }

    /// Serializes canonical signing bytes after validation has passed.
    pub(crate) fn encode_signing_bytes(&self) -> Result<Vec<u8>, UpdateError> {
        let body = serde_json::to_vec(self)
            .map_err(|error| UpdateError::Serialization(error.to_string()))?;
        let mut payload =
            Vec::with_capacity(MANIFEST_SIGNING_DOMAIN.len().saturating_add(body.len()));
        payload.extend_from_slice(MANIFEST_SIGNING_DOMAIN);
        payload.extend_from_slice(&body);
        Ok(payload)
    }
}

/// Stateful signature carried alongside ML-DSA-87.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatefulSignature {
    /// Scheme used.
    pub scheme: StatefulScheme,
    /// Raw signature bytes.
    pub signature: Vec<u8>,
}

impl StatefulSignature {
    /// Creates a stateful signature envelope.
    #[must_use]
    pub const fn new(scheme: StatefulScheme, signature: Vec<u8>) -> Self {
        Self { scheme, signature }
    }
}

/// Release manifest signed by both ML-DSA-87 and a stateful LMS/XMSS key.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedReleaseManifest {
    /// Signed manifest contents.
    pub manifest: ReleaseManifest,
    /// ML-DSA-87 signature over canonical manifest bytes.
    pub ml_dsa_signature: Vec<u8>,
    /// Stateful LMS/XMSS signature over the same canonical manifest bytes.
    pub stateful: StatefulSignature,
}

impl SignedReleaseManifest {
    /// Creates a signed manifest envelope.
    #[must_use]
    pub const fn new(
        manifest: ReleaseManifest,
        ml_dsa_signature: Vec<u8>,
        stateful: StatefulSignature,
    ) -> Self {
        Self {
            manifest,
            ml_dsa_signature,
            stateful,
        }
    }
}

/// Trusted release verification keys pinned by the node/operator.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseTrustRoot {
    /// ML-DSA-87 verifying key encoded bytes.
    pub ml_dsa_public_key: Vec<u8>,
    /// Optional LMS/HSS public key.
    pub lms_public_key: Option<Vec<u8>>,
    /// Optional XMSS-SHA2_10_256 public key.
    pub xmss_public_key: Option<Vec<u8>>,
}

impl ReleaseTrustRoot {
    /// Creates a trust root with ML-DSA-87 key and optional stateful keys.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::InvalidSignature`] for malformed ML-DSA key bytes.
    pub fn new(
        ml_dsa_public_key: Vec<u8>,
        lms_public_key: Option<Vec<u8>>,
        xmss_public_key: Option<Vec<u8>>,
    ) -> Result<Self, UpdateError> {
        let _parsed = VerifyingKey::from_bytes(&ml_dsa_public_key).map_err(|_error| {
            UpdateError::InvalidSignature(String::from("invalid ML-DSA-87 public key"))
        })?;
        Ok(Self {
            ml_dsa_public_key,
            lms_public_key,
            xmss_public_key,
        })
    }

    /// Returns pinned key for a stateful scheme.
    #[must_use]
    pub fn stateful_key(&self, scheme: StatefulScheme) -> Option<&[u8]> {
        match scheme {
            StatefulScheme::LmsSha256 => self.lms_public_key.as_deref(),
            StatefulScheme::XmssSha256H10 => self.xmss_public_key.as_deref(),
        }
    }
}

/// Signs canonical manifest bytes with ML-DSA-87 for offline tooling/tests.
///
/// # Errors
///
/// Returns [`UpdateError::InvalidManifest`] or [`UpdateError::Crypto`].
pub fn sign_manifest_ml_dsa(
    manifest: &ReleaseManifest,
    key: &SignatureKeyPair,
) -> Result<Vec<u8>, UpdateError> {
    let payload = manifest.signing_bytes()?;
    let signature = sign(key.secret_key(), &payload)
        .map_err(|_error| UpdateError::Crypto(String::from("ML-DSA-87 signing failed")))?;
    Ok(signature.as_bytes().to_vec())
}

/// Verifies ML-DSA-87 and stateful signatures over a release manifest.
///
/// # Errors
///
/// Returns [`UpdateError::InvalidSignature`] for malformed keys/signatures or
/// failed verification.
pub fn verify_signed_manifest(
    signed: &SignedReleaseManifest,
    trust_root: &ReleaseTrustRoot,
) -> Result<(), UpdateError> {
    signed.manifest.validate()?;
    let payload = signed.manifest.encode_signing_bytes()?;
    let verifying_key =
        VerifyingKey::from_bytes(&trust_root.ml_dsa_public_key).map_err(|_error| {
            UpdateError::InvalidSignature(String::from("invalid ML-DSA-87 public key"))
        })?;
    let ml_signature = Signature::from_bytes(&signed.ml_dsa_signature).map_err(|_error| {
        UpdateError::InvalidSignature(String::from("invalid ML-DSA-87 signature encoding"))
    })?;
    verify(&verifying_key, &payload, &ml_signature).map_err(|_error| {
        UpdateError::InvalidSignature(String::from("ML-DSA-87 verification failed"))
    })?;
    let stateful_key = trust_root
        .stateful_key(signed.stateful.scheme)
        .ok_or_else(|| {
            UpdateError::InvalidSignature(String::from("no trusted key for stateful scheme"))
        })?;
    verify_stateful_signature(
        signed.stateful.scheme,
        stateful_key,
        &payload,
        &signed.stateful.signature,
    )
}

/// Validates a SHA-384 digest field.
fn validate_digest(digest: &[u8], field: &'static str) -> Result<(), UpdateError> {
    if digest.len() != DIGEST_LEN {
        return Err(UpdateError::InvalidManifest(alloc::format!(
            "{field} must be {DIGEST_LEN} bytes"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        reason = "manifest tests use fixed digests and direct vector assertions"
    )]

    use super::*;

    #[test]
    fn signing_bytes_are_domain_prefixed_canonical_json() {
        let artifact_sha384 = alloc::vec![0x11_u8; DIGEST_LEN];
        let manifest =
            ReleaseManifest::new_full("v1.2.3", 7, UpdateChannel::Stable, artifact_sha384, None)
                .unwrap();
        let body = serde_json::to_vec(&manifest).unwrap();
        let mut expected = MANIFEST_SIGNING_DOMAIN.to_vec();
        expected.extend_from_slice(&body);
        assert_eq!(manifest.signing_bytes().unwrap(), expected);
        assert_eq!(manifest.encode_signing_bytes().unwrap(), expected);

        let mut invalid = manifest;
        invalid.release_id.clear();
        assert!(matches!(
            invalid.signing_bytes(),
            Err(UpdateError::InvalidManifest(_))
        ));
    }

    #[test]
    fn verification_validates_manifest_before_keys_or_signatures() {
        let artifact_sha384 = alloc::vec![0x22_u8; DIGEST_LEN];
        let mut manifest =
            ReleaseManifest::new_full("v1.2.4", 8, UpdateChannel::Beta, artifact_sha384, None)
                .unwrap();
        manifest.schema_version = RELEASE_MANIFEST_VERSION.saturating_add(1);
        let signed = SignedReleaseManifest::new(
            manifest,
            Vec::new(),
            StatefulSignature::new(StatefulScheme::XmssSha256H10, Vec::new()),
        );
        let root = ReleaseTrustRoot {
            ml_dsa_public_key: Vec::new(),
            lms_public_key: None,
            xmss_public_key: None,
        };
        assert!(matches!(
            verify_signed_manifest(&signed, &root),
            Err(UpdateError::InvalidManifest(_))
        ));
    }
}
