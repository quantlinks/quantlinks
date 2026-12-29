// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Personal identities: signed device directories, enrollment requests, and
//! the rules that order successive directories.

use serde::{Deserialize, Serialize};

use crate::capability::ResourceId;
use crate::content::{CLOCK_SKEW_SECS, EncryptionKey, RecipientKey};
use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, hex, verify_signature};
use crate::wire::domain_bytes;

const DIRECTORY_DOMAIN: &[u8] = b"quantlinks.integration.directory.v2\0";
const ENROLL_DOMAIN: &[u8] = b"quantlinks.integration.device-request.v2\0";
/// Most devices one directory may list.
pub const MAX_DEVICES: usize = 32;
/// Most directories one node advertises to its peers.
pub const MAX_ADVERTISED: usize = 10;
/// Lifetime used when a caller names none.
pub const DEFAULT_DIRECTORY_LIFETIME: u64 = 30 * 86_400;
/// Furthest ahead of the accepting clock a directory may expire.
pub const MAX_DIRECTORY_LIFETIME: u64 = 366 * 86_400;
/// Statement shown whenever devices are removed or replaced.
pub const PRIOR_CONTENT_NOTICE: &str = "Removed devices receive no new content, but they can still read content encrypted to them earlier.";

fn invalid(message: &str) -> AccessError {
    AccessError::Invalid(message.into())
}

/// One enrolled device in a personal identity's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeviceEntry {
    /// Device identifier chosen by the identity owner.
    pub device_id: String,
    /// Encryption public key used to wrap content keys.
    #[serde(with = "crate::wire::encryption_key")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::schema::encryption_key")
    )]
    pub encryption_key: EncryptionKey,
}

/// Node and mailbox that accept content for an identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DirectoryHost {
    /// Mesh endpoint of the hosting node.
    pub endpoint: String,
    /// Mailbox on that node.
    pub mailbox: String,
}

impl DirectoryHost {
    fn validate(&self) -> Result<(), AccessError> {
        if self.endpoint.is_empty()
            || self.endpoint.len() > 128
            || !self.endpoint.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(invalid("invalid directory host endpoint"));
        }
        ResourceId::new(self.mailbox.as_str()).map(drop)
    }
}

/// Signed body of a device directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeviceDirectoryBody {
    /// Personal identity signing key.
    #[serde(with = "crate::wire::public_key")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::schema::public_key")
    )]
    pub identity: PublicKey,
    /// Monotonic directory version. Senders must not use a lower version.
    pub version: u64,
    /// Unix time after which senders must treat the directory as stale.
    pub expires_at: u64,
    /// Where content is delivered. Without it the directory stays local.
    pub host: Option<DirectoryHost>,
    /// Devices eligible for newly wrapped content.
    pub devices: Vec<DeviceEntry>,
    /// Enrolled devices that the owner explicitly marked as nodes.
    pub node_devices: Vec<String>,
}

/// Choices for issuing one directory version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryTerms {
    /// Version to issue.
    pub version: u64,
    /// Expiry in Unix seconds.
    pub expires_at: u64,
    /// Hosting node.
    pub host: Option<DirectoryHost>,
    /// Enrolled devices.
    pub devices: Vec<DeviceEntry>,
    /// Identifiers of enrolled devices that are nodes.
    pub node_devices: Vec<String>,
}

/// What a holder remembers about the newest accepted directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DirectoryMark {
    /// Identifier of the identity key.
    pub identity: String,
    /// Accepted version.
    pub version: u64,
    /// Digest of the accepted body.
    pub digest: String,
}

impl DirectoryMark {
    /// Whether this mark has the shape produced by [`DeviceDirectory::mark`].
    pub fn validate(&self) -> Result<(), AccessError> {
        if is_digest(&self.identity) && is_digest(&self.digest) {
            Ok(())
        } else {
            Err(invalid("malformed directory pointer"))
        }
    }

    /// Catalog locator for this pointer.
    #[must_use]
    pub fn locator(&self) -> String {
        format!("qldir://{}/{}/{}", self.identity, self.version, self.digest)
    }

    /// Parses a catalog locator produced by [`DirectoryMark::locator`].
    pub fn from_locator(locator: &str) -> Result<Self, AccessError> {
        let malformed = || invalid("malformed directory locator");
        let mut parts = locator
            .strip_prefix("qldir://")
            .ok_or_else(malformed)?
            .split('/');
        let mark = Self {
            identity: parts.next().ok_or_else(malformed)?.to_owned(),
            version: parts
                .next()
                .and_then(|text| text.parse().ok())
                .ok_or_else(malformed)?,
            digest: parts.next().ok_or_else(malformed)?.to_owned(),
        };
        mark.validate()?;
        if mark.locator() != locator {
            return Err(malformed());
        }
        Ok(mark)
    }

    /// Judges a later sighting. Returns whether it advances this mark; the
    /// same directory again is accepted without change.
    pub fn succeeds(&self, next: &Self) -> Result<bool, AccessError> {
        if self.identity != next.identity {
            return Err(AccessError::Authentication);
        }
        match next.version.cmp(&self.version) {
            core::cmp::Ordering::Less => Err(AccessError::Rollback),
            core::cmp::Ordering::Equal if self.digest != next.digest => Err(AccessError::Conflict),
            core::cmp::Ordering::Equal => Ok(false),
            core::cmp::Ordering::Greater => Ok(true),
        }
    }
}

/// Whether `text` is shaped like an identity identifier or digest.
#[must_use]
pub fn is_digest(text: &str) -> bool {
    text.len() == 96
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Rejects an expired directory and one valid implausibly far ahead.
pub fn check_freshness(expires_at: u64, now: u64) -> Result<(), AccessError> {
    if now >= expires_at {
        return Err(AccessError::Expired);
    }
    if expires_at
        > now
            .saturating_add(MAX_DIRECTORY_LIFETIME)
            .saturating_add(CLOCK_SKEW_SECS)
    {
        return Err(invalid("directory lifetime is too long"));
    }
    Ok(())
}

/// A personal identity's signed device directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeviceDirectory {
    /// Signed entries.
    pub body: DeviceDirectoryBody,
    /// Signature by the personal identity key.
    #[serde(with = "crate::wire::signature")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::signature"))]
    pub signature: SignatureBytes,
}

impl DeviceDirectory {
    /// Creates a node-local directory that expires after the default lifetime.
    /// Removing a device prevents it from receiving newly wrapped content but
    /// cannot erase content already held.
    pub fn create(
        identity: &KeyPair,
        version: u64,
        devices: Vec<DeviceEntry>,
    ) -> Result<Self, AccessError> {
        Self::issue(
            identity,
            DirectoryTerms {
                version,
                expires_at: crate::channel::unix_now().saturating_add(DEFAULT_DIRECTORY_LIFETIME),
                host: None,
                devices,
                node_devices: Vec::new(),
            },
        )
    }

    /// Validates and signs one directory version.
    pub fn issue(identity: &KeyPair, terms: DirectoryTerms) -> Result<Self, AccessError> {
        let body = DeviceDirectoryBody {
            identity: identity.public_key(),
            version: terms.version,
            expires_at: terms.expires_at,
            host: terms.host,
            devices: terms.devices,
            node_devices: terms.node_devices,
        };
        validate(&body)?;
        let signature = identity.sign(&domain_bytes(DIRECTORY_DOMAIN, &body)?)?;
        Ok(Self { body, signature })
    }

    /// The terms needed to issue a later version with the same contents.
    #[must_use]
    pub fn terms(&self) -> DirectoryTerms {
        DirectoryTerms {
            version: self.body.version,
            expires_at: self.body.expires_at,
            host: self.body.host.clone(),
            devices: self.body.devices.clone(),
            node_devices: self.body.node_devices.clone(),
        }
    }

    /// Returns recipient keys for sealing new objects to every enrolled device.
    pub fn recipient_keys(&self) -> Result<Vec<RecipientKey>, AccessError> {
        self.verify()?;
        self.body
            .devices
            .iter()
            .map(|device| {
                Ok(RecipientKey {
                    key_id: device.encryption_key.key_id()?,
                    key: device.encryption_key.clone(),
                })
            })
            .collect()
    }

    fn successor(&self, identity: &KeyPair, version: u64) -> Result<DirectoryTerms, AccessError> {
        self.verify()?;
        if identity.public_key() != self.body.identity {
            return Err(AccessError::Authentication);
        }
        if version <= self.body.version {
            return Err(AccessError::Conflict);
        }
        Ok(DirectoryTerms {
            version,
            ..self.terms()
        })
    }

    /// Creates a newer signed directory with one device added.
    pub fn with_added_device(
        &self,
        identity: &KeyPair,
        version: u64,
        entry: DeviceEntry,
    ) -> Result<Self, AccessError> {
        let mut terms = self.successor(identity, version)?;
        terms.devices.push(entry);
        Self::issue(identity, terms)
    }

    /// Creates a newer signed directory with one device removed. The last
    /// device cannot be removed.
    pub fn with_removed_device(
        &self,
        identity: &KeyPair,
        version: u64,
        device_id: &str,
    ) -> Result<Self, AccessError> {
        let mut terms = self.successor(identity, version)?;
        let before = terms.devices.len();
        terms.devices.retain(|device| device.device_id != device_id);
        terms.node_devices.retain(|known| known != device_id);
        if terms.devices.len() == before {
            return Err(invalid("unknown device identifier"));
        }
        Self::issue(identity, terms)
    }

    /// Verifies the directory signature and contents. Expiry is separate
    /// because an expired directory still anchors rollback protection.
    pub fn verify(&self) -> Result<(), AccessError> {
        validate(&self.body)?;
        verify_signature(
            &self.body.identity,
            &domain_bytes(DIRECTORY_DOMAIN, &self.body)?,
            &self.signature,
        )
    }

    /// Fails when senders should no longer trust this directory.
    pub fn check_fresh(&self, now: u64) -> Result<(), AccessError> {
        check_freshness(self.body.expires_at, now)
    }

    /// Pointer identifying this version's signed content.
    pub fn mark(&self) -> Result<DirectoryMark, AccessError> {
        let digest = net_crypto::hash::sha384(&domain_bytes(DIRECTORY_DOMAIN, &self.body)?)?;
        Ok(DirectoryMark {
            identity: self.body.identity.identifier(),
            version: self.body.version,
            digest: hex(&digest),
        })
    }

    /// Whether `device_id` was enrolled as a node.
    #[must_use]
    pub fn is_node(&self, device_id: &str) -> bool {
        self.body
            .node_devices
            .iter()
            .any(|known| known == device_id)
    }
}

fn validate_device(device_id: &str) -> Result<(), AccessError> {
    if device_id.is_empty() || device_id.len() > 128 || device_id.chars().any(char::is_control) {
        return Err(invalid("invalid device identifier"));
    }
    Ok(())
}

fn validate(body: &DeviceDirectoryBody) -> Result<(), AccessError> {
    if let Some(host) = &body.host {
        host.validate()?;
    }
    let devices = &body.devices;
    if devices.is_empty() || devices.len() > MAX_DEVICES {
        return Err(invalid("a device directory must contain 1..=32 devices"));
    }
    for (index, device) in devices.iter().enumerate() {
        validate_device(&device.device_id)?;
        for prior in devices.get(..index).unwrap_or(&[]) {
            if prior.device_id == device.device_id {
                return Err(invalid("duplicate device identifier"));
            }
            if prior.encryption_key == device.encryption_key {
                return Err(invalid("duplicate device key"));
            }
        }
    }
    for (index, node) in body.node_devices.iter().enumerate() {
        if !devices.iter().any(|device| device.device_id == *node)
            || body.node_devices.get(..index).unwrap_or(&[]).contains(node)
        {
            return Err(invalid("invalid node device"));
        }
    }
    Ok(())
}

/// Public request from a device that wants to join an identity. Its
/// encryption key cannot sign, so the owner authenticates the request by
/// comparing fingerprints out of band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeviceRequest {
    /// The device.
    pub device: DeviceEntry,
    /// Whether the requester is a node rather than a personal device.
    pub node: bool,
}

impl DeviceRequest {
    /// Fingerprint to compare on both devices. It covers every field.
    pub fn fingerprint(&self) -> Result<String, AccessError> {
        validate_device(&self.device.device_id)?;
        let digest = net_crypto::hash::sha384(&domain_bytes(ENROLL_DOMAIN, self)?)?;
        let text = hex(digest.get(..16).unwrap_or(&digest));
        let groups: Vec<String> = text
            .as_bytes()
            .chunks(4)
            .map(|group| String::from_utf8_lossy(group).into_owned())
            .collect();
        Ok(groups.join("-"))
    }

    /// Releases the entry only when the compared fingerprint matches and a
    /// node requester was explicitly allowed.
    pub fn confirm(&self, compared: &str, allow_node: bool) -> Result<DeviceEntry, AccessError> {
        let normalize = |text: &str| -> String {
            text.chars()
                .filter(|symbol| *symbol != '-' && !symbol.is_whitespace())
                .map(|symbol| symbol.to_ascii_lowercase())
                .collect()
        };
        if normalize(compared) != normalize(&self.fingerprint()?) {
            return Err(AccessError::Authentication);
        }
        if self.node && !allow_node {
            return Err(invalid(
                "enrolling a node lets that node read personal content and needs explicit consent",
            ));
        }
        Ok(self.device.clone())
    }
}
