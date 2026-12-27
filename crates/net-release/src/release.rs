// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Release manifest construction, external-signature assembly, trust-root
//! documents, verification, and CycloneDX SBOM generation from `cargo
//! metadata`.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_update::{
    OfflineManifestSigner, ReleaseManifest, ReleaseTrustRoot, SbomComponent, SbomDocument,
    SignedReleaseManifest, StatefulScheme, StatefulSignature, UpdateChannel, sign_manifest_offline,
    verify_sbom_attachment, verify_signed_manifest,
};
use serde::{Deserialize, Serialize};

use crate::error::ReleaseError;

/// Encodes bytes as lowercase hexadecimal.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes ASCII hexadecimal bytes.
///
/// # Errors
///
/// Returns [`ReleaseError::Encoding`] for odd length or non-hex characters.
pub fn hex_decode(text: &str) -> Result<Vec<u8>, ReleaseError> {
    let raw = text.trim().as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err(ReleaseError::Encoding(String::from(
            "hex input must have even length",
        )));
    }
    let mut out = Vec::with_capacity(raw.len().saturating_div(2));
    for pair in raw.chunks_exact(2) {
        let Some(first) = pair.first().copied() else {
            return Err(ReleaseError::Encoding(String::from("truncated hex input")));
        };
        let Some(second) = pair.get(1).copied() else {
            return Err(ReleaseError::Encoding(String::from("truncated hex input")));
        };
        let hi = hex_digit(first)?;
        let lo = hex_digit(second)?;
        out.push(hi.wrapping_shl(4) | lo);
    }
    Ok(out)
}

fn hex_digit(byte: u8) -> Result<u8, ReleaseError> {
    match byte {
        b'0'..=b'9' => Ok(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Ok(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Ok(byte.wrapping_sub(b'A').wrapping_add(10)),
        _other => Err(ReleaseError::Encoding(String::from(
            "invalid hexadecimal digit",
        ))),
    }
}

/// Computes the SHA-384 digest of bytes.
///
/// # Errors
///
/// Returns [`ReleaseError::Crypto`] when the backend fails.
pub fn sha384_bytes(bytes: &[u8]) -> Result<Vec<u8>, ReleaseError> {
    net_crypto::hash::sha384(bytes)
        .map(|digest| digest.to_vec())
        .map_err(|_error| ReleaseError::Crypto(String::from("SHA-384 digest failed")))
}

/// Computes the lowercase hex SHA-384 digest of bytes.
///
/// # Errors
///
/// Returns [`ReleaseError::Crypto`] when the backend fails.
pub fn sha384_hex(bytes: &[u8]) -> Result<String, ReleaseError> {
    sha384_bytes(bytes).map(|digest| hex_encode(&digest))
}

/// Parses a release channel name.
///
/// # Errors
///
/// Returns [`ReleaseError::Usage`] for unknown channels.
pub fn parse_channel(value: &str) -> Result<UpdateChannel, ReleaseError> {
    match value {
        "stable" => Ok(UpdateChannel::Stable),
        "beta" => Ok(UpdateChannel::Beta),
        "nightly" => Ok(UpdateChannel::Nightly),
        other => Err(ReleaseError::Usage(format!(
            "unknown release channel {other}; expected stable|beta|nightly"
        ))),
    }
}

/// Parses a stateful release-signature scheme name.
///
/// # Errors
///
/// Returns [`ReleaseError::Usage`] for unknown schemes.
pub fn parse_stateful_scheme(value: &str) -> Result<StatefulScheme, ReleaseError> {
    match value {
        "lms_sha256" | "lms" => Ok(StatefulScheme::LmsSha256),
        "xmss_sha256_h10" | "xmss" => Ok(StatefulScheme::XmssSha256H10),
        other => Err(ReleaseError::Usage(format!(
            "unknown stateful scheme {other}; expected lms_sha256|xmss_sha256_h10"
        ))),
    }
}

/// Generates a deterministic `CycloneDX` 1.5 SBOM from `cargo metadata --format-version 1`
/// JSON output.
///
/// # Errors
///
/// Returns [`ReleaseError::Serialization`] for malformed metadata or
/// [`ReleaseError::Validation`] when no packages are present.
pub fn sbom_from_cargo_metadata(metadata_json: &str) -> Result<SbomDocument, ReleaseError> {
    let metadata: serde_json::Value = serde_json::from_str(metadata_json)
        .map_err(|error| ReleaseError::Serialization(format!("cargo metadata JSON: {error}")))?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| ReleaseError::Validation(String::from("metadata has no packages array")))?;
    let mut components = Vec::new();
    for package in packages {
        let Some(name) = package.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(version) = package.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let license = package
            .get("license")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or("NOASSERTION");
        components.push(SbomComponent::new(name, version, license));
    }
    if components.is_empty() {
        return Err(ReleaseError::Validation(String::from(
            "cargo metadata contains no packages",
        )));
    }
    components
        .sort_by(|left, right| (&left.name, &left.version).cmp(&(&right.name, &right.version)));
    let mut seen = BTreeSet::new();
    components.retain(|component| {
        seen.insert((
            component.name.clone(),
            component.version.clone(),
            component
                .licenses
                .first()
                .map_or_else(String::new, |license| license.id.clone()),
        ))
    });
    Ok(SbomDocument::cyclone_dx(components)
        .with_metadata("quantlinks-net-release", env!("CARGO_PKG_VERSION")))
}

/// Builds an unsigned full-release manifest with an attached SBOM digest.
///
/// # Errors
///
/// Returns release/update/crypto errors for invalid metadata or digest failure.
pub fn build_manifest(
    artifact: &[u8],
    sbom: &SbomDocument,
    release_id: &str,
    counter: u64,
    channel: UpdateChannel,
) -> Result<ReleaseManifest, ReleaseError> {
    let artifact_digest = sha384_bytes(artifact)?;
    let sbom_digest = sbom.digest_sha384()?;
    let manifest = ReleaseManifest::new_full(
        release_id,
        counter,
        channel,
        artifact_digest,
        Some(sbom_digest),
    )?;
    manifest.validate()?;
    Ok(manifest)
}

/// Trust-root JSON document with lowercase-hex encoded public keys.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustRootDocument {
    /// ML-DSA-87 verifying key bytes as lowercase hex.
    pub ml_dsa_public_key_hex: String,
    /// Optional LMS/HSS verifying key bytes as lowercase hex.
    pub lms_public_key_hex: Option<String>,
    /// Optional XMSS-SHA2_10_256 verifying key bytes as lowercase hex.
    pub xmss_public_key_hex: Option<String>,
}

impl TrustRootDocument {
    /// Creates a trust-root document from lowercase hex public keys.
    #[must_use]
    pub fn new(
        ml_dsa_public_key_hex: String,
        lms_public_key_hex: Option<String>,
        xmss_public_key_hex: Option<String>,
    ) -> Self {
        Self {
            ml_dsa_public_key_hex,
            lms_public_key_hex,
            xmss_public_key_hex,
        }
    }

    /// Converts a trust root into a JSON-friendly document.
    #[must_use]
    pub fn from_root(root: &ReleaseTrustRoot) -> Self {
        Self {
            ml_dsa_public_key_hex: hex_encode(&root.ml_dsa_public_key),
            lms_public_key_hex: root.lms_public_key.as_ref().map(|key| hex_encode(key)),
            xmss_public_key_hex: root.xmss_public_key.as_ref().map(|key| hex_encode(key)),
        }
    }

    /// Parses and validates a trust root from a JSON-friendly document.
    ///
    /// # Errors
    ///
    /// Returns encoding or net-update validation errors.
    pub fn to_root(&self) -> Result<ReleaseTrustRoot, ReleaseError> {
        let ml_dsa = hex_decode(&self.ml_dsa_public_key_hex)?;
        let lms = match &self.lms_public_key_hex {
            Some(text) => Some(hex_decode(text)?),
            None => None,
        };
        let xmss = match &self.xmss_public_key_hex {
            Some(text) => Some(hex_decode(text)?),
            None => None,
        };
        Ok(ReleaseTrustRoot::new(ml_dsa, lms, xmss)?)
    }
}

/// Assembles an externally produced signature pair into a signed manifest.
/// The tooling never receives private key material; raw signatures come from
/// the offline signer/HSM.
///
/// # Errors
///
/// Returns manifest validation or optional trust-root verification errors.
pub fn assemble_signed_manifest(
    manifest: ReleaseManifest,
    ml_dsa_signature: Vec<u8>,
    stateful_scheme: StatefulScheme,
    stateful_signature: Vec<u8>,
    trust_root: Option<&ReleaseTrustRoot>,
) -> Result<SignedReleaseManifest, ReleaseError> {
    manifest.validate()?;
    let signed = SignedReleaseManifest::new(
        manifest,
        ml_dsa_signature,
        StatefulSignature::new(stateful_scheme, stateful_signature),
    );
    if let Some(root) = trust_root {
        verify_signed_manifest(&signed, root)?;
    }
    Ok(signed)
}

/// Signs a manifest through an external offline/HSM signer implementation and
/// validates the resulting envelope against the trust root.
///
/// # Errors
///
/// Returns validation, offline-signer, or signature-verification errors.
pub fn sign_manifest_with_hsm(
    manifest: ReleaseManifest,
    signer: &mut dyn OfflineManifestSigner,
    trust_root: &ReleaseTrustRoot,
) -> Result<SignedReleaseManifest, ReleaseError> {
    let signed = sign_manifest_offline(manifest, signer)?;
    verify_signed_manifest(&signed, trust_root)?;
    Ok(signed)
}

/// Summary of a verified release artifact.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedRelease {
    /// Release identifier from the signed manifest.
    pub release_id: String,
    /// Channel from the signed manifest.
    pub channel: String,
    /// Accepted monotonic release counter.
    pub counter: u64,
    /// Lowercase hex artifact SHA-384 digest.
    pub artifact_sha384_hex: String,
    /// Whether an SBOM attachment was verified.
    pub sbom_verified: bool,
}

impl VerifiedRelease {
    /// Serializes this verification report deterministically.
    ///
    /// # Errors
    ///
    /// Returns serialization errors.
    pub fn to_json_pretty(&self) -> Result<String, ReleaseError> {
        serde_json::to_string_pretty(self)
            .map_err(|error| ReleaseError::Serialization(error.to_string()))
    }
}

/// Verifies a signed manifest, artifact digest, optional channel policy, and
/// optional SBOM attachment using the Phase 20 updater verification path.
///
/// # Errors
///
/// Returns signature, channel, digest, or SBOM verification errors.
pub fn verify_release(
    signed: &SignedReleaseManifest,
    trust_root: &ReleaseTrustRoot,
    expected_channel: Option<UpdateChannel>,
    artifact: &[u8],
    sbom: Option<&SbomDocument>,
) -> Result<VerifiedRelease, ReleaseError> {
    verify_signed_manifest(signed, trust_root)?;
    if let Some(channel) = expected_channel
        && signed.manifest.channel != channel
    {
        return Err(ReleaseError::Validation(format!(
            "manifest channel {} is not allowed (expected {})",
            signed.manifest.channel.as_str(),
            channel.as_str()
        )));
    }
    let artifact_digest = sha384_bytes(artifact)?;
    if let Some(delta) = &signed.manifest.delta {
        if artifact_digest != delta.delta_sha384 {
            return Err(ReleaseError::Update(String::from(
                "delta artifact digest does not match manifest delta_sha384",
            )));
        }
        if delta.target_full_release_hash != signed.manifest.full_release_hash {
            return Err(ReleaseError::Update(String::from(
                "delta target hash does not match manifest full_release_hash",
            )));
        }
    } else if artifact_digest != signed.manifest.artifact_sha384 {
        return Err(ReleaseError::Update(String::from(
            "artifact digest does not match manifest artifact_sha384",
        )));
    }
    if let Some(document) = sbom {
        verify_sbom_attachment(&signed.manifest, document)?;
    }
    Ok(VerifiedRelease {
        release_id: signed.manifest.release_id.clone(),
        channel: String::from(signed.manifest.channel.as_str()),
        counter: signed.manifest.counter,
        artifact_sha384_hex: hex_encode(&artifact_digest),
        sbom_verified: sbom.is_some(),
    })
}

/// Serializes a signed manifest to deterministic pretty JSON.
///
/// # Errors
///
/// Returns serialization errors.
pub fn signed_manifest_json(signed: &SignedReleaseManifest) -> Result<String, ReleaseError> {
    serde_json::to_string_pretty(signed)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Parses a signed manifest JSON document.
///
/// # Errors
///
/// Returns serialization errors.
pub fn parse_signed_manifest(text: &str) -> Result<SignedReleaseManifest, ReleaseError> {
    serde_json::from_str(text).map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Parses an unsigned manifest JSON document.
///
/// # Errors
///
/// Returns serialization errors.
pub fn parse_manifest(text: &str) -> Result<ReleaseManifest, ReleaseError> {
    serde_json::from_str(text).map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Parses an SBOM JSON document.
///
/// # Errors
///
/// Returns serialization errors.
pub fn parse_sbom(text: &str) -> Result<SbomDocument, ReleaseError> {
    serde_json::from_str(text).map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Renders a manifest as deterministic pretty JSON.
///
/// # Errors
///
/// Returns serialization errors.
pub fn manifest_json(manifest: &ReleaseManifest) -> Result<String, ReleaseError> {
    serde_json::to_string_pretty(manifest)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))
}
