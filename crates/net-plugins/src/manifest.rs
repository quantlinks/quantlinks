// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed plugin manifests bound to WIT worlds, resources, and limits.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use std::sync::{Mutex, OnceLock};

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
/// Maximum verified manifest digests retained in the process cache.
const VERIFIED_CACHE_CAPACITY: usize = 64;
/// Content-addressed cache of verified manifests and parsed publisher keys.
static VERIFIED_MANIFESTS: OnceLock<Mutex<BTreeMap<[u8; 48], DidKey>>> = OnceLock::new();

/// Looks up a verified manifest digest and cached publisher key.
fn verified_cache_get(digest: &[u8; 48]) -> Option<DidKey> {
    VERIFIED_MANIFESTS.get().and_then(|cache| {
        cache
            .lock()
            .ok()
            .and_then(|guard| guard.get(digest).cloned())
    })
}

/// Records a verified manifest digest and parsed publisher key.
fn verified_cache_insert(digest: [u8; 48], publisher: DidKey) {
    let cache = VERIFIED_MANIFESTS.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= VERIFIED_CACHE_CAPACITY {
            guard.clear();
        }
        let _previous = guard.insert(digest, publisher);
    }
}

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
        let _publisher = self.validate_with_publisher()?;
        Ok(())
    }

    /// Validates the manifest and returns its parsed publisher DID once.
    fn validate_with_publisher(&self) -> Result<DidKey, PluginError> {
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
        let publisher = DidKey::parse(&self.publisher)
            .map_err(|_| PluginError::ManifestInvalid("invalid publisher did:key"))?;
        if self.resources.is_empty() || self.resources.len() > 64 {
            return Err(PluginError::ManifestInvalid(
                "plugin must declare 1-64 resource patterns",
            ));
        }
        let mut seen = BTreeSet::new();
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
        Ok(publisher)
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

    /// Builds the domain-separated signing payload from canonical manifest bytes.
    fn signing_payload_from_canonical(manifest_bytes: &[u8]) -> Vec<u8> {
        let mut payload =
            Vec::with_capacity(MANIFEST_DOMAIN.len().saturating_add(manifest_bytes.len()));
        payload.extend_from_slice(MANIFEST_DOMAIN);
        payload.extend_from_slice(manifest_bytes);
        payload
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
        let publisher = manifest.validate_with_publisher()?;
        let signer = DidKey::from_verifying_key(key.public_key().clone());
        if signer != publisher {
            return Err(PluginError::ManifestInvalid(
                "signing key does not match publisher did:key",
            ));
        }
        let manifest_bytes = manifest.canonical_bytes()?;
        let payload = PluginManifest::signing_payload_from_canonical(&manifest_bytes);
        let signature =
            sign(key.secret_key(), &payload).map_err(|_| PluginError::ManifestSignatureInvalid)?;
        Ok(Self {
            manifest,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Builds canonical signed manifest JSON from pre-serialized manifest bytes.
    fn encode_signed_from_manifest_bytes(
        &self,
        manifest_bytes: &[u8],
    ) -> Result<Vec<u8>, PluginError> {
        let mut out = Vec::with_capacity(manifest_bytes.len().saturating_add(64));
        out.extend_from_slice(b"{\"manifest\":");
        out.extend_from_slice(manifest_bytes);
        out.extend_from_slice(b",\"signature\":");
        serde_json::to_writer(&mut out, &self.signature)
            .map_err(|_| PluginError::InvalidEncoding("signed manifest serialization failed"))?;
        out.push(b'}');
        if out.len() > MAX_PLUGIN_MANIFEST_BYTES {
            return Err(PluginError::ManifestInvalid(
                "signed plugin manifest exceeds size limit",
            ));
        }
        Ok(out)
    }

    /// Verifies schema and signature, returning parsed publisher and digest.
    fn verify_with_publisher(&self) -> Result<(DidKey, [u8; 48]), PluginError> {
        let canonical = serde_json::to_vec(self)
            .map_err(|_| PluginError::InvalidEncoding("signed manifest serialization failed"))?;
        if canonical.len() > MAX_PLUGIN_MANIFEST_BYTES {
            return Err(PluginError::ManifestInvalid(
                "signed plugin manifest exceeds size limit",
            ));
        }
        let digest = sha384(&canonical)
            .map_err(|_| PluginError::InvalidEncoding("plugin manifest digest failed"))?;
        if let Some(publisher) = verified_cache_get(&digest) {
            return Ok((publisher, digest));
        }
        let publisher = self.manifest.validate_with_publisher()?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| PluginError::ManifestSignatureInvalid)?;
        let manifest_bytes = self.manifest.canonical_bytes()?;
        let payload = PluginManifest::signing_payload_from_canonical(&manifest_bytes);
        verify(publisher.verifying_key(), &payload, &signature)
            .map_err(|_| PluginError::ManifestSignatureInvalid)?;
        verified_cache_insert(digest, publisher.clone());
        Ok((publisher, digest))
    }

    /// Verifies schema and signature.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ManifestSignatureInvalid`] on failure.
    pub fn verify(&self) -> Result<(), PluginError> {
        let _verified = self.verify_with_publisher()?;
        Ok(())
    }

    /// Verifies schema and signature, returning the canonical manifest digest.
    ///
    /// # Errors
    ///
    /// Returns schema, encoding, or signature errors.
    pub fn verify_with_digest(&self) -> Result<[u8; 48], PluginError> {
        self.verify_with_publisher()
            .map(|(_publisher, digest)| digest)
    }

    /// Encodes the signed manifest as JSON.
    ///
    /// # Errors
    ///
    /// Returns encoding or size-limit errors.
    pub fn encode(&self) -> Result<Vec<u8>, PluginError> {
        let _publisher = self.manifest.validate_with_publisher()?;
        let manifest_bytes = self.manifest.canonical_bytes()?;
        self.encode_signed_from_manifest_bytes(&manifest_bytes)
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
        let _publisher = self.manifest.validate_with_publisher()?;
        let manifest_bytes = self.manifest.canonical_bytes()?;
        let encoded = self.encode_signed_from_manifest_bytes(&manifest_bytes)?;
        sha384(&encoded).map_err(|_| PluginError::InvalidEncoding("plugin manifest digest failed"))
    }
}

/// Verified signed plugin manifest with cached publisher key and digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedPluginManifest {
    /// Verified signed manifest.
    signed: SignedPluginManifest,
    /// Parsed publisher key.
    publisher: DidKey,
    /// Canonical signed manifest digest.
    digest: [u8; 48],
}

impl VerifiedPluginManifest {
    /// Verifies a signed manifest once and caches parsed key and digest.
    ///
    /// # Errors
    ///
    /// Returns schema, encoding, or signature errors.
    pub(crate) fn verify(signed: SignedPluginManifest) -> Result<Self, PluginError> {
        let (publisher, digest) = signed.verify_with_publisher()?;
        Ok(Self {
            signed,
            publisher,
            digest,
        })
    }

    /// Returns the signed manifest.
    #[allow(
        dead_code,
        reason = "cached verification metadata is retained for trust-boundary introspection"
    )]
    pub(crate) const fn signed(&self) -> &SignedPluginManifest {
        &self.signed
    }

    /// Returns the manifest payload.
    pub(crate) const fn manifest(&self) -> &PluginManifest {
        &self.signed.manifest
    }

    /// Returns the parsed publisher key.
    #[allow(
        dead_code,
        reason = "cached verification metadata is retained for trust-boundary introspection"
    )]
    pub(crate) const fn publisher(&self) -> &DidKey {
        &self.publisher
    }

    /// Returns the cached canonical signed manifest digest.
    pub(crate) const fn digest(&self) -> [u8; 48] {
        self.digest
    }

    /// Returns the plugin identifier.
    pub(crate) fn plugin_id(&self) -> &str {
        &self.signed.manifest.plugin_id
    }

    /// Returns the declared WIT world.
    pub(crate) const fn world(&self) -> PluginWorld {
        self.signed.manifest.world
    }

    /// Returns configured plugin limits.
    pub(crate) const fn limits(&self) -> PluginLimits {
        self.signed.manifest.limits
    }

    /// Returns whether the manifest declares a resource pattern covering `resource`.
    #[allow(
        dead_code,
        reason = "cached verification metadata is retained for trust-boundary introspection"
    )]
    pub(crate) fn allows_resource(&self, resource: &str) -> bool {
        self.signed.manifest.allows_resource(resource)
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
