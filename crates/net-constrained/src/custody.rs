//! Custody queues, quotas, per-source rate limits, store-and-forward for
//! sleeping leaves, and signed/encrypted sneakernet bundle import/export.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "custody accounting and bundle framing are bounded by validated quotas and field lengths"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use net_crypto::suite::AES_256_GCM_NONCE_LEN;
use net_crypto::{
    AeadKey, AwsLcProvider, CiphertextWithTag, Nonce, Provider, Signature, SignatureKeyPair, Suite,
    VerifyingKey, sign, verify,
};

use crate::address::Handle;
use crate::error::ConstrainedError;
use crate::parcel::{MessageDedupe, MessageId, Parcel, ParcelPriority, SequenceVector};
use crate::wire::{WireReader, put_bytes, put_u8, put_u16};

/// Domain separator for sneakernet bundle encryption.
const SNEAKERNET_DOMAIN: &[u8] = b"quantlinks.e0.sneakernet.v1";
/// Domain separator for sneakernet bundle signatures.
const SNEAKERNET_SIGN_DOMAIN: &[u8] = b"quantlinks.e0.sneakernet-sign.v1";
/// Sneakernet bundle format version.
const SNEAKERNET_VERSION: u8 = 1;

/// Custody quotas and per-source rate limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustodyConfig {
    /// Maximum queued entries.
    pub max_entries: usize,
    /// Maximum queued payload bytes.
    pub max_bytes: usize,
    /// Maximum parcels per source per rate window.
    pub max_per_source_per_window: u32,
    /// Rate window length in virtual milliseconds.
    pub rate_window_ms: u64,
    /// Maximum retained dedupe ids.
    pub dedupe_capacity: usize,
}

impl CustodyConfig {
    /// Creates a validated custody configuration.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero limits.
    pub const fn new(
        max_entries: usize,
        max_bytes: usize,
        max_per_source_per_window: u32,
        rate_window_ms: u64,
        dedupe_capacity: usize,
    ) -> Result<Self, ConstrainedError> {
        if max_entries == 0
            || max_bytes == 0
            || max_per_source_per_window == 0
            || rate_window_ms == 0
            || dedupe_capacity == 0
        {
            return Err(ConstrainedError::InvalidConfig(
                "custody quotas and rate limits must be non-zero",
            ));
        }
        Ok(Self {
            max_entries,
            max_bytes,
            max_per_source_per_window,
            rate_window_ms,
            dedupe_capacity,
        })
    }
}

impl Default for CustodyConfig {
    fn default() -> Self {
        Self {
            max_entries: 256,
            max_bytes: 256 * 1024,
            max_per_source_per_window: 32,
            rate_window_ms: 60_000,
            dedupe_capacity: 4_096,
        }
    }
}

/// Queued custody entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustodyEntry {
    /// Stored parcel.
    pub parcel: Parcel,
    /// Virtual receive time in milliseconds.
    pub received_at_ms: u64,
}

/// Per-source rate-limit window state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RateWindow {
    /// Window start virtual time.
    start_ms: u64,
    /// Parcels accepted in this window.
    count: u32,
}

/// In-memory sans-io custody queue with quotas, dedupe, sequence windows, and
/// per-source rate limiting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustodyQueue {
    /// Quota/rate configuration.
    config: CustodyConfig,
    /// Queued entries by message id.
    entries: BTreeMap<MessageId, CustodyEntry>,
    /// Retained message id dedupe set.
    dedupe: MessageDedupe,
    /// Per-source sequence vectors.
    sequence: SequenceVector,
    /// Per-source rate windows.
    rates: BTreeMap<Handle, RateWindow>,
    /// Total queued payload bytes.
    total_bytes: usize,
}

impl CustodyQueue {
    /// Creates an empty custody queue.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid dedupe capacity.
    pub fn new(config: CustodyConfig) -> Result<Self, ConstrainedError> {
        let dedupe = MessageDedupe::new(config.dedupe_capacity)?;
        Ok(Self {
            config,
            entries: BTreeMap::new(),
            dedupe,
            sequence: SequenceVector::new(),
            rates: BTreeMap::new(),
            total_bytes: 0,
        })
    }

    /// Returns the configuration.
    #[must_use]
    pub const fn config(&self) -> CustodyConfig {
        self.config
    }

    /// Returns the number of queued parcels.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the queue is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns total queued bytes.
    #[must_use]
    pub const fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns the per-source sequence vector.
    #[must_use]
    pub const fn sequence_vector(&self) -> &SequenceVector {
        &self.sequence
    }

    /// Enqueues a parcel after expiry, dedupe, quota, and rate-limit checks.
    ///
    /// # Errors
    ///
    /// Returns policy, sequence, rate-limit, or quota errors.
    pub fn enqueue(&mut self, parcel: Parcel, now_ms: u64) -> Result<(), ConstrainedError> {
        let envelope = &parcel.envelope;
        if envelope.expiry_ms <= now_ms {
            return Err(ConstrainedError::PolicyRejected("parcel already expired"));
        }
        if self.dedupe.contains(&envelope.message_id)
            || self.entries.contains_key(&envelope.message_id)
        {
            return Err(ConstrainedError::SequenceRejected("duplicate message id"));
        }
        let size = parcel.byte_len();
        if self.entries.len() >= self.config.max_entries
            || self.total_bytes.saturating_add(size) > self.config.max_bytes
        {
            return Err(ConstrainedError::QuotaExceeded);
        }
        self.check_rate(envelope.source, now_ms)?;
        self.sequence.observe(envelope.source, envelope.sequence)?;
        self.dedupe.observe(envelope.message_id)?;
        self.record_rate(envelope.source, now_ms);
        self.total_bytes = self.total_bytes.saturating_add(size);
        let _inserted = self.entries.insert(
            envelope.message_id,
            CustodyEntry {
                parcel,
                received_at_ms: now_ms,
            },
        );
        Ok(())
    }

    /// Checks whether a source is within its per-window rate limit.
    fn check_rate(&self, source: Handle, now_ms: u64) -> Result<(), ConstrainedError> {
        let Some(window) = self.rates.get(&source) else {
            return Ok(());
        };
        let expired = now_ms >= window.start_ms.saturating_add(self.config.rate_window_ms);
        if !expired && window.count >= self.config.max_per_source_per_window {
            return Err(ConstrainedError::RateLimited);
        }
        Ok(())
    }

    /// Records one accepted parcel against a source rate window.
    fn record_rate(&mut self, source: Handle, now_ms: u64) {
        let expired = self.rates.get(&source).is_none_or(|window| {
            now_ms >= window.start_ms.saturating_add(self.config.rate_window_ms)
        });
        if expired {
            let _inserted = self.rates.insert(
                source,
                RateWindow {
                    start_ms: now_ms,
                    count: 1,
                },
            );
        } else if let Some(window) = self.rates.get_mut(&source) {
            window.count = window.count.saturating_add(1);
        }
    }

    /// Removes all expired entries and returns the number removed.
    pub fn expire(&mut self, now_ms: u64) -> usize {
        let expired_ids: Vec<MessageId> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.parcel.envelope.expiry_ms <= now_ms)
            .map(|(id, _)| *id)
            .collect();
        let mut removed = 0_usize;
        for id in expired_ids {
            if let Some(entry) = self.entries.remove(&id) {
                self.total_bytes = self.total_bytes.saturating_sub(entry.parcel.byte_len());
                removed = removed.saturating_add(1);
            }
        }
        removed
    }

    /// Returns the next parcel to forward under priority/expiry ordering,
    /// removing it from the queue.
    pub fn pop_next(&mut self, now_ms: u64) -> Option<CustodyEntry> {
        let _expired = self.expire(now_ms);
        let best_id = self
            .entries
            .iter()
            .min_by(|(_, left), (_, right)| {
                let left_key = (
                    left.parcel.envelope.priority,
                    core::cmp::Reverse(left.parcel.envelope.expiry_ms),
                    left.parcel.envelope.sequence,
                );
                let right_key = (
                    right.parcel.envelope.priority,
                    core::cmp::Reverse(right.parcel.envelope.expiry_ms),
                    right.parcel.envelope.sequence,
                );
                right_key.cmp(&left_key)
            })
            .map(|(id, _)| *id)?;
        let entry = self.entries.remove(&best_id)?;
        self.total_bytes = self.total_bytes.saturating_sub(entry.parcel.byte_len());
        Some(entry)
    }

    /// Drains up to `max` parcels destined for a waking sleeping leaf.
    pub fn drain_for_handle(
        &mut self,
        destination: Handle,
        now_ms: u64,
        max: usize,
    ) -> Vec<Parcel> {
        let mut drains = Vec::new();
        while drains.len() < max {
            let candidate_id = self
                .entries
                .iter()
                .filter(|(_, entry)| {
                    entry.parcel.envelope.destination == destination
                        && entry.parcel.envelope.expiry_ms > now_ms
                })
                .min_by(|(_, left), (_, right)| {
                    let left_key = (
                        left.parcel.envelope.priority,
                        core::cmp::Reverse(left.parcel.envelope.expiry_ms),
                        left.parcel.envelope.sequence,
                    );
                    let right_key = (
                        right.parcel.envelope.priority,
                        core::cmp::Reverse(right.parcel.envelope.expiry_ms),
                        right.parcel.envelope.sequence,
                    );
                    right_key.cmp(&left_key)
                })
                .map(|(id, _)| *id);
            let Some(id) = candidate_id else {
                break;
            };
            if let Some(entry) = self.entries.remove(&id) {
                self.total_bytes = self.total_bytes.saturating_sub(entry.parcel.byte_len());
                drains.push(entry.parcel);
            }
        }
        drains
    }

    /// Acknowledges/removes a message id.
    pub fn ack(&mut self, id: &MessageId) -> Option<CustodyEntry> {
        let entry = self.entries.remove(id)?;
        self.total_bytes = self.total_bytes.saturating_sub(entry.parcel.byte_len());
        Some(entry)
    }

    /// Imports sneakernet-opened parcels with the same expiry/sequence semantics
    /// as air parcels, skipping expired or duplicate entries.
    ///
    /// # Errors
    ///
    /// Returns policy, sequence, rate-limit, or quota errors on the first
    /// rejected parcel.
    pub fn import_sneakernet(
        &mut self,
        parcels: impl IntoIterator<Item = Parcel>,
        now_ms: u64,
    ) -> Result<usize, ConstrainedError> {
        let mut imported = 0_usize;
        for parcel in parcels {
            self.enqueue(parcel, now_ms)?;
            imported = imported.saturating_add(1);
        }
        Ok(imported)
    }
}

/// Sneakernet bundle: signed, encrypted export/import over removable media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SneakernetBundle {
    /// Bundle identifier.
    bundle_id: [u8; 16],
    /// Creation time in virtual milliseconds.
    created_at_ms: u64,
    /// Expiry time in virtual milliseconds.
    expires_at_ms: u64,
    /// Sealed parcel payload.
    sealed: Vec<u8>,
    /// Exporter ML-DSA signature.
    signature: Signature,
}

impl SneakernetBundle {
    /// Exports parcels into a signed, encrypted bundle.
    ///
    /// # Errors
    ///
    /// Returns config, crypto, or encoding errors.
    pub fn export(
        bundle_id: [u8; 16],
        entries: &[Parcel],
        key_bytes: &[u8],
        identity: &SignatureKeyPair,
        created_at_ms: u64,
        expires_at_ms: u64,
    ) -> Result<Vec<u8>, ConstrainedError> {
        if entries.is_empty() {
            return Err(ConstrainedError::InvalidConfig(
                "sneakernet bundle requires at least one parcel",
            ));
        }
        if expires_at_ms <= created_at_ms {
            return Err(ConstrainedError::InvalidConfig(
                "sneakernet expiry must be after creation",
            ));
        }
        let key = AeadKey::from_bytes(key_bytes)
            .map_err(|_| ConstrainedError::InvalidConfig("sneakernet key must be 32 bytes"))?;
        let mut plaintext = Vec::new();
        let count = u16::try_from(entries.len())
            .map_err(|_| ConstrainedError::InvalidEncoding("too many sneakernet entries"))?;
        put_u16(&mut plaintext, count);
        for entry in entries {
            put_bytes(&mut plaintext, &entry.encode()?)?;
        }
        let mut nonce_input = Vec::new();
        nonce_input.extend_from_slice(SNEAKERNET_DOMAIN);
        nonce_input.extend_from_slice(&bundle_id);
        nonce_input.extend_from_slice(&created_at_ms.to_be_bytes());
        nonce_input.extend_from_slice(&expires_at_ms.to_be_bytes());
        nonce_input.extend_from_slice(&plaintext);
        let digest = net_crypto::hash::sha384(&nonce_input)
            .map_err(|_| ConstrainedError::Crypto("sneakernet nonce hash failed"))?;
        let nonce_bytes: [u8; AES_256_GCM_NONCE_LEN] = digest
            .get(..AES_256_GCM_NONCE_LEN)
            .ok_or(ConstrainedError::Crypto("sneakernet nonce too short"))?
            .try_into()
            .map_err(|_| ConstrainedError::Crypto("sneakernet nonce length mismatch"))?;
        let nonce = Nonce::from_bytes(&nonce_bytes)
            .map_err(|_| ConstrainedError::Crypto("sneakernet nonce invalid"))?;
        let mut aad = Vec::new();
        aad.extend_from_slice(SNEAKERNET_DOMAIN);
        aad.extend_from_slice(&bundle_id);
        aad.extend_from_slice(&created_at_ms.to_be_bytes());
        aad.extend_from_slice(&expires_at_ms.to_be_bytes());
        let sealed = AwsLcProvider::new()
            .aead_seal(&Suite::V1, &key, &nonce, &aad, &plaintext)
            .map_err(|_| ConstrainedError::Crypto("sneakernet seal failed"))?;
        let mut header = Vec::new();
        header.extend_from_slice(&bundle_id);
        header.extend_from_slice(&created_at_ms.to_be_bytes());
        header.extend_from_slice(&expires_at_ms.to_be_bytes());
        header.extend_from_slice(&nonce_bytes);
        put_bytes(&mut header, sealed.as_bytes())?;
        let mut sign_payload = Vec::new();
        sign_payload.extend_from_slice(SNEAKERNET_SIGN_DOMAIN);
        sign_payload.extend_from_slice(&header);
        let signature = sign(identity.secret_key(), &sign_payload)
            .map_err(|_| ConstrainedError::Crypto("sneakernet signing failed"))?;
        let mut out = Vec::new();
        out.extend_from_slice(SNEAKERNET_DOMAIN);
        put_u8(&mut out, SNEAKERNET_VERSION);
        out.extend_from_slice(&header);
        put_bytes(&mut out, signature.as_bytes())?;
        Ok(out)
    }

    /// Verifies, decrypts, and imports a sneakernet bundle.
    ///
    /// # Errors
    ///
    /// Returns signature, expiry, encryption, or encoding errors.
    pub fn open(
        bytes: &[u8],
        exporter_key: &VerifyingKey,
        key_bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Parcel>, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader.take(SNEAKERNET_DOMAIN.len())?;
        if domain != SNEAKERNET_DOMAIN {
            return Err(ConstrainedError::InvalidEncoding(
                "invalid sneakernet domain",
            ));
        }
        let version = reader.u8()?;
        if version != SNEAKERNET_VERSION {
            return Err(ConstrainedError::InvalidEncoding(
                "unsupported sneakernet version",
            ));
        }
        let bundle_id: [u8; 16] = reader
            .take(16)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated snackernet bundle id"))?;
        let created_at_ms = reader.u64()?;
        let expires_at_ms = reader.u64()?;
        let nonce_bytes: [u8; AES_256_GCM_NONCE_LEN] = reader
            .take(AES_256_GCM_NONCE_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated sneakernet nonce"))?;
        let sealed_bytes = reader.bytes()?;
        let signature_bytes = reader.bytes()?;
        reader.finish()?;
        if expires_at_ms <= created_at_ms || now_ms > expires_at_ms {
            return Err(ConstrainedError::PolicyRejected(
                "sneakernet bundle expired or invalid window",
            ));
        }
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid sneakernet signature"))?;
        let mut sign_payload = Vec::new();
        sign_payload.extend_from_slice(SNEAKERNET_SIGN_DOMAIN);
        sign_payload.extend_from_slice(&bundle_id);
        sign_payload.extend_from_slice(&created_at_ms.to_be_bytes());
        sign_payload.extend_from_slice(&expires_at_ms.to_be_bytes());
        sign_payload.extend_from_slice(&nonce_bytes);
        let sealed_len = u32::try_from(sealed_bytes.len())
            .map_err(|_| ConstrainedError::InvalidEncoding("sealed bundle too long"))?;
        sign_payload.extend_from_slice(&sealed_len.to_be_bytes());
        sign_payload.extend_from_slice(&sealed_bytes);
        verify(exporter_key, &sign_payload, &signature)
            .map_err(|_| ConstrainedError::AuthenticationFailed)?;
        let key = AeadKey::from_bytes(key_bytes)
            .map_err(|_| ConstrainedError::InvalidConfig("sneakernet key must be 32 bytes"))?;
        let nonce = Nonce::from_bytes(&nonce_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid sneakernet nonce"))?;
        let mut aad = Vec::new();
        aad.extend_from_slice(SNEAKERNET_DOMAIN);
        aad.extend_from_slice(&bundle_id);
        aad.extend_from_slice(&created_at_ms.to_be_bytes());
        aad.extend_from_slice(&expires_at_ms.to_be_bytes());
        let ciphertext = CiphertextWithTag::from_bytes(&sealed_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated sneakernet ciphertext"))?;
        let plaintext = AwsLcProvider::new()
            .aead_open(&Suite::V1, &key, &nonce, &aad, &ciphertext)
            .map_err(|_| ConstrainedError::AuthenticationFailed)?;
        let mut inner = WireReader::new(&plaintext);
        let count = usize::from(inner.u16()?);
        let mut parcels = Vec::with_capacity(count);
        for _ in 0..count {
            let entry_bytes = inner.bytes()?;
            parcels.push(Parcel::decode(&entry_bytes)?);
        }
        inner.finish()?;
        Ok(parcels)
    }
}

/// Priority scheduling helper used by storage backends.
#[must_use]
pub const fn priority_order_key(priority: ParcelPriority) -> u8 {
    priority.to_u8()
}

/// Collects unique destinations in deterministic order.
#[must_use]
pub fn unique_destinations(entries: &[CustodyEntry]) -> BTreeSet<Handle> {
    let mut destinations = BTreeSet::new();
    for entry in entries {
        let _inserted = destinations.insert(entry.parcel.envelope.destination);
    }
    destinations
}
