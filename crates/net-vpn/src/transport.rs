// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! RFC 9221 unreliable QUIC datagram VPN transport, MTU clamping, pacing/BBR
//! hooks, envelope cutoff enforcement, and Profile B CGNAT mesh fallback.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "MTU/datagram accounting and token-bucket refill use bounded integer arithmetic"
)]

use alloc::vec::Vec;

use net_auth::DidKey;
use net_envelope::{HardCutoff, enforce_cutoff};
use net_overlay::{CgnatFallback, NatType, cgnat_policy};
use net_transport_proto::{Plane, SessionAuthMode, SessionConfig};

use crate::error::VpnError;

/// Maximum clamped VPN MTU in bytes.
pub const VPN_MTU_CLAMP: usize = 1_400;
/// Minimum accepted VPN MTU in bytes.
pub const VPN_MIN_MTU: usize = 576;
/// VPN datagram wire format version.
pub const VPN_DATAGRAM_VERSION: u8 = 1;
/// Maximum encoded datagram payload bytes (clamped MTU).
pub const MAX_VPN_DATAGRAM_BYTES: usize = VPN_MTU_CLAMP;

/// RFC 9221 unreliable VPN datagram payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpnDatagram {
    /// IP packet payload.
    pub payload: Vec<u8>,
}

impl VpnDatagram {
    /// Creates a validated VPN datagram.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::FrameTooLarge`] for payloads above clamped MTU.
    pub fn new(payload: Vec<u8>) -> Result<Self, VpnError> {
        if payload.len() > VPN_MTU_CLAMP {
            return Err(VpnError::FrameTooLarge);
        }
        Ok(Self { payload })
    }

    /// Encodes version + payload.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.payload.len().saturating_add(1));
        out.push(VPN_DATAGRAM_VERSION);
        out.extend_from_slice(&self.payload);
        out
    }

    /// Decodes version + payload strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding/frame errors for malformed or oversized datagrams.
    pub fn decode(bytes: &[u8]) -> Result<Self, VpnError> {
        let version = *bytes
            .first()
            .ok_or(VpnError::InvalidEncoding("empty VPN datagram"))?;
        if version != VPN_DATAGRAM_VERSION {
            return Err(VpnError::InvalidEncoding(
                "unsupported VPN datagram version",
            ));
        }
        let payload = bytes
            .get(1..)
            .ok_or(VpnError::InvalidEncoding("VPN datagram payload missing"))?;
        if payload.len() > VPN_MTU_CLAMP {
            return Err(VpnError::FrameTooLarge);
        }
        Ok(Self {
            payload: payload.to_vec(),
        })
    }
}

/// Pacing hook called before sending a VPN datagram.
pub trait PacingHook {
    /// Returns whether `bytes` may be sent at `now_ms`.
    fn allow_send(&mut self, bytes: usize, now_ms: u64) -> bool;
}

/// Deterministic token-bucket pacing hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenBucketPacing {
    /// Maximum burst tokens in bytes.
    capacity: u64,
    /// Current tokens in bytes.
    tokens: u64,
    /// Refill rate in bytes per second.
    rate_bytes_per_sec: u64,
    /// Last refill timestamp.
    last_refill_ms: u64,
}

impl TokenBucketPacing {
    /// Creates a token-bucket pacing hook.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero capacity/rate.
    pub const fn new(capacity: u64, rate_bytes_per_sec: u64) -> Result<Self, VpnError> {
        if capacity == 0 || rate_bytes_per_sec == 0 {
            return Err(VpnError::InvalidConfig(
                "pacing capacity and rate must be non-zero",
            ));
        }
        Ok(Self {
            capacity,
            tokens: capacity,
            rate_bytes_per_sec,
            last_refill_ms: 0,
        })
    }

    /// Refills pacing tokens up to `now_ms`.
    fn refill(&mut self, now_ms: u64) {
        let elapsed = now_ms.saturating_sub(self.last_refill_ms);
        if elapsed == 0 {
            return;
        }
        let added = elapsed.saturating_mul(self.rate_bytes_per_sec) / 1_000;
        self.tokens = self.tokens.saturating_add(added).min(self.capacity);
        self.last_refill_ms = now_ms;
    }

    /// Returns current available tokens.
    #[must_use]
    pub const fn tokens(&self) -> u64 {
        self.tokens
    }
}

impl PacingHook for TokenBucketPacing {
    fn allow_send(&mut self, bytes: usize, now_ms: u64) -> bool {
        self.refill(now_ms);
        let needed = u64::try_from(bytes).unwrap_or(u64::MAX);
        if self.tokens >= needed {
            self.tokens = self.tokens.saturating_sub(needed);
            true
        } else {
            false
        }
    }
}

/// BBR/congestion hook interface.
pub trait CongestionHook {
    /// Called after a datagram is sent.
    fn on_datagram_sent(&mut self, bytes: usize);
    /// Called after a datagram is received/acknowledged.
    fn on_datagram_acked(&mut self, bytes: usize);
    /// Returns current congestion window bytes.
    fn congestion_window_bytes(&self) -> u64;
}

/// Deterministic BBR-like congestion window hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BbrCongestionHook {
    /// Current congestion window.
    current: u64,
    /// Minimum congestion window.
    min_window: u64,
    /// Maximum congestion window.
    max_window: u64,
}

impl BbrCongestionHook {
    /// Creates a BBR-like congestion hook.
    ///
    /// # Errors
    ///
    /// Returns config errors for inverted/zero bounds.
    pub const fn new(min_cwnd_bytes: u64, max_cwnd_bytes: u64) -> Result<Self, VpnError> {
        if min_cwnd_bytes == 0 || min_cwnd_bytes > max_cwnd_bytes {
            return Err(VpnError::InvalidConfig("BBR cwnd bounds invalid"));
        }
        Ok(Self {
            current: min_cwnd_bytes,
            min_window: min_cwnd_bytes,
            max_window: max_cwnd_bytes,
        })
    }
}

impl CongestionHook for BbrCongestionHook {
    fn on_datagram_sent(&mut self, bytes: usize) {
        let byte_count = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.current = self.current.saturating_sub(byte_count).max(self.min_window);
    }

    fn on_datagram_acked(&mut self, bytes: usize) {
        let byte_count = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.current = self
            .current
            .saturating_add(byte_count.saturating_mul(2))
            .min(self.max_window);
    }

    fn congestion_window_bytes(&self) -> u64 {
        self.current
    }
}

/// VPN path selection outcome.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpnPath {
    /// Direct Profile A QUIC datagram path.
    DirectQuicDatagram,
    /// Profile B mesh fallback behind CGNAT.
    ProfileBMeshFallback(CgnatFallback),
    /// No feasible VPN path.
    Unavailable,
}

/// Selects direct Profile A or Profile B CGNAT mesh fallback.
#[must_use]
pub const fn select_vpn_path(
    nat: NatType,
    direct_available: bool,
    mesh_available: bool,
) -> VpnPath {
    let fallback = cgnat_policy(nat);
    if direct_available && !fallback.relay_via_parent {
        VpnPath::DirectQuicDatagram
    } else if mesh_available {
        VpnPath::ProfileBMeshFallback(fallback)
    } else {
        VpnPath::Unavailable
    }
}

/// VPN transport configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VpnTransportConfig {
    /// Clamped MTU (<= 1400).
    pub mtu: usize,
    /// Enable BBR congestion hook metadata.
    pub bbr_enabled: bool,
    /// Enable pacing hook metadata.
    pub pacing_enabled: bool,
    /// Allow Profile B mesh fallback behind CGNAT.
    pub mesh_fallback_enabled: bool,
}

impl Default for VpnTransportConfig {
    fn default() -> Self {
        Self {
            mtu: VPN_MTU_CLAMP,
            bbr_enabled: true,
            pacing_enabled: true,
            mesh_fallback_enabled: true,
        }
    }
}

impl VpnTransportConfig {
    /// Creates a config with MTU clamped to 1400 and minimum 576.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub const fn new(
        requested_mtu: usize,
        bbr_enabled: bool,
        pacing_enabled: bool,
        mesh_fallback_enabled: bool,
    ) -> Result<Self, VpnError> {
        match clamp_mtu(requested_mtu) {
            Ok(mtu) => Ok(Self {
                mtu,
                bbr_enabled,
                pacing_enabled,
                mesh_fallback_enabled,
            }),
            Err(error) => Err(error),
        }
    }
}

/// Clamps a requested MTU to 576..=1400.
///
/// # Errors
///
/// Returns config error for zero MTU.
pub const fn clamp_mtu(requested_mtu: usize) -> Result<usize, VpnError> {
    if requested_mtu == 0 {
        return Err(VpnError::InvalidConfig("VPN MTU must be non-zero"));
    }
    if requested_mtu < VPN_MIN_MTU {
        Ok(VPN_MIN_MTU)
    } else if requested_mtu > VPN_MTU_CLAMP {
        Ok(VPN_MTU_CLAMP)
    } else {
        Ok(requested_mtu)
    }
}

/// Authenticated VPN datagram transport session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpnTransport {
    /// Peer identity authenticated via ML-DSA-87 session.
    peer: DidKey,
    /// Transport config.
    config: VpnTransportConfig,
    /// Datagrams sent.
    datagrams_sent: u64,
    /// Datagrams received.
    datagrams_received: u64,
}

impl VpnTransport {
    /// Creates an authenticated VPN transport after validating the session
    /// envelope cutoff, VPN datagram ALPN plane, and ML-DSA-87 auth mode.
    ///
    /// # Errors
    ///
    /// Returns policy/config errors for E0, missing VPN plane, missing raw
    /// public-key auth, or invalid MTU.
    pub fn new(
        peer: DidKey,
        config: VpnTransportConfig,
        session: &SessionConfig,
    ) -> Result<Self, VpnError> {
        enforce_cutoff(session.envelope, HardCutoff::TunWorkload)
            .map_err(|_| VpnError::PolicyRejected("TUN/VPN workload requires E1 or above"))?;
        if !session.allowed_planes.contains(&Plane::VpnDatagrams) {
            return Err(VpnError::PolicyRejected(
                "session policy does not allow VPN datagram plane",
            ));
        }
        if !session.auth_policy.allows(SessionAuthMode::RawPublicKey) {
            return Err(VpnError::PolicyRejected(
                "private/group VPN requires ML-DSA-87 raw public-key auth",
            ));
        }
        let clamped = clamp_mtu(config.mtu)?;
        let mut normalized = config;
        normalized.mtu = clamped;
        Ok(Self {
            peer,
            config: normalized,
            datagrams_sent: 0,
            datagrams_received: 0,
        })
    }

    /// Returns the authenticated peer.
    #[must_use]
    pub const fn peer(&self) -> &DidKey {
        &self.peer
    }

    /// Returns the normalized config.
    #[must_use]
    pub const fn config(&self) -> VpnTransportConfig {
        self.config
    }

    /// Returns sent datagram count.
    #[must_use]
    pub const fn datagrams_sent(&self) -> u64 {
        self.datagrams_sent
    }

    /// Returns received datagram count.
    #[must_use]
    pub const fn datagrams_received(&self) -> u64 {
        self.datagrams_received
    }

    /// Encodes and sends one VPN datagram through pacing/congestion hooks.
    ///
    /// # Errors
    ///
    /// Returns frame/pacing errors.
    pub fn send(
        &mut self,
        packet: &[u8],
        now_ms: u64,
        pacing: &mut impl PacingHook,
        congestion: &mut impl CongestionHook,
    ) -> Result<Vec<u8>, VpnError> {
        if packet.is_empty() || packet.len() > self.config.mtu {
            return Err(VpnError::FrameTooLarge);
        }
        if self.config.pacing_enabled && !pacing.allow_send(packet.len(), now_ms) {
            return Err(VpnError::TransportRefused("pacing token bucket empty"));
        }
        if packet.len() > VPN_MTU_CLAMP {
            return Err(VpnError::FrameTooLarge);
        }
        if self.config.bbr_enabled {
            congestion.on_datagram_sent(packet.len());
        }
        self.datagrams_sent = self.datagrams_sent.saturating_add(1);
        let mut encoded = Vec::with_capacity(packet.len().saturating_add(1));
        encoded.push(VPN_DATAGRAM_VERSION);
        encoded.extend_from_slice(packet);
        Ok(encoded)
    }

    /// Decodes and receives one VPN datagram.
    ///
    /// # Errors
    ///
    /// Returns frame/encoding errors.
    pub fn recv(
        &mut self,
        datagram: &[u8],
        congestion: &mut impl CongestionHook,
    ) -> Result<Vec<u8>, VpnError> {
        let decoded = VpnDatagram::decode(datagram)?;
        if decoded.payload.is_empty() || decoded.payload.len() > self.config.mtu {
            return Err(VpnError::FrameTooLarge);
        }
        if self.config.bbr_enabled {
            congestion.on_datagram_acked(decoded.payload.len());
        }
        self.datagrams_received = self.datagrams_received.saturating_add(1);
        Ok(decoded.payload)
    }
}
