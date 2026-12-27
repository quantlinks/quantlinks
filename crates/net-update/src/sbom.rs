// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `CycloneDX` SBOM document model and hook for release manifests.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::error::UpdateError;
use crate::manifest::ReleaseManifest;

/// Current `CycloneDX` JSON schema version emitted by release tooling.
pub const CYCLONEDX_SPEC_VERSION: &str = "1.5";

/// One license entry in a `CycloneDX` component.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomLicense {
    /// SPDX license identifier or `NOASSERTION`.
    pub id: String,
}

impl SbomLicense {
    /// Creates a license entry.
    #[must_use]
    pub fn new(id: &str) -> Self {
        Self {
            id: String::from(id),
        }
    }
}

/// One `CycloneDX` component entry.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomComponent {
    /// Component type (`library` for crates/packages).
    #[serde(rename = "type")]
    pub component_type: String,
    /// Component name.
    pub name: String,
    /// Component version.
    pub version: String,
    /// Declared license identifiers.
    pub licenses: Vec<SbomLicense>,
}

impl SbomComponent {
    /// Creates a `CycloneDX` library component from a declared license string.
    #[must_use]
    pub fn new(name: &str, version: &str, license: &str) -> Self {
        let license_id = if license.trim().is_empty() {
            "NOASSERTION"
        } else {
            license
        };
        Self {
            component_type: String::from("library"),
            name: String::from(name),
            version: String::from(version),
            licenses: alloc::vec![SbomLicense::new(license_id)],
        }
    }
}

/// Source metadata for a generated `CycloneDX` document.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomMetadata {
    /// Tool name that generated the SBOM.
    pub tool: String,
    /// Tool version.
    pub tool_version: String,
}

impl SbomMetadata {
    /// Creates deterministic SBOM metadata.
    #[must_use]
    pub fn new(tool: &str, tool_version: &str) -> Self {
        Self {
            tool: String::from(tool),
            tool_version: String::from(tool_version),
        }
    }
}

/// `CycloneDX` 1.5 JSON SBOM document.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomDocument {
    /// SBOM format identifier (`CycloneDX`).
    #[serde(rename = "bomFormat")]
    pub bom_format: String,
    /// `CycloneDX` specification version.
    #[serde(rename = "specVersion")]
    pub spec_version: String,
    /// Document version.
    pub version: u32,
    /// Optional deterministic tool metadata.
    pub metadata: Option<SbomMetadata>,
    /// Components included in the release.
    pub components: Vec<SbomComponent>,
}

impl SbomDocument {
    /// Creates a `CycloneDX` 1.5 JSON document from components.
    #[must_use]
    pub fn cyclone_dx(components: Vec<SbomComponent>) -> Self {
        Self {
            bom_format: String::from("CycloneDX"),
            spec_version: String::from(CYCLONEDX_SPEC_VERSION),
            version: 1,
            metadata: None,
            components,
        }
    }

    /// Attaches deterministic tool metadata.
    #[must_use]
    pub fn with_metadata(mut self, tool: &str, tool_version: &str) -> Self {
        self.metadata = Some(SbomMetadata::new(tool, tool_version));
        self
    }

    /// Computes the canonical SHA-384 digest of this SBOM.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Sbom`] if serialization/digest fails.
    pub fn digest_sha384(&self) -> Result<Vec<u8>, UpdateError> {
        let encoded =
            serde_json::to_vec(self).map_err(|error| UpdateError::Sbom(error.to_string()))?;
        net_crypto::hash::sha384(&encoded)
            .map(|digest| digest.to_vec())
            .map_err(|_error| UpdateError::Sbom(String::from("SBOM digest failed")))
    }
}

/// Hook interface that attaches an SBOM digest to a release manifest.
pub trait SbomHook {
    /// Attaches the SBOM digest and returns it.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Sbom`] on digest failure.
    fn attach(
        &mut self,
        manifest: &mut ReleaseManifest,
        sbom: &SbomDocument,
    ) -> Result<Vec<u8>, UpdateError>;
}

/// Default SHA-384 SBOM digest hook.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sha384SbomHook;

impl SbomHook for Sha384SbomHook {
    fn attach(
        &mut self,
        manifest: &mut ReleaseManifest,
        sbom: &SbomDocument,
    ) -> Result<Vec<u8>, UpdateError> {
        let digest = sbom.digest_sha384()?;
        manifest.sbom_sha384 = Some(digest.clone());
        Ok(digest)
    }
}

/// Verifies that a manifest's attached SBOM digest matches the SBOM document.
///
/// # Errors
///
/// Returns [`UpdateError::Sbom`] when the digest is missing or mismatched.
pub fn verify_sbom_attachment(
    manifest: &ReleaseManifest,
    sbom: &SbomDocument,
) -> Result<(), UpdateError> {
    let Some(attached) = &manifest.sbom_sha384 else {
        return Err(UpdateError::Sbom(String::from(
            "manifest has no SBOM digest attached",
        )));
    };
    let expected = sbom.digest_sha384()?;
    if attached != &expected {
        return Err(UpdateError::Sbom(String::from(
            "manifest SBOM digest does not match SBOM document",
        )));
    }
    Ok(())
}
