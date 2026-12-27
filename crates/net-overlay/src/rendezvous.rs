// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Rendezvous/routing profile selection plumbing, signed peer address/identity
//! bindings, and Profile A direct multipath orchestration with relay fallback.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "path scoring and SocketAddr encoding math are bounded by validated fields"
)]

use alloc::string::String;
use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use net_auth::DidKey;
use net_crypto::identity::ShortHandle;
use net_crypto::{SignatureKeyPair, VerifyingKey};
use net_envelope::{Envelope, RoutingProfile};
use net_transport_proto::PathId;

use crate::dht::{DhtKey, MutableRecord, ensure_dht_envelope};
use crate::error::OverlayError;
use crate::wire::{OverlayReader, put_bytes, put_u8};

/// Domain separator for signed peer binding values.
const PEER_BINDING_DOMAIN: &[u8] = b"quantlinks.overlay.peer-binding.v1";
/// Maximum direct addresses in a peer binding.
pub const MAX_BINDING_ADDRESSES: usize = 16;
/// Maximum relay addresses in a peer binding.
pub const MAX_RELAY_ADDRESSES: usize = 8;

/// Signed peer address/identity binding carried as a mutable DHT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerBinding {
    /// Bound identity principal.
    pub identity: DidKey,
    /// Stable 8-byte short handle derived from the root public key.
    pub handle: [u8; 8],
    /// Direct reachable socket addresses.
    pub addresses: Vec<SocketAddr>,
    /// Relay fallback socket addresses.
    pub relay_addresses: Vec<SocketAddr>,
}

impl PeerBinding {
    /// Creates and validates a peer binding for an identity key.
    ///
    /// # Errors
    ///
    /// Returns config, crypto, or encoding errors for empty/oversized address lists.
    pub fn new(
        identity_key: &VerifyingKey,
        addresses: Vec<SocketAddr>,
        relay_addresses: Vec<SocketAddr>,
    ) -> Result<Self, OverlayError> {
        if addresses.is_empty() && relay_addresses.is_empty() {
            return Err(OverlayError::InvalidConfig(
                "peer binding requires at least one address",
            ));
        }
        if addresses.len() > MAX_BINDING_ADDRESSES || relay_addresses.len() > MAX_RELAY_ADDRESSES {
            return Err(OverlayError::InvalidConfig(
                "peer binding address list exceeds limit",
            ));
        }
        let handle = ShortHandle::from_root_key(identity_key)
            .map_err(|_| OverlayError::InvalidEncoding("short handle derivation failed"))?;
        Ok(Self {
            identity: DidKey::from_verifying_key(identity_key.clone()),
            handle: *handle.as_bytes(),
            addresses,
            relay_addresses,
        })
    }

    /// Encodes the signed value bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    pub fn encode_value(&self) -> Result<Vec<u8>, OverlayError> {
        let mut out = Vec::new();
        out.extend_from_slice(PEER_BINDING_DOMAIN);
        crate::wire::put_str(&mut out, &self.identity.to_did_string())?;
        out.extend_from_slice(&self.handle);
        put_u8(
            &mut out,
            u8::try_from(self.addresses.len()).unwrap_or(u8::MAX),
        );
        for address in &self.addresses {
            encode_socket_addr(&mut out, *address)?;
        }
        put_u8(
            &mut out,
            u8::try_from(self.relay_addresses.len()).unwrap_or(u8::MAX),
        );
        for address in &self.relay_addresses {
            encode_socket_addr(&mut out, *address)?;
        }
        Ok(out)
    }

    /// Decodes a peer binding value strictly.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed values.
    pub fn decode_value(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > crate::wire::MAX_OVERLAY_FIELD_LEN {
            return Err(OverlayError::InvalidEncoding(
                "peer binding exceeds size limit",
            ));
        }
        let mut reader = OverlayReader::new(bytes);
        let domain = reader.take(PEER_BINDING_DOMAIN.len())?;
        if domain != PEER_BINDING_DOMAIN {
            return Err(OverlayError::InvalidEncoding("invalid peer binding domain"));
        }
        let identity_text = reader.string()?;
        let identity = DidKey::parse(&identity_text)
            .map_err(|_| OverlayError::InvalidEncoding("invalid binding identity DID"))?;
        let handle_slice = reader.take(8)?;
        let handle: [u8; 8] = handle_slice
            .try_into()
            .map_err(|_| OverlayError::InvalidEncoding("truncated binding handle"))?;
        let address_count = usize::from(reader.u8()?);
        if address_count > MAX_BINDING_ADDRESSES {
            return Err(OverlayError::InvalidEncoding(
                "peer binding address count exceeds limit",
            ));
        }
        let mut addresses = Vec::with_capacity(address_count);
        for _ in 0..address_count {
            addresses.push(decode_socket_addr(&mut reader)?);
        }
        let relay_count = usize::from(reader.u8()?);
        if relay_count > MAX_RELAY_ADDRESSES {
            return Err(OverlayError::InvalidEncoding(
                "peer binding relay count exceeds limit",
            ));
        }
        let mut relay_addresses = Vec::with_capacity(relay_count);
        for _ in 0..relay_count {
            relay_addresses.push(decode_socket_addr(&mut reader)?);
        }
        reader.finish()?;
        if addresses.is_empty() && relay_addresses.is_empty() {
            return Err(OverlayError::InvalidEncoding(
                "peer binding requires at least one address",
            ));
        }
        let binding = Self {
            identity,
            handle,
            addresses,
            relay_addresses,
        };
        binding.validate_derived()?;
        Ok(binding)
    }

    /// Validates that the short handle derives from the bound identity.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::RecordKeyMismatch`] or crypto errors.
    pub fn validate_derived(&self) -> Result<(), OverlayError> {
        let expected = ShortHandle::from_root_key(self.identity.verifying_key())
            .map_err(|_| OverlayError::InvalidEncoding("short handle derivation failed"))?;
        if expected.as_bytes() != &self.handle {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(())
    }
}

/// Signed peer binding plus its mutable DHT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPeerBinding {
    /// Mutable DHT record carrying the binding value.
    record: MutableRecord,
    /// Decoded binding.
    binding: PeerBinding,
}

impl SignedPeerBinding {
    /// Signs a peer address/identity binding into a mutable DHT record.
    ///
    /// # Errors
    ///
    /// Returns config, crypto, or encoding errors.
    pub fn mint(
        identity_key: &SignatureKeyPair,
        sequence: u64,
        addresses: Vec<SocketAddr>,
        relay_addresses: Vec<SocketAddr>,
    ) -> Result<Self, OverlayError> {
        let binding = PeerBinding::new(identity_key.public_key(), addresses, relay_addresses)?;
        let value = binding.encode_value()?;
        let record = MutableRecord::sign(sequence, value, identity_key)?;
        Ok(Self { record, binding })
    }

    /// Decodes and verifies a peer binding from a mutable DHT record.
    ///
    /// # Errors
    ///
    /// Returns record verification, key, or binding decode errors.
    pub fn from_record(record: &MutableRecord) -> Result<Self, OverlayError> {
        record.verify()?;
        Self::from_verified_record(record)
    }

    /// Builds a signed peer binding from an already verified mutable record.
    ///
    /// # Errors
    ///
    /// Returns binding decoding or identity/key mismatch errors.
    pub(crate) fn from_verified_record(record: &MutableRecord) -> Result<Self, OverlayError> {
        let binding = PeerBinding::decode_value(record.value())?;
        if binding.identity != *record.signer() {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(Self {
            record: record.clone(),
            binding,
        })
    }

    /// Returns the underlying DHT key.
    #[must_use]
    pub const fn dht_key(&self) -> DhtKey {
        self.record.key()
    }

    /// Returns the binding sequence counter.
    #[must_use]
    pub const fn sequence(&self) -> u64 {
        self.record.seq()
    }

    /// Returns the binding identity.
    #[must_use]
    pub const fn identity(&self) -> &DidKey {
        &self.binding.identity
    }

    /// Returns the short handle bytes.
    #[must_use]
    pub const fn handle(&self) -> &[u8; 8] {
        &self.binding.handle
    }

    /// Returns direct addresses.
    #[must_use]
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.binding.addresses
    }

    /// Returns relay fallback addresses.
    #[must_use]
    pub fn relay_addresses(&self) -> &[SocketAddr] {
        &self.binding.relay_addresses
    }

    /// Verifies record signature, key binding, and identity/handle binding.
    ///
    /// # Errors
    ///
    /// Returns verification errors.
    pub fn verify(&self) -> Result<(), OverlayError> {
        let verified = Self::from_record(&self.record)?;
        if verified.binding != self.binding {
            return Err(OverlayError::RecordKeyMismatch);
        }
        Ok(())
    }

    /// Returns the mutable record.
    #[must_use]
    pub const fn record(&self) -> &MutableRecord {
        &self.record
    }
}

/// Rendezvous plan selected from envelope and routing profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RendezvousPlan {
    /// Selected routing profile.
    pub profile: RoutingProfile,
    /// Active envelope.
    pub envelope: Envelope,
    /// Whether DHT discovery is enabled (E2+ only).
    pub dht_enabled: bool,
    /// Whether DHT record persistence is enabled (disabled for Profile C).
    pub dht_persistence: bool,
    /// Whether announcements must be targeted DHT record puts.
    pub targeted_dht: bool,
    /// Whether LAN multicast rendezvous is enabled.
    pub lan_multicast: bool,
    /// Whether IBSS direct LAN mesh rendezvous is enabled.
    pub lan_ibss: bool,
    /// Whether relay fallback hooks are permitted.
    pub relay_fallback: bool,
}

/// Announcement mode requested from rendezvous plumbing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnounceMode {
    /// Targeted per-key DHT record publication/lookup.
    TargetedDht,
    /// Receiver-driven LAN multicast announcement.
    LanMulticast,
    /// IBSS direct LAN mesh announcement.
    LanIbss,
    /// Flat global announce flooding (always forbidden).
    FlatGlobalFlood,
}

impl RendezvousPlan {
    /// Authorizes an announcement mode against the plan and envelope guard.
    ///
    /// # Errors
    ///
    /// Rejects flat global flooding, DHT below E2, or disabled LAN modes.
    pub fn authorize_announce(&self, mode: AnnounceMode) -> Result<(), OverlayError> {
        match mode {
            AnnounceMode::FlatGlobalFlood => Err(OverlayError::PolicyRejected(
                "flat global announce flooding is forbidden; E0 uses constrained parcel paths",
            )),
            AnnounceMode::TargetedDht => {
                ensure_dht_envelope(self.envelope)?;
                if !self.dht_persistence {
                    return Err(OverlayError::PolicyRejected(
                        "DHT persistence is disabled for this plan",
                    ));
                }
                if self.targeted_dht {
                    Ok(())
                } else {
                    Err(OverlayError::PolicyRejected(
                        "targeted DHT announce not enabled by plan",
                    ))
                }
            }
            AnnounceMode::LanMulticast => {
                if self.lan_multicast {
                    Ok(())
                } else {
                    Err(OverlayError::PolicyRejected(
                        "LAN multicast not enabled by plan",
                    ))
                }
            }
            AnnounceMode::LanIbss => {
                if self.lan_ibss {
                    Ok(())
                } else {
                    Err(OverlayError::PolicyRejected("LAN IBSS not enabled by plan"))
                }
            }
        }
    }
}

/// Selects rendezvous/direct-discovery plumbing for an envelope/profile pair.
///
/// # Errors
///
/// Rejects DHT use below E2 and profiles owned by later phases.
pub fn plan_rendezvous(
    envelope: Envelope,
    profile: RoutingProfile,
    lan_available: bool,
) -> Result<RendezvousPlan, OverlayError> {
    match profile {
        RoutingProfile::DirectMultipath => {
            if envelope < Envelope::E2 {
                return Err(OverlayError::DhtCutoff(
                    "Profile A direct multipath requires E2 or above",
                ));
            }
            ensure_dht_envelope(envelope)?;
            Ok(RendezvousPlan {
                profile,
                envelope,
                dht_enabled: true,
                dht_persistence: true,
                targeted_dht: true,
                lan_multicast: false,
                lan_ibss: false,
                relay_fallback: true,
            })
        }
        RoutingProfile::CompactSpanningMesh => {
            if envelope == Envelope::E0 {
                return Err(OverlayError::DhtCutoff(
                    "Profile B mesh requires E1 or above; E0 uses constrained paths",
                ));
            }
            let dht_enabled = envelope >= Envelope::E2 && !lan_available;
            if envelope >= Envelope::E3 {
                ensure_dht_envelope(envelope)?;
            }
            if !lan_available && envelope < Envelope::E2 {
                return Err(OverlayError::DhtCutoff(
                    "Profile B requires LAN multicast/IBSS or E2+ DHT",
                ));
            }
            Ok(RendezvousPlan {
                profile,
                envelope,
                dht_enabled,
                dht_persistence: dht_enabled,
                targeted_dht: dht_enabled,
                lan_multicast: lan_available,
                lan_ibss: lan_available,
                relay_fallback: true,
            })
        }
        RoutingProfile::GarlicMixnet => {
            if envelope != Envelope::E2 {
                return Err(OverlayError::PolicyRejected(
                    "Profile C anonymous sessions require E2 broadband",
                ));
            }
            Ok(RendezvousPlan {
                profile,
                envelope,
                dht_enabled: false,
                dht_persistence: false,
                targeted_dht: false,
                lan_multicast: false,
                lan_ibss: false,
                relay_fallback: false,
            })
        }
        RoutingProfile::ConstrainedParcel => {
            if envelope > Envelope::E1 {
                return Err(OverlayError::PolicyRejected(
                    "Profile D constrained parcel routing applies to E0/E1",
                ));
            }
            Ok(RendezvousPlan {
                profile,
                envelope,
                dht_enabled: false,
                dht_persistence: false,
                targeted_dht: false,
                lan_multicast: false,
                lan_ibss: false,
                relay_fallback: false,
            })
        }
        _ => Err(OverlayError::PolicyRejected(
            "unknown routing profile is not supported by net-overlay phase 8",
        )),
    }
}

/// Profile A direct path candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathCandidate {
    /// Transport path identifier.
    pub path_id: PathId,
    /// Path envelope.
    pub envelope: Envelope,
    /// Measured RTT in milliseconds.
    pub rtt_ms: u32,
    /// Estimated path bandwidth in bits per second.
    pub bandwidth_bps: u64,
    /// Loss in parts per million.
    pub loss_ppm: u32,
    /// Whether path is direct (false for relay).
    pub direct: bool,
    /// Whether ECN is available.
    pub ecn: bool,
}

/// Profile A direct multipath selection thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileAConfig {
    /// Maximum direct paths selected.
    pub max_paths: usize,
    /// Minimum acceptable path bandwidth.
    pub min_bandwidth_bps: u64,
    /// Maximum acceptable RTT.
    pub max_rtt_ms: u32,
    /// Maximum acceptable loss.
    pub max_loss_ppm: u32,
}

impl Default for ProfileAConfig {
    fn default() -> Self {
        Self {
            max_paths: 4,
            min_bandwidth_bps: 1_000_000,
            max_rtt_ms: 250,
            max_loss_ppm: 50_000,
        }
    }
}

impl ProfileAConfig {
    /// Validates thresholds.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for zero paths/bandwidth.
    pub const fn validate(&self) -> Result<(), OverlayError> {
        if self.max_paths == 0 || self.min_bandwidth_bps == 0 {
            return Err(OverlayError::InvalidConfig(
                "Profile A max paths and min bandwidth must be non-zero",
            ));
        }
        Ok(())
    }
}

/// Relay fallback candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayCandidate {
    /// Relay identity.
    pub relay: DidKey,
    /// Relay routing address.
    pub address: SocketAddr,
    /// Relay latency in milliseconds.
    pub latency_ms: u32,
    /// Relay bandwidth in bits per second.
    pub bandwidth_bps: u64,
}

/// Relay fallback selection hook for Profile A.
pub trait RelayFallback {
    /// Chooses a relay candidate, or `None` if none is suitable.
    fn select_relay(&mut self, candidates: &[RelayCandidate]) -> Option<RelayCandidate>;
}

/// Default relay hook choosing lowest latency/address then bandwidth.
#[derive(Debug, Default)]
pub struct LowestLatencyRelay;

impl RelayFallback for LowestLatencyRelay {
    fn select_relay(&mut self, candidates: &[RelayCandidate]) -> Option<RelayCandidate> {
        candidates
            .iter()
            .min_by(|left, right| {
                left.latency_ms
                    .cmp(&right.latency_ms)
                    .then_with(|| right.bandwidth_bps.cmp(&left.bandwidth_bps))
                    .then_with(|| left.address.cmp(&right.address))
            })
            .cloned()
    }
}

/// Result of Profile A direct multipath orchestration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileAResult {
    /// Primary direct path, when available.
    pub primary: Option<PathId>,
    /// Selected multipath set in preference order.
    pub multipath: Vec<PathId>,
    /// Chosen relay fallback when direct paths are unavailable.
    pub relay: Option<RelayCandidate>,
}

impl ProfileAResult {
    /// Returns whether a usable path exists.
    #[must_use]
    pub const fn has_path(&self) -> bool {
        self.primary.is_some() || self.relay.is_some()
    }
}

/// Selects Profile A direct multipath candidates using link/hop-aware scores.
///
/// # Errors
///
/// Returns config errors.
pub fn select_profile_a_paths(
    candidates: &[PathCandidate],
    config: &ProfileAConfig,
) -> Result<ProfileAResult, OverlayError> {
    config.validate()?;
    let mut acceptable: Vec<(u64, PathId)> = candidates
        .iter()
        .filter(|candidate| {
            candidate.direct
                && candidate.envelope >= Envelope::E2
                && candidate.bandwidth_bps >= config.min_bandwidth_bps
                && candidate.rtt_ms <= config.max_rtt_ms
                && candidate.loss_ppm <= config.max_loss_ppm
        })
        .map(|candidate| {
            let bandwidth = candidate.bandwidth_bps.max(1);
            let score = u64::from(candidate.rtt_ms)
                .saturating_mul(1_000)
                .saturating_add(u64::from(candidate.loss_ppm))
                .saturating_add(1_000_000_000_u64 / bandwidth)
                .saturating_sub(if candidate.ecn { 500 } else { 0 });
            (score, candidate.path_id)
        })
        .collect();
    acceptable.sort();
    let multipath: Vec<PathId> = acceptable
        .into_iter()
        .take(config.max_paths)
        .map(|(_, path_id)| path_id)
        .collect();
    let primary = multipath.first().copied();
    Ok(ProfileAResult {
        primary,
        multipath,
        relay: None,
    })
}

/// Selects Profile A direct paths, falling back to a relay hook when none work.
///
/// # Errors
///
/// Returns config errors or [`OverlayError::RouteUnavailable`] if neither direct
/// paths nor a relay candidate are available.
pub fn select_profile_a_with_relay(
    candidates: &[PathCandidate],
    config: &ProfileAConfig,
    relays: &[RelayCandidate],
    hook: &mut impl RelayFallback,
) -> Result<ProfileAResult, OverlayError> {
    let mut result = select_profile_a_paths(candidates, config)?;
    if result.primary.is_none() {
        let relay = hook
            .select_relay(relays)
            .ok_or(OverlayError::RouteUnavailable)?;
        result.relay = Some(relay);
    }
    Ok(result)
}

/// Encodes a socket address canonically.
fn encode_socket_addr(out: &mut Vec<u8>, address: SocketAddr) -> Result<(), OverlayError> {
    match address {
        SocketAddr::V4(v4) => {
            put_u8(out, 1);
            put_bytes(out, &v4.ip().octets())?;
            out.extend_from_slice(&v4.port().to_be_bytes());
        }
        SocketAddr::V6(v6) => {
            put_u8(out, 2);
            put_bytes(out, &v6.ip().octets())?;
            out.extend_from_slice(&v6.port().to_be_bytes());
            out.extend_from_slice(&v6.flowinfo().to_be_bytes());
            out.extend_from_slice(&v6.scope_id().to_be_bytes());
        }
    }
    Ok(())
}

/// Decodes a socket address canonically.
fn decode_socket_addr(reader: &mut OverlayReader<'_>) -> Result<SocketAddr, OverlayError> {
    match reader.u8()? {
        1 => {
            let octets = reader.bytes()?;
            let v4_octets: [u8; 4] = octets
                .try_into()
                .map_err(|_| OverlayError::InvalidEncoding("invalid IPv4 address length"))?;
            let port = reader.u16()?;
            Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::from(v4_octets)), port))
        }
        2 => {
            let octets = reader.bytes()?;
            let v6_octets: [u8; 16] = octets
                .try_into()
                .map_err(|_| OverlayError::InvalidEncoding("invalid IPv6 address length"))?;
            let port = reader.u16()?;
            let flowinfo = reader.u32()?;
            let scope_id = reader.u32()?;
            Ok(SocketAddr::V6(core::net::SocketAddrV6::new(
                Ipv6Addr::from(v6_octets),
                port,
                flowinfo,
                scope_id,
            )))
        }
        _ => Err(OverlayError::InvalidEncoding(
            "unknown socket address family tag",
        )),
    }
}

/// Formats a peer binding summary string for diagnostics (never secrets).
#[must_use]
pub fn binding_summary(binding: &SignedPeerBinding) -> String {
    let mut out = String::new();
    out.push_str(&binding.identity().to_did_string());
    out.push(':');
    for byte in binding.handle() {
        let high = byte >> 4;
        let low = byte & 0x0f;
        for nibble in [high, low] {
            let ch = b"0123456789abcdef"
                .get(usize::from(nibble))
                .copied()
                .unwrap_or(b'0');
            out.push(char::from(ch));
        }
    }
    out
}
