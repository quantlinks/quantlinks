// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Profile C privacy policy plumbing.
//!
//! Covers guard isolation, randomized build-delay hooks, Sybil/eclipse
//! mitigation hooks, F2F darknet allowlists, and Phase 4/5 anonymous-session
//! contracts (no 0-RTT, no DHT persistence, no metadata fallback).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "guard delay sampling uses bounded u64 ranges and modulo rejection-free sampling"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::net::{IpAddr, SocketAddr};

use net_auth::DidKey;
use net_envelope::Envelope;
use net_transport_proto::SessionConfig;

use crate::error::OverlayError;
use crate::mesh::MeshNodeId;
use crate::rendezvous::SignedPeerBinding;

/// Default minimum randomized tunnel-build delay in milliseconds.
pub const DEFAULT_BUILD_DELAY_MIN_MS: u64 = 50;
/// Default maximum randomized tunnel-build delay in milliseconds.
pub const DEFAULT_BUILD_DELAY_MAX_MS: u64 = 500;

/// Profile C anonymous-session policy contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileCPolicy {
    /// Sessions are anonymous Profile C sessions.
    pub anonymous_sessions: bool,
    /// 0-RTT early data is disabled for anonymous sessions.
    pub allow_0rtt: bool,
    /// DHT record persistence is disabled for anonymous sessions.
    pub dht_persistence: bool,
    /// Metadata-leaking fallback (flat flooding/direct announce) is disabled.
    pub metadata_fallback_allowed: bool,
    /// No cover-traffic claim is made.
    pub cover_traffic_claimed: bool,
}

impl ProfileCPolicy {
    /// Returns the fixed Profile C policy contract.
    #[must_use]
    pub const fn anonymous() -> Self {
        Self {
            anonymous_sessions: true,
            allow_0rtt: false,
            dht_persistence: false,
            metadata_fallback_allowed: false,
            cover_traffic_claimed: false,
        }
    }
}

/// Returns the fixed Profile C policy contract.
#[must_use]
pub const fn profile_c_policy() -> ProfileCPolicy {
    ProfileCPolicy::anonymous()
}

/// Enforces Profile C session contracts on a Phase 5 session configuration.
///
/// Profile C requires E2 broadband (per Phase 4 presets), disables 0-RTT, and
/// marks the session anonymous so no metadata-leaking fallback is permitted.
///
/// # Errors
///
/// Returns [`OverlayError::PolicyRejected`] for envelopes other than E2.
pub fn enforce_profile_c_session(
    config: &mut SessionConfig,
) -> Result<ProfileCPolicy, OverlayError> {
    if config.envelope != Envelope::E2 {
        return Err(OverlayError::PolicyRejected(
            "Profile C anonymous sessions require E2 broadband",
        ));
    }
    config.profile_anonymous = true;
    config.allow_0rtt = false;
    Ok(profile_c_policy())
}

/// Long-lived guard candidate endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardCandidate {
    /// Relay identifier.
    pub id: MeshNodeId,
    /// Relay address.
    pub address: SocketAddr,
}

/// Long-lived guards kept separate from public floodfills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardSet {
    /// Long-lived guard candidates.
    long_lived: Vec<GuardCandidate>,
    /// Public floodfill node IDs (never used as guards).
    floodfills: BTreeSet<MeshNodeId>,
}

impl GuardSet {
    /// Creates a guard set, rejecting overlap with public floodfills.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for an empty guard set, duplicate
    /// guard IDs, or any guard also listed as a public floodfill.
    pub fn new(
        long_lived: Vec<GuardCandidate>,
        floodfill_ids: impl IntoIterator<Item = MeshNodeId>,
    ) -> Result<Self, OverlayError> {
        if long_lived.is_empty() {
            return Err(OverlayError::InvalidConfig(
                "at least one long-lived guard is required",
            ));
        }
        let floodfills: BTreeSet<MeshNodeId> = floodfill_ids.into_iter().collect();
        let mut seen = BTreeSet::new();
        for candidate in &long_lived {
            if !seen.insert(candidate.id) {
                return Err(OverlayError::InvalidConfig("duplicate guard candidate"));
            }
            if floodfills.contains(&candidate.id) {
                return Err(OverlayError::InvalidConfig(
                    "long-lived guards must be separate from public floodfills",
                ));
            }
        }
        Ok(Self {
            long_lived,
            floodfills,
        })
    }

    /// Returns whether a node ID is a long-lived guard.
    #[must_use]
    pub fn is_guard(&self, id: &MeshNodeId) -> bool {
        self.long_lived.iter().any(|candidate| candidate.id == *id)
    }

    /// Returns whether a node ID is a public floodfill.
    #[must_use]
    pub fn is_floodfill(&self, id: &MeshNodeId) -> bool {
        self.floodfills.contains(id)
    }

    /// Returns the long-lived guard candidates.
    #[must_use]
    pub fn candidates(&self) -> &[GuardCandidate] {
        &self.long_lived
    }

    /// Returns public floodfill node IDs.
    #[must_use]
    pub const fn floodfills(&self) -> &BTreeSet<MeshNodeId> {
        &self.floodfills
    }
}

/// Identifier for an isolated anonymous session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnonymousSessionId(u64);

impl AnonymousSessionId {
    /// Creates an anonymous session ID.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the raw ID.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Hook for Sybil/eclipse mitigation during guard selection.
pub trait GuardSelectionHook {
    /// Returns whether a candidate guard may be assigned to a session.
    fn permit(&mut self, candidate: &GuardCandidate, session: AnonymousSessionId) -> bool;
}

/// Subnet-diversity hook limiting guards from the same IP prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubnetDiversityHook {
    /// Maximum guards from one prefix.
    max_per_prefix: usize,
    /// Recorded prefix counts.
    counts: BTreeMap<(u8, [u8; 8]), usize>,
}

impl SubnetDiversityHook {
    /// Creates a subnet diversity hook.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for a zero limit.
    pub const fn new(max_per_prefix: usize) -> Result<Self, OverlayError> {
        if max_per_prefix == 0 {
            return Err(OverlayError::InvalidConfig(
                "subnet diversity limit must be non-zero",
            ));
        }
        Ok(Self {
            max_per_prefix,
            counts: BTreeMap::new(),
        })
    }

    /// Returns the prefix bucket key for an IP address (/16 IPv4, /48 IPv6).
    #[must_use]
    pub fn prefix_key(address: IpAddr) -> (u8, [u8; 8]) {
        let mut key = [0_u8; 8];
        match address {
            IpAddr::V4(v4) => {
                let octets = v4.octets();
                if let (Some(first), Some(second)) = (octets.first(), octets.get(1)) {
                    key[0] = *first;
                    key[1] = *second;
                }
                (4, key)
            }
            IpAddr::V6(v6) => {
                let octets = v6.octets();
                for (index, slot) in key.iter_mut().take(6).enumerate() {
                    if let Some(byte) = octets.get(index) {
                        *slot = *byte;
                    }
                }
                (6, key)
            }
        }
    }
}

impl GuardSelectionHook for SubnetDiversityHook {
    fn permit(&mut self, candidate: &GuardCandidate, _session: AnonymousSessionId) -> bool {
        let key = Self::prefix_key(candidate.address.ip());
        let count = self.counts.get(&key).copied().unwrap_or(0);
        if count >= self.max_per_prefix {
            return false;
        }
        self.counts.insert(key, count.saturating_add(1));
        true
    }
}

/// Guard allocator ensuring isolated anonymous sessions never reuse a guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardAllocator {
    /// Guard set separated from public floodfills.
    guards: GuardSet,
    /// Session-to-guard assignments.
    sessions: BTreeMap<AnonymousSessionId, MeshNodeId>,
    /// Guards ever assigned to an isolated session (never reused).
    assigned: BTreeSet<MeshNodeId>,
}

impl GuardAllocator {
    /// Creates an allocator over a validated guard set.
    #[must_use]
    pub const fn new(guards: GuardSet) -> Self {
        Self {
            guards,
            sessions: BTreeMap::new(),
            assigned: BTreeSet::new(),
        }
    }

    /// Returns the guard set.
    #[must_use]
    pub const fn guards(&self) -> &GuardSet {
        &self.guards
    }

    /// Assigns a never-before-used long-lived guard to an isolated session.
    ///
    /// Assignments are permanent for allocator lifetime, so two different
    /// isolated anonymous sessions can never share a guard by construction.
    /// Calling again for the same session is idempotent.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::GuardUnavailable`] when all guards were consumed.
    pub fn allocate(&mut self, session: AnonymousSessionId) -> Result<MeshNodeId, OverlayError> {
        if let Some(existing) = self.sessions.get(&session) {
            return Ok(*existing);
        }
        for candidate in self.guards.candidates() {
            if self.assigned.contains(&candidate.id) {
                continue;
            }
            self.assigned.insert(candidate.id);
            self.sessions.insert(session, candidate.id);
            return Ok(candidate.id);
        }
        Err(OverlayError::GuardUnavailable(
            "no unused isolated long-lived guard remains",
        ))
    }

    /// Assigns a guard after applying a Sybil/eclipse selection hook.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::GuardUnavailable`] if no permitted unused guard exists.
    pub fn allocate_with_hook(
        &mut self,
        session: AnonymousSessionId,
        hook: &mut impl GuardSelectionHook,
    ) -> Result<MeshNodeId, OverlayError> {
        if let Some(existing) = self.sessions.get(&session) {
            return Ok(*existing);
        }
        for candidate in self.guards.candidates() {
            if self.assigned.contains(&candidate.id) {
                continue;
            }
            if !hook.permit(candidate, session) {
                continue;
            }
            self.assigned.insert(candidate.id);
            self.sessions.insert(session, candidate.id);
            return Ok(candidate.id);
        }
        Err(OverlayError::GuardUnavailable(
            "no hook-permitted unused isolated long-lived guard remains",
        ))
    }

    /// Returns the assigned guard for a session.
    #[must_use]
    pub fn guard_for(&self, session: &AnonymousSessionId) -> Option<MeshNodeId> {
        self.sessions.get(session).copied()
    }

    /// Returns the number of permanently assigned guards.
    #[must_use]
    pub fn assigned_count(&self) -> usize {
        self.assigned.len()
    }
}

/// Injectable random source for deterministic tunnel-build delay tests.
pub trait RandomSource {
    /// Returns the next pseudo-random `u64`.
    fn next_u64(&mut self) -> u64;
}

/// Deterministic xorshift64 random source for tests and simulations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeterministicRng {
    /// Internal xorshift state.
    state: u64,
}

impl DeterministicRng {
    /// Creates a deterministic RNG with a non-zero seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }
}

impl RandomSource for DeterministicRng {
    fn next_u64(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value.wrapping_shl(13);
        value ^= value.wrapping_shr(7);
        value ^= value.wrapping_shl(17);
        self.state = value;
        value
    }
}

/// Injectable randomized tunnel-build delay range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomizedBuildDelay {
    /// Minimum delay in milliseconds.
    pub min_ms: u64,
    /// Maximum delay in milliseconds.
    pub max_ms: u64,
}

impl Default for RandomizedBuildDelay {
    fn default() -> Self {
        Self {
            min_ms: DEFAULT_BUILD_DELAY_MIN_MS,
            max_ms: DEFAULT_BUILD_DELAY_MAX_MS,
        }
    }
}

impl RandomizedBuildDelay {
    /// Creates a validated randomized build-delay range.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] when `min_ms > max_ms` or
    /// `max_ms == 0`.
    pub const fn new(min_ms: u64, max_ms: u64) -> Result<Self, OverlayError> {
        if max_ms == 0 || min_ms > max_ms {
            return Err(OverlayError::InvalidConfig(
                "build delay requires 0 < max and min <= max",
            ));
        }
        Ok(Self { min_ms, max_ms })
    }

    /// Samples one delay deterministically from an injected random source.
    #[must_use]
    pub fn sample(&self, source: &mut impl RandomSource) -> u64 {
        let span = self.max_ms.saturating_sub(self.min_ms).saturating_add(1);
        let offset = source.next_u64() % span.max(1);
        self.min_ms.saturating_add(offset)
    }
}

/// Friend-to-friend darknet allowlist restricted to trusted peers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct F2fDarknet {
    /// Allowed trusted peer DIDs (canonical strings).
    allowed: BTreeSet<String>,
}

impl F2fDarknet {
    /// Creates an F2F allowlist from trusted peer DIDs.
    #[must_use]
    pub fn new(allowed: impl IntoIterator<Item = DidKey>) -> Self {
        Self {
            allowed: allowed.into_iter().map(|did| did.to_did_string()).collect(),
        }
    }

    /// Returns whether a DID is allowlisted.
    #[must_use]
    pub fn is_allowed(&self, peer: &DidKey) -> bool {
        self.allowed.contains(&peer.to_did_string())
    }

    /// Authorizes a peer identity against the F2F allowlist.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::F2fRejected`] for non-allowlisted peers.
    pub fn authorize_peer(&self, peer: &DidKey) -> Result<(), OverlayError> {
        if self.is_allowed(peer) {
            Ok(())
        } else {
            Err(OverlayError::F2fRejected)
        }
    }

    /// Verifies a signed peer binding and authorizes its identity.
    ///
    /// # Errors
    ///
    /// Returns binding verification errors or [`OverlayError::F2fRejected`].
    pub fn authorize_binding(&self, binding: &SignedPeerBinding) -> Result<(), OverlayError> {
        binding.verify()?;
        self.authorize_peer(binding.identity())
    }

    /// Returns the number of trusted peers.
    #[must_use]
    pub fn trusted_count(&self) -> usize {
        self.allowed.len()
    }
}
