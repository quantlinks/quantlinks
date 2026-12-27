// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bounded, expiring next-hop path table.

use alloc::collections::BTreeMap;

use crate::address::{EndpointId, InterfaceId};
use crate::error::MeshError;

/// Maximum number of destinations retained in one path table.
pub const MAX_PATH_ENTRIES: usize = 4_096;

/// Route quality metric; lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteMetric {
    /// Number of hops to the destination.
    pub hops: u8,
    /// Measured or estimated round-trip time in milliseconds.
    pub rtt_ms: u32,
    /// Measured or estimated path bandwidth in bits per second.
    pub bandwidth_bps: u64,
}

impl RouteMetric {
    /// Returns whether this metric is strictly better than `other`.
    ///
    /// Fewer hops wins first, then lower RTT, then higher bandwidth.
    #[must_use]
    pub const fn better_than(&self, other: &Self) -> bool {
        if self.hops != other.hops {
            return self.hops < other.hops;
        }
        if self.rtt_ms != other.rtt_ms {
            return self.rtt_ms < other.rtt_ms;
        }
        self.bandwidth_bps > other.bandwidth_bps
    }
}

/// One next-hop route to a destination endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathEntry {
    /// Final destination.
    pub destination: EndpointId,
    /// Neighbour to which packets for the destination should be sent.
    pub next_hop: EndpointId,
    /// Local interface that reaches the next hop.
    pub interface: InterfaceId,
    /// Route quality metric.
    pub metric: RouteMetric,
    /// Monotonic route sequence from the destination's advertisement.
    pub sequence: u64,
    /// Virtual time at which the route expires.
    pub expires_at_ms: u64,
}

/// Bounded path table keyed by destination endpoint.
#[derive(Debug, Clone)]
pub struct PathTable {
    /// Retained destination routes.
    entries: BTreeMap<EndpointId, PathEntry>,
    /// Maximum retained destinations before expiry pruning.
    max_entries: usize,
}

impl PathTable {
    /// Creates an empty path table with the requested capacity.
    ///
    /// # Errors
    ///
    /// Returns [`MeshError::InvalidCapacity`] when `max_entries` is zero.
    pub const fn new(max_entries: usize) -> Result<Self, MeshError> {
        if max_entries == 0 || max_entries > MAX_PATH_ENTRIES {
            return Err(MeshError::InvalidCapacity);
        }
        Ok(Self {
            entries: BTreeMap::new(),
            max_entries,
        })
    }

    /// Returns the number of retained entries, including expired entries that
    /// have not yet been pruned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the table has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns all retained entries, including expired entries.
    #[must_use]
    pub const fn entries(&self) -> &BTreeMap<EndpointId, PathEntry> {
        &self.entries
    }

    /// Looks up an unexpired route.
    #[must_use]
    pub fn lookup(&self, destination: EndpointId, now_ms: u64) -> Option<&PathEntry> {
        self.entries
            .get(&destination)
            .filter(|entry| entry.expires_at_ms > now_ms)
    }

    /// Removes expired routes and returns how many were removed.
    pub fn prune(&mut self, now_ms: u64) -> usize {
        let before = self.entries.len();
        self.entries
            .retain(|_destination, entry| entry.expires_at_ms > now_ms);
        before.saturating_sub(self.entries.len())
    }

    /// Removes one destination route.
    pub fn remove(&mut self, destination: EndpointId) -> Option<PathEntry> {
        self.entries.remove(&destination)
    }

    /// Installs or replaces a route if it is fresh and better than the
    /// existing unexpired route.
    ///
    /// A higher advertisement sequence always replaces an older sequence.
    /// Equal sequences replace only when the candidate metric is better. An
    /// expired route is always replaceable. New destinations are rejected when
    /// the table is full after expiry pruning.
    ///
    /// # Errors
    ///
    /// Returns a limit error when `ttl_ms` is zero or the table is full.
    #[allow(
        clippy::too_many_arguments,
        reason = "route installation names every path field explicitly at the boundary"
    )]
    pub fn install(
        &mut self,
        destination: EndpointId,
        next_hop: EndpointId,
        interface: InterfaceId,
        metric: RouteMetric,
        sequence: u64,
        now_ms: u64,
        ttl_ms: u64,
    ) -> Result<bool, MeshError> {
        if ttl_ms == 0 {
            return Err(MeshError::LimitExceeded("route ttl"));
        }
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        if let Some(existing) = self.entries.get(&destination) {
            let unexpired = existing.expires_at_ms > now_ms;
            if unexpired {
                let should_replace = sequence > existing.sequence
                    || (sequence == existing.sequence && metric.better_than(&existing.metric));
                if !should_replace {
                    return Ok(false);
                }
            }
        }
        if !self.entries.contains_key(&destination) && self.entries.len() >= self.max_entries {
            self.prune(now_ms);
        }
        if !self.entries.contains_key(&destination) && self.entries.len() >= self.max_entries {
            return Err(MeshError::LimitExceeded("path table"));
        }
        let _previous = self.entries.insert(
            destination,
            PathEntry {
                destination,
                next_hop,
                interface,
                metric,
                sequence,
                expires_at_ms,
            },
        );
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "path-table tests use fixed fixtures with checked construction"
    )]

    use super::*;

    fn id(byte: u8) -> EndpointId {
        EndpointId::from_bytes([byte; 16])
    }

    fn metric(hops: u8, rtt_ms: u32, bandwidth_bps: u64) -> RouteMetric {
        RouteMetric {
            hops,
            rtt_ms,
            bandwidth_bps,
        }
    }

    #[test]
    fn installs_prefers_freshness_and_expires_routes() {
        let destination = id(1);
        let mut table = PathTable::new(2).unwrap();
        assert!(
            table
                .install(
                    destination,
                    id(2),
                    InterfaceId(1),
                    metric(2, 50, 1_000),
                    10,
                    100,
                    500
                )
                .unwrap()
        );
        assert!(table.lookup(destination, 100).is_some());
        assert!(
            !table
                .install(
                    destination,
                    id(3),
                    InterfaceId(1),
                    metric(1, 10, 1_000),
                    9,
                    100,
                    500
                )
                .unwrap()
        );
        assert!(
            table
                .install(
                    destination,
                    id(3),
                    InterfaceId(1),
                    metric(1, 10, 1_000),
                    11,
                    100,
                    500
                )
                .unwrap()
        );
        assert_eq!(table.lookup(destination, 100).unwrap().next_hop, id(3));
        assert!(table.lookup(destination, 600).is_none());
        assert_eq!(table.prune(600), 1);
        assert!(table.is_empty());
    }

    #[test]
    fn rejects_new_destinations_when_full() {
        let mut table = PathTable::new(1).unwrap();
        assert!(
            table
                .install(id(1), id(9), InterfaceId(0), metric(1, 1, 1), 1, 0, 100)
                .unwrap()
        );
        assert!(
            table
                .install(id(2), id(9), InterfaceId(0), metric(1, 1, 1), 1, 0, 100)
                .is_err()
        );
        assert!(
            table
                .install(id(2), id(9), InterfaceId(0), metric(1, 1, 1), 1, 200, 100)
                .unwrap()
        );
    }
}
