// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live overlay RPC driver over an injected transport.
//!
//! Encodes DHT put/get/value, announcement/unannouncement, mesh-beacon,
//! garlic tunnel-cell, and revocation-relay messages into bounded datagrams
//! and dispatches them into sans-io `DhtNode`/`MeshTreeCrdt` state. The
//! crate stays I/O-free; the live transport loop lives in `net-transport-io`
//! and `node-daemon`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "RPC frame handling is a flat bounded tag dispatch table"
)]

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use net_auth::RevocationBundle;
use net_crypto::{SignatureKeyPair, VerifyingKey};
use net_envelope::Envelope;

use crate::dht::{DhtKey, DhtNode, DhtRecord, MutableRecord, ensure_dht_envelope};
use crate::error::OverlayError;
use crate::mesh::{MeshTreeCrdt, SignedMeshBeacon};
use crate::rendezvous::SignedPeerBinding;
use crate::service::{
    SERVICE_CATALOG_NAMESPACE, ServiceDescriptor, SignedServiceCatalog, service_catalog_key_for,
};
use crate::tunnel::TunnelCell;
use crate::wire::{OverlayReader, put_bytes, put_key, put_u8, put_u64};

/// Maximum encoded overlay RPC packet bytes.
pub const MAX_OVERLAY_PACKET_BYTES: usize = 256 * 1024;
/// Maximum inbound tunnel cells retained until the caller reads them.
pub const MAX_INBOUND_TUNNEL_CELLS: usize = 256;
/// Maximum inbound revocation bundles retained until the caller reads them.
pub const MAX_INBOUND_REVOCATIONS: usize = 256;
/// Signed mutable-record tombstone value used for authenticated unannounce.
pub const UNANNOUNCE_TOMBSTONE_VALUE: &[u8] = b"quantlinks.unannounce.v1";

/// One overlay control/data-plane RPC packet.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OverlayPacket {
    /// Liveness request.
    Ping(u64),
    /// Liveness response.
    Pong(u64),
    /// Store one verified DHT record.
    DhtPut(Vec<u8>),
    /// Fetch one DHT key.
    DhtGet(DhtKey),
    /// Fetch/put response carrying an optional verified record.
    DhtValue {
        /// Requested/acknowledged key.
        key: DhtKey,
        /// encoded record bytes, when present.
        record: Option<Vec<u8>>,
    },
    /// Targeted signed peer-binding announcement stored as a mutable record.
    Announce(Vec<u8>),
    /// Targeted removal of a peer binding, carrying an owner-signed tombstone.
    Unannounce(Vec<u8>),
    /// Signed service catalog announcement stored as a namespaced mutable record.
    ServiceAnnounce(Vec<u8>),
    /// Signed Profile B mesh beacon.
    MeshBeacon(Vec<u8>),
    /// Profile C garlic tunnel cell.
    TunnelCell(Vec<u8>),
    /// Encoded signed revocation-epoch bundle relayed for short-lived gossip.
    Revocation(Vec<u8>),
}

impl OverlayPacket {
    /// Encodes the packet canonically into bounded wire bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding/size errors when a field exceeds overlay bounds.
    pub fn encode(&self) -> Result<Vec<u8>, OverlayError> {
        let mut out = Vec::new();
        match self {
            Self::Ping(nonce) => {
                put_u8(&mut out, 1);
                put_u64(&mut out, *nonce);
            }
            Self::Pong(nonce) => {
                put_u8(&mut out, 2);
                put_u64(&mut out, *nonce);
            }
            Self::DhtPut(bytes) => {
                put_u8(&mut out, 3);
                put_bytes(&mut out, bytes)?;
            }
            Self::DhtGet(key) => {
                put_u8(&mut out, 4);
                put_key(&mut out, key.as_bytes());
            }
            Self::DhtValue { key, record } => {
                put_u8(&mut out, 5);
                put_key(&mut out, key.as_bytes());
                if let Some(bytes) = record {
                    put_u8(&mut out, 1);
                    put_bytes(&mut out, bytes)?;
                } else {
                    put_u8(&mut out, 0);
                }
            }
            Self::Announce(bytes) => {
                put_u8(&mut out, 6);
                put_bytes(&mut out, bytes)?;
            }
            Self::Unannounce(bytes) => {
                put_u8(&mut out, 7);
                put_bytes(&mut out, bytes)?;
            }
            Self::MeshBeacon(bytes) => {
                put_u8(&mut out, 8);
                put_bytes(&mut out, bytes)?;
            }
            Self::TunnelCell(bytes) => {
                put_u8(&mut out, 9);
                put_bytes(&mut out, bytes)?;
            }
            Self::Revocation(bytes) => {
                put_u8(&mut out, 10);
                put_bytes(&mut out, bytes)?;
            }
            Self::ServiceAnnounce(bytes) => {
                put_u8(&mut out, 11);
                put_bytes(&mut out, bytes)?;
            }
        }
        if out.len() > MAX_OVERLAY_PACKET_BYTES {
            return Err(OverlayError::InvalidEncoding("overlay packet too large"));
        }
        Ok(out)
    }

    /// Decodes one packet strictly from untrusted wire bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed/oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_OVERLAY_PACKET_BYTES {
            return Err(OverlayError::InvalidEncoding("overlay packet too large"));
        }
        let mut reader = OverlayReader::new(bytes);
        let tag = reader.u8()?;
        let packet = match tag {
            1 => Self::Ping(reader.u64()?),
            2 => Self::Pong(reader.u64()?),
            3 => Self::DhtPut(reader.bytes()?),
            4 => Self::DhtGet(DhtKey::from_bytes(reader.key()?)),
            5 => {
                let key = DhtKey::from_bytes(reader.key()?);
                let present = reader.u8()?;
                let record = match present {
                    0 => None,
                    1 => Some(reader.bytes()?),
                    _ => {
                        return Err(OverlayError::InvalidEncoding(
                            "invalid DHT value presence flag",
                        ));
                    }
                };
                Self::DhtValue { key, record }
            }
            6 => Self::Announce(reader.bytes()?),
            7 => Self::Unannounce(reader.bytes()?),
            8 => Self::MeshBeacon(reader.bytes()?),
            9 => Self::TunnelCell(reader.bytes()?),
            10 => Self::Revocation(reader.bytes()?),
            11 => Self::ServiceAnnounce(reader.bytes()?),
            _ => return Err(OverlayError::InvalidEncoding("unknown overlay packet tag")),
        };
        reader.finish()?;
        Ok(packet)
    }
}

/// Sans-io overlay node driver with queued outbound RPCs and verified state.
#[derive(Debug)]
pub struct OverlayDriver {
    /// Operating envelope enforced on DHT/tunnel operations.
    envelope: Envelope,
    /// DHT node state when envelope is E2+.
    dht: Option<DhtNode>,
    /// Verified Profile B mesh tree state.
    mesh: MeshTreeCrdt,
    /// Verified peer bindings learned from announcements.
    bindings: BTreeMap<DhtKey, SignedPeerBinding>,
    /// Verified signed service catalogs learned from announcements or DHT.
    service_catalogs: BTreeMap<DhtKey, SignedServiceCatalog>,
    /// Received tunnel cells.
    received_cells: Vec<TunnelCell>,
    /// Received verified revocation bundles (encoded bytes).
    revocations: Vec<Vec<u8>>,
    /// Outbound queued packets awaiting transport send.
    outbound: Vec<OverlayPacket>,
}

impl OverlayDriver {
    /// Creates a driver for `envelope` and local node identity.
    ///
    /// # Errors
    ///
    /// Returns DHT cutoff/config errors when E2+ DHT initialization fails.
    pub fn new(
        envelope: Envelope,
        local_identity: &VerifyingKey,
        k: usize,
    ) -> Result<Self, OverlayError> {
        let dht = if matches!(envelope, Envelope::E2 | Envelope::E3) {
            Some(DhtNode::new(envelope, local_identity, k)?)
        } else {
            None
        };
        Ok(Self {
            envelope,
            dht,
            mesh: MeshTreeCrdt::new(),
            bindings: BTreeMap::new(),
            service_catalogs: BTreeMap::new(),
            received_cells: Vec::new(),
            revocations: Vec::new(),
            outbound: Vec::new(),
        })
    }

    /// Returns the operating envelope.
    #[must_use]
    pub const fn envelope(&self) -> Envelope {
        self.envelope
    }

    /// Returns the DHT node when available (E2+).
    #[must_use]
    pub const fn dht(&self) -> Option<&DhtNode> {
        self.dht.as_ref()
    }

    /// Returns verified mesh-tree state.
    #[must_use]
    pub const fn mesh(&self) -> &MeshTreeCrdt {
        &self.mesh
    }

    /// Returns a learned peer binding by DHT key.
    #[must_use]
    pub fn binding(&self, key: &DhtKey) -> Option<&SignedPeerBinding> {
        self.bindings.get(key)
    }

    /// Returns a learned signed service catalog for an owner key.
    #[must_use]
    pub fn service_catalog(&self, public_key: &VerifyingKey) -> Option<&SignedServiceCatalog> {
        let key = service_catalog_key_for(public_key).ok()?;
        self.service_catalogs.get(&key)
    }

    /// Returns descriptors for an owner key filtered to the given clock.
    #[must_use]
    pub fn service_descriptors(
        &self,
        public_key: &VerifyingKey,
        now_ms: u64,
    ) -> Vec<ServiceDescriptor> {
        self.service_catalog(public_key)
            .map_or_else(Vec::new, |catalog| {
                catalog
                    .descriptors()
                    .iter()
                    .filter(|descriptor| !descriptor.is_expired(now_ms))
                    .cloned()
                    .collect()
            })
    }

    /// Returns received tunnel cells.
    #[must_use]
    pub fn received_cells(&self) -> &[TunnelCell] {
        &self.received_cells
    }

    /// Returns received verified revocation bundle bytes.
    #[must_use]
    pub fn revocations(&self) -> &[Vec<u8>] {
        &self.revocations
    }

    /// Drains queued outbound packets.
    pub fn drain_outbound(&mut self) -> Vec<OverlayPacket> {
        core::mem::take(&mut self.outbound)
    }

    /// Queues a ping packet.
    pub fn queue_ping(&mut self, nonce: u64) {
        self.outbound.push(OverlayPacket::Ping(nonce));
    }

    /// Queues a DHT record put after local verification/encoding.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2 or invalid records.
    pub fn queue_dht_put(&mut self, record: &DhtRecord) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        record.verify()?;
        self.outbound.push(OverlayPacket::DhtPut(record.encode()?));
        Ok(())
    }

    /// Queues a targeted DHT get.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2.
    pub fn queue_dht_get(&mut self, key: DhtKey) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        self.outbound.push(OverlayPacket::DhtGet(key));
        Ok(())
    }

    /// Queues a signed peer-binding announcement as a targeted DHT put.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2 or invalid bindings.
    pub fn queue_announcement(&mut self, binding: &SignedPeerBinding) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        binding.verify()?;
        let record = DhtRecord::Mutable(binding.record().clone());
        self.outbound
            .push(OverlayPacket::Announce(record.encode()?));
        Ok(())
    }

    /// Queues a signed service catalog announcement as a targeted DHT put.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2 or invalid catalogs.
    pub fn queue_service_announcement(
        &mut self,
        catalog: &SignedServiceCatalog,
    ) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        catalog.verify()?;
        let record = DhtRecord::Mutable(catalog.record().clone());
        self.outbound
            .push(OverlayPacket::ServiceAnnounce(record.encode()?));
        Ok(())
    }

    /// Queues a targeted DHT lookup for an owner's signed service catalog.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2 or key derivation errors.
    pub fn queue_service_lookup(&mut self, public_key: &VerifyingKey) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        self.queue_dht_get(service_catalog_key_for(public_key)?)
    }

    /// Queues an owner-signed targeted unannounce tombstone.
    ///
    /// # Errors
    ///
    /// Rejects DHT below E2, signing failures, or encoding errors.
    pub fn queue_unannounce(
        &mut self,
        identity_key: &SignatureKeyPair,
        sequence: u64,
    ) -> Result<(), OverlayError> {
        ensure_dht_envelope(self.envelope)?;
        let tombstone =
            MutableRecord::sign(sequence, UNANNOUNCE_TOMBSTONE_VALUE.to_vec(), identity_key)?;
        let encoded = DhtRecord::Mutable(tombstone).encode()?;
        self.outbound.push(OverlayPacket::Unannounce(encoded));
        Ok(())
    }

    /// Queues a signed mesh beacon for Profile B dissemination.
    ///
    /// # Errors
    ///
    /// Returns beacon verification/encoding errors.
    pub fn queue_mesh_beacon(&mut self, beacon: &SignedMeshBeacon) -> Result<(), OverlayError> {
        beacon.verify()?;
        self.outbound
            .push(OverlayPacket::MeshBeacon(beacon.encode()?));
        Ok(())
    }

    /// Queues a Profile C tunnel cell (forbidden on E0 constrained links).
    ///
    /// # Errors
    ///
    /// Rejects E0 links or malformed cells.
    pub fn queue_tunnel_cell(&mut self, cell: &TunnelCell) -> Result<(), OverlayError> {
        if self.envelope == Envelope::E0 {
            return Err(OverlayError::PolicyRejected(
                "garlic tunnel cells are not permitted on E0 constrained links",
            ));
        }
        self.outbound
            .push(OverlayPacket::TunnelCell(cell.encode()?));
        Ok(())
    }

    /// Queues a verified revocation epoch bundle for short-lived gossip.
    ///
    /// # Errors
    ///
    /// Returns verification/encoding errors.
    pub fn queue_revocation(&mut self, bundle: &RevocationBundle) -> Result<(), OverlayError> {
        bundle
            .verify()
            .map_err(|_| OverlayError::SignatureInvalid)?;
        self.outbound
            .push(OverlayPacket::Revocation(bundle.encode().map_err(
                |_| OverlayError::InvalidEncoding("revocation bundle encoding failed"),
            )?));
        Ok(())
    }

    /// Handles one inbound packet and returns immediate response packets.
    ///
    /// `now_ms` is the injected virtual time used for mesh soft-state expiry.
    ///
    /// # Errors
    ///
    /// Returns cutoff, verification, sequence-rollback, or encoding errors.
    pub fn handle_packet(
        &mut self,
        packet: OverlayPacket,
        now_ms: u64,
    ) -> Result<Vec<OverlayPacket>, OverlayError> {
        match packet {
            OverlayPacket::Ping(nonce) => Ok(vec![OverlayPacket::Pong(nonce)]),
            OverlayPacket::Pong(_) => Ok(Vec::new()),
            OverlayPacket::DhtPut(bytes) => {
                ensure_dht_envelope(self.envelope)?;
                let record = DhtRecord::decode_verified(&bytes)?;
                let key = record.key();
                let observed_catalog = Self::observe_service_catalog(&record);
                let node = self
                    .dht
                    .as_mut()
                    .ok_or(OverlayError::DhtCutoff("DHT unavailable below E2"))?;
                let _outcome = node.put_verified(record)?;
                if let Some((catalog_key, catalog)) = observed_catalog {
                    let _previous = self.service_catalogs.insert(catalog_key, catalog);
                }
                Ok(vec![OverlayPacket::DhtValue {
                    key,
                    record: Some(bytes),
                }])
            }
            OverlayPacket::DhtGet(key) => {
                ensure_dht_envelope(self.envelope)?;
                let node = self
                    .dht
                    .as_ref()
                    .ok_or(OverlayError::DhtCutoff("DHT unavailable below E2"))?;
                let record = node.get_record(&key).map(DhtRecord::encode).transpose()?;
                Ok(vec![OverlayPacket::DhtValue { key, record }])
            }
            OverlayPacket::DhtValue { key, record } => {
                ensure_dht_envelope(self.envelope)?;
                if let Some(bytes) = record {
                    let decoded = DhtRecord::decode_verified(&bytes)?;
                    if decoded.key() != key {
                        return Err(OverlayError::RecordKeyMismatch);
                    }
                    let observed_catalog = Self::observe_service_catalog(&decoded);
                    let node = self
                        .dht
                        .as_mut()
                        .ok_or(OverlayError::DhtCutoff("DHT unavailable below E2"))?;
                    let _outcome = node.put_verified(decoded)?;
                    if let Some((catalog_key, catalog)) = observed_catalog {
                        let _previous = self.service_catalogs.insert(catalog_key, catalog);
                    }
                }
                Ok(Vec::new())
            }
            OverlayPacket::ServiceAnnounce(bytes) => {
                ensure_dht_envelope(self.envelope)?;
                let record = DhtRecord::decode_verified(&bytes)?;
                let DhtRecord::Mutable(mutable) = record else {
                    return Err(OverlayError::InvalidEncoding(
                        "service announcement must be a signed mutable record",
                    ));
                };
                let catalog = SignedServiceCatalog::from_verified_record(&mutable)?;
                let key = catalog.dht_key();
                let node = self
                    .dht
                    .as_mut()
                    .ok_or(OverlayError::DhtCutoff("DHT unavailable below E2"))?;
                let _outcome = node.put_verified(DhtRecord::Mutable(mutable))?;
                let _previous = self.service_catalogs.insert(key, catalog);
                Ok(Vec::new())
            }
            OverlayPacket::Announce(bytes) => {
                ensure_dht_envelope(self.envelope)?;
                let record = DhtRecord::decode_verified(&bytes)?;
                let DhtRecord::Mutable(mutable) = record else {
                    return Err(OverlayError::InvalidEncoding(
                        "announcement must be a mutable signed record",
                    ));
                };
                let binding = SignedPeerBinding::from_verified_record(&mutable)?;
                let key = binding.dht_key();
                let node = self
                    .dht
                    .as_mut()
                    .ok_or(OverlayError::DhtCutoff("DHT unavailable below E2"))?;
                let _outcome = node.put_verified(DhtRecord::Mutable(mutable))?;
                let _previous = self.bindings.insert(key, binding);
                Ok(Vec::new())
            }
            OverlayPacket::Unannounce(bytes) => {
                ensure_dht_envelope(self.envelope)?;
                let record = DhtRecord::decode_verified(&bytes)?;
                let DhtRecord::Mutable(tombstone) = record else {
                    return Err(OverlayError::InvalidEncoding(
                        "unannounce must be a signed mutable tombstone",
                    ));
                };
                if tombstone.value() != UNANNOUNCE_TOMBSTONE_VALUE {
                    return Err(OverlayError::InvalidEncoding(
                        "invalid unannounce tombstone value",
                    ));
                }
                let key = tombstone.key();
                if let Some(binding) = self.bindings.get(&key)
                    && tombstone.seq() <= binding.sequence()
                {
                    return Err(OverlayError::SeqRollback {
                        existing: binding.sequence(),
                        incoming: tombstone.seq(),
                    });
                }
                if let Some(node) = self.dht.as_ref() {
                    if let Some(existing) = node.tombstone_sequence(&key)
                        && tombstone.seq() <= existing
                    {
                        return Err(OverlayError::SeqRollback {
                            existing,
                            incoming: tombstone.seq(),
                        });
                    }
                    if let Some(DhtRecord::Mutable(existing)) = node.get_record(&key)
                        && tombstone.seq() <= existing.seq()
                    {
                        return Err(OverlayError::SeqRollback {
                            existing: existing.seq(),
                            incoming: tombstone.seq(),
                        });
                    }
                }
                if let Some(node) = self.dht.as_mut() {
                    node.record_tombstone(&key, tombstone.seq())?;
                }
                let _removed = self.bindings.remove(&key);
                Ok(Vec::new())
            }
            OverlayPacket::MeshBeacon(bytes) => {
                let beacon = SignedMeshBeacon::decode(&bytes)?;
                beacon.verify()?;
                let _changed = self.mesh.apply_beacon(&beacon, now_ms)?;
                Ok(Vec::new())
            }
            OverlayPacket::TunnelCell(bytes) => {
                if self.envelope == Envelope::E0 {
                    return Err(OverlayError::PolicyRejected(
                        "garlic tunnel cells are not permitted on E0 constrained links",
                    ));
                }
                let cell = TunnelCell::decode(&bytes)?;
                if self.received_cells.len() >= MAX_INBOUND_TUNNEL_CELLS {
                    return Err(OverlayError::PolicyRejected(
                        "inbound tunnel cell queue is full",
                    ));
                }
                self.received_cells.push(cell);
                Ok(Vec::new())
            }
            OverlayPacket::Revocation(bytes) => {
                let bundle = RevocationBundle::decode(&bytes)
                    .map_err(|_| OverlayError::InvalidEncoding("invalid revocation bundle"))?;
                bundle
                    .verify()
                    .map_err(|_| OverlayError::SignatureInvalid)?;
                if self.revocations.len() >= MAX_INBOUND_REVOCATIONS {
                    return Err(OverlayError::PolicyRejected(
                        "inbound revocation queue is full",
                    ));
                }
                self.revocations.push(bytes);
                Ok(Vec::new())
            }
        }
    }

    /// Parses and verifies a service catalog record when its namespace matches.
    fn observe_service_catalog(record: &DhtRecord) -> Option<(DhtKey, SignedServiceCatalog)> {
        let DhtRecord::Mutable(mutable) = record else {
            return None;
        };
        if mutable.namespace() != Some(SERVICE_CATALOG_NAMESPACE) {
            return None;
        }
        let catalog = SignedServiceCatalog::from_verified_record(mutable).ok()?;
        let key = catalog.dht_key();
        Some((key, catalog))
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::indexing_slicing,
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "overlay tombstone replay regression tests use deterministic keys and packets"
    )]

    use core::net::SocketAddr;

    use net_crypto::identity_from_seed;

    use super::*;

    #[test]
    fn unannounce_tombstone_blocks_replayed_announce_and_dht_put() {
        let node_a = identity_from_seed(&[1_u8; 32]).unwrap();
        let node_b = identity_from_seed(&[2_u8; 32]).unwrap();
        let mut a = OverlayDriver::new(Envelope::E2, node_a.public_key(), 8).unwrap();
        let mut b = OverlayDriver::new(Envelope::E2, node_b.public_key(), 8).unwrap();
        let direct: SocketAddr = "192.0.2.1:4433".parse().unwrap();
        let binding = SignedPeerBinding::mint(&node_a, 2, vec![direct], vec![]).unwrap();
        let key = binding.dht_key();

        a.queue_announcement(&binding).unwrap();
        let announce = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
        assert!(b.handle_packet(announce.clone(), 100).unwrap().is_empty());
        assert!(b.binding(&key).is_some());

        a.queue_unannounce(&node_a, 3).unwrap();
        let unannounce = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
        assert!(b.handle_packet(unannounce, 100).unwrap().is_empty());
        assert!(b.binding(&key).is_none());
        assert!(b.dht().unwrap().get_record(&key).is_none());
        assert_eq!(b.dht().unwrap().tombstone_sequence(&key), Some(3));

        // Replaying the older signed announce cannot resurrect the binding.
        assert!(matches!(
            b.handle_packet(announce, 100),
            Err(OverlayError::SeqRollback {
                existing: 3,
                incoming: 2
            })
        ));
        assert!(b.binding(&key).is_none());
        assert!(b.dht().unwrap().get_record(&key).is_none());

        // Replaying the stale record through DhtPut or DhtValue is also blocked.
        let stale_record = DhtRecord::Mutable(binding.record().clone());
        let stale_bytes = stale_record.encode().unwrap();
        assert!(matches!(
            b.handle_packet(OverlayPacket::DhtPut(stale_bytes.clone()), 100),
            Err(OverlayError::SeqRollback {
                existing: 3,
                incoming: 2
            })
        ));
        assert!(matches!(
            b.handle_packet(
                OverlayPacket::DhtValue {
                    key,
                    record: Some(stale_bytes),
                },
                100
            ),
            Err(OverlayError::SeqRollback {
                existing: 3,
                incoming: 2
            })
        ));
        assert!(b.binding(&key).is_none());
        assert!(b.dht().unwrap().get_record(&key).is_none());

        // A newer higher-sequence announce is accepted.
        let newer = SignedPeerBinding::mint(&node_a, 4, vec![direct], vec![]).unwrap();
        a.queue_announcement(&newer).unwrap();
        let newer_packet = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
        assert!(b.handle_packet(newer_packet, 100).unwrap().is_empty());
        assert_eq!(b.binding(&key).unwrap().sequence(), 4);
        assert!(b.dht().unwrap().get_record(&key).is_some());
    }
}
