// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Kademlia-style DHT records for E2+ envelopes.
//!
//! Mutable signed records live under hash(publicKey) with monotonic sequence
//! counters, immutable records are content-addressed, and records are verified
//! with routing table plumbing.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "bucket index and key-length math are bounded by fixed SHA-384 key sizes"
)]

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::net::SocketAddr;

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};
use net_envelope::{Envelope, HardCutoff, enforce_cutoff};

use crate::error::OverlayError;
use crate::wire::{OverlayReader, put_bytes, put_key, put_str, put_u8, put_u64};

/// SHA-384 DHT key/hash length.
pub const DHT_KEY_LEN: usize = 48;
/// Maximum mutable/immutable record value length in bytes.
pub const MAX_DHT_VALUE_BYTES: usize = 16 * 1024;
/// Maximum encoded DHT record size in bytes.
pub const MAX_DHT_RECORD_BYTES: usize = 128 * 1024;
/// Maximum verified records retained by one DHT node.
pub const MAX_DHT_RECORDS: usize = 4_096;
/// Default Kademlia k-bucket capacity.
pub const DEFAULT_K: usize = 20;
/// Maximum routing table peers accepted in a find request.
pub const MAX_FIND_LIMIT: usize = 64;
/// Domain separator for mutable record keys.
const MUTABLE_KEY_DOMAIN: &[u8] = b"quantlinks.dht.mutable-key.v1";
/// Maximum namespaced mutable record namespace length in bytes.
pub const MAX_MUTABLE_NAMESPACE_BYTES: usize = 128;
/// Domain separator for mutable record signatures.
const MUTABLE_SIGN_DOMAIN: &[u8] = b"quantlinks.dht.mutable-record.v1";
/// Domain separator for immutable content keys.
const IMMUTABLE_KEY_DOMAIN: &[u8] = b"quantlinks.dht.immutable-key.v1";

/// A 48-byte DHT key (SHA-384).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DhtKey([u8; DHT_KEY_LEN]);

impl DhtKey {
    /// Constructs a DHT key from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; DHT_KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// Borrows raw key bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; DHT_KEY_LEN] {
        &self.0
    }
}

/// Derives the mutable record key `SHA-384("mutable-key" || publicKey)`.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] if hashing fails.
pub fn mutable_key_for(public_key: &VerifyingKey) -> Result<DhtKey, OverlayError> {
    let mut payload = Vec::with_capacity(MUTABLE_KEY_DOMAIN.len() + public_key.as_bytes().len());
    payload.extend_from_slice(MUTABLE_KEY_DOMAIN);
    payload.extend_from_slice(public_key.as_bytes());
    let digest = sha384(&payload).map_err(|_| OverlayError::InvalidEncoding("hash failed"))?;
    Ok(DhtKey::from_bytes(digest))
}

/// Validates a mutable-record namespace string.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] for empty, oversized, or
/// control-character namespaces.
pub fn validate_mutable_namespace(namespace: &str) -> Result<(), OverlayError> {
    if namespace.is_empty()
        || namespace.len() > MAX_MUTABLE_NAMESPACE_BYTES
        || namespace.chars().any(|ch| ch < ' ' || ch == '\u{7f}')
    {
        return Err(OverlayError::InvalidEncoding(
            "invalid mutable record namespace",
        ));
    }
    Ok(())
}

/// Derives a namespaced mutable record key
/// `SHA-384("mutable-key" || namespace || publicKey)`.
///
/// Namespaces let one identity publish independent signed records (for example
/// peer bindings and service catalogs) without sharing mutable sequence state.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] for invalid namespaces or hashing
/// failures.
pub fn namespaced_mutable_key_for(
    namespace: &str,
    public_key: &VerifyingKey,
) -> Result<DhtKey, OverlayError> {
    validate_mutable_namespace(namespace)?;
    let mut payload = Vec::with_capacity(
        MUTABLE_KEY_DOMAIN.len() + namespace.len() + public_key.as_bytes().len(),
    );
    payload.extend_from_slice(MUTABLE_KEY_DOMAIN);
    put_str(&mut payload, namespace)?;
    payload.extend_from_slice(public_key.as_bytes());
    let digest = sha384(&payload).map_err(|_| OverlayError::InvalidEncoding("hash failed"))?;
    Ok(DhtKey::from_bytes(digest))
}

/// Derives the immutable content key `SHA-384("immutable-key" || value)`.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidEncoding`] if the value is oversized or hashing fails.
pub fn immutable_key_for(value: &[u8]) -> Result<DhtKey, OverlayError> {
    if value.len() > MAX_DHT_VALUE_BYTES {
        return Err(OverlayError::InvalidEncoding("DHT value too large"));
    }
    let mut payload = Vec::with_capacity(IMMUTABLE_KEY_DOMAIN.len() + value.len());
    payload.extend_from_slice(IMMUTABLE_KEY_DOMAIN);
    payload.extend_from_slice(value);
    let digest = sha384(&payload).map_err(|_| OverlayError::InvalidEncoding("hash failed"))?;
    Ok(DhtKey::from_bytes(digest))
}

/// Mutable signed DHT record keyed under `hash(publicKey)` with monotonic seq.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutableRecord {
    /// Key under `hash(publicKey)`.
    key: DhtKey,
    /// Monotonic sequence counter.
    seq: u64,
    /// Opaque record value.
    value: Vec<u8>,
    /// Signer principal.
    signer: DidKey,
    /// ML-DSA-87 signature over domain || key || seq || value.
    signature: Vec<u8>,
    /// Optional namespace for a namespaced mutable record.
    namespace: Option<String>,
}

impl MutableRecord {
    /// Signs a new mutable record under the signer's public key hash.
    ///
    /// # Errors
    ///
    /// Returns over-size or signing errors.
    pub fn sign(
        seq: u64,
        value: Vec<u8>,
        keypair: &SignatureKeyPair,
    ) -> Result<Self, OverlayError> {
        if value.len() > MAX_DHT_VALUE_BYTES {
            return Err(OverlayError::InvalidEncoding("DHT value too large"));
        }
        let signer = DidKey::from_verifying_key(keypair.public_key().clone());
        let key = mutable_key_for(signer.verifying_key())?;
        let payload = mutable_sign_payload(&key, seq, &value)?;
        let signature = sign(keypair.secret_key(), &payload)
            .map_err(|_| OverlayError::InvalidEncoding("mutable record sign failed"))?;
        Ok(Self {
            key,
            seq,
            value,
            signer,
            signature: signature.as_bytes().to_vec(),
            namespace: None,
        })
    }

    /// Signs a new mutable record in an explicit namespace.
    ///
    /// # Errors
    ///
    /// Returns namespace, over-size, or signing errors.
    pub fn sign_namespaced(
        seq: u64,
        value: Vec<u8>,
        keypair: &SignatureKeyPair,
        namespace: &str,
    ) -> Result<Self, OverlayError> {
        validate_mutable_namespace(namespace)?;
        if value.len() > MAX_DHT_VALUE_BYTES {
            return Err(OverlayError::InvalidEncoding("DHT value too large"));
        }
        let signer = DidKey::from_verifying_key(keypair.public_key().clone());
        let key = namespaced_mutable_key_for(namespace, signer.verifying_key())?;
        let payload = mutable_sign_payload(&key, seq, &value)?;
        let signature = sign(keypair.secret_key(), &payload)
            .map_err(|_| OverlayError::InvalidEncoding("mutable record sign failed"))?;
        Ok(Self {
            key,
            seq,
            value,
            signer,
            signature: signature.as_bytes().to_vec(),
            namespace: Some(namespace.to_string()),
        })
    }

    /// Returns the record key.
    #[must_use]
    pub const fn key(&self) -> DhtKey {
        self.key
    }

    /// Returns the sequence counter.
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// Returns the value bytes.
    #[must_use]
    pub const fn value(&self) -> &[u8] {
        self.value.as_slice()
    }

    /// Returns the signer principal.
    #[must_use]
    pub const fn signer(&self) -> &DidKey {
        &self.signer
    }

    /// Returns the optional mutable-record namespace.
    #[must_use]
    pub fn namespace(&self) -> Option<&str> {
        self.namespace.as_deref()
    }

    /// Verifies key derivation, signature, and bounds.
    ///
    /// # Errors
    ///
    /// Returns key mismatch, signature, or encoding errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        if self.value.len() > MAX_DHT_VALUE_BYTES {
            return Err(OverlayError::InvalidEncoding("DHT value too large"));
        }
        let expected = match &self.namespace {
            Some(namespace) => namespaced_mutable_key_for(namespace, self.signer.verifying_key())?,
            None => mutable_key_for(self.signer.verifying_key())?,
        };
        if expected != self.key {
            return Err(OverlayError::RecordKeyMismatch);
        }
        let payload = mutable_sign_payload(&self.key, self.seq, &self.value)?;
        let signature =
            Signature::from_bytes(&self.signature).map_err(|_| OverlayError::SignatureInvalid)?;
        verify(self.signer.verifying_key(), &payload, &signature)
            .map_err(|_| OverlayError::SignatureInvalid)
    }
}

/// Immutable content-addressed DHT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImmutableRecord {
    /// Content hash key.
    key: DhtKey,
    /// Content bytes.
    value: Vec<u8>,
}

impl ImmutableRecord {
    /// Creates an immutable record and derives its content key.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized values or hashing failures.
    pub fn new(value: Vec<u8>) -> Result<Self, OverlayError> {
        let key = immutable_key_for(&value)?;
        Ok(Self { key, value })
    }

    /// Returns the content key.
    #[must_use]
    pub const fn key(&self) -> DhtKey {
        self.key
    }

    /// Returns the content value.
    #[must_use]
    pub const fn value(&self) -> &[u8] {
        self.value.as_slice()
    }

    /// Verifies content hash key derivation.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::RecordKeyMismatch`] or encoding errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        if immutable_key_for(&self.value)? != self.key {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(())
    }
}

/// Unified DHT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DhtRecord {
    /// Mutable signed record under hash(publicKey).
    Mutable(MutableRecord),
    /// Immutable content-addressed record.
    Immutable(ImmutableRecord),
}

impl DhtRecord {
    /// Returns the record key.
    #[must_use]
    pub const fn key(&self) -> DhtKey {
        match self {
            Self::Mutable(record) => record.key(),
            Self::Immutable(record) => record.key(),
        }
    }

    /// Returns whether this is a mutable record.
    #[must_use]
    pub const fn is_mutable(&self) -> bool {
        matches!(self, Self::Mutable(_))
    }

    /// Returns the record value.
    #[must_use]
    pub const fn value(&self) -> &[u8] {
        match self {
            Self::Mutable(record) => record.value(),
            Self::Immutable(record) => record.value(),
        }
    }

    /// Verifies record key derivation and signature (mutable).
    ///
    /// # Errors
    ///
    /// Returns record/signature/key errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        match self {
            Self::Mutable(record) => record.verify(),
            Self::Immutable(record) => record.verify(),
        }
    }

    /// Encodes the record canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, OverlayError> {
        let mut out = Vec::new();
        match self {
            Self::Mutable(record) => {
                if let Some(namespace) = &record.namespace {
                    put_u8(&mut out, 3);
                    put_str(&mut out, namespace)?;
                } else {
                    put_u8(&mut out, 1);
                }
                put_key(&mut out, record.key.as_bytes());
                put_u64(&mut out, record.seq);
                put_str(&mut out, &record.signer.to_did_string())?;
                put_bytes(&mut out, &record.value)?;
                put_bytes(&mut out, &record.signature)?;
            }
            Self::Immutable(record) => {
                put_u8(&mut out, 2);
                put_key(&mut out, record.key.as_bytes());
                put_bytes(&mut out, &record.value)?;
            }
        }
        if out.len() > MAX_DHT_RECORD_BYTES {
            return Err(OverlayError::InvalidEncoding("DHT record too large"));
        }
        Ok(out)
    }

    /// Decodes a record strictly from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed or oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_DHT_RECORD_BYTES {
            return Err(OverlayError::InvalidEncoding("DHT record too large"));
        }
        let mut reader = OverlayReader::new(bytes);
        let tag = reader.u8()?;
        let record = match tag {
            1 => {
                let key = DhtKey::from_bytes(reader.key()?);
                let seq = reader.u64()?;
                let signer_text = reader.string()?;
                let signer = DidKey::parse(&signer_text)
                    .map_err(|_| OverlayError::InvalidEncoding("invalid signer DID"))?;
                let value = reader.bytes()?;
                if value.len() > MAX_DHT_VALUE_BYTES {
                    return Err(OverlayError::InvalidEncoding("DHT value too large"));
                }
                let signature = reader.bytes()?;
                Self::Mutable(MutableRecord {
                    key,
                    seq,
                    value,
                    signer,
                    signature,
                    namespace: None,
                })
            }
            3 => {
                let namespace = reader.string()?;
                validate_mutable_namespace(&namespace)?;
                let key = DhtKey::from_bytes(reader.key()?);
                let seq = reader.u64()?;
                let signer_text = reader.string()?;
                let signer = DidKey::parse(&signer_text)
                    .map_err(|_| OverlayError::InvalidEncoding("invalid signer DID"))?;
                let value = reader.bytes()?;
                if value.len() > MAX_DHT_VALUE_BYTES {
                    return Err(OverlayError::InvalidEncoding("DHT value too large"));
                }
                let signature = reader.bytes()?;
                Self::Mutable(MutableRecord {
                    key,
                    seq,
                    value,
                    signer,
                    signature,
                    namespace: Some(namespace),
                })
            }
            2 => {
                let key = DhtKey::from_bytes(reader.key()?);
                let value = reader.bytes()?;
                if value.len() > MAX_DHT_VALUE_BYTES {
                    return Err(OverlayError::InvalidEncoding("DHT value too large"));
                }
                Self::Immutable(ImmutableRecord { key, value })
            }
            _ => return Err(OverlayError::InvalidEncoding("unknown DHT record tag")),
        };
        reader.finish()?;
        Ok(record)
    }

    /// Decodes and verifies a record.
    ///
    /// # Errors
    ///
    /// Returns decoding, key, or signature errors.
    pub fn decode_verified(bytes: &[u8]) -> Result<Self, OverlayError> {
        let record = Self::decode(bytes)?;
        record.verify()?;
        Ok(record)
    }
}

/// Outcome of storing a DHT record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutOutcome {
    /// New key stored.
    Stored,
    /// Existing mutable record replaced by higher sequence.
    Replaced,
    /// Identical immutable record already present.
    Idempotent,
}

/// Enforces the DHT discovery envelope cutoff (E2 and above only).
///
/// # Errors
///
/// Returns [`OverlayError::DhtCutoff`] below E2.
pub fn ensure_dht_envelope(envelope: Envelope) -> Result<(), OverlayError> {
    enforce_cutoff(envelope, HardCutoff::DhtDiscovery)
        .map_err(|_| OverlayError::DhtCutoff("DHT discovery is not permitted below E2"))
}

/// Routing table peer contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerContact {
    /// Peer DHT key.
    pub key: DhtKey,
    /// Reachable peer socket address (identity-bound via signed records).
    pub address: SocketAddr,
}

/// Kademlia-style routing table with fixed-size k-buckets by XOR distance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingTable {
    /// Local node key.
    local: DhtKey,
    /// Maximum peers per bucket.
    k: usize,
    /// Buckets keyed by leading common-prefix length of XOR distance.
    buckets: BTreeMap<u32, Vec<PeerContact>>,
}

impl RoutingTable {
    /// Creates an empty routing table.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] when `k` is zero.
    pub const fn new(local: DhtKey, k: usize) -> Result<Self, OverlayError> {
        if k == 0 {
            return Err(OverlayError::InvalidConfig(
                "routing table bucket size must be non-zero",
            ));
        }
        Ok(Self {
            local,
            k,
            buckets: BTreeMap::new(),
        })
    }

    /// Returns the local key.
    #[must_use]
    pub const fn local_key(&self) -> DhtKey {
        self.local
    }

    /// Returns total known peers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buckets.values().map(Vec::len).sum()
    }

    /// Returns whether the table has no peers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Inserts or updates a peer contact, keeping buckets bounded.
    ///
    /// Returns whether the peer was newly inserted or updated.
    pub fn add_peer(&mut self, contact: PeerContact) -> bool {
        if contact.key == self.local {
            return false;
        }
        let bucket_index = bucket_index(&self.local, &contact.key);
        let Some(bucket) = self.buckets.get_mut(&bucket_index) else {
            self.buckets.insert(bucket_index, vec![contact]);
            return true;
        };
        if let Some(existing) = bucket.iter_mut().find(|peer| peer.key == contact.key) {
            *existing = contact;
            return true;
        }
        if bucket.len() < self.k {
            bucket.push(contact);
            return true;
        }
        // Keep the closest peers to the local key in the full bucket.
        let new_distance = xor_distance(&self.local, &contact.key);
        let Some(first) = bucket.first() else {
            bucket.push(contact);
            return true;
        };
        let mut worst_index = 0;
        let mut worst_distance = xor_distance(&self.local, &first.key);
        for (index, peer) in bucket.iter().enumerate() {
            let distance = xor_distance(&self.local, &peer.key);
            if distance > worst_distance {
                worst_distance = distance;
                worst_index = index;
            }
        }
        if new_distance < worst_distance
            && let Some(slot) = bucket.get_mut(worst_index)
        {
            *slot = contact;
            return true;
        }
        false
    }

    /// Removes a peer by key.
    pub fn remove_peer(&mut self, key: &DhtKey) -> bool {
        let bucket_index = bucket_index(&self.local, key);
        let Some(bucket) = self.buckets.get_mut(&bucket_index) else {
            return false;
        };
        let before = bucket.len();
        bucket.retain(|peer| peer.key != *key);
        before != bucket.len()
    }

    /// Returns up to `limit` peers closest to `target` by XOR distance.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for zero or excessive limits.
    pub fn find_closest(
        &self,
        target: &DhtKey,
        limit: usize,
    ) -> Result<Vec<PeerContact>, OverlayError> {
        if limit == 0 || limit > MAX_FIND_LIMIT {
            return Err(OverlayError::InvalidConfig(
                "find limit must be between 1 and 64",
            ));
        }
        let mut peers: Vec<PeerContact> = self
            .buckets
            .values()
            .flat_map(|bucket| bucket.iter().cloned())
            .collect();
        peers.sort_by(|left, right| {
            let left_distance = xor_distance(target, &left.key);
            let right_distance = xor_distance(target, &right.key);
            left_distance
                .cmp(&right_distance)
                .then_with(|| left.key.cmp(&right.key))
        });
        peers.truncate(limit);
        Ok(peers)
    }
}

/// Local DHT node storing verified records and a routing table.
#[derive(Debug)]
pub struct DhtNode {
    /// Active operating envelope.
    envelope: Envelope,
    /// Local node key (mutable key of local identity).
    local_key: DhtKey,
    /// Routing table.
    routing: RoutingTable,
    /// Stored verified records.
    records: BTreeMap<DhtKey, DhtRecord>,
    /// Highest authenticated tombstone sequence per mutable DHT key.
    tombstones: BTreeMap<DhtKey, u64>,
}

impl DhtNode {
    /// Creates a DHT node, enforcing the E2+ DHT cutoff.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::DhtCutoff`] below E2 or encoding errors.
    pub fn new(
        envelope: Envelope,
        local_identity: &VerifyingKey,
        k: usize,
    ) -> Result<Self, OverlayError> {
        ensure_dht_envelope(envelope)?;
        let local_key = mutable_key_for(local_identity)?;
        let routing = RoutingTable::new(local_key, k)?;
        Ok(Self {
            envelope,
            local_key,
            routing,
            records: BTreeMap::new(),
            tombstones: BTreeMap::new(),
        })
    }

    /// Returns the node's envelope.
    #[must_use]
    pub const fn envelope(&self) -> Envelope {
        self.envelope
    }

    /// Returns the local DHT key.
    #[must_use]
    pub const fn local_key(&self) -> DhtKey {
        self.local_key
    }

    /// Returns the routing table.
    #[must_use]
    pub const fn routing(&self) -> &RoutingTable {
        &self.routing
    }

    /// Returns the mutable routing table.
    pub const fn routing_mut(&mut self) -> &mut RoutingTable {
        &mut self.routing
    }

    /// Stores a verified record, rejecting mutable sequence rollback.
    ///
    /// # Errors
    ///
    /// Returns cutoff, record verification, key mismatch, or rollback errors.
    pub fn put_record(&mut self, record: DhtRecord) -> Result<PutOutcome, OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        record.verify()?;
        self.put_verified(record)
    }

    /// Stores a record whose key/signature was already verified once at ingress.
    ///
    /// # Errors
    ///
    /// Returns cutoff, key mismatch, or rollback errors.
    pub(crate) fn put_verified(&mut self, record: DhtRecord) -> Result<PutOutcome, OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        let key = record.key();
        if let DhtRecord::Mutable(incoming) = &record
            && let Some(existing) = self.tombstones.get(&key).copied()
            && incoming.seq() <= existing
        {
            return Err(OverlayError::SeqRollback {
                existing,
                incoming: incoming.seq(),
            });
        }
        if let Some(existing) = self.records.get(&key) {
            let outcome = match (existing, &record) {
                (DhtRecord::Mutable(old), DhtRecord::Mutable(new)) => {
                    if new.seq <= old.seq {
                        return Err(OverlayError::SeqRollback {
                            existing: old.seq,
                            incoming: new.seq,
                        });
                    }
                    PutOutcome::Replaced
                }
                (DhtRecord::Immutable(old), DhtRecord::Immutable(new)) => {
                    if old.value == new.value {
                        return Ok(PutOutcome::Idempotent);
                    }
                    return Err(OverlayError::InvalidEncoding(
                        "immutable key conflict with different value",
                    ));
                }
                _ => {
                    return Err(OverlayError::InvalidEncoding(
                        "record kind conflict for existing key",
                    ));
                }
            };
            self.records.insert(key, record);
            Ok(outcome)
        } else {
            if self.records.len() >= MAX_DHT_RECORDS {
                return Err(OverlayError::PolicyRejected("DHT record store is full"));
            }
            self.records.insert(key, record);
            Ok(PutOutcome::Stored)
        }
    }

    /// Fetches a stored record by key.
    #[must_use]
    pub fn get_record(&self, key: &DhtKey) -> Option<&DhtRecord> {
        self.records.get(key)
    }

    /// Removes a record, if present.
    pub fn remove_record(&mut self, key: &DhtKey) -> Option<DhtRecord> {
        self.records.remove(key)
    }

    /// Returns the retained tombstone sequence for a mutable key, if any.
    #[must_use]
    pub fn tombstone_sequence(&self, key: &DhtKey) -> Option<u64> {
        self.tombstones.get(key).copied()
    }

    /// Records an authenticated unannounce watermark and removes the record.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::PolicyRejected`] when the tombstone store is full.
    pub fn record_tombstone(&mut self, key: &DhtKey, sequence: u64) -> Result<(), OverlayError> {
        if let Some(existing) = self.tombstones.get_mut(key) {
            *existing = (*existing).max(sequence);
        } else {
            if self.tombstones.len() >= MAX_DHT_RECORDS {
                return Err(OverlayError::PolicyRejected("DHT tombstone store is full"));
            }
            let _inserted = self.tombstones.insert(*key, sequence);
        }
        let _removed = self.records.remove(key);
        Ok(())
    }

    /// Returns stored record count.
    #[must_use]
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// Finds closest routing peers to a target key.
    ///
    /// # Errors
    ///
    /// Returns routing lookup configuration errors.
    pub fn find_closest_peers(
        &self,
        target: &DhtKey,
        limit: usize,
    ) -> Result<Vec<PeerContact>, OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        self.routing.find_closest(target, limit)
    }
}

/// Computes XOR distance between two DHT keys.
#[must_use]
pub fn xor_distance(left: &DhtKey, right: &DhtKey) -> [u8; DHT_KEY_LEN] {
    let mut out = [0_u8; DHT_KEY_LEN];
    for (index, slot) in out.iter_mut().enumerate() {
        let left_byte = left.as_bytes().get(index).copied().unwrap_or(0);
        let right_byte = right.as_bytes().get(index).copied().unwrap_or(0);
        *slot = left_byte ^ right_byte;
    }
    out
}

/// Returns the Kademlia bucket index (leading zero bits of XOR distance).
fn bucket_index(local: &DhtKey, remote: &DhtKey) -> u32 {
    let distance = xor_distance(local, remote);
    for (index, byte) in distance.iter().enumerate() {
        if *byte != 0 {
            let leading = byte.leading_zeros();
            return u32::try_from(index)
                .unwrap_or(0)
                .saturating_mul(8)
                .saturating_add(leading);
        }
    }
    u32::try_from(DHT_KEY_LEN.saturating_mul(8)).unwrap_or(u32::MAX)
}

/// Builds the mutable record signing payload.
fn mutable_sign_payload(key: &DhtKey, seq: u64, value: &[u8]) -> Result<Vec<u8>, OverlayError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(MUTABLE_SIGN_DOMAIN);
    put_key(&mut payload, key.as_bytes());
    put_u64(&mut payload, seq);
    put_bytes(&mut payload, value)?;
    Ok(payload)
}
