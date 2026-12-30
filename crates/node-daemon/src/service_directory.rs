// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable directory of signed service catalogs learned from the peer/DHT
//! layer, plus local catalog minting helpers.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    reason = "service directory persistence mirrors bounded workspace store patterns"
)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use net_auth::DidKey;
use net_crypto::SignatureKeyPair;
use net_overlay::{
    DhtRecord, ServiceCatalog, ServiceDescriptor, SignedServiceCatalog, service_catalog_key_for,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// File name for durable learned service catalogs under the daemon state dir.
pub const SERVICE_DIRECTORY_FILE_NAME: &str = "service-descriptors.json";
/// Maximum learned remote service catalogs retained.
pub const MAX_LEARNED_SERVICE_CATALOGS: usize = 512;
/// Maximum persisted service directory bytes.
const MAX_SERVICE_DIRECTORY_BYTES: usize = 4 * 1024 * 1024;
/// Service directory schema version.
const SERVICE_DIRECTORY_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredServiceDirectory {
    version: u32,
    local_sequence: u64,
    learned_records: Vec<String>,
}

/// Durable local/learned signed service catalog directory.
#[derive(Debug, Clone, Default)]
pub struct ServiceDirectory {
    local_sequence: u64,
    local_catalog: Option<SignedServiceCatalog>,
    learned: BTreeMap<String, SignedServiceCatalog>,
    persist_path: Option<PathBuf>,
    pointers: Vec<ServiceDescriptor>,
    public_sites: Vec<ServiceDescriptor>,
}

impl ServiceDirectory {
    /// Opens/loads persisted learned catalogs from the daemon state directory.
    ///
    /// # Errors
    ///
    /// Returns corrupt-state, verification, limit, or I/O errors.
    pub fn open(state_dir: &Path) -> Result<Self, DaemonError> {
        let path = state_dir.join(SERVICE_DIRECTORY_FILE_NAME);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    persist_path: Some(path),
                    ..Self::default()
                });
            }
            Err(_) => {
                return Err(DaemonError::Io(String::from(
                    "cannot read service directory state",
                )));
            }
        };
        if bytes.len() > MAX_SERVICE_DIRECTORY_BYTES {
            return Err(DaemonError::Operation(String::from(
                "service directory state exceeds size limit",
            )));
        }
        let stored: StoredServiceDirectory = serde_json::from_slice(&bytes).map_err(|_| {
            DaemonError::Operation(String::from("service directory state file is corrupt"))
        })?;
        if stored.version != SERVICE_DIRECTORY_VERSION {
            return Err(DaemonError::Operation(String::from(
                "unsupported service directory state version",
            )));
        }
        if stored.learned_records.len() > MAX_LEARNED_SERVICE_CATALOGS {
            return Err(DaemonError::Operation(String::from(
                "service directory exceeds catalog limit",
            )));
        }
        let mut directory = Self {
            local_sequence: stored.local_sequence,
            local_catalog: None,
            learned: BTreeMap::new(),
            persist_path: Some(path),
            pointers: Vec::new(),
            public_sites: Vec::new(),
        };
        for encoded in stored.learned_records {
            let record_bytes = decode_hex(&encoded).ok_or_else(|| {
                DaemonError::Operation(String::from("service directory record is not valid hex"))
            })?;
            let owner = directory.ingest_record_inner(&record_bytes).map_err(|_| {
                DaemonError::Operation(String::from(
                    "service directory contains an invalid signed record",
                ))
            })?;
            if !directory.learned.contains_key(&owner) {
                return Err(DaemonError::Operation(String::from(
                    "service directory record was not retained",
                )));
            }
        }
        Ok(directory)
    }

    /// Replaces the directory pointers carried beside the service
    /// descriptors of the local catalog. Service descriptors keep priority
    /// when the catalog is full.
    pub fn set_directory_pointers(
        &mut self,
        marks: &[net_access::identity::DirectoryMark],
    ) -> Result<(), DaemonError> {
        self.pointers = marks
            .iter()
            .enumerate()
            .map(|(index, mark)| {
                ServiceDescriptor::new(
                    format!("{POINTER_PREFIX}{index}"),
                    net_overlay::ServiceKind::Other,
                    "Personal directory",
                    mark.locator(),
                    0,
                    0,
                )
                .map_err(|error| DaemonError::Operation(error.to_string()))
            })
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    /// Replaces the published sites carried in the local catalog.
    ///
    /// The catalog reaches every linked peer, so callers pass only sites
    /// with public visibility. Any other `p2p://site/` descriptor is removed
    /// when the catalog is minted, including one left in a cached catalog.
    pub fn set_public_sites(&mut self, sites: Vec<ServiceDescriptor>) {
        self.public_sites = sites
            .into_iter()
            .filter(|descriptor| {
                is_published_site(descriptor)
                    && descriptor.kind == net_overlay::ServiceKind::Site
                    && descriptor.validate().is_ok()
            })
            .collect();
    }

    /// Encodes a catalog for exchange with a peer.
    pub fn encode_catalog(catalog: &SignedServiceCatalog) -> Result<Vec<u8>, DaemonError> {
        DhtRecord::Mutable(catalog.record().clone())
            .encode()
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Ingests a catalog received directly from `peer`, which must be its
    /// signer, and returns its directory pointers.
    pub fn ingest_from_peer(
        &mut self,
        peer: &str,
        encoded: &[u8],
    ) -> Result<Vec<net_access::identity::DirectoryMark>, DaemonError> {
        let refuse = |reason: &str| DaemonError::Operation(String::from(reason));
        let DhtRecord::Mutable(record) = DhtRecord::decode_verified(encoded)
            .map_err(|error| DaemonError::Operation(error.to_string()))?
        else {
            return Err(refuse("catalog record must be signed"));
        };
        if endpoint_hex(record.signer().verifying_key()).as_deref() != Some(peer) {
            return Err(refuse("catalog was not signed by the sending peer"));
        }
        let catalog = SignedServiceCatalog::from_record(&record)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let marks = catalog
            .descriptors()
            .iter()
            .filter(|descriptor| is_directory_pointer(descriptor))
            .map(|descriptor| {
                net_access::identity::DirectoryMark::from_locator(&descriptor.locator)
                    .map_err(|error| DaemonError::Operation(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let owner = catalog.identity().to_did_string();
        let known = self.learned.get(&owner).is_some_and(|held| {
            held.sequence() == catalog.sequence()
                && held.record().value() == catalog.record().value()
        });
        if !known {
            self.ingest_record(encoded)?;
        }
        Ok(marks)
    }

    /// Returns the cached local catalog, when already minted in this process.
    #[must_use]
    pub const fn local_catalog(&self) -> Option<&SignedServiceCatalog> {
        self.local_catalog.as_ref()
    }

    /// Returns the last used local catalog sequence counter.
    #[must_use]
    pub const fn local_sequence(&self) -> u64 {
        self.local_sequence
    }

    /// Ensures a signed local catalog exists for the supplied descriptors.
    ///
    /// Reuses the cached record when the descriptor list is unchanged so
    /// repeated workspace reads do not churn DHT sequence counters.
    ///
    /// # Errors
    ///
    /// Returns validation, signing, limit, or persistence errors.
    pub fn ensure_local_catalog(
        &mut self,
        identity: &SignatureKeyPair,
        mut descriptors: Vec<ServiceDescriptor>,
    ) -> Result<SignedServiceCatalog, DaemonError> {
        descriptors.retain(|descriptor| {
            !is_directory_pointer(descriptor) && !is_published_site(descriptor)
        });
        let room = net_overlay::service::MAX_SERVICE_DESCRIPTORS.saturating_sub(descriptors.len());
        descriptors.extend(self.public_sites.iter().take(room).cloned());
        let room = net_overlay::service::MAX_SERVICE_DESCRIPTORS.saturating_sub(descriptors.len());
        descriptors.extend(self.pointers.iter().take(room).cloned());
        let identity_did = DidKey::from_verifying_key(identity.public_key().clone());
        if let Some(existing) = &self.local_catalog
            && existing.identity() == &identity_did
            && same_local_descriptors(existing.descriptors(), &descriptors)
        {
            return Ok(existing.clone());
        }
        self.local_sequence = self.local_sequence.saturating_add(1);
        let catalog = SignedServiceCatalog::mint(identity, self.local_sequence, descriptors)
            .map_err(|error| {
                DaemonError::Operation(format!("mint service catalog failed: {error}"))
            })?;
        self.local_catalog = Some(catalog.clone());
        self.save()?;
        Ok(catalog)
    }

    /// Verifies and stores one encoded signed service catalog DHT record.
    ///
    /// Returns the owner DID. A stale or replayed sequence is rejected.
    ///
    /// # Errors
    ///
    /// Returns decoding, verification, rollback, limit, or persistence errors.
    pub fn ingest_record(&mut self, encoded: &[u8]) -> Result<String, DaemonError> {
        let owner = self.ingest_record_inner(encoded)?;
        self.save()?;
        Ok(owner)
    }

    fn ingest_record_inner(&mut self, encoded: &[u8]) -> Result<String, DaemonError> {
        let record = DhtRecord::decode_verified(encoded).map_err(|error| {
            DaemonError::Operation(format!("invalid service descriptor record: {error}"))
        })?;
        let DhtRecord::Mutable(mutable) = record else {
            return Err(DaemonError::Operation(String::from(
                "service descriptor record must be mutable and signed",
            )));
        };
        let expected_key =
            service_catalog_key_for(mutable.signer().verifying_key()).map_err(|_| {
                DaemonError::Operation(String::from("service catalog key derivation failed"))
            })?;
        if mutable.key() != expected_key {
            return Err(DaemonError::Operation(String::from(
                "service descriptor record key does not match service catalog namespace",
            )));
        }
        let catalog = SignedServiceCatalog::from_record(&mutable).map_err(|error| {
            DaemonError::Operation(format!("invalid signed service catalog: {error}"))
        })?;
        let owner = catalog.identity().to_did_string();
        if let Some(existing) = self.learned.get(&owner) {
            if catalog.sequence() < existing.sequence()
                || (catalog.sequence() == existing.sequence()
                    && catalog.record().value() != existing.record().value())
            {
                return Err(DaemonError::Operation(String::from(
                    "stale service descriptor catalog sequence",
                )));
            }
            if catalog.sequence() == existing.sequence() {
                return Ok(owner);
            }
        }
        if self.learned.len() >= MAX_LEARNED_SERVICE_CATALOGS && !self.learned.contains_key(&owner)
        {
            return Err(DaemonError::Operation(String::from(
                "learned service catalog limit reached",
            )));
        }
        let _previous = self.learned.insert(owner.clone(), catalog);
        Ok(owner)
    }

    /// Verifies and stores one signed service catalog.
    ///
    /// # Errors
    ///
    /// Returns encoding, verification, rollback, limit, or persistence errors.
    pub fn ingest_catalog(
        &mut self,
        catalog: &SignedServiceCatalog,
    ) -> Result<String, DaemonError> {
        catalog
            .verify()
            .map_err(|error| DaemonError::Operation(format!("invalid service catalog: {error}")))?;
        let encoded = DhtRecord::Mutable(catalog.record().clone())
            .encode()
            .map_err(|error| {
                DaemonError::Operation(format!("encode service catalog failed: {error}"))
            })?;
        self.ingest_record(&encoded)
    }

    /// Finds a learned catalog matching a contact peer identifier, DID, or
    /// endpoint identifier derived from the catalog owner's public key.
    #[must_use]
    pub fn catalog_for_peer(&self, peer: &str) -> Option<&SignedServiceCatalog> {
        let trimmed = peer.trim();
        if let Some(catalog) = self.learned.get(trimmed) {
            return Some(catalog);
        }
        let lower = trimmed.to_ascii_lowercase();
        self.learned.values().find(|catalog| {
            catalog.identity().to_did_string() == trimmed
                || endpoint_hex(catalog.identity().verifying_key())
                    .is_some_and(|endpoint| endpoint == lower)
                || parse_did(trimmed).is_some_and(|did| did == *catalog.identity())
        })
    }

    /// Returns the number of learned remote catalogs.
    #[must_use]
    pub fn learned_count(&self) -> usize {
        self.learned.len()
    }

    fn save(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };
        let learned_records = self
            .learned
            .values()
            .map(|catalog| {
                DhtRecord::Mutable(catalog.record().clone())
                    .encode()
                    .map(|bytes| encode_hex(&bytes))
                    .map_err(|error| {
                        DaemonError::Operation(format!(
                            "encode service catalog record failed: {error}"
                        ))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let stored = StoredServiceDirectory {
            version: SERVICE_DIRECTORY_VERSION,
            local_sequence: self.local_sequence,
            learned_records,
        };
        let bytes = serde_json::to_vec(&stored).map_err(|_| {
            DaemonError::Operation(String::from("cannot encode service directory state"))
        })?;
        if bytes.len() > MAX_SERVICE_DIRECTORY_BYTES {
            return Err(DaemonError::Operation(String::from(
                "service directory state exceeds size limit",
            )));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| {
                DaemonError::Io(String::from("cannot create service directory state dir"))
            })?;
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, &bytes)
            .map_err(|_| DaemonError::Io(String::from("cannot write service directory state")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            drop(fs::set_permissions(
                &temp,
                fs::Permissions::from_mode(0o600),
            ));
        }
        fs::rename(&temp, path)
            .map_err(|_| DaemonError::Io(String::from("cannot persist service directory state")))?;
        Ok(())
    }
}

/// Compares local descriptors ignoring the refreshed publication timestamp.
const POINTER_PREFIX: &str = "directory:";

/// Identifier prefix of published site descriptors.
pub(crate) const PUBLISHED_SITE_PREFIX: &str = "site:";

fn is_published_site(descriptor: &ServiceDescriptor) -> bool {
    descriptor.id.starts_with(PUBLISHED_SITE_PREFIX)
        || descriptor
            .locator
            .get(..11)
            .is_some_and(|start| start.eq_ignore_ascii_case("p2p://site/"))
}

pub(crate) fn is_directory_pointer(descriptor: &ServiceDescriptor) -> bool {
    descriptor.kind == net_overlay::ServiceKind::Other && descriptor.id.starts_with(POINTER_PREFIX)
}

fn same_local_descriptors(left: &[ServiceDescriptor], right: &[ServiceDescriptor]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(existing, candidate)| {
            existing.id == candidate.id
                && existing.kind == candidate.kind
                && existing.label == candidate.label
                && existing.locator == candidate.locator
                && existing.expires_at_ms == candidate.expires_at_ms
        })
}

/// Derives the lowercase 32-character mesh endpoint hex for an identity key.
fn endpoint_hex(public_key: &net_crypto::VerifyingKey) -> Option<String> {
    let endpoint = net_mesh::EndpointId::from_public_key(public_key.as_bytes()).ok()?;
    Some(endpoint.to_string())
}

/// Parses a DID string when it is a valid `did:key` principal.
fn parse_did(text: &str) -> Option<DidKey> {
    DidKey::parse(text).ok()
}

/// Encodes bytes as lowercase hex.
fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _written = write!(out, "{byte:02x}");
    }
    out
}

/// Decodes strict lowercase/uppercase even-length hex.
fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len().saturating_div(2));
    let bytes = text.as_bytes();
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        out.push((high << 4) | low);
    }
    Some(out)
}

/// Maps one ASCII hex digit to its nibble value.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => byte.checked_sub(b'a')?.checked_add(10),
        b'A'..=b'F' => byte.checked_sub(b'A')?.checked_add(10),
        _ => None,
    }
}

/// Builds a validated local catalog descriptor helper used by daemon tests.
pub fn test_descriptor(
    id: &str,
    kind: net_overlay::ServiceKind,
    label: &str,
    locator: &str,
    published_at_ms: u64,
) -> Result<ServiceDescriptor, DaemonError> {
    ServiceDescriptor::new(id, kind, label, locator, published_at_ms, 0)
        .map_err(|error| DaemonError::Operation(format!("invalid service descriptor: {error}")))
}

/// Builds a validated local service catalog value without signing.
pub fn local_catalog(
    identity: &SignatureKeyPair,
    descriptors: Vec<ServiceDescriptor>,
) -> Result<ServiceCatalog, DaemonError> {
    ServiceCatalog::new(identity.public_key(), descriptors)
        .map_err(|error| DaemonError::Operation(format!("invalid service catalog: {error}")))
}
