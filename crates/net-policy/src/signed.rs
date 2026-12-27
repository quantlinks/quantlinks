// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed `PolicyBundle` envelope and reference constraint-class bundles.

use net_auth::DidKey;
use net_crypto::{Signature, SignatureKeyPair};
use serde::{Deserialize, Serialize};

use crate::bundle::PolicyBundle;
use crate::error::PolicyError;

/// Domain separator for `PolicyBundle` signatures.
const POLICY_SIGNING_DOMAIN: &[u8] = b"quantlinks.policy.bundle.v1";
/// Reference constraint-class names.
pub const REFERENCE_CONSTRAINT_CLASSES: &[&str] =
    &["restricted-egress", "high-duty-cycle", "deep-space"];

/// Signed, versioned deployment policy bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedPolicyBundle {
    /// Signed policy bundle.
    bundle: PolicyBundle,
    /// Issuer `did:key` string.
    issuer: String,
    /// Lowercase hex ML-DSA-87 signature.
    signature_hex: String,
}

/// Encodes bytes as lowercase hexadecimal.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte.wrapping_shr(4));
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes lowercase/uppercase hexadecimal bytes.
fn hex_decode(value: &str) -> Result<Vec<u8>, PolicyError> {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(PolicyError::InvalidEncoding("odd-length hex"));
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair.as_slice())
                .map_err(|_| PolicyError::InvalidEncoding("invalid hex"))?;
            u8::from_str_radix(text, 16)
                .map_err(|_| PolicyError::InvalidEncoding("invalid hex digit"))
        })
        .collect()
}

/// Builds the domain-separated canonical signing payload.
fn signing_payload(bundle: &PolicyBundle) -> Result<Vec<u8>, PolicyError> {
    let encoded = serde_json::to_vec(bundle)
        .map_err(|error| PolicyError::Serialization(error.to_string()))?;
    let mut payload = Vec::with_capacity(POLICY_SIGNING_DOMAIN.len().saturating_add(encoded.len()));
    payload.extend_from_slice(POLICY_SIGNING_DOMAIN);
    payload.extend_from_slice(&encoded);
    Ok(payload)
}

impl SignedPolicyBundle {
    /// Signs a validated `PolicyBundle` with an issuer ML-DSA-87 key.
    ///
    /// # Errors
    ///
    /// Returns validation, serialization, or signing errors.
    pub fn sign(bundle: PolicyBundle, issuer_key: &SignatureKeyPair) -> Result<Self, PolicyError> {
        bundle.validate()?;
        let issuer = DidKey::from_verifying_key(issuer_key.public_key().clone());
        let payload = signing_payload(&bundle)?;
        let signature = net_crypto::sign(issuer_key.secret_key(), &payload)
            .map_err(|_| PolicyError::CryptographicFailure)?;
        Ok(Self {
            bundle,
            issuer: issuer.to_did_string(),
            signature_hex: hex_encode(signature.as_bytes()),
        })
    }

    /// Returns the signed bundle.
    #[must_use]
    pub const fn bundle(&self) -> &PolicyBundle {
        &self.bundle
    }

    /// Returns the issuer `did:key` string.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// Verifies issuer DID, signature, and bundle validation.
    ///
    /// # Errors
    ///
    /// Returns signature, encoding, validation, or serialization errors.
    pub fn verify(&self) -> Result<(), PolicyError> {
        self.bundle.validate()?;
        let issuer = DidKey::parse(&self.issuer).map_err(|_| PolicyError::InvalidSignature)?;
        let signature_bytes = hex_decode(&self.signature_hex)?;
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| PolicyError::InvalidEncoding("invalid signature length"))?;
        let payload = signing_payload(&self.bundle)?;
        net_crypto::verify(issuer.verifying_key(), &payload, &signature)
            .map_err(|_| PolicyError::InvalidSignature)
    }
}

/// Returns the raw JSON for a named reference constraint-class bundle.
#[must_use]
pub fn reference_bundle_json(class: &str) -> Option<&'static str> {
    match class {
        "restricted-egress" => Some(include_str!("../bundles/restricted-egress.json")),
        "high-duty-cycle" => Some(include_str!("../bundles/high-duty-cycle.json")),
        "deep-space" => Some(include_str!("../bundles/deep-space.json")),
        _ => None,
    }
}

/// Parses and validates a named reference constraint-class bundle.
///
/// # Errors
///
/// Returns [`PolicyError::InvalidBundle`] for unknown classes or parse/validation failures.
pub fn reference_bundle(class: &str) -> Result<PolicyBundle, PolicyError> {
    let json = reference_bundle_json(class).ok_or(PolicyError::InvalidBundle(
        "unknown reference constraint class",
    ))?;
    let bundle: PolicyBundle = serde_json::from_str(json)
        .map_err(|error| PolicyError::Serialization(error.to_string()))?;
    bundle.validate()?;
    Ok(bundle)
}
