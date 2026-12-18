//! SBOM hook for release manifests.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::error::UpdateError;
use crate::manifest::ReleaseManifest;

/// One SBOM component entry.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomComponent {
    /// Component name.
    pub name: String,
    /// Component version.
    pub version: String,
    /// Declared license identifier.
    pub license: String,
}

impl SbomComponent {
    /// Creates an SBOM component.
    #[must_use]
    pub fn new(name: &str, version: &str, license: &str) -> Self {
        Self {
            name: String::from(name),
            version: String::from(version),
            license: String::from(license),
        }
    }
}

/// Minimal CycloneDX-oriented SBOM document.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SbomDocument {
    /// SBOM format identifier.
    pub bom_format: String,
    /// Components included in the release.
    pub components: Vec<SbomComponent>,
}

impl SbomDocument {
    /// Creates a `CycloneDX` JSON document from components.
    #[must_use]
    pub fn cyclone_dx(components: Vec<SbomComponent>) -> Self {
        Self {
            bom_format: String::from("CycloneDX"),
            components,
        }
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
