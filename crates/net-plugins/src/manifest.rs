//! Signed plugin manifests bound to WIT worlds, resources, and limits.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};
use serde::{Deserialize, Serialize};

use crate::error::PluginError;
use crate::limits::PluginLimits;

/// Plugin manifest schema version.
pub const PLUGIN_MANIFEST_VERSION: u8 = 1;
/// Maximum serialized signed manifest bytes.
pub const MAX_PLUGIN_MANIFEST_BYTES: usize = 1_048_576;
/// Domain separator for manifest signatures.
const MANIFEST_DOMAIN: &[u8] = b"quantlinks.plugin.manifest.v1";

/// Typed WIT world exposed to a plugin.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginWorld {
    /// `wasi:http/service` world.
    HttpService,
    /// `wasi:http/middleware` world.
    HttpMiddleware,
    /// `p2p:service/chat` world.
    Chat,
    /// `p2p:service/blobs` world.
    Blobs,
}

impl PluginWorld {
    /// Returns the fully qualified WIT world name.
    #[must_use]
    pub const fn wit_name(self) -> &'static str {
        match self {
            Self::HttpService => "wasi:http/service",
            Self::HttpMiddleware => "wasi:http/middleware",
            Self::Chat => "p2p:service/chat",
            Self::Blobs => "p2p:service/blobs",
        }
    }
}

/// Signed plugin manifest payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginManifest {
    /// Manifest schema version (must be 1).
    pub schema_version: u8,
    /// Stable plugin identifier.
    pub plugin_id: String,
    /// Plugin release version string.
    pub plugin_version: String,
    /// Typed WIT world.
    pub world: PluginWorld,
    /// Publisher `did:key`.
    pub publisher: String,
    /// Exported component entry function name.
    pub entry: String,
    /// Allowed resource patterns (for example `chat/*`).
    pub resources: Vec<String>,
    /// Memory, fuel, and disk limits.
    pub limits: PluginLimits,
}

impl PluginManifest {
    /// Creates a validated plugin manifest.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ManifestInvalid`] for malformed fields.
    #[allow(
        clippy::too_many_arguments,
        reason = "manifest constructor mirrors the signed schema fields"
    )]
    pub fn new(
        plugin_id: &str,
        plugin_version: &str,
        world: PluginWorld,
        publisher: &DidKey,
        entry: &str,
        resources: Vec<String>,
        limits: PluginLimits,
    ) -> Result<Self, PluginError> {
        let manifest = Self {
            schema_version: PLUGIN_MANIFEST_VERSION,
            plugin_id: String::from(plugin_id),
            plugin_version: String::from(plugin_version),
            world,
            publisher: publisher.to_did_string(),
            entry: String::from(entry),
            resources,
            limits,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validates schema version, identifiers, publisher DID, resources, and limits.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ManifestInvalid`] when invalid.
    pub fn validate(&self) -> Result<(), PluginError> {
        if self.schema_version != PLUGIN_MANIFEST_VERSION {
            return Err(PluginError::ManifestInvalid(
                "unsupported plugin manifest schema version",
            ));
        }
        if !valid_identifier(&self.plugin_id, 64) {
            return Err(PluginError::ManifestInvalid("invalid plugin id"));
        }
        if !valid_version(&self.plugin_version) {
            return Err(PluginError::ManifestInvalid("invalid plugin version"));
        }
        if !valid_identifier(&self.entry, 64) {
            return Err(PluginError::ManifestInvalid("invalid plugin entry name"));
        }
        let _publisher = DidKey::parse(&self.publisher)
            .map_err(|_| PluginError::ManifestInvalid("invalid publisher did:key"))?;
        if self.resources.is_empty() || self.resources.len() > 64 {
            return Err(PluginError::ManifestInvalid(
                "plugin must declare 1-64 resource patterns",
            ));
        }
        let mut seen = alloc::collections::BTreeSet::new();
        for resource in &self.resources {
            if !valid_resource_pattern(resource) {
                return Err(PluginError::ManifestInvalid(
                    "invalid plugin resource pattern",
                ));
            }
            if !seen.insert(resource.as_str()) {
                return Err(PluginError::ManifestInvalid("duplicate plugin resource"));
            }
        }
        self.limits.validate()?;
        Ok(())
    }

    /// Parses and returns the publisher DID.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ManifestInvalid`] for an invalid DID.
    pub fn publisher_did(&self) -> Result<DidKey, PluginError> {
        DidKey::parse(&self.publisher)
            .map_err(|_| PluginError::ManifestInvalid("invalid publisher did:key"))
    }

    /// Returns whether this manifest declares a resource pattern covering `resource`.
    #[must_use]
    pub fn allows_resource(&self, resource: &str) -> bool {
        self.resources
            .iter()
            .any(|pattern| resource_covers(pattern, resource))
    }

    /// Returns canonical manifest JSON bytes used for signing.
    fn canonical_bytes(&self) -> Result<Vec<u8>, PluginError> {
        serde_json::to_vec(self)
            .map_err(|_| PluginError::InvalidEncoding("manifest serialization failed"))
    }

    /// Returns the bytes signed by the publisher.
    fn signing_payload(&self) -> Result<Vec<u8>, PluginError> {
        let mut payload = Vec::from(MANIFEST_DOMAIN);
        payload.extend_from_slice(&self.canonical_bytes()?);
        Ok(payload)
    }
}

/// ML-DSA-87-signed plugin manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedPluginManifest {
    /// Signed manifest payload.
    pub manifest: PluginManifest,
    /// ML-DSA-87 signature over domain || canonical manifest JSON.
    pub signature: Vec<u8>,
}

impl SignedPluginManifest {
    /// Signs a plugin manifest with its publisher key.
    ///
    /// # Errors
    ///
    /// Returns validation, key-mismatch, or signing errors.
    pub fn sign(manifest: PluginManifest, key: &SignatureKeyPair) -> Result<Self, PluginError> {
        manifest.validate()?;
        let signer = DidKey::from_verifying_key(key.public_key().clone());
        if signer != manifest.publisher_did()? {
            return Err(PluginError::ManifestInvalid(
                "signing key does not match publisher did:key",
            ));
        }
        let signature = sign(key.secret_key(), &manifest.signing_payload()?)
            .map_err(|_| PluginError::ManifestSignatureInvalid)?;
        Ok(Self {
            manifest,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies schema and signature.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ManifestSignatureInvalid`] on failure.
    pub fn verify(&self) -> Result<(), PluginError> {
        self.manifest.validate()?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| PluginError::ManifestSignatureInvalid)?;
        verify(
            self.manifest.publisher_did()?.verifying_key(),
            &self.manifest.signing_payload()?,
            &signature,
        )
        .map_err(|_| PluginError::ManifestSignatureInvalid)
    }

    /// Encodes the signed manifest as JSON.
    ///
    /// # Errors
    ///
    /// Returns encoding or size-limit errors.
    pub fn encode(&self) -> Result<Vec<u8>, PluginError> {
        self.manifest.validate()?;
        let bytes = serde_json::to_vec(self)
            .map_err(|_| PluginError::InvalidEncoding("signed manifest serialization failed"))?;
        if bytes.len() > MAX_PLUGIN_MANIFEST_BYTES {
            return Err(PluginError::ManifestInvalid(
                "signed plugin manifest exceeds size limit",
            ));
        }
        Ok(bytes)
    }

    /// Decodes and verifies a signed plugin manifest.
    ///
    /// # Errors
    ///
    /// Returns encoding, schema, or signature errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, PluginError> {
        if bytes.len() > MAX_PLUGIN_MANIFEST_BYTES {
            return Err(PluginError::ManifestInvalid(
                "signed plugin manifest exceeds size limit",
            ));
        }
        let signed: Self = serde_json::from_slice(bytes)
            .map_err(|_| PluginError::InvalidEncoding("invalid signed plugin manifest JSON"))?;
        signed.verify()?;
        Ok(signed)
    }

    /// Loads and verifies a signed manifest file, enforcing the manifest size bound.
    ///
    /// # Errors
    ///
    /// Returns I/O, encoding, schema, or signature errors.
    pub fn load_file(path: &std::path::Path) -> Result<Self, PluginError> {
        let metadata = std::fs::metadata(path)
            .map_err(|_| PluginError::InvalidEncoding("cannot stat plugin manifest file"))?;
        if metadata.len() > u64::try_from(MAX_PLUGIN_MANIFEST_BYTES).unwrap_or(u64::MAX) {
            return Err(PluginError::ManifestInvalid(
                "plugin manifest file exceeds limit",
            ));
        }
        let bytes = std::fs::read(path)
            .map_err(|_| PluginError::InvalidEncoding("cannot read plugin manifest file"))?;
        Self::decode(&bytes)
    }

    /// Persists a verified signed manifest atomically to `path`.
    ///
    /// # Errors
    ///
    /// Returns verification, encoding, or I/O errors.
    pub fn save_file(&self, path: &std::path::Path) -> Result<(), PluginError> {
        self.verify()?;
        let bytes = self.encode()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| PluginError::InvalidEncoding("cannot create manifest directory"))?;
        }
        let temp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&temp)
                .map_err(|_| PluginError::InvalidEncoding("cannot write manifest temp file"))?;
            file.write_all(&bytes)
                .map_err(|_| PluginError::InvalidEncoding("cannot write manifest temp file"))?;
            file.sync_all()
                .map_err(|_| PluginError::InvalidEncoding("cannot sync manifest temp file"))?;
        }
        replace_file(&temp, path)?;
        Ok(())
    }

    /// Computes the SHA-384 digest of canonical signed manifest JSON bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding or hashing errors.
    pub fn digest(&self) -> Result<[u8; 48], PluginError> {
        sha384(&self.encode()?)
            .map_err(|_| PluginError::InvalidEncoding("plugin manifest digest failed"))
    }
}

/// Checks whether a resource pattern covers a requested resource.
#[must_use]
pub fn resource_covers(pattern: &str, resource: &str) -> bool {
    if pattern == resource {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return resource.starts_with(prefix);
    }
    false
}

/// Validates a plugin/entry identifier.
fn valid_identifier(value: &str, max_len: usize) -> bool {
    if value.is_empty() || value.len() > max_len {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
}

/// Validates a simple release version string.
fn valid_version(value: &str) -> bool {
    if value.is_empty() || value.len() > 32 {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

/// Validates a resource pattern (wildcard allowed only as trailing `*`).
fn valid_resource_pattern(pattern: &str) -> bool {
    if pattern.is_empty() || pattern.len() > 128 {
        return false;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        if prefix.is_empty() || prefix.contains('*') {
            return false;
        }
    } else if pattern.contains('*') {
        return false;
    }
    pattern
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '-' | '.' | '*'))
}

/// Replaces `dest` with `temp` without deleting the live file first.
fn replace_file(temp: &std::path::Path, dest: &std::path::Path) -> Result<(), PluginError> {
    match std::fs::rename(temp, dest) {
        Ok(()) => Ok(()),
        Err(_) if dest.exists() => {
            let backup = dest.with_extension("json.bak");
            std::fs::rename(dest, &backup)
                .map_err(|_| PluginError::InvalidEncoding("cannot stage manifest replacement"))?;
            if std::fs::rename(temp, dest).is_ok() {
                let _ignored = std::fs::remove_file(&backup);
                Ok(())
            } else {
                let _ignored = std::fs::rename(&backup, dest);
                Err(PluginError::InvalidEncoding("cannot replace manifest file"))
            }
        }
        Err(_) => Err(PluginError::InvalidEncoding("cannot replace manifest file")),
    }
}
