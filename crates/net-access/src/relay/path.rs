// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Observed paths of interactive streams and the conditions callers set.

use serde::{Deserialize, Serialize};

use super::{EndReason, invalid};
use crate::channel::Carrier;
use crate::delivery::PeerLink;
use crate::error::AccessError;
use crate::stream::ServiceDeliveryClass;

const MAX_LEGS: usize = 8;
const MAX_LABEL: usize = 96;

/// Role of one leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum LegKind {
    /// Local IPC between an application and the node on its machine.
    ApplicationData,
    /// Network hop between an application and a headless node relaying it.
    HeadlessRelay,
    /// Hop between two mesh nodes.
    Mesh,
}

/// Transport observed on a leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum LegTransport {
    /// Unix socket or named pipe.
    Ipc,
    /// QUIC.
    Quic,
    /// Sealed mesh-link session over UDP.
    MeshLink,
    /// A route known from mesh announcements, unusable for streams.
    MeshRoute,
    /// The daemon observed no route.
    Unknown,
}

/// Route the daemon's mesh router holds for a destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ObservedRoute {
    /// Next hop.
    pub next_hop: String,
    /// Local interface.
    pub interface: u32,
    /// Announced hop count.
    pub hops: u8,
}

/// One observed leg.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PathLeg {
    /// Role.
    pub kind: LegKind,
    /// Transport.
    pub transport: LegTransport,
    /// Application key identifier or node.
    pub from: String,
    /// Application key identifier or node.
    pub to: String,
    /// Measured round-trip time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u64>,
    /// What the mesh router separately knows about this destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<ObservedRoute>,
}

/// How far a stream travels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum PathScope {
    /// Both applications share one machine with the node.
    Local,
    /// One node relays between its applications over the network.
    Remote,
    /// The stream crosses from one node to another.
    #[default]
    Relayed,
}

/// Who can read stream contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Protection {
    /// Only the two applications hold the keys.
    EndToEnd,
}

/// Whether a direct fast path to the other node was observed. Streams
/// always travel over mesh-link sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum FastPath {
    /// The stream stays on one node.
    #[default]
    NotApplicable,
    /// The daemon observed none.
    Absent,
    /// A direct fast-path session to that node exists.
    Direct,
    /// Only a relayed fast-path session to that node exists.
    Relayed,
}

/// Daemon observations beyond the live mesh links for one destination.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteObservation {
    /// Mesh router entry.
    pub route: Option<ObservedRoute>,
    /// Fast path seen toward the destination.
    pub fast_path: FastPath,
}

/// The path as observed by the nodes carrying it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PathReport {
    /// Local, remote, or relayed.
    pub scope: PathScope,
    /// Delivery class.
    pub delivery: ServiceDeliveryClass,
    /// Protection boundary.
    pub protection: Protection,
    /// Legs from caller to host.
    pub legs: Vec<PathLeg>,
    /// Known intermediaries in order.
    pub relays: Vec<String>,
    /// Intermediaries exist that were not observed.
    pub unknown_hops: bool,
    /// False while part of the path has not been learned.
    pub complete: bool,
    /// Whether the known legs can carry an interactive stream.
    pub usable: bool,
    /// Sum of leg round-trip times, when every network leg was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u64>,
    /// Index of the slowest measured leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottleneck: Option<u8>,
    /// Fast path availability.
    pub fast_path: FastPath,
}

fn label(text: &str) -> Result<(), AccessError> {
    if text.is_empty() || text.len() > MAX_LABEL || text.chars().any(char::is_control) {
        return Err(invalid("invalid path label"));
    }
    Ok(())
}

impl PathLeg {
    /// Leg between an application and its node.
    #[must_use]
    pub fn application(
        carrier: Option<&Carrier>,
        rtt_ms: Option<u64>,
        from: &str,
        to: &str,
    ) -> Self {
        let (kind, transport, rtt_ms) = match carrier {
            Some(Carrier::Quic { .. }) => (LegKind::HeadlessRelay, LegTransport::Quic, rtt_ms),
            _ => (LegKind::ApplicationData, LegTransport::Ipc, None),
        };
        Self {
            kind,
            transport,
            from: from.into(),
            to: to.into(),
            rtt_ms,
            route: None,
        }
    }

    /// Leg between two nodes.
    #[must_use]
    pub fn mesh(
        from: &str,
        to: &str,
        link: Option<&PeerLink>,
        route: Option<ObservedRoute>,
    ) -> Self {
        let live = link.filter(|link| link.reachable && link.peer == to);
        let transport = match (live, &route) {
            (Some(_), _) => LegTransport::MeshLink,
            (None, Some(_)) => LegTransport::MeshRoute,
            (None, None) => LegTransport::Unknown,
        };
        Self {
            kind: LegKind::Mesh,
            transport,
            from: from.into(),
            to: to.into(),
            rtt_ms: live.and_then(|link| link.rtt_ms),
            route,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), AccessError> {
        use LegTransport as T;
        label(&self.from)?;
        label(&self.to)?;
        let consistent = match self.kind {
            LegKind::ApplicationData => self.transport == T::Ipc && self.route.is_none(),
            LegKind::HeadlessRelay => self.transport == T::Quic && self.route.is_none(),
            LegKind::Mesh => matches!(self.transport, T::MeshLink | T::MeshRoute | T::Unknown),
        };
        if !consistent || self.rtt_ms.is_some_and(|rtt| rtt > 3_600_000) {
            return Err(invalid("inconsistent path leg"));
        }
        self.route
            .as_ref()
            .map_or(Ok(()), |route| label(&route.next_hop))
    }

    /// The same leg seen from the other direction.
    #[must_use]
    pub fn reversed(mut self) -> Self {
        core::mem::swap(&mut self.from, &mut self.to);
        self
    }
}

impl PathReport {
    /// Derives every summary field from the legs.
    #[must_use]
    pub fn build(legs: Vec<PathLeg>, fast_path: FastPath, complete: bool) -> Self {
        let mut scope = PathScope::Local;
        let mut relays: Vec<String> = Vec::new();
        let mut relay = |name: &str| {
            if relays.last().is_none_or(|last| last != name) {
                relays.push(name.to_owned());
            }
        };
        let mut unknown_hops = false;
        let mut usable = true;
        let mut total = Some(0_u64);
        let mut slowest: Option<(u8, u64)> = None;
        for (index, leg) in legs.iter().enumerate() {
            if index > 0 {
                relay(&leg.from);
            }
            match leg.kind {
                LegKind::ApplicationData => continue,
                LegKind::HeadlessRelay => scope = scope.max(PathScope::Remote),
                LegKind::Mesh => {
                    scope = PathScope::Relayed;
                    relay(&leg.from);
                    if leg.transport != LegTransport::MeshLink {
                        usable = false;
                        match &leg.route {
                            Some(route) if route.next_hop != leg.to => {
                                relay(&route.next_hop);
                                unknown_hops |= route.hops > 2;
                            }
                            Some(_) => {}
                            None => unknown_hops = true,
                        }
                    }
                    relay(&leg.to);
                }
            }
            total = total
                .zip(leg.rtt_ms)
                .map(|(sum, rtt)| sum.saturating_add(rtt));
            if let Some(rtt) = leg.rtt_ms
                && slowest.is_none_or(|(_, worst)| rtt > worst)
            {
                slowest = Some((index as u8, rtt));
            }
        }
        Self {
            scope,
            delivery: ServiceDeliveryClass::Interactive,
            protection: Protection::EndToEnd,
            legs,
            relays,
            unknown_hops,
            complete,
            usable,
            rtt_ms: total.filter(|_| complete),
            bottleneck: slowest.map(|(index, _)| index),
            fast_path: if scope == PathScope::Relayed {
                fast_path
            } else {
                FastPath::NotApplicable
            },
        }
    }

    /// Checks bounds and that the summary follows from the legs.
    pub fn validate(&self) -> Result<(), AccessError> {
        if self.legs.is_empty() || self.legs.len() > MAX_LEGS {
            return Err(invalid("invalid number of path legs"));
        }
        for leg in &self.legs {
            leg.validate()?;
        }
        if self.legs.windows(2).any(|pair| pair[0].to != pair[1].from) {
            return Err(invalid("path legs do not connect"));
        }
        if *self != Self::build(self.legs.clone(), self.fast_path, self.complete) {
            return Err(invalid("path summary contradicts its legs"));
        }
        Ok(())
    }

    /// Whether `newer` differs enough from `self` to tell applications.
    #[must_use]
    pub fn changed(&self, newer: &Self, requires: &PathRequirements) -> bool {
        let shape = |report: &Self| {
            let mut copy = report.clone();
            for leg in &mut copy.legs {
                leg.rtt_ms = None;
            }
            copy.rtt_ms = None;
            copy.bottleneck = None;
            copy
        };
        if shape(self) != shape(newer) || requires.check(self) != requires.check(newer) {
            return true;
        }
        match (self.rtt_ms, newer.rtt_ms) {
            (Some(old), Some(new)) => old.abs_diff(new) >= (old / 2).max(50),
            (old, new) => old.is_some() != new.is_some(),
        }
    }
}

/// Conditions a caller sets for the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct PathRequirements {
    /// Longest acceptable round-trip time. Unmeasured legs fail this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_rtt_ms: Option<u64>,
    /// Widest acceptable scope.
    pub widest: PathScope,
    /// Most intermediaries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_relays: Option<u8>,
    /// Refuse paths with unobserved intermediaries.
    pub known_hops: bool,
    /// Refuse unless a direct fast path to the other node was observed.
    pub direct_fast_path: bool,
    /// End an established stream when its path stops qualifying. Otherwise
    /// the change is only reported.
    pub end_on_degrade: bool,
}

impl Default for PathRequirements {
    fn default() -> Self {
        Self {
            max_rtt_ms: None,
            widest: PathScope::Relayed,
            max_relays: None,
            known_hops: false,
            direct_fast_path: false,
            end_on_degrade: false,
        }
    }
}

impl PathRequirements {
    /// Decides whether `path` qualifies. An incomplete path is judged only
    /// on what is already known.
    pub fn check(&self, path: &PathReport) -> Result<(), EndReason> {
        if !path.usable {
            return Err(EndReason::NoPath);
        }
        let slow = self.max_rtt_ms.is_some_and(|limit| {
            let known: u64 = path
                .legs
                .iter()
                .filter_map(|leg| leg.rtt_ms)
                .fold(0, u64::saturating_add);
            known > limit || (path.complete && path.rtt_ms.is_none())
        });
        let fast = !self.direct_fast_path
            || path.scope != PathScope::Relayed
            || path.fast_path == FastPath::Direct;
        if slow
            || !fast
            || path.scope > self.widest
            || (self.known_hops && path.unknown_hops)
            || self
                .max_relays
                .is_some_and(|limit| path.relays.len() > usize::from(limit))
        {
            return Err(EndReason::Unsuitable);
        }
        Ok(())
    }
}
