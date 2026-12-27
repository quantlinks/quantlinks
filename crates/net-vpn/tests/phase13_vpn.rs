// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 13 VPN tests: TUN abstraction/platform capabilities, QUIC datagram
//! transport, addressing, prefix UCAN authorization/revocation, kill switch,
//! route isolation/journal reconciliation, and leak probe.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic VPN platform/policy fixtures"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;

use net_auth::{
    Capability, Delegation, DidKey, Lease, RevocationBundle, RevocationState, TimeConfidence,
};
use net_crypto::SignatureKeyPair;
use net_crypto::SuiteId;
use net_crypto::identity_from_seed;
use net_envelope::{Envelope, TranscriptPolicy};
use net_overlay::NatType;
use net_transport_proto::{AuthPolicy, Plane, SessionAuthMode, SessionConfig};
use net_vpn::{
    BbrCongestionHook, CongestionHook, FirewallState, InMemoryRevocationGossip,
    InMemoryStateJournal, KillSwitchController, KillSwitchPolicy, LeakProbeInputs, LeakTestProbe,
    MacOsUtunCodec, MockTun, PacingHook, PlatformCapabilities, PlatformOs, PlatformTun,
    RevocationGossip, RouteClass, RouteEntry, RouteIsolationGuard, SplitTunnelTier, StateJournal,
    TokenBucketPacing, TunDevice, TunPlatform, TunnelLiveness, VpnDatagram, VpnError, VpnPath,
    VpnPrefix, VpnRuntimeState, VpnTransport, VpnTransportConfig, authorize_prefix_chain,
    clamp_mtu, macos_utun_sc_unit, platform_capabilities, select_vpn_path,
    self_certifying_overlay_string, self_certifying_v6,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn derived_nonce(label: &str) -> [u8; 16] {
    let digest = net_crypto::hash::sha384(label.as_bytes()).unwrap();
    digest.get(..16).unwrap().try_into().unwrap()
}

fn session(envelope: Envelope) -> SessionConfig {
    let transcript = TranscriptPolicy {
        required_envelope: envelope,
        suite_floor: SuiteId::V1,
        allowed_suites: vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    };
    SessionConfig::new(envelope, transcript, AuthPolicy::default()).unwrap()
}

#[test]
fn platform_capabilities_mock_tun_and_utun_codec() {
    let caps = platform_capabilities();
    assert_eq!(caps, PlatformCapabilities::detect());
    let expected_os = if cfg!(target_os = "linux") {
        PlatformOs::Linux
    } else if cfg!(target_os = "macos") {
        PlatformOs::MacOs
    } else if cfg!(target_os = "windows") {
        PlatformOs::Windows
    } else {
        PlatformOs::Other
    };
    assert_eq!(caps.os, expected_os);
    assert!(caps.tun_requires_privilege);
    assert_eq!(
        caps.macos_utun_header_bytes,
        if cfg!(target_os = "macos") { 4 } else { 0 }
    );
    assert_ne!(caps.split_tunnel.reason, "");
    match caps.os {
        PlatformOs::Linux => {
            assert_eq!(caps.split_tunnel.tier, SplitTunnelTier::LinuxPolicyRouting);
        }
        PlatformOs::MacOs => assert_eq!(
            caps.split_tunnel.tier,
            SplitTunnelTier::MacOsNetworkExtensionEntitlement
        ),
        PlatformOs::Windows => {
            assert_eq!(caps.split_tunnel.tier, SplitTunnelTier::WindowsWfpCallout);
        }
        _ => assert_eq!(caps.split_tunnel.tier, SplitTunnelTier::Unavailable),
    }
    let expected_split_tunnel = cfg!(all(target_os = "linux", feature = "split-tunnel"));
    assert_eq!(caps.split_tunnel.available, expected_split_tunnel);
    if caps.split_tunnel.available {
        assert_ne!(caps.split_tunnel.tier, SplitTunnelTier::Unavailable);
    }

    assert_eq!(self_certifying_overlay_string(), "0200::/7");
    let public = key(1).public_key().clone();
    let address = self_certifying_v6(&public).unwrap();
    let octets = address.octets();
    assert_eq!(octets[0] & 0xfe, 0x02);
    assert_eq!(address, self_certifying_v6(&public).unwrap());
    assert_ne!(address, self_certifying_v6(key(2).public_key()).unwrap());
    let overlay = VpnPrefix::parse("0200::/7").unwrap();
    assert!(overlay.covers(VpnPrefix::new_v6(address, 128).unwrap()));

    let ipv4_packet = vec![0x45, 0, 0, 20];
    let with_header = MacOsUtunCodec::add_header(&ipv4_packet).unwrap();
    assert_eq!(&with_header[..4], &2_u32.to_be_bytes());
    assert_eq!(
        MacOsUtunCodec::strip_header(&with_header).unwrap(),
        ipv4_packet
    );
    let ipv6_packet = vec![0x60, 0, 0, 0];
    let with_v6 = MacOsUtunCodec::add_header(&ipv6_packet).unwrap();
    assert_eq!(&with_v6[..4], &30_u32.to_be_bytes());
    assert_eq!(MacOsUtunCodec::strip_header(&with_v6).unwrap(), ipv6_packet);
    assert!(MacOsUtunCodec::add_header(&[]).is_err());
    assert!(MacOsUtunCodec::add_header(&[0x00]).is_err());
    assert!(MacOsUtunCodec::strip_header(&[0, 1]).is_err());
    assert!(MacOsUtunCodec::strip_header(&[0, 0, 0, 99]).is_err());

    let mut tun = MockTun::new("mock0", 1_400).unwrap();
    assert_eq!(tun.name(), "mock0");
    assert_eq!(tun.mtu(), 1_400);
    assert_eq!(tun.platform(), TunPlatform::Mock);
    assert!(tun.is_open());
    tun.inject_inbound(ipv4_packet.clone());
    let mut buf = [0_u8; 64];
    assert_eq!(tun.read_packet(&mut buf).unwrap(), 4);
    assert_eq!(&buf[..4], ipv4_packet.as_slice());
    assert_eq!(tun.read_packet(&mut buf).unwrap(), 0);
    assert_eq!(tun.write_packet(&ipv4_packet).unwrap(), 4);
    assert_eq!(tun.written_packets(), &[ipv4_packet]);
    assert!(matches!(
        tun.write_packet(&vec![0_u8; 1_401]),
        Err(VpnError::FrameTooLarge)
    ));
    tun.close().unwrap();
    assert!(!tun.is_open());
    assert!(tun.write_packet(&[1]).is_err());
    assert!(MockTun::new("x", 0).is_err());
    assert_eq!(
        PlatformTun::open("utun0", 0).unwrap_err(),
        VpnError::InvalidConfig("TUN MTU must be non-zero")
    );
    assert_eq!(macos_utun_sc_unit("utun0").unwrap(), 1);
    assert_eq!(macos_utun_sc_unit("utun7").unwrap(), 8);
    assert!(macos_utun_sc_unit("utun").is_err());
    assert!(macos_utun_sc_unit("tun0").is_err());
    assert!(macos_utun_sc_unit("utunX").is_err());
}

#[test]
fn quic_datagram_transport_mtu_clamping_hooks_and_mesh_fallback() {
    assert_eq!(clamp_mtu(1_500).unwrap(), 1_400);
    assert_eq!(clamp_mtu(1_400).unwrap(), 1_400);
    assert_eq!(clamp_mtu(1_000).unwrap(), 1_000);
    assert_eq!(clamp_mtu(100).unwrap(), 576);
    assert!(clamp_mtu(0).is_err());
    let config = VpnTransportConfig::new(1_500, true, true, true).unwrap();
    assert_eq!(config.mtu, 1_400);
    assert!(VpnTransportConfig::new(0, true, true, true).is_err());

    let datagram = VpnDatagram::new(vec![0x45, 1, 2, 3]).unwrap();
    let encoded = datagram.encode();
    assert_eq!(VpnDatagram::decode(&encoded).unwrap(), datagram);
    assert!(VpnDatagram::decode(&[]).is_err());
    assert!(VpnDatagram::decode(&[2, 1, 2]).is_err());
    assert!(VpnDatagram::new(vec![0_u8; 1_401]).is_err());
    assert!(VpnDatagram::decode(&[1; 1_402]).is_err());

    let peer = did(&key(3));
    let mut vpn_session = session(Envelope::E2);
    vpn_session.allowed_planes = vec![Plane::VpnDatagrams];
    let mut transport = VpnTransport::new(peer.clone(), config, &vpn_session).unwrap();
    assert_eq!(transport.peer(), &peer);
    assert_eq!(transport.config().mtu, 1_400);
    let mut pacing = TokenBucketPacing::new(300, 100).unwrap();
    assert_eq!(pacing.tokens(), 300);
    assert!(pacing.allow_send(100, 0));
    assert!(!pacing.allow_send(300, 0));
    assert!(pacing.allow_send(100, 1_000));
    let mut congestion = BbrCongestionHook::new(1_000, 10_000).unwrap();
    assert_eq!(congestion.congestion_window_bytes(), 1_000);
    let wire = transport
        .send(&[0x45_u8; 100], 0, &mut pacing, &mut congestion)
        .unwrap();
    assert_eq!(transport.datagrams_sent(), 1);
    assert!(congestion.congestion_window_bytes() <= 1_000);
    let received = transport.recv(&wire, &mut congestion).unwrap();
    assert_eq!(received, vec![0x45_u8; 100]);
    assert_eq!(transport.datagrams_received(), 1);
    assert_eq!(congestion.congestion_window_bytes(), 1_200);
    assert!(matches!(
        transport.send(&[0_u8; 1_401], 0, &mut pacing, &mut congestion),
        Err(VpnError::FrameTooLarge)
    ));
    assert!(matches!(
        transport.recv(&[2, 1, 2], &mut congestion),
        Err(VpnError::InvalidEncoding(_))
    ));
    assert!(matches!(
        transport.recv(&[], &mut congestion),
        Err(VpnError::InvalidEncoding(_))
    ));
    assert!(BbrCongestionHook::new(0, 1).is_err());
    assert!(BbrCongestionHook::new(10, 5).is_err());
    assert!(TokenBucketPacing::new(0, 1).is_err());
    assert!(TokenBucketPacing::new(1, 0).is_err());

    // E0 TUN workload rejected; missing plane/auth rejected.
    let e0 = session(Envelope::E0);
    assert!(matches!(
        VpnTransport::new(peer.clone(), config, &e0),
        Err(VpnError::PolicyRejected(_))
    ));
    let mut no_plane = session(Envelope::E2);
    no_plane.allowed_planes = vec![Plane::Chat];
    assert!(matches!(
        VpnTransport::new(peer.clone(), config, &no_plane),
        Err(VpnError::PolicyRejected(_))
    ));
    let mut no_raw = session(Envelope::E2);
    no_raw.allowed_planes = vec![Plane::VpnDatagrams];
    no_raw.auth_policy = AuthPolicy::new(vec![SessionAuthMode::SelfSignedX509]).unwrap();
    assert!(matches!(
        VpnTransport::new(peer, config, &no_raw),
        Err(VpnError::PolicyRejected(_))
    ));

    // Profile B CGNAT fallback selection.
    assert_eq!(
        select_vpn_path(NatType::Open, true, true),
        VpnPath::DirectQuicDatagram
    );
    assert_eq!(
        select_vpn_path(NatType::Cone, true, true),
        VpnPath::DirectQuicDatagram
    );
    assert!(matches!(
        select_vpn_path(NatType::SymmetricCgnat, true, true),
        VpnPath::ProfileBMeshFallback(fallback) if fallback.relay_via_parent && !fallback.advertise_direct
    ));
    assert_eq!(
        select_vpn_path(NatType::SymmetricCgnat, true, false),
        VpnPath::Unavailable
    );
}

#[test]
fn overlay_prefixes_self_certifying_and_dn42_segments() {
    let v4 = VpnPrefix::parse("172.20.4.32/27").unwrap();
    assert!(v4.is_dn42_v4_segment());
    assert!(v4.contains_ip("172.20.4.33".parse().unwrap()));
    assert!(!v4.contains_ip("172.20.4.64".parse().unwrap()));
    assert!(
        !VpnPrefix::parse("172.20.4.32/28")
            .unwrap()
            .is_dn42_v4_segment()
    );
    assert!(
        !VpnPrefix::parse("172.24.0.0/27")
            .unwrap()
            .is_dn42_v4_segment()
    );
    let v6 = VpnPrefix::parse("fd12:3456:789a::/48").unwrap();
    assert!(v6.is_dn42_v6_segment());
    assert!(
        !VpnPrefix::parse("fd12:3456:789a::/47")
            .unwrap()
            .is_dn42_v6_segment()
    );
    assert!(
        !VpnPrefix::parse("fd12:3456:789a::/65")
            .unwrap()
            .is_dn42_v6_segment()
    );
    assert!(!VpnPrefix::parse("fe80::/48").unwrap().is_dn42_v6_segment());
    assert!(
        VpnPrefix::parse("fd12:3456:789a:1::/64")
            .unwrap()
            .is_dn42_v6_segment()
    );
    let self_cert = VpnPrefix::parse("0200::/7").unwrap();
    assert!(self_cert.is_self_certifying_overlay());
    assert!(self_cert.is_group_overlay());
    assert!(self_cert.covers(VpnPrefix::parse("02ab::/16").unwrap()));
    assert!(!self_cert.covers(VpnPrefix::parse("0400::/16").unwrap()));
    assert!(VpnPrefix::parse("0.0.0.0/0").unwrap().is_default_route());
    assert!(VpnPrefix::parse("::/0").unwrap().is_default_route());
    assert!(VpnPrefix::parse("192.0.2.1/33").is_err());
    assert!(VpnPrefix::parse("not-a-prefix").is_err());
    assert_eq!(alloc::format!("{v4}"), "172.20.4.32/27");
    assert_eq!(alloc::format!("{v6}"), "fd12:3456:789a::/48");
}

#[test]
fn prefix_ucan_authorization_and_revocation_gossip() {
    let group_key = key(10);
    let router_key = key(11);
    let leaf_key = key(12);
    let group = did(&group_key);
    let router = did(&router_key);
    let leaf = did(&leaf_key);
    let lease = Lease::new(Some(100), 1_000).unwrap();
    let root_capability = Capability::VpnForward {
        prefix: String::from("fd12:3456:789a::/48"),
    };
    let root_token = Delegation::issue_with_nonce(
        &group_key,
        router.clone(),
        group.clone(),
        vec![root_capability],
        lease,
        None,
        derived_nonce("phase13-root-ucan"),
    )
    .unwrap();
    let root_id = root_token.id().unwrap();
    let leaf_token = Delegation::issue_with_nonce(
        &router_key,
        leaf.clone(),
        group.clone(),
        vec![Capability::VpnForward {
            prefix: String::from("fd12:3456:789a:1::/64"),
        }],
        lease,
        Some(root_id),
        derived_nonce("phase13-leaf-ucan"),
    )
    .unwrap();
    let chain = vec![root_token, leaf_token];
    let time = TimeConfidence::new(500, 10).unwrap();
    let revocations = RevocationState::new();
    let route = VpnPrefix::parse("fd12:3456:789a:1::/64").unwrap();
    let auth = authorize_prefix_chain(&chain, &group, &route, &time, &revocations).unwrap();
    assert_eq!(auth.route, route);
    assert_eq!(auth.group_root, group);
    assert_eq!(auth.leaf_audience, leaf);
    assert_eq!(auth.granted_prefix, route);
    assert_eq!(auth.token_ids.len(), 2);

    // Unauthorized prefix and wrong group root rejected.
    let other_route = VpnPrefix::parse("fd12:3456:789a:2::/64").unwrap();
    assert!(matches!(
        authorize_prefix_chain(&chain, &group, &other_route, &time, &revocations),
        Err(VpnError::PrefixUnauthorized(_))
    ));
    let other_group = did(&key(13));
    assert!(matches!(
        authorize_prefix_chain(&chain, &other_group, &route, &time, &revocations),
        Err(VpnError::PrefixUnauthorized(_))
    ));

    // Revocation gossip publishes and applies a short-lived revocation list.
    let leaf_id = chain[1].id().unwrap();
    let bundle = RevocationBundle::issue(&group_key, 1, 500, vec![leaf_id]).unwrap();
    let mut gossip = InMemoryRevocationGossip::new();
    let mut revoked = RevocationState::new();
    assert!(gossip.apply_latest(&mut revoked, &group, &time).is_err());
    gossip.publish(bundle);
    assert!(gossip.latest().is_some());
    gossip.apply_latest(&mut revoked, &group, &time).unwrap();
    assert!(revoked.is_revoked(&leaf_id));
    assert!(matches!(
        authorize_prefix_chain(&chain, &group, &route, &time, &revoked),
        Err(VpnError::RevocationRejected(_))
    ));
    // Expired lease rejected.
    let expired_time = TimeConfidence::new(2_000, 10).unwrap();
    assert!(matches!(
        authorize_prefix_chain(&chain, &group, &route, &expired_time, &revocations),
        Err(VpnError::RevocationRejected(_))
    ));
}

#[test]
fn kill_switch_state_machine_route_isolation_journal_and_leak_probe() {
    let policy = KillSwitchPolicy::default();
    assert!(policy.default_enabled);
    let mut ks = KillSwitchController::new(policy, TunnelLiveness::Down);
    assert!(ks.is_enabled());
    assert_eq!(ks.firewall_state(), FirewallState::BlockAll);
    assert!(!ks.allows(RouteClass::HostDefault));
    assert!(!ks.allows(RouteClass::Tunnel));
    assert!(ks.allows(RouteClass::LocalLoopback));
    ks.on_liveness(TunnelLiveness::Up);
    assert_eq!(ks.firewall_state(), FirewallState::BlockNonTunnel);
    assert!(ks.allows(RouteClass::Tunnel));
    assert!(ks.allows(RouteClass::Overlay));
    assert!(!ks.allows(RouteClass::ClearnetDirect));
    ks.on_liveness(TunnelLiveness::Degraded);
    assert_eq!(ks.firewall_state(), FirewallState::BlockAll);
    assert!(!ks.allows(RouteClass::Overlay));
    ks.set_enabled(false);
    assert_eq!(ks.firewall_state(), FirewallState::PermitAll);
    assert!(ks.allows(RouteClass::HostDefault));
    ks.set_enabled(true);
    assert_eq!(ks.firewall_state(), FirewallState::BlockAll);
    let mut off = KillSwitchController::new(
        KillSwitchPolicy {
            default_enabled: false,
        },
        TunnelLiveness::Down,
    );
    assert!(!off.is_enabled());
    assert_eq!(off.firewall_state(), FirewallState::PermitAll);
    off.set_enabled(true);
    assert_eq!(off.firewall_state(), FirewallState::BlockAll);

    let allowed = VpnPrefix::parse("fd12:3456:789a::/48").unwrap();
    let guard = RouteIsolationGuard::new(vec![allowed]);
    let valid = RouteEntry {
        prefix: VpnPrefix::parse("fd12:3456:789a:1::/64").unwrap(),
        route_class: RouteClass::Overlay,
        metric: 10,
    };
    guard.validate_entry(&valid).unwrap();
    let default_route = RouteEntry {
        prefix: VpnPrefix::parse("::/0").unwrap(),
        route_class: RouteClass::Overlay,
        metric: 1,
    };
    assert!(matches!(
        guard.validate_entry(&default_route),
        Err(VpnError::RoutePolicy(_))
    ));
    let host_route = RouteEntry {
        prefix: VpnPrefix::parse("10.0.0.0/8").unwrap(),
        route_class: RouteClass::Overlay,
        metric: 1,
    };
    assert!(matches!(
        guard.validate_entry(&host_route),
        Err(VpnError::RoutePolicy(_))
    ));
    let wrong_class = RouteEntry {
        prefix: VpnPrefix::parse("fd12:3456:789a:1::/64").unwrap(),
        route_class: RouteClass::HostDefault,
        metric: 1,
    };
    assert!(matches!(
        guard.validate_entry(&wrong_class),
        Err(VpnError::RoutePolicy(_))
    ));
    assert!(RouteIsolationGuard::preserves_host_default(&[valid]));
    assert!(!RouteIsolationGuard::preserves_host_default(&[
        default_route
    ]));

    let mut runtime = VpnRuntimeState::new(TunnelLiveness::Up);
    runtime.set_routes(&guard, vec![valid]).unwrap();
    let snapshot = runtime.snapshot();
    let mut journal = InMemoryStateJournal::new();
    assert!(journal.load().unwrap().is_none());
    journal.record(&snapshot).unwrap();
    let mut restored = VpnRuntimeState::new(TunnelLiveness::Down);
    assert!(restored.reconcile(&guard, &mut journal).unwrap());
    assert_eq!(restored.routes(), &[valid]);
    assert_eq!(restored.kill_switch().liveness(), TunnelLiveness::Up);
    assert_eq!(
        restored.kill_switch().firewall_state(),
        FirewallState::BlockNonTunnel
    );
    let mut empty_journal = InMemoryStateJournal::new();
    assert!(!restored.reconcile(&guard, &mut empty_journal).unwrap());

    let probe = LeakTestProbe::new();
    let passing = LeakProbeInputs {
        tunnel_liveness: TunnelLiveness::Up,
        kill_switch_enabled: true,
        firewall_state: FirewallState::BlockNonTunnel,
        routes: &[valid],
        resolver_scoped: true,
    };
    let report = probe.run(&passing);
    assert!(report.passed);
    assert_eq!(report.checks.len(), 3);
    let failing_route = LeakProbeInputs {
        routes: &[valid, default_route],
        ..passing
    };
    let report = probe.run(&failing_route);
    assert!(!report.passed);
    assert!(!report.checks[1].passed);
    let failing_resolver = LeakProbeInputs {
        resolver_scoped: false,
        ..passing
    };
    assert!(!probe.run(&failing_resolver).passed);
    let failing_firewall = LeakProbeInputs {
        firewall_state: FirewallState::PermitAll,
        ..passing
    };
    assert!(!probe.run(&failing_firewall).passed);
}

#[test]
fn platform_cfg_source_guards_against_cross_target_lint_pitfalls() {
    let source = include_str!("../src/platform.rs");
    let tokens = [
        "IFF_TUN",
        "IFF_NO_PI",
        "AF_INET",
        "AF_INET6",
        "PF_SYSTEM",
        "SYSPROTO_CONTROL",
        "CAP_NET_ADMIN",
        "TUNSETIFF",
        "CTLIOCGINFO",
    ];
    for line in source.lines() {
        let trimmed = line.trim_start();
        if !(trimmed.starts_with("///") || trimmed.starts_with("//!")) {
            continue;
        }
        for token in tokens {
            for (index, _) in line.match_indices(token) {
                let before = line[..index].chars().next_back();
                let after = line[index + token.len()..].chars().next();
                let standalone = !before.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    && !after.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_');
                if standalone {
                    assert!(
                        before == Some('`') && after == Some('`'),
                        "platform doc token {token} must be backticked: {line}"
                    );
                }
            }
        }
    }
    assert!(!source.contains("let _name = name;"));
}

#[test]
#[ignore = "privileged TUN test; requires CAP_NET_ADMIN/root on Linux or utun entitlement on macOS"]
fn privileged_tun_open_probe() {
    match PlatformTun::open("utun250", 1_400) {
        Ok(mut tun) => {
            assert_eq!(tun.mtu(), 1_400);
            let _closed = tun.close();
        }
        Err(VpnError::PrivilegeRequired | VpnError::PlatformUnavailable(_)) => {}
        Err(other) => panic!("unexpected TUN error: {other}"),
    }
}
