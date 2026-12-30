// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-vpn`: cross-platform Layer 3 VPN support for quantlinks.
//!
//! This is an approved platform crate: small, documented `unsafe` blocks wrap
//! OS TUN syscalls in `platform.rs`; every unsafe block carries a `SAFETY`
//! comment. The crate provides platform capability reporting, a Layer 3 TUN
//! abstraction, RFC 9221 QUIC datagram VPN transport with MTU clamping and
//! pacing/congestion hooks, Profile B CGNAT mesh fallback, prefix UCAN
//! ownership verification with revocation gossip, kill switch/route isolation,
//! state journal hooks, and a diagnostics leak probe.

#![allow(
    unsafe_code,
    reason = "approved platform crate for OS TUN syscalls with documented SAFETY comments"
)]
#![deny(missing_docs)]
#![forbid(unsafe_op_in_unsafe_fn)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod error;
pub mod group;
pub mod helper;
pub mod kill_switch;
pub mod leak;
pub mod platform;
pub mod prefix;
pub mod prefix_auth;
pub mod route;
pub mod transport;
#[cfg(all(windows, feature = "wintun-embed"))]
pub mod wintun;

pub use error::VpnError;
pub use kill_switch::{
    FirewallState, KillSwitchController, KillSwitchPolicy, RouteClass, TunnelLiveness,
};
pub use leak::{LeakCheck, LeakProbeInputs, LeakTestProbe, LeakTestReport};
pub use platform::{
    MACOS_AF_INET, MACOS_AF_INET6, MacOsUtunCodec, MockTun, PlatformCapabilities, PlatformOs,
    PlatformTun, SplitTunnelCapability, SplitTunnelTier, TunDevice, TunPlatform,
    macos_utun_sc_unit, platform_capabilities,
};
pub use prefix::{
    DN42_V4_AGGREGATE_LEN, DN42_V4_BASE, DN42_V4_SUBNET_LEN, DN42_V6_AGGREGATE_LEN, DN42_V6_BASE,
    DN42_V6_SUBNET_MAX_LEN, DN42_V6_SUBNET_MIN_LEN, SELF_CERTIFYING_V6_PREFIX_BYTE,
    SELF_CERTIFYING_V6_PREFIX_LEN, VpnPrefix, self_certifying_overlay_string, self_certifying_v6,
};
pub use prefix_auth::{
    InMemoryRevocationGossip, PrefixAuthorization, RevocationGossip, authorize_prefix_chain,
};
pub use route::{
    InMemoryStateJournal, RouteEntry, RouteIsolationGuard, StateJournal, VpnRuntimeState,
    VpnStateSnapshot,
};
pub use transport::{
    BbrCongestionHook, CongestionHook, MAX_VPN_DATAGRAM_BYTES, PacingHook, TokenBucketPacing,
    VPN_DATAGRAM_VERSION, VPN_MIN_MTU, VPN_MTU_CLAMP, VpnDatagram, VpnPath, VpnTransport,
    VpnTransportConfig, clamp_mtu, select_vpn_path,
};
#[cfg(all(windows, feature = "wintun-embed"))]
pub use wintun::wintun_driver_version;
