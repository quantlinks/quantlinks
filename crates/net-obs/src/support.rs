// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Review-before-write support-bundle pipeline with mandatory redaction checks.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::ObsError;
use crate::redaction::{RedactionClass, RedactionSummary, Redactor, contains_unredacted_sensitive};

/// One raw support-bundle artifact before redaction.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportArtifact {
    /// Safe relative file name.
    pub name: String,
    /// Media type.
    pub media_type: String,
    /// Text content (config, logs, metrics, qlog, airtime ledger, etc.).
    pub content: String,
}

impl SupportArtifact {
    /// Creates an artifact.
    #[must_use]
    pub fn new(name: &str, media_type: &str, content: &str) -> Self {
        Self {
            name: String::from(name),
            media_type: String::from(media_type),
            content: String::from(content),
        }
    }
}

/// Redacted artifact inside a draft or approved bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RedactedArtifact {
    /// Safe relative file name.
    name: String,
    /// Media type.
    media_type: String,
    /// Redacted content.
    content: String,
}

/// Review preview presented to an operator before writing.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportBundlePreview {
    /// Artifact names included in the bundle.
    pub artifact_names: Vec<String>,
    /// Aggregate redaction summary.
    pub redactions: RedactionSummary,
    /// Digest of the redacted bundle contents.
    pub digest_hex: String,
    /// Whether every artifact passed residual-secret scanning.
    pub ready_for_approval: bool,
}

/// Support bundle that has been assembled and redacted but not yet written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportBundleDraft {
    /// Redacted artifacts.
    artifacts: Vec<RedactedArtifact>,
    /// Aggregate redaction summary.
    redactions: RedactionSummary,
    /// Digest of canonical redacted contents.
    digest: [u8; 48],
}

/// Support bundle approved by a named reviewer and ready to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedSupportBundle {
    /// Redacted artifacts.
    artifacts: Vec<RedactedArtifact>,
    /// Aggregate redaction summary.
    redactions: RedactionSummary,
    /// Digest of canonical redacted contents.
    digest: [u8; 48],
    /// Reviewer identifier.
    reviewer: String,
    /// Injected approval time in milliseconds.
    approved_at_ms: u64,
}

impl ApprovedSupportBundle {
    /// Returns the reviewer identifier.
    #[must_use]
    pub fn reviewer(&self) -> &str {
        &self.reviewer
    }

    /// Returns the approval timestamp.
    #[must_use]
    pub const fn approved_at_ms(&self) -> u64 {
        self.approved_at_ms
    }

    /// Returns the canonical digest hex.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        hex_encode(&self.digest)
    }

    /// Returns the redaction summary.
    #[must_use]
    pub const fn redactions(&self) -> &RedactionSummary {
        &self.redactions
    }

    /// Writes the approved bundle to a directory. Only approved bundles have
    /// this method, enforcing review-before-write.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::Bundle`] or [`ObsError::Io`] on write failures.
    pub fn write_to_dir(&self, directory: &Path) -> Result<PathBuf, ObsError> {
        fs::create_dir_all(directory).map_err(|error| ObsError::Io(error.to_string()))?;
        for artifact in &self.artifacts {
            validate_artifact_name(&artifact.name)?;
            let path = directory.join(&artifact.name);
            fs::write(&path, artifact.content.as_bytes())
                .map_err(|error| ObsError::Io(error.to_string()))?;
        }
        let manifest = serde_json::json!({
            "reviewer": self.reviewer,
            "approved_at_ms": self.approved_at_ms,
            "digest_sha384": self.digest_hex(),
            "redactions": self.redactions,
            "artifacts": self.artifacts.iter().map(|artifact| {
                serde_json::json!({
                    "name": artifact.name,
                    "media_type": artifact.media_type,
                    "bytes": artifact.content.len(),
                })
            }).collect::<Vec<_>>(),
        });
        let manifest_path = directory.join("bundle-manifest.json");
        let encoded = serde_json::to_vec_pretty(&manifest)
            .map_err(|error| ObsError::Serialization(error.to_string()))?;
        fs::write(&manifest_path, encoded).map_err(|error| ObsError::Io(error.to_string()))?;
        Ok(directory.to_path_buf())
    }
}

impl SupportBundleDraft {
    /// Assembles a draft from raw artifacts and redacts every artifact.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::Bundle`] for unsafe artifact names and
    /// [`ObsError::RedactionViolation`] if residual sensitive data survives.
    pub fn assemble(artifacts: &[SupportArtifact]) -> Result<Self, ObsError> {
        let redactor = Redactor::new();
        let mut redacted = Vec::with_capacity(artifacts.len());
        let mut summary = RedactionSummary::new();
        for artifact in artifacts {
            validate_artifact_name(&artifact.name)?;
            if artifact.content.len() > 4 * 1024 * 1024 {
                return Err(ObsError::Bundle(format!(
                    "artifact {} exceeds 4 MiB limit",
                    artifact.name
                )));
            }
            let (content, artifact_summary) = redactor.redact_text_with_summary(&artifact.content);
            summary.merge(&artifact_summary);
            if contains_unredacted_sensitive(&content) {
                return Err(ObsError::RedactionViolation(format!(
                    "artifact {} still contains sensitive data after redaction",
                    artifact.name
                )));
            }
            redacted.push(RedactedArtifact {
                name: artifact.name.clone(),
                media_type: artifact.media_type.clone(),
                content,
            });
        }
        let digest = bundle_digest(&redacted)?;
        Ok(Self {
            artifacts: redacted,
            redactions: summary,
            digest,
        })
    }

    /// Returns a review preview without writing anything.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::RedactionViolation`] if a residual-secret scan fails.
    pub fn review(&self) -> Result<SupportBundlePreview, ObsError> {
        for artifact in &self.artifacts {
            if contains_unredacted_sensitive(&artifact.content) {
                return Err(ObsError::RedactionViolation(format!(
                    "artifact {} failed review scan",
                    artifact.name
                )));
            }
        }
        Ok(SupportBundlePreview {
            artifact_names: self.artifacts.iter().map(|a| a.name.clone()).collect(),
            redactions: self.redactions.clone(),
            digest_hex: hex_encode(&self.digest),
            ready_for_approval: true,
        })
    }

    /// Returns canonical redacted bundle bytes suitable for encrypted sharing.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::Serialization`] if artifact encoding fails.
    pub fn payload_bytes(&self) -> Result<Vec<u8>, ObsError> {
        serde_json::to_vec(&self.artifacts)
            .map_err(|error| ObsError::Serialization(error.to_string()))
    }

    /// Approves the reviewed bundle for writing.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::RedactionViolation`] for empty reviewers or failed
    /// residual-secret validation.
    pub fn approve(
        self,
        reviewer: &str,
        approved_at_ms: u64,
    ) -> Result<ApprovedSupportBundle, ObsError> {
        if reviewer.trim().is_empty() {
            return Err(ObsError::RedactionViolation(String::from(
                "support bundle approval requires a reviewer",
            )));
        }
        for artifact in &self.artifacts {
            if contains_unredacted_sensitive(&artifact.content) {
                return Err(ObsError::RedactionViolation(format!(
                    "artifact {} failed approval scan",
                    artifact.name
                )));
            }
        }
        Ok(ApprovedSupportBundle {
            artifacts: self.artifacts,
            redactions: self.redactions,
            digest: self.digest,
            reviewer: String::from(reviewer),
            approved_at_ms,
        })
    }

    /// Convenience helper listing redaction counts per class.
    #[must_use]
    pub fn redaction_counts(&self) -> BTreeMap<RedactionClass, u64> {
        self.redactions.occurrences.clone()
    }
}

/// Validates a bundle artifact relative filename.
fn validate_artifact_name(name: &str) -> Result<(), ObsError> {
    if name.is_empty()
        || name.len() > 128
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || name.chars().any(char::is_control)
    {
        return Err(ObsError::Bundle(format!(
            "unsafe support artifact name {name}"
        )));
    }
    Ok(())
}

/// Computes SHA-384 over canonical redacted bundle contents.
fn bundle_digest(artifacts: &[RedactedArtifact]) -> Result<[u8; 48], ObsError> {
    let encoded = serde_json::to_vec(artifacts)
        .map_err(|error| ObsError::Serialization(error.to_string()))?;
    net_crypto::hash::sha384(&encoded).map_err(|_| ObsError::Bundle(String::from("digest failed")))
}

/// Encodes bytes as lowercase hex.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(*byte >> 4);
        let low = usize::from(*byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
