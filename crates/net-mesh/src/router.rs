// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sans-io mesh forwarding, route learning, and duplicate suppression.

use alloc::collections::BinaryHeap;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;
use std::collections::HashMap;

use crate::address::{EndpointId, InterfaceId};
use crate::error::MeshError;
use crate::packet::{MAX_MESH_HOP_LIMIT, MeshPacket, PacketKind, broadcast_endpoint};
use crate::path::{PathTable, RouteMetric};

/// Seen-cache key `(source, sequence)`.
type SeenKey = (EndpointId, u64);
/// Min-heap entry `(expires_at_ms, source, sequence)` for expiry ordering.
type SeenExpiry = Reverse<(u64, EndpointId, u64)>;

/// Maximum retained duplicate-suppression entries.
pub const MAX_SEEN_PACKETS: usize = 65_536;
/// Maximum default announcement lifetime in milliseconds (24 hours).
pub const MAX_ANNOUNCE_TTL_MS: u64 = 86_400_000;
/// Maximum duplicate-suppression window in milliseconds (1 hour).
pub const MAX_DEDUPE_TTL_MS: u64 = 3_600_000;

/// Why a packet was not delivered or forwarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    /// The packet was already seen within the duplicate-suppression window.
    Duplicate,
    /// The hop limit was exhausted.
    HopLimitExceeded,
    /// No unexpired path is known for the destination.
    NoRoute,
    /// The selected next hop would send the packet back to its sender.
    Loop,
    /// A packet claiming the local endpoint as source arrived from the mesh.
    LocalSourceLoop,
    /// The path table is full of unexpired routes.
    PathTableFull,
}

/// One routing decision for the interface layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteAction {
    /// Deliver the packet to a local application or link handler.
    Deliver(MeshPacket),
    /// Send the packet to one next-hop neighbour on one interface.
    Forward {
        /// Egress interface.
        interface: InterfaceId,
        /// Neighbour endpoint that should receive the packet.
        next_hop: EndpointId,
        /// Packet with its hop limit already decremented.
        packet: MeshPacket,
    },
    /// Send the packet on every eligible interface except the ingress one.
    ///
    /// The interface layer must enforce scoped discovery and interface roles.
    Flood(MeshPacket),
    /// Drop the packet for the stated reason.
    Drop(DropReason),
}

/// Sans-io mesh router for one local endpoint.
#[derive(Debug, Clone)]
pub struct MeshRouter {
    /// Local endpoint identifier.
    local: EndpointId,
    /// Bounded next-hop path table.
    paths: PathTable,
    /// Seen `(source, sequence)` keys mapped to expiry time.
    seen: HashMap<SeenKey, u64>,
    /// Expiry-ordered duplicate-suppression keys for pruning/eviction.
    seen_expiry: BinaryHeap<SeenExpiry>,
    /// Maximum retained duplicate-suppression keys.
    max_seen: usize,
    /// Lifetime of observed announce routes.
    announce_ttl_ms: u64,
    /// Duplicate-suppression window.
    dedupe_ttl_ms: u64,
}

impl MeshRouter {
    /// Creates a router around an existing bounded path table.
    ///
    /// # Errors
    ///
    /// Returns a limit error when a cache or TTL bound is zero or excessive.
    pub fn new(
        local: EndpointId,
        paths: PathTable,
        max_seen: usize,
        announce_ttl_ms: u64,
        dedupe_ttl_ms: u64,
    ) -> Result<Self, MeshError> {
        if max_seen == 0 || max_seen > MAX_SEEN_PACKETS {
            return Err(MeshError::LimitExceeded("seen packet cache"));
        }
        if announce_ttl_ms == 0 || announce_ttl_ms > MAX_ANNOUNCE_TTL_MS {
            return Err(MeshError::LimitExceeded("announce ttl"));
        }
        if dedupe_ttl_ms == 0 || dedupe_ttl_ms > MAX_DEDUPE_TTL_MS {
            return Err(MeshError::LimitExceeded("dedupe ttl"));
        }
        Ok(Self {
            local,
            paths,
            seen: HashMap::new(),
            seen_expiry: BinaryHeap::new(),
            max_seen,
            announce_ttl_ms,
            dedupe_ttl_ms,
        })
    }

    /// Returns the local endpoint identifier.
    #[must_use]
    pub const fn local(&self) -> EndpointId {
        self.local
    }

    /// Returns the current path table.
    #[must_use]
    pub const fn paths(&self) -> &PathTable {
        &self.paths
    }

    /// Removes expired duplicate-suppression entries.
    pub fn prune_seen(&mut self, now_ms: u64) {
        while let Some(Reverse((expires, source, sequence))) = self.seen_expiry.peek().copied() {
            if expires > now_ms {
                break;
            }
            let _popped = self.seen_expiry.pop();
            let key = (source, sequence);
            if self
                .seen
                .get(&key)
                .is_some_and(|current| *current == expires)
            {
                let _removed = self.seen.remove(&key);
            }
        }
    }

    /// Removes the earliest-expiring live seen-cache entry.
    fn evict_earliest_seen(&mut self) {
        while let Some(Reverse((expires, source, sequence))) = self.seen_expiry.pop() {
            let key = (source, sequence);
            if self
                .seen
                .get(&key)
                .is_some_and(|current| *current == expires)
            {
                let _removed = self.seen.remove(&key);
                break;
            }
        }
    }

    /// Routes one received packet from `ingress` at `now_ms`.
    ///
    /// The returned actions are ordered: local delivery first, then forwarding
    /// or flooding. The caller must not send a flood back on the ingress
    /// interface.
    #[allow(
        clippy::needless_pass_by_value,
        clippy::too_many_lines,
        reason = "route takes ownership at the receive boundary; routing arms keep one explicit drop path"
    )]
    pub fn route(
        &mut self,
        packet: MeshPacket,
        from: EndpointId,
        ingress: InterfaceId,
        now_ms: u64,
    ) -> Vec<RouteAction> {
        if packet.hop_limit == 0 {
            return vec![RouteAction::Drop(DropReason::HopLimitExceeded)];
        }
        if packet.source == self.local {
            return vec![RouteAction::Drop(DropReason::LocalSourceLoop)];
        }
        if self.is_duplicate(&packet, now_ms) {
            return vec![RouteAction::Drop(DropReason::Duplicate)];
        }
        match packet.kind {
            PacketKind::Announce => self.route_announce(packet, from, ingress, now_ms),
            PacketKind::PathRequest => self.route_path_request(packet, from, ingress, now_ms),
            PacketKind::PathResponse | PacketKind::Data | PacketKind::Link => {
                self.route_unicast(packet, from, now_ms)
            }
        }
    }

    /// Records the packet in the seen cache and reports whether it was a
    /// duplicate.
    fn is_duplicate(&mut self, packet: &MeshPacket, now_ms: u64) -> bool {
        let key = (packet.source, packet.sequence);
        if self.seen.get(&key).is_some_and(|expires| *expires > now_ms) {
            return true;
        }
        let expires = now_ms.saturating_add(self.dedupe_ttl_ms);
        if self.seen.contains_key(&key) {
            self.prune_seen(now_ms);
        }
        if self.seen.len() >= self.max_seen {
            self.prune_seen(now_ms);
            if self.seen.len() >= self.max_seen {
                self.evict_earliest_seen();
            }
        }
        let _previous = self.seen.insert(key, expires);
        self.seen_expiry.push(Reverse((expires, key.0, key.1)));
        false
    }

    /// Learns a route to the announcer and floods the announcement when
    /// addressed to broadcast.
    fn route_announce(
        &mut self,
        packet: MeshPacket,
        from: EndpointId,
        ingress: InterfaceId,
        now_ms: u64,
    ) -> Vec<RouteAction> {
        let travelled = MAX_MESH_HOP_LIMIT.saturating_sub(packet.hop_limit);
        let metric = RouteMetric {
            hops: travelled.saturating_add(1),
            rtt_ms: 0,
            bandwidth_bps: 0,
        };
        let installed = self.paths.install(
            packet.source,
            from,
            ingress,
            metric,
            packet.sequence,
            now_ms,
            self.announce_ttl_ms,
        );
        if matches!(installed, Err(MeshError::LimitExceeded("path table"))) {
            return vec![RouteAction::Drop(DropReason::PathTableFull)];
        }
        let flood = if packet.destination == broadcast_endpoint() {
            packet.forwarded().ok()
        } else {
            None
        };
        let mut actions = Vec::with_capacity(if flood.is_some() { 2 } else { 1 });
        actions.push(RouteAction::Deliver(packet));
        if let Some(forwarded) = flood {
            actions.push(RouteAction::Flood(forwarded));
        }
        actions
    }

    /// Delivers a local path request, forwards it when a route exists, or
    /// floods it within the hop limit while learning the reverse path to the
    /// requester.
    fn route_path_request(
        &mut self,
        packet: MeshPacket,
        from: EndpointId,
        ingress: InterfaceId,
        now_ms: u64,
    ) -> Vec<RouteAction> {
        let travelled = MAX_MESH_HOP_LIMIT.saturating_sub(packet.hop_limit);
        let metric = RouteMetric {
            hops: travelled.saturating_add(1),
            rtt_ms: 0,
            bandwidth_bps: 0,
        };
        let _installed = self.paths.install(
            packet.source,
            from,
            ingress,
            metric,
            packet.sequence,
            now_ms,
            self.announce_ttl_ms,
        );
        if packet.destination == self.local {
            return vec![RouteAction::Deliver(packet)];
        }
        if let Some(entry) = self.paths.lookup(packet.destination, now_ms) {
            return Self::forward(packet, from, entry.next_hop, entry.interface);
        }
        packet.into_forwarded().map_or_else(
            |_| vec![RouteAction::Drop(DropReason::HopLimitExceeded)],
            |forwarded| vec![RouteAction::Flood(forwarded)],
        )
    }

    /// Delivers a local unicast packet or forwards it along the installed path.
    fn route_unicast(&self, packet: MeshPacket, from: EndpointId, now_ms: u64) -> Vec<RouteAction> {
        if packet.destination == self.local || packet.destination == broadcast_endpoint() {
            return vec![RouteAction::Deliver(packet)];
        }
        let Some(entry) = self.paths.lookup(packet.destination, now_ms) else {
            return vec![RouteAction::Drop(DropReason::NoRoute)];
        };
        Self::forward(packet, from, entry.next_hop, entry.interface)
    }

    /// Decrements the hop limit and returns a unicast forward action unless it
    /// would loop back to the sender.
    fn forward(
        packet: MeshPacket,
        from: EndpointId,
        next_hop: EndpointId,
        interface: InterfaceId,
    ) -> Vec<RouteAction> {
        if next_hop == from {
            return vec![RouteAction::Drop(DropReason::Loop)];
        }
        packet.into_forwarded().map_or_else(
            |_| vec![RouteAction::Drop(DropReason::HopLimitExceeded)],
            |forwarded| {
                vec![RouteAction::Forward {
                    interface,
                    next_hop,
                    packet: forwarded,
                }]
            },
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::redundant_clone,
        reason = "router tests assert fixed packet fixtures and decision vectors"
    )]

    use super::*;
    use crate::packet::MAX_MESH_PAYLOAD_BYTES;

    fn id(byte: u8) -> EndpointId {
        EndpointId::from_bytes([byte; 16])
    }

    fn router(local: EndpointId) -> MeshRouter {
        MeshRouter::new(local, PathTable::new(64).unwrap(), 128, 60_000, 10_000).unwrap()
    }

    fn packet(
        kind: PacketKind,
        source: EndpointId,
        destination: EndpointId,
        hop_limit: u8,
        sequence: u64,
    ) -> MeshPacket {
        MeshPacket::new(kind, source, destination, hop_limit, sequence, vec![1_u8]).unwrap()
    }

    #[test]
    fn announcement_installs_multi_hop_paths() {
        let a = id(1);
        let b = id(2);
        let c = id(3);
        let mut rb = router(b);
        let mut rc = router(c);
        let announce = packet(
            PacketKind::Announce,
            a,
            broadcast_endpoint(),
            MAX_MESH_HOP_LIMIT,
            1,
        );
        let b_actions = rb.route(announce.clone(), a, InterfaceId(1), 100);
        assert_eq!(b_actions[0], RouteAction::Deliver(announce.clone()));
        let RouteAction::Flood(flooded) = &b_actions[1] else {
            panic!("announce should flood");
        };
        let c_actions = rc.route(flooded.clone(), b, InterfaceId(2), 100);
        assert_eq!(c_actions[0], RouteAction::Deliver(flooded.clone()));
        let entry = rc.paths().lookup(a, 100).unwrap();
        assert_eq!(entry.next_hop, b);
        assert_eq!(entry.interface, InterfaceId(2));
        assert_eq!(entry.metric.hops, 2);
    }

    #[test]
    fn forwards_data_along_path_and_drops_without_route() {
        let a = id(1);
        let b = id(2);
        let c = id(3);
        let mut rb = router(b);
        let _announce_actions = rb.route(
            packet(
                PacketKind::Announce,
                c,
                broadcast_endpoint(),
                MAX_MESH_HOP_LIMIT,
                1,
            ),
            c,
            InterfaceId(2),
            100,
        );
        let data = packet(PacketKind::Data, a, c, 8, 7);
        let actions = rb.route(data, a, InterfaceId(1), 110);
        let RouteAction::Forward {
            interface,
            next_hop,
            packet: forwarded,
        } = &actions[0]
        else {
            panic!("expected forward");
        };
        assert_eq!(*interface, InterfaceId(2));
        assert_eq!(*next_hop, c);
        assert_eq!(forwarded.hop_limit, 7);

        let mut isolated = router(id(9));
        let dropped = isolated.route(packet(PacketKind::Data, a, c, 8, 8), a, InterfaceId(1), 110);
        assert_eq!(dropped, vec![RouteAction::Drop(DropReason::NoRoute)]);
    }

    #[test]
    fn suppresses_duplicates_and_floods_unknown_path_request() {
        let a = id(1);
        let b = id(2);
        let c = id(3);
        let mut rb = router(b);
        let request = packet(PacketKind::PathRequest, a, c, 2, 4);
        let first = rb.route(request.clone(), a, InterfaceId(1), 100);
        assert!(matches!(first.as_slice(), [RouteAction::Flood(_)]));
        let second = rb.route(request, a, InterfaceId(1), 101);
        assert_eq!(second, vec![RouteAction::Drop(DropReason::Duplicate)]);
        let exhausted = rb.route(
            packet(PacketKind::PathRequest, a, c, 1, 5),
            a,
            InterfaceId(1),
            102,
        );
        assert_eq!(
            exhausted,
            vec![RouteAction::Drop(DropReason::HopLimitExceeded)]
        );
    }

    #[test]
    fn rejects_local_source_and_payload_over_limit() {
        let local = id(1);
        let mut router = router(local);
        let looped = packet(PacketKind::Data, local, id(2), 8, 1);
        assert_eq!(
            router.route(looped, local, InterfaceId(1), 100),
            vec![RouteAction::Drop(DropReason::LocalSourceLoop)]
        );
        let local_path_response = packet(PacketKind::PathResponse, local, id(2), 8, 3);
        assert_eq!(
            router.route(local_path_response, local, InterfaceId(0), 101),
            vec![RouteAction::Drop(DropReason::LocalSourceLoop)]
        );
        assert!(
            MeshPacket::new(
                PacketKind::Data,
                id(2),
                id(3),
                8,
                2,
                vec![0_u8; MAX_MESH_PAYLOAD_BYTES + 1],
            )
            .is_err()
        );
    }
}
