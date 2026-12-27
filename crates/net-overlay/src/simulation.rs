// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic sans-io simulation of Profile B spanning-tree mesh churn,
//! partitions, soft-state expiry, and beacon delivery.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use net_crypto::SignatureKeyPair;

use crate::error::OverlayError;
use crate::mesh::{
    LinkMetric, MeshNodeId, MeshTreeCrdt, NatType, NeighborLink, SignedMeshBeacon, TreeEdge,
    choose_parent,
};

/// One simulated mesh node with local CRDT view and neighbor metrics.
#[derive(Debug)]
struct SimNode {
    /// Identity signing key for signed beacons.
    key: SignatureKeyPair,
    /// NAT type for CGNAT fallback behavior.
    nat: NatType,
    /// Direct active neighbor links.
    neighbors: BTreeMap<MeshNodeId, LinkMetric>,
    /// Local CRDT view of tree edges/links.
    state: MeshTreeCrdt,
    /// Node generation counter.
    generation: u64,
    /// Last chosen edge.
    edge: Option<TreeEdge>,
}

/// Deterministic churn/partition simulator for a Profile B mesh.
#[derive(Debug)]
pub struct MeshSimulation {
    /// Synthetic current time in milliseconds.
    now_ms: u64,
    /// Soft-state TTL in milliseconds.
    ttl_ms: u64,
    /// Time step advanced per tick in milliseconds.
    tick_ms: u64,
    /// Active simulated nodes.
    nodes: BTreeMap<MeshNodeId, SimNode>,
}

impl MeshSimulation {
    /// Creates a simulation with TTL and tick step.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for zero TTL or tick.
    pub const fn new(ttl_ms: u64, tick_ms: u64) -> Result<Self, OverlayError> {
        if ttl_ms == 0 || tick_ms == 0 {
            return Err(OverlayError::InvalidConfig(
                "mesh simulation TTL and tick must be non-zero",
            ));
        }
        Ok(Self {
            now_ms: 0,
            ttl_ms,
            tick_ms,
            nodes: BTreeMap::new(),
        })
    }

    /// Returns the current simulation time.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Returns the number of active nodes.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Adds a node derived from its identity key.
    ///
    /// # Errors
    ///
    /// Returns key derivation errors or duplicate node errors.
    pub fn add_node(
        &mut self,
        key: SignatureKeyPair,
        nat: NatType,
    ) -> Result<MeshNodeId, OverlayError> {
        let id = MeshNodeId::from_verifying_key(key.public_key())?;
        if self.nodes.contains_key(&id) {
            return Err(OverlayError::InvalidConfig("duplicate mesh node"));
        }
        self.nodes.insert(
            id,
            SimNode {
                key,
                nat,
                neighbors: BTreeMap::new(),
                state: MeshTreeCrdt::new(),
                generation: 0,
                edge: None,
            },
        );
        Ok(id)
    }

    /// Removes a node and all its incident links (churn event).
    pub fn remove_node(&mut self, id: &MeshNodeId) -> bool {
        let removed = self.nodes.remove(id).is_some();
        if removed {
            for node in self.nodes.values_mut() {
                let _removed = node.neighbors.remove(id);
                node.state.prune(self.now_ms);
            }
        }
        removed
    }

    /// Adds or updates a bidirectional link between two active nodes.
    ///
    /// # Errors
    ///
    /// Returns config/link errors or [`OverlayError::RecordNotFound`] for
    /// missing nodes.
    pub fn set_link(
        &mut self,
        left: MeshNodeId,
        right: MeshNodeId,
        metric: LinkMetric,
    ) -> Result<(), OverlayError> {
        if left == right || !metric.is_valid() {
            return Err(OverlayError::InvalidConfig(
                "mesh link requires distinct nodes and valid metric",
            ));
        }
        if !self.nodes.contains_key(&left) || !self.nodes.contains_key(&right) {
            return Err(OverlayError::RecordNotFound);
        }
        if let Some(node) = self.nodes.get_mut(&left) {
            node.neighbors.insert(right, metric);
        }
        if let Some(node) = self.nodes.get_mut(&right) {
            node.neighbors.insert(left, metric);
        }
        Ok(())
    }

    /// Removes a bidirectional link (partition/cut event).
    pub fn remove_link(&mut self, left: &MeshNodeId, right: &MeshNodeId) {
        if let Some(node) = self.nodes.get_mut(left) {
            let _removed = node.neighbors.remove(right);
        }
        if let Some(node) = self.nodes.get_mut(right) {
            let _removed = node.neighbors.remove(left);
        }
    }

    /// Returns the NAT type for a node.
    #[must_use]
    pub fn nat(&self, id: &MeshNodeId) -> Option<NatType> {
        self.nodes.get(id).map(|node| node.nat)
    }

    /// Returns a node's last selected edge.
    #[must_use]
    pub fn edge_of(&self, id: &MeshNodeId) -> Option<TreeEdge> {
        self.nodes.get(id).and_then(|node| node.edge)
    }

    /// Advances one simulation tick, emitting signed beacons and delivering
    /// them only across active links.
    ///
    /// # Errors
    ///
    /// Returns signing, verification, or encoding errors.
    pub fn tick(&mut self) -> Result<usize, OverlayError> {
        self.now_ms = self.now_ms.saturating_add(self.tick_ms);
        let now = self.now_ms;
        let active_ids: BTreeSet<MeshNodeId> = self.nodes.keys().copied().collect();
        let mut deliveries: Vec<(SignedMeshBeacon, Vec<MeshNodeId>)> = Vec::new();
        for (id, node) in &mut self.nodes {
            let active_neighbors: BTreeMap<MeshNodeId, LinkMetric> = node
                .neighbors
                .iter()
                .filter(|(peer, _)| active_ids.contains(peer))
                .map(|(peer, metric)| (*peer, *metric))
                .collect();
            let mut edge = choose_parent(*id, &active_neighbors, &node.state, now);
            node.generation = node.generation.saturating_add(1);
            edge.generation = node.generation;
            edge.updated_ms = now;
            edge.expires_ms = now.saturating_add(self.ttl_ms);
            node.edge = Some(edge);
            let _inserted = node.state.insert_edge(edge);
            let neighbor_links = active_neighbors
                .iter()
                .map(|(peer, metric)| NeighborLink {
                    peer: *peer,
                    metric: *metric,
                })
                .collect();
            let beacon = SignedMeshBeacon::sign(&node.key, edge, neighbor_links)?;
            let recipients = active_neighbors.keys().copied().collect();
            deliveries.push((beacon, recipients));
        }
        let mut delivered = 0_usize;
        for (beacon, recipients) in deliveries {
            for recipient in recipients {
                if let Some(node) = self.nodes.get_mut(&recipient) {
                    let _changed = node.state.apply_beacon(&beacon, now)?;
                    delivered = delivered.saturating_add(1);
                }
            }
        }
        for node in self.nodes.values_mut() {
            node.state.prune(now);
        }
        Ok(delivered)
    }

    /// Merges all active nodes' local views into one deterministic state.
    ///
    /// # Errors
    ///
    /// Returns merge errors.
    pub fn merged_state(&self) -> Result<MeshTreeCrdt, OverlayError> {
        let mut merged = MeshTreeCrdt::new();
        for node in self.nodes.values() {
            merged.merge(&node.state, self.now_ms);
        }
        Ok(merged)
    }

    /// Returns active node IDs in sorted order.
    #[must_use]
    pub fn node_ids(&self) -> Vec<MeshNodeId> {
        self.nodes.keys().copied().collect()
    }
}
