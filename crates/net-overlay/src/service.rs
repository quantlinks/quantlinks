// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed service catalogs announced through the peer/DHT layer.
//!
//! A node signs one bounded catalog of user-facing service descriptors under
//! its `did:key` identity and publishes it as a namespaced mutable DHT record.
//! Receivers verify the record signature, identity/handle binding, and strict
//! sequence monotonicity before exposing descriptors in a contact profile.

use alloc::string::String;
use alloc::vec::Vec;

use crate::dht::MAX_DHT_VALUE_BYTES;
use net_auth::DidKey;
use net_crypto::identity::ShortHandle;
use net_crypto::{SignatureKeyPair, VerifyingKey};

use crate::dht::{DhtKey, MutableRecord, namespaced_mutable_key_for};
use crate::error::OverlayError;
use crate::wire::{OverlayReader, put_str, put_u8, put_u64};

/// Namespaced mutable DHT record namespace for signed service catalogs.
pub const SERVICE_CATALOG_NAMESPACE: &str = "quantlinks.service-descriptors.v1";
/// Domain separator for signed service catalog values.
const SERVICE_CATALOG_DOMAIN: &[u8] = b"quantlinks.service-catalog.v1";
/// Maximum descriptors in one catalog.
pub const MAX_SERVICE_DESCRIPTORS: usize = 16;
/// Maximum descriptor identifier bytes.
pub const MAX_SERVICE_ID_BYTES: usize = 64;
/// Maximum descriptor display label bytes.
pub const MAX_SERVICE_LABEL_BYTES: usize = 64;
/// Maximum descriptor locator bytes.
pub const MAX_SERVICE_LOCATOR_BYTES: usize = 256;

/// Service class advertised by a signed descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceKind {
    /// Encrypted messaging.
    Chat,
    /// File sharing or transfer endpoints.
    FileTransfer,
    /// Hosted `p2p://` site or share link.
    Site,
    /// Voice/video media sessions.
    Media,
    /// VPN exit or tunnel service.
    Vpn,
    /// Sandboxed plugin host.
    Plugin,
    /// HTTP/3 site gateway.
    Gateway,
    /// Extension-defined service class.
    Other,
}

impl ServiceKind {
    /// Returns the stable wire/UI identifier.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::FileTransfer => "file-transfer",
            Self::Site => "site",
            Self::Media => "media",
            Self::Vpn => "vpn",
            Self::Plugin => "plugin",
            Self::Gateway => "gateway",
            Self::Other => "other",
        }
    }

    /// Parses a stable service kind identifier.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for unknown kinds.
    pub fn parse(text: &str) -> Result<Self, OverlayError> {
        match text {
            "chat" => Ok(Self::Chat),
            "file-transfer" => Ok(Self::FileTransfer),
            "site" => Ok(Self::Site),
            "media" => Ok(Self::Media),
            "vpn" => Ok(Self::Vpn),
            "plugin" => Ok(Self::Plugin),
            "gateway" => Ok(Self::Gateway),
            "other" => Ok(Self::Other),
            _ => Err(OverlayError::InvalidEncoding("unknown service kind")),
        }
    }
}

/// One signed service descriptor advertised by a contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceDescriptor {
    /// Stable identifier unique within one owner's catalog.
    pub id: String,
    /// Service class.
    pub kind: ServiceKind,
    /// Human-readable label.
    pub label: String,
    /// Contact-usable locator (peer identifier, mesh endpoint, share link).
    pub locator: String,
    /// Publication timestamp in milliseconds.
    pub published_at_ms: u64,
    /// Optional expiry timestamp in milliseconds (`0` never expires).
    pub expires_at_ms: u64,
}

impl ServiceDescriptor {
    /// Creates and validates one service descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] if a field is empty, oversized,
    /// contains control characters, or has an expiry before publication.
    pub fn new(
        id: impl Into<String>,
        kind: ServiceKind,
        label: impl Into<String>,
        locator: impl Into<String>,
        published_at_ms: u64,
        expires_at_ms: u64,
    ) -> Result<Self, OverlayError> {
        let descriptor = Self {
            id: id.into(),
            kind,
            label: label.into(),
            locator: locator.into(),
            published_at_ms,
            expires_at_ms,
        };
        descriptor.validate()?;
        Ok(descriptor)
    }

    /// Validates descriptor bounds and text fields.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for invalid fields.
    pub fn validate(&self) -> Result<(), OverlayError> {
        validate_identifier(&self.id, MAX_SERVICE_ID_BYTES, "service descriptor id")?;
        validate_text(
            &self.label,
            MAX_SERVICE_LABEL_BYTES,
            "service descriptor label",
        )?;
        validate_text(
            &self.locator,
            MAX_SERVICE_LOCATOR_BYTES,
            "service descriptor locator",
        )?;
        if self.expires_at_ms != 0 && self.expires_at_ms <= self.published_at_ms {
            return Err(OverlayError::InvalidEncoding(
                "service descriptor expiry must be after publication",
            ));
        }
        Ok(())
    }

    /// Returns whether this descriptor is expired at `now_ms`.
    #[must_use]
    pub const fn is_expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms != 0 && now_ms >= self.expires_at_ms
    }
}

/// Catalog of services owned by one identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCatalog {
    /// Owner identity principal.
    pub identity: DidKey,
    /// Stable 8-byte short handle derived from the owner key.
    pub handle: [u8; 8],
    /// Bounded advertised service descriptors.
    pub descriptors: Vec<ServiceDescriptor>,
}

impl ServiceCatalog {
    /// Creates and validates a service catalog for an identity key.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for invalid descriptors,
    /// duplicate ids, derived-handle failures, or oversized catalogs.
    pub fn new(
        identity_key: &VerifyingKey,
        descriptors: Vec<ServiceDescriptor>,
    ) -> Result<Self, OverlayError> {
        if descriptors.len() > MAX_SERVICE_DESCRIPTORS {
            return Err(OverlayError::InvalidEncoding(
                "service catalog exceeds descriptor limit",
            ));
        }
        for descriptor in &descriptors {
            descriptor.validate()?;
        }
        for (index, descriptor) in descriptors.iter().enumerate() {
            if descriptors
                .iter()
                .skip(index.saturating_add(1))
                .any(|other| other.id == descriptor.id)
            {
                return Err(OverlayError::InvalidEncoding(
                    "duplicate service descriptor id",
                ));
            }
        }
        let handle = ShortHandle::from_root_key(identity_key)
            .map_err(|_| OverlayError::InvalidEncoding("short handle derivation failed"))?;
        let catalog = Self {
            identity: DidKey::from_verifying_key(identity_key.clone()),
            handle: *handle.as_bytes(),
            descriptors,
        };
        let _encoded = catalog.encode_value()?;
        Ok(catalog)
    }

    /// Encodes the signed catalog value bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] when the encoded value exceeds
    /// the DHT value bound or fields are invalid.
    pub fn encode_value(&self) -> Result<Vec<u8>, OverlayError> {
        for descriptor in &self.descriptors {
            descriptor.validate()?;
        }
        if self.descriptors.len() > MAX_SERVICE_DESCRIPTORS {
            return Err(OverlayError::InvalidEncoding(
                "service catalog exceeds descriptor limit",
            ));
        }
        let mut out = Vec::new();
        out.extend_from_slice(SERVICE_CATALOG_DOMAIN);
        put_str(&mut out, &self.identity.to_did_string())?;
        out.extend_from_slice(&self.handle);
        put_u8(
            &mut out,
            u8::try_from(self.descriptors.len()).unwrap_or(u8::MAX),
        );
        for descriptor in &self.descriptors {
            put_str(&mut out, &descriptor.id)?;
            put_str(&mut out, descriptor.kind.key())?;
            put_str(&mut out, &descriptor.label)?;
            put_str(&mut out, &descriptor.locator)?;
            put_u64(&mut out, descriptor.published_at_ms);
            put_u64(&mut out, descriptor.expires_at_ms);
        }
        if out.len() > MAX_DHT_VALUE_BYTES {
            return Err(OverlayError::InvalidEncoding(
                "service catalog exceeds value size limit",
            ));
        }
        Ok(out)
    }

    /// Decodes a catalog value strictly.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed values.
    pub fn decode_value(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_DHT_VALUE_BYTES {
            return Err(OverlayError::InvalidEncoding(
                "service catalog exceeds value size limit",
            ));
        }
        let mut reader = OverlayReader::new(bytes);
        let domain = reader.take(SERVICE_CATALOG_DOMAIN.len())?;
        if domain != SERVICE_CATALOG_DOMAIN {
            return Err(OverlayError::InvalidEncoding(
                "invalid service catalog domain",
            ));
        }
        let identity_text = reader.string()?;
        let identity = DidKey::parse(&identity_text)
            .map_err(|_| OverlayError::InvalidEncoding("invalid catalog identity DID"))?;
        let handle_slice = reader.take(8)?;
        let handle: [u8; 8] = handle_slice
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated catalog handle"))?;
        let count = usize::from(reader.u8()?);
        if count > MAX_SERVICE_DESCRIPTORS {
            return Err(OverlayError::InvalidEncoding(
                "service catalog descriptor count exceeds limit",
            ));
        }
        let mut descriptors = Vec::with_capacity(count);
        for _ in 0..count {
            let id = reader.string()?;
            let kind = ServiceKind::parse(&reader.string()?)?;
            let label = reader.string()?;
            let locator = reader.string()?;
            let published_at_ms = reader.u64()?;
            let expires_at_ms = reader.u64()?;
            let descriptor = ServiceDescriptor {
                id,
                kind,
                label,
                locator,
                published_at_ms,
                expires_at_ms,
            };
            descriptor.validate()?;
            descriptors.push(descriptor);
        }
        reader.finish()?;
        let catalog = Self {
            identity,
            handle,
            descriptors,
        };
        catalog.validate_derived()?;
        for (index, descriptor) in catalog.descriptors.iter().enumerate() {
            if catalog
                .descriptors
                .iter()
                .skip(index.saturating_add(1))
                .any(|other| other.id == descriptor.id)
            {
                return Err(OverlayError::InvalidEncoding(
                    "duplicate service descriptor id",
                ));
            }
        }
        Ok(catalog)
    }

    /// Validates that the short handle derives from the catalog identity.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::RecordKeyMismatch`] or crypto errors.
    pub fn validate_derived(&self) -> Result<(), OverlayError> {
        let expected = ShortHandle::from_root_key(self.identity.verifying_key())
            .map_err(|_| OverlayError::InvalidEncoding("short handle derivation failed"))?;
        if expected.as_bytes() != &self.handle {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(())
    }

    /// Returns descriptors that have not expired at `now_ms`.
    #[must_use]
    pub fn active_descriptors(&self, now_ms: u64) -> Vec<ServiceDescriptor> {
        self.descriptors
            .iter()
            .filter(|descriptor| !descriptor.is_expired(now_ms))
            .cloned()
            .collect()
    }
}

/// Signed service catalog carried as a namespaced mutable DHT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedServiceCatalog {
    /// Namespaced mutable record carrying the catalog value.
    record: MutableRecord,
    /// Decoded catalog.
    catalog: ServiceCatalog,
}

impl SignedServiceCatalog {
    /// Signs a service catalog into a namespaced mutable DHT record.
    ///
    /// # Errors
    ///
    /// Returns config, crypto, encoding, or value-size errors.
    pub fn mint(
        identity_key: &SignatureKeyPair,
        sequence: u64,
        descriptors: Vec<ServiceDescriptor>,
    ) -> Result<Self, OverlayError> {
        let catalog = ServiceCatalog::new(identity_key.public_key(), descriptors)?;
        let value = catalog.encode_value()?;
        let record = MutableRecord::sign_namespaced(
            sequence,
            value,
            identity_key,
            SERVICE_CATALOG_NAMESPACE,
        )?;
        Ok(Self { record, catalog })
    }

    /// Decodes and verifies a service catalog from a namespaced mutable record.
    ///
    /// # Errors
    ///
    /// Returns record verification, namespace, identity/key, or decode errors.
    pub fn from_record(record: &MutableRecord) -> Result<Self, OverlayError> {
        record.verify()?;
        Self::from_verified_record(record)
    }

    /// Builds a signed service catalog from an already verified mutable record.
    ///
    /// # Errors
    ///
    /// Returns namespace, catalog decode, or identity/key mismatch errors.
    pub(crate) fn from_verified_record(record: &MutableRecord) -> Result<Self, OverlayError> {
        if record.namespace() != Some(SERVICE_CATALOG_NAMESPACE) {
            return Err(OverlayError::InvalidEncoding(
                "service catalog record namespace mismatch",
            ));
        }
        let catalog = ServiceCatalog::decode_value(record.value())?;
        if catalog.identity != *record.signer() {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(Self {
            record: record.clone(),
            catalog,
        })
    }

    /// Returns the DHT key for this catalog record.
    #[must_use]
    pub const fn dht_key(&self) -> DhtKey {
        self.record.key()
    }

    /// Returns the monotonic sequence counter.
    #[must_use]
    pub const fn sequence(&self) -> u64 {
        self.record.seq()
    }

    /// Returns the owner identity.
    #[must_use]
    pub const fn identity(&self) -> &DidKey {
        &self.catalog.identity
    }

    /// Returns the owner short handle bytes.
    #[must_use]
    pub const fn handle(&self) -> &[u8; 8] {
        &self.catalog.handle
    }

    /// Returns all advertised descriptors.
    #[must_use]
    pub fn descriptors(&self) -> &[ServiceDescriptor] {
        &self.catalog.descriptors
    }

    /// Returns the underlying mutable record.
    #[must_use]
    pub const fn record(&self) -> &MutableRecord {
        &self.record
    }

    /// Verifies record signature, namespace, identity binding, and value.
    ///
    /// # Errors
    ///
    /// Returns verification or decoding errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        let verified = Self::from_record(&self.record)?;
        if verified.catalog != self.catalog {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(())
    }
}

/// Returns the DHT key holding an identity's signed service catalog.
///
/// # Errors
///
/// Returns encoding or hashing errors.
pub fn service_catalog_key_for(public_key: &VerifyingKey) -> Result<DhtKey, OverlayError> {
    namespaced_mutable_key_for(SERVICE_CATALOG_NAMESPACE, public_key)
}

/// Validates a bounded identifier string (ASCII safe characters).
fn validate_identifier(value: &str, max_bytes: usize, field: &str) -> Result<(), OverlayError> {
    if value.is_empty()
        || value.len() > max_bytes
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err(OverlayError::InvalidEncoding(match field {
            "service descriptor id" => "invalid service descriptor id",
            _ => "invalid service descriptor field",
        }));
    }
    Ok(())
}

/// Validates a bounded printable text field.
fn validate_text(value: &str, max_bytes: usize, field: &str) -> Result<(), OverlayError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || value.len() > max_bytes
        || value.chars().any(|ch| ch < ' ' || ch == '\u{7f}')
    {
        return Err(OverlayError::InvalidEncoding(match field {
            "service descriptor label" => "invalid service descriptor label",
            "service descriptor locator" => "invalid service descriptor locator",
            _ => "invalid service descriptor field",
        }));
    }
    Ok(())
}
