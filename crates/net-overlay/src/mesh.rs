//! Profile B compact spanning-tree mesh: soft-state CRDT-Set tree, signed
//! beacons, greedy treespace routing, LAN multicast/IBSS helpers, and CGNAT
//! fallback policy.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "mesh metric/tree math is bounded by validated hop counts and link metrics"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::net::SocketAddr;

use net_auth::DidKey;
use net_crypto::identity::ShortHandle;
use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};

use crate::error::OverlayError;
use crate::wire::{OverlayReader, put_bytes, put_str, put_u8, put_u16, put_u32, put_u64};

/// Domain separator for signed mesh beacons.
const BEACON_DOMAIN: &[u8] = b"quantlinks.overlay.mesh-beacon.v1";
/// Extra cost per tree hop for link/hop-dependent parent selection.
pub const HOP_PENALTY: u64 = 500_000;
/// Default soft-state expiry TTL in milliseconds.
pub const DEFAULT_SOFT_TTL_MS: u64 = 4_000;

/// Eight-byte short handle identifying a mesh node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshNodeId([u8; 8]);

impl MeshNodeId {
    /// Constructs a mesh node ID from short handle bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 8]) -> Self {
        Self(bytes)
    }

    /// Derives a mesh node ID from a verifying key's short handle.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] if handle derivation fails.
    pub fn from_verifying_key(key: &VerifyingKey) -> Result<Self, OverlayError> {
        let handle = ShortHandle::from_root_key(key)
            .map_err(|_| OverlayError::InvalidEncoding("short handle derivation failed"))?;
        Ok(Self(*handle.as_bytes()))
    }

    /// Borrows the raw handle bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 8] {
        &self.0
    }
}

/// Link/hop-dependent link metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkMetric {
    /// One-way latency in milliseconds.
    pub latency_ms: u32,
    /// Loss in parts per million.
    pub loss_ppm: u32,
    /// Bandwidth in kilobits per second.
    pub bandwidth_kbps: u32,
}

impl Default for LinkMetric {
    fn default() -> Self {
        Self {
            latency_ms: 10,
            loss_ppm: 0,
            bandwidth_kbps: 10_000,
        }
    }
}

impl LinkMetric {
    /// Returns whether the metric is usable for routing.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.bandwidth_kbps > 0
    }

    /// Computes deterministic link cost with latency, loss, bandwidth, hop terms.
    #[must_use]
    pub fn cost(&self) -> u64 {
        let bandwidth = u64::from(self.bandwidth_kbps).max(1);
        u64::from(self.latency_ms)
            .saturating_mul(1_000)
            .saturating_add(u64::from(self.loss_ppm))
            .saturating_add(1_000_000_000_u64 / bandwidth)
            .saturating_add(HOP_PENALTY)
    }
}

/// Soft-state tree edge state for one node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeEdge {
    /// Node that owns this parent choice.
    pub node: MeshNodeId,
    /// Selected parent, or `None` for a root.
    pub parent: Option<MeshNodeId>,
    /// Elected component root.
    pub root: MeshNodeId,
    /// Hop distance to the root.
    pub hops: u32,
    /// Accumulated link/hop cost to the root.
    pub cost: u64,
    /// Monotonic node generation for LWW merge.
    pub generation: u64,
    /// Last refresh time in milliseconds.
    pub updated_ms: u64,
    /// Soft-state expiry time in milliseconds.
    pub expires_ms: u64,
}

impl TreeEdge {
    /// Returns whether this edge is still live at `now_ms`.
    #[must_use]
    pub const fn is_valid(&self, now_ms: u64) -> bool {
        now_ms < self.expires_ms
    }
}

/// Neighbor link advertised in a beacon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeighborLink {
    /// Neighbor node ID.
    pub peer: MeshNodeId,
    /// Link metric.
    pub metric: LinkMetric,
}

/// Signed soft-state mesh beacon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedMeshBeacon {
    /// Beacon origin node ID (derived from identity short handle).
    pub origin: MeshNodeId,
    /// Identity principal that signed this beacon.
    pub identity: DidKey,
    /// Origin's tree edge state.
    pub edge: TreeEdge,
    /// Direct neighbor links observed by the origin (at most 64).
    pub neighbors: Vec<NeighborLink>,
    /// ML-DSA-87 signature over the beacon payload.
    pub signature: Vec<u8>,
}

impl SignedMeshBeacon {
    /// Signs a mesh beacon for the origin key.
    ///
    /// # Errors
    ///
    /// Returns config, key derivation, encoding, or signing errors.
    pub fn sign(
        key: &SignatureKeyPair,
        edge: TreeEdge,
        neighbors: Vec<NeighborLink>,
    ) -> Result<Self, OverlayError> {
        if neighbors.len() > 64 {
            return Err(OverlayError::InvalidConfig(
                "mesh beacon neighbor list exceeds limit",
            ));
        }
        let origin = MeshNodeId::from_verifying_key(key.public_key())?;
        if edge.node != origin {
            return Err(OverlayError::InvalidConfig(
                "beacon edge node does not match origin",
            ));
        }
        let identity = DidKey::from_verifying_key(key.public_key().clone());
        let payload = beacon_payload(origin, &identity, &edge, &neighbors)?;
        let signature = sign(key.secret_key(), &payload)
            .map_err(|_| OverlayError::InvalidEncoding("mesh beacon signing failed"))?;
        Ok(Self {
            origin,
            identity,
            edge,
            neighbors,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Encodes a signed mesh beacon into canonical wire bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding/size errors or invalid beacon payload errors.
    pub fn encode(&self) -> Result<Vec<u8>, OverlayError> {
        let payload = beacon_payload(self.origin, &self.identity, &self.edge, &self.neighbors)?;
        let mut out = Vec::new();
        put_bytes(&mut out, &payload)?;
        put_bytes(&mut out, &self.signature)?;
        if out.len() > MAX_MESH_BEACON_BYTES {
            return Err(OverlayError::InvalidEncoding("mesh beacon too large"));
        }
        Ok(out)
    }

    /// Decodes and verifies a mesh beacon strictly from wire bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding, bounds, or signature verification errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_MESH_BEACON_BYTES {
            return Err(OverlayError::InvalidEncoding("mesh beacon too large"));
        }
        let mut reader = OverlayReader::new(bytes);
        let payload = reader.bytes()?;
        let signature = reader.bytes()?;
        reader.finish()?;
        if !payload.starts_with(BEACON_DOMAIN) {
            return Err(OverlayError::InvalidEncoding("invalid mesh beacon domain"));
        }
        let body = payload
            .get(BEACON_DOMAIN.len()..)
            .ok_or(OverlayError::InvalidEncoding(
                "truncated mesh beacon payload",
            ))?;
        let mut body_reader = OverlayReader::new(body);
        let origin = read_node_id(&mut body_reader)?;
        let identity_text = body_reader.string()?;
        let identity = DidKey::parse(&identity_text)
            .map_err(|_| OverlayError::InvalidEncoding("invalid mesh beacon identity"))?;
        let node = read_node_id(&mut body_reader)?;
        let parent = match body_reader.u8()? {
            0 => None,
            1 => Some(read_node_id(&mut body_reader)?),
            _ => {
                return Err(OverlayError::InvalidEncoding(
                    "invalid mesh beacon parent tag",
                ));
            }
        };
        let root = read_node_id(&mut body_reader)?;
        let hops = body_reader.u32()?;
        let cost = body_reader.u64()?;
        let generation = body_reader.u64()?;
        let updated_ms = body_reader.u64()?;
        let expires_ms = body_reader.u64()?;
        let neighbor_count = usize::from(body_reader.u16()?);
        if neighbor_count > 64 {
            return Err(OverlayError::InvalidEncoding(
                "mesh beacon neighbor count exceeds limit",
            ));
        }
        let mut neighbors = Vec::with_capacity(neighbor_count);
        for _ in 0..neighbor_count {
            let peer = read_node_id(&mut body_reader)?;
            let latency_ms = body_reader.u32()?;
            let loss_ppm = body_reader.u32()?;
            let bandwidth_kbps = body_reader.u32()?;
            neighbors.push(NeighborLink {
                peer,
                metric: LinkMetric {
                    latency_ms,
                    loss_ppm,
                    bandwidth_kbps,
                },
            });
        }
        body_reader.finish()?;
        let beacon = Self {
            origin,
            identity,
            edge: TreeEdge {
                node,
                parent,
                root,
                hops,
                cost,
                generation,
                updated_ms,
                expires_ms,
            },
            neighbors,
            signature,
        };
        beacon.verify()?;
        Ok(beacon)
    }

    /// Verifies signature, origin/handle binding, and neighbor bounds.
    ///
    /// # Errors
    ///
    /// Returns signature, encoding, or key mismatch errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        if self.neighbors.len() > 64 {
            return Err(OverlayError::InvalidEncoding(
                "mesh beacon neighbor list exceeds limit",
            ));
        }
        let expected_origin = MeshNodeId::from_verifying_key(self.identity.verifying_key())?;
        if expected_origin != self.origin || self.edge.node != self.origin {
            return Err(OverlayError::RecordKeyMismatch);
        }
        let payload = beacon_payload(self.origin, &self.identity, &self.edge, &self.neighbors)?;
        let signature =
            Signature::from_bytes(&self.signature).map_err(|_| OverlayError::SignatureInvalid)?;
        verify(self.identity.verifying_key(), &payload, &signature)
            .map_err(|_| OverlayError::SignatureInvalid)
    }
}

/// Soft-state link sample in the mesh CRDT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkSample {
    /// Metric from `from` to `to`.
    pub metric: LinkMetric,
    /// Update timestamp in milliseconds.
    pub updated_ms: u64,
    /// Soft-state expiry timestamp in milliseconds.
    pub expires_ms: u64,
}

impl LinkSample {
    /// Returns whether this sample is live at `now_ms`.
    #[must_use]
    pub const fn is_valid(&self, now_ms: u64) -> bool {
        now_ms < self.expires_ms
    }
}

/// Soft-state CRDT-Set tree state (LWW registers per node plus link samples).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeshTreeCrdt {
    /// Current edges keyed by node.
    edges: BTreeMap<MeshNodeId, TreeEdge>,
    /// Highest observed generation per node (prevents stale resurrection).
    highwater: BTreeMap<MeshNodeId, u64>,
    /// Link samples keyed by ordered `(from, to)` pair.
    links: BTreeMap<(MeshNodeId, MeshNodeId), LinkSample>,
}

impl MeshTreeCrdt {
    /// Creates an empty CRDT tree state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies a verified beacon into the CRDT state.
    ///
    /// # Errors
    ///
    /// Returns beacon verification or encoding errors.
    pub fn apply_beacon(
        &mut self,
        beacon: &SignedMeshBeacon,
        now_ms: u64,
    ) -> Result<bool, OverlayError> {
        beacon.verify()?;
        if !beacon.edge.is_valid(now_ms) {
            return Ok(false);
        }
        let mut changed = self.insert_edge(beacon.edge);
        for link in &beacon.neighbors {
            if link.peer == beacon.origin || !link.metric.is_valid() {
                continue;
            }
            let sample = LinkSample {
                metric: link.metric,
                updated_ms: beacon.edge.updated_ms,
                expires_ms: beacon.edge.expires_ms,
            };
            if self.insert_link(beacon.origin, link.peer, sample) {
                changed = true;
            }
        }
        self.prune(now_ms);
        Ok(changed)
    }

    /// Inserts/updates a tree edge with LWW generation/rank ordering.
    pub fn insert_edge(&mut self, edge: TreeEdge) -> bool {
        let highwater_entry = self.highwater.get(&edge.node).copied().unwrap_or(0);
        if edge.generation < highwater_entry {
            return false;
        }
        if let Some(existing) = self.edges.get(&edge.node) {
            if edge.generation == existing.generation && !better_edge(existing, &edge) {
                return false;
            }
            if edge.generation < existing.generation {
                return false;
            }
            if *existing == edge {
                return false;
            }
            self.edges.insert(edge.node, edge);
            self.highwater.insert(edge.node, edge.generation);
            return true;
        }
        self.edges.insert(edge.node, edge);
        self.highwater.insert(edge.node, edge.generation);
        true
    }

    /// Inserts/updates a link sample using LWW timestamp ordering.
    pub fn insert_link(&mut self, from: MeshNodeId, to: MeshNodeId, sample: LinkSample) -> bool {
        let key = (from, to);
        if let Some(existing) = self.links.get(&key) {
            if sample.updated_ms < existing.updated_ms {
                return false;
            }
            if sample.updated_ms == existing.updated_ms && *existing == sample {
                return false;
            }
            if sample.updated_ms == existing.updated_ms
                && sample.metric.cost() > existing.metric.cost()
            {
                return false;
            }
            self.links.insert(key, sample);
            return true;
        }
        self.links.insert(key, sample);
        true
    }

    /// Merges another CRDT state deterministically and prunes expired entries.
    pub fn merge(&mut self, other: &Self, now_ms: u64) {
        for edge in other.edges.values() {
            // Merge ignores expiry based on stale generation, then prunes.
            if let Some(existing) = self.edges.get(&edge.node) {
                if edge.generation > existing.generation
                    || (edge.generation == existing.generation && better_edge(existing, edge))
                {
                    let _changed: bool = self.insert_edge(*edge);
                }
            } else {
                let _changed: bool = self.insert_edge(*edge);
            }
        }
        for (node, generation) in &other.highwater {
            let entry = self.highwater.entry(*node).or_insert(0);
            if *generation > *entry {
                *entry = *generation;
            }
        }
        for (key, sample) in &other.links {
            let _changed: bool = self.insert_link(key.0, key.1, *sample);
        }
        self.prune(now_ms);
    }

    /// Removes expired edges and link samples while keeping generation highwater.
    pub fn prune(&mut self, now_ms: u64) {
        self.edges.retain(|_, edge| edge.is_valid(now_ms));
        self.links.retain(|_, link| link.is_valid(now_ms));
    }

    /// Returns a live edge for `node`, if any.
    #[must_use]
    pub fn edge(&self, node: &MeshNodeId, now_ms: u64) -> Option<&TreeEdge> {
        self.edges.get(node).filter(|edge| edge.is_valid(now_ms))
    }

    /// Returns all live edges.
    #[must_use]
    pub const fn edges(&self) -> &BTreeMap<MeshNodeId, TreeEdge> {
        &self.edges
    }

    /// Returns live link samples.
    #[must_use]
    pub const fn links(&self) -> &BTreeMap<(MeshNodeId, MeshNodeId), LinkSample> {
        &self.links
    }

    /// Returns the parent of `node` at `now_ms`.
    #[must_use]
    pub fn parent_of(&self, node: &MeshNodeId, now_ms: u64) -> Option<MeshNodeId> {
        self.edge(node, now_ms).and_then(|edge| edge.parent)
    }

    /// Returns live children of `node` at `now_ms`.
    #[must_use]
    pub fn children_of(&self, node: &MeshNodeId, now_ms: u64) -> Vec<MeshNodeId> {
        self.edges
            .values()
            .filter(|edge| edge.is_valid(now_ms) && edge.parent == Some(*node))
            .map(|edge| edge.node)
            .collect()
    }

    /// Returns the root recorded by `node` at `now_ms`.
    #[must_use]
    pub fn root_of(&self, node: &MeshNodeId, now_ms: u64) -> Option<MeshNodeId> {
        self.edge(node, now_ms).map(|edge| edge.root)
    }

    /// Returns the number of live edges.
    #[must_use]
    pub fn len(&self) -> usize {
        self.edges.len()
    }

    /// Returns whether the state has no live edges.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Returns whether live state forms one cycle-free tree over `nodes`.
    #[must_use]
    pub fn is_spanning_tree(&self, nodes: &[MeshNodeId], now_ms: u64) -> bool {
        if nodes.is_empty() {
            return true;
        }
        let mut roots = 0_usize;
        for node in nodes {
            let Some(edge) = self.edge(node, now_ms) else {
                return false;
            };
            if edge.parent.is_none() {
                roots = roots.saturating_add(1);
            }
            let Some(path) = path_to_root(self, now_ms, *node) else {
                return false;
            };
            if path.last().copied() != Some(edge.root) {
                return false;
            }
        }
        roots == 1
    }

    /// Computes a deterministic hash root over sorted edge/link state for tests.
    ///
    /// # Errors
    ///
    /// Returns backend encoding errors.
    pub fn state_root(&self) -> Result<[u8; 48], OverlayError> {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"quantlinks.overlay.mesh-state.v1");
        put_u32(
            &mut payload,
            u32::try_from(self.edges.len()).unwrap_or(u32::MAX),
        );
        for edge in self.edges.values() {
            payload.extend_from_slice(edge.node.as_bytes());
            match edge.parent {
                Some(parent) => {
                    put_u8(&mut payload, 1);
                    payload.extend_from_slice(parent.as_bytes());
                }
                None => put_u8(&mut payload, 0),
            }
            payload.extend_from_slice(edge.root.as_bytes());
            put_u32(&mut payload, edge.hops);
            put_u64(&mut payload, edge.cost);
            put_u64(&mut payload, edge.generation);
        }
        net_crypto::hash::sha384(&payload)
            .map_err(|_| OverlayError::InvalidEncoding("mesh state hash failed"))
    }
}

/// Returns whether following known parent links from `start` reaches `target`.
fn path_includes(state: &MeshTreeCrdt, start: MeshNodeId, target: MeshNodeId, now_ms: u64) -> bool {
    let mut current = Some(start);
    for _ in 0..64 {
        let Some(node) = current else {
            return false;
        };
        if node == target {
            return true;
        }
        let Some(edge) = state.edge(&node, now_ms) else {
            return false;
        };
        current = edge.parent;
    }
    false
}

/// Chooses the best parent edge for `self_id` from direct neighbor link metrics
/// and known neighbor edges using hop/link-dependent metrics.
#[must_use]
pub fn choose_parent(
    self_id: MeshNodeId,
    neighbors: &BTreeMap<MeshNodeId, LinkMetric>,
    known_state: &MeshTreeCrdt,
    now_ms: u64,
) -> TreeEdge {
    let mut best_root = self_id;
    let mut best_parent = None;
    let mut best_hops = 0_u32;
    let mut best_cost = 0_u64;
    for (peer, metric) in neighbors {
        if *peer == self_id || !metric.is_valid() {
            continue;
        }
        let Some(peer_edge) = known_state.edge(peer, now_ms) else {
            continue;
        };
        if path_includes(known_state, *peer, self_id, now_ms) {
            continue;
        }
        let candidate_root = peer_edge.root;
        let candidate_hops = peer_edge.hops.saturating_add(1);
        let candidate_cost = peer_edge
            .cost
            .saturating_add(metric.cost())
            .saturating_add(HOP_PENALTY);
        let is_better = if best_parent.is_none() {
            candidate_root < self_id
        } else if candidate_root < best_root {
            true
        } else if candidate_root == best_root {
            candidate_hops < best_hops
                || (candidate_hops == best_hops
                    && (candidate_cost < best_cost
                        || (candidate_cost == best_cost
                            && best_parent.is_none_or(|parent: MeshNodeId| *peer < parent))))
        } else {
            false
        };
        if is_better {
            best_root = candidate_root;
            best_parent = Some(*peer);
            best_hops = candidate_hops;
            best_cost = candidate_cost;
        }
    }
    TreeEdge {
        node: self_id,
        parent: best_parent,
        root: best_root,
        hops: best_hops,
        cost: best_cost,
        generation: 0,
        updated_ms: now_ms,
        expires_ms: now_ms,
    }
}

/// Returns whether `candidate` is better than `existing` for equal generations.
#[must_use]
pub fn better_edge(existing: &TreeEdge, candidate: &TreeEdge) -> bool {
    (
        candidate.root,
        candidate.hops,
        candidate.cost,
        candidate.parent,
    ) < (existing.root, existing.hops, existing.cost, existing.parent)
}

/// Computes hop distance between two nodes in the live tree.
#[must_use]
pub fn tree_distance(
    state: &MeshTreeCrdt,
    now_ms: u64,
    left: MeshNodeId,
    right: MeshNodeId,
) -> Option<u32> {
    let left_path = path_to_root(state, now_ms, left)?;
    let right_path = path_to_root(state, now_ms, right)?;
    let left_root = *left_path.last()?;
    let right_root = *right_path.last()?;
    if left_root != right_root {
        return None;
    }
    let min_len = left_path.len().min(right_path.len());
    let mut common = 0_usize;
    while common < min_len {
        let left_node = left_path.get(left_path.len().saturating_sub(1).saturating_sub(common));
        let right_node = right_path.get(right_path.len().saturating_sub(1).saturating_sub(common));
        if left_node != right_node {
            break;
        }
        common = common.saturating_add(1);
    }
    let left_len = u32::try_from(left_path.len()).unwrap_or(u32::MAX);
    let right_len = u32::try_from(right_path.len()).unwrap_or(u32::MAX);
    let common_len = u32::try_from(common).unwrap_or(u32::MAX);
    Some(
        left_len
            .saturating_add(right_len)
            .saturating_sub(common_len.saturating_mul(2)),
    )
}

/// Returns the path from `node` to its root (inclusive), or `None` on cycle.
#[must_use]
pub fn path_to_root(
    state: &MeshTreeCrdt,
    now_ms: u64,
    node: MeshNodeId,
) -> Option<Vec<MeshNodeId>> {
    let mut path = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = node;
    loop {
        if !seen.insert(current) {
            return None;
        }
        path.push(current);
        let edge = state.edge(&current, now_ms)?;
        match edge.parent {
            Some(parent) => current = parent,
            None => break,
        }
    }
    Some(path)
}

/// Greedy treespace routing result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteResult {
    /// Visited node path from source to destination or local minimum.
    pub path: Vec<MeshNodeId>,
    /// Whether the destination was reached.
    pub delivered: bool,
    /// Whether routing got stuck (for example a partitioned tree).
    pub local_minimum: bool,
}

/// Greedy treespace routing over the current tree (parent/children neighbors).
///
/// # Errors
///
/// Returns [`OverlayError::RouteUnavailable`] if roots differ,
/// [`OverlayError::InvalidConfig`] for zero max hops, or
/// [`OverlayError::MeshInvalid`] for cycles.
pub fn greedy_route(
    state: &MeshTreeCrdt,
    now_ms: u64,
    from: MeshNodeId,
    to: MeshNodeId,
    max_hops: usize,
) -> Result<RouteResult, OverlayError> {
    if max_hops == 0 {
        return Err(OverlayError::InvalidConfig(
            "greedy route max hops must be non-zero",
        ));
    }
    if from == to {
        return Ok(RouteResult {
            path: vec![from],
            delivered: true,
            local_minimum: false,
        });
    }
    let from_distance =
        tree_distance(state, now_ms, from, to).ok_or(OverlayError::RouteUnavailable)?;
    let mut path = vec![from];
    let mut current = from;
    let mut distance = from_distance;
    for _ in 0..max_hops {
        if current == to {
            return Ok(RouteResult {
                path,
                delivered: true,
                local_minimum: false,
            });
        }
        let mut neighbors = Vec::new();
        if let Some(parent) = state.parent_of(&current, now_ms) {
            neighbors.push(parent);
        }
        neighbors.extend(state.children_of(&current, now_ms));
        let mut best: Option<(u32, MeshNodeId)> = None;
        for neighbor in neighbors {
            if path.contains(&neighbor) {
                continue;
            }
            let Some(neighbor_distance) = tree_distance(state, now_ms, neighbor, to) else {
                continue;
            };
            if neighbor_distance >= distance {
                continue;
            }
            if best.is_none_or(|(best_distance, best_node)| {
                neighbor_distance < best_distance
                    || (neighbor_distance == best_distance && neighbor < best_node)
            }) {
                best = Some((neighbor_distance, neighbor));
            }
        }
        let Some((next_distance, next)) = best else {
            return Ok(RouteResult {
                path,
                delivered: false,
                local_minimum: true,
            });
        };
        current = next;
        distance = next_distance;
        path.push(current);
    }
    if current == to {
        Ok(RouteResult {
            path,
            delivered: true,
            local_minimum: false,
        })
    } else {
        Ok(RouteResult {
            path,
            delivered: false,
            local_minimum: true,
        })
    }
}

/// LAN transport mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanMode {
    /// Receiver-driven multicast group.
    Multicast,
    /// IBSS direct peer-to-peer mode without infrastructure AP.
    Ibss,
}

/// Receiver-driven LAN multicast/IBSS subscription bus (sans-io simulation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanMulticast {
    /// LAN mode.
    mode: LanMode,
    /// Topic subscriptions keyed by node ID.
    subscriptions: BTreeMap<MeshNodeId, BTreeSet<String>>,
}

impl LanMulticast {
    /// Creates a LAN multicast/IBSS bus.
    #[must_use]
    pub const fn new(mode: LanMode) -> Self {
        Self {
            mode,
            subscriptions: BTreeMap::new(),
        }
    }

    /// Returns the LAN mode.
    #[must_use]
    pub const fn mode(&self) -> LanMode {
        self.mode
    }

    /// Subscribes a node to a topic.
    pub fn subscribe(&mut self, node: MeshNodeId, topic: &str) {
        self.subscriptions
            .entry(node)
            .or_default()
            .insert(String::from(topic));
    }

    /// Unsubscribes a node from a topic.
    pub fn unsubscribe(&mut self, node: &MeshNodeId, topic: &str) {
        if let Some(topics) = self.subscriptions.get_mut(node) {
            let _removed = topics.remove(topic);
        }
    }

    /// Returns interested receivers for a topic among `candidates`.
    ///
    /// In multicast mode only subscribed candidates receive; in IBSS mode all
    /// candidate peers receive direct frames while subscribed peers remain
    /// tracking the topic.
    #[must_use]
    pub fn receivers(&self, topic: &str, candidates: &[MeshNodeId]) -> Vec<MeshNodeId> {
        candidates
            .iter()
            .copied()
            .filter(|node| {
                self.mode == LanMode::Ibss
                    || self
                        .subscriptions
                        .get(node)
                        .is_some_and(|topics| topics.contains(topic))
            })
            .collect()
    }

    /// Returns whether a node is subscribed to a topic.
    #[must_use]
    pub fn is_subscribed(&self, node: &MeshNodeId, topic: &str) -> bool {
        self.subscriptions
            .get(node)
            .is_some_and(|topics| topics.contains(topic))
    }
}

/// Host NAT type relevant to Profile B CGNAT fallback behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatType {
    /// Publicly reachable direct endpoint.
    Open,
    /// NAT with endpoint-independent mapping (hole punching viable).
    Cone,
    /// Symmetric CGNAT requiring relay via parent.
    SymmetricCgnat,
}

/// CGNAT fallback policy for Profile B.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CgnatFallback {
    /// Whether the node advertises direct addresses.
    pub advertise_direct: bool,
    /// Whether outbound/inbound flows relay through the tree parent.
    pub relay_via_parent: bool,
    /// Whether QNT/hole-punch direct attempts are allowed.
    pub allow_hole_punch: bool,
}

/// Returns Profile B CGNAT fallback behavior for a NAT type.
#[must_use]
pub const fn cgnat_policy(nat: NatType) -> CgnatFallback {
    match nat {
        NatType::Open | NatType::Cone => CgnatFallback {
            advertise_direct: true,
            relay_via_parent: false,
            allow_hole_punch: true,
        },
        NatType::SymmetricCgnat => CgnatFallback {
            advertise_direct: false,
            relay_via_parent: true,
            allow_hole_punch: false,
        },
    }
}

/// Resolves a relay socket address for a CGNAT node via its parent endpoint.
///
/// # Errors
///
/// Returns [`OverlayError::RouteUnavailable`] when no parent relay is available.
pub fn cgnat_relay_address(
    nat: NatType,
    parent_address: Option<SocketAddr>,
) -> Result<Option<SocketAddr>, OverlayError> {
    let policy = cgnat_policy(nat);
    if !policy.relay_via_parent {
        return Ok(None);
    }
    parent_address
        .map(Some)
        .ok_or(OverlayError::RouteUnavailable)
}

/// Maximum encoded signed mesh beacon bytes.
pub const MAX_MESH_BEACON_BYTES: usize = 32 * 1024;

/// Reads an 8-byte mesh node identifier from an overlay reader.
fn read_node_id(reader: &mut OverlayReader<'_>) -> Result<MeshNodeId, OverlayError> {
    let bytes: [u8; 8] = reader
        .take(8)?
        .try_into()
        .map_err(|_| OverlayError::InvalidEncoding("truncated mesh node id"))?;
    Ok(MeshNodeId::from_bytes(bytes))
}

/// Encodes the signed beacon payload.
fn beacon_payload(
    origin: MeshNodeId,
    identity: &DidKey,
    edge: &TreeEdge,
    neighbors: &[NeighborLink],
) -> Result<Vec<u8>, OverlayError> {
    let mut out = Vec::new();
    out.extend_from_slice(BEACON_DOMAIN);
    out.extend_from_slice(origin.as_bytes());
    put_str(&mut out, &identity.to_did_string())?;
    out.extend_from_slice(edge.node.as_bytes());
    match edge.parent {
        Some(parent) => {
            put_u8(&mut out, 1);
            out.extend_from_slice(parent.as_bytes());
        }
        None => put_u8(&mut out, 0),
    }
    out.extend_from_slice(edge.root.as_bytes());
    put_u32(&mut out, edge.hops);
    put_u64(&mut out, edge.cost);
    put_u64(&mut out, edge.generation);
    put_u64(&mut out, edge.updated_ms);
    put_u64(&mut out, edge.expires_ms);
    put_u16(&mut out, u16::try_from(neighbors.len()).unwrap_or(u16::MAX));
    for link in neighbors {
        out.extend_from_slice(link.peer.as_bytes());
        put_u32(&mut out, link.metric.latency_ms);
        put_u32(&mut out, link.metric.loss_ppm);
        put_u32(&mut out, link.metric.bandwidth_kbps);
    }
    Ok(out)
}
