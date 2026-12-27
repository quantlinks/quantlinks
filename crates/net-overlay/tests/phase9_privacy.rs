// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 9 privacy routing tests: guard isolation, deterministic randomized
//! delays, F2F allowlists, Profile C contracts, tunnel cells/frames, tunnel
//! state ordering, and unidirectional/dropped-hop simulation.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::let_underscore_untyped,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic privacy/tunnel state and simulation fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use core::net::SocketAddr;

use net_auth::TimeConfidence;
use net_crypto::SuiteId;
use net_crypto::identity::identity_from_seed;
use net_crypto::{SignatureKeyPair, hash::sha384};
use net_envelope::{Envelope, RoutingProfile, TranscriptPolicy};
use net_overlay::OverlayError;
use net_overlay::{
    AnonymousSessionId, DeliveryOutcome, DeterministicRng, F2fDarknet, GarlicBundle, GarlicClove,
    GuardAllocator, GuardCandidate, GuardSet, LatencyPolicy, MeshNodeId, ProfileCPolicy,
    RandomSource, RandomizedBuildDelay, SessionMux, SubnetDiversityHook, Tunnel, TunnelCell,
    TunnelCommand, TunnelDirection, TunnelId, TunnelSimulation, TunnelState,
    enforce_profile_c_session, plan_rendezvous, profile_c_policy, select_three_hops,
};
use net_transport_proto::{
    AuthPolicy, PathId, Plane, SessionAuthMode, SessionConfig, SessionEngine, TransportError,
    ZeroRttOperation,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn node_id(key: &SignatureKeyPair) -> MeshNodeId {
    MeshNodeId::from_verifying_key(key.public_key()).unwrap()
}

fn hash16(label: &str) -> [u8; 16] {
    let digest = sha384(label.as_bytes()).unwrap();
    digest.get(..16).unwrap().try_into().unwrap()
}

#[test]
fn guards_are_isolated_from_floodfills_and_never_reused() {
    let guard_keys: Vec<SignatureKeyPair> = (80..85_u8).map(key).collect();
    let floodfill_key = key(90);
    let floodfill = node_id(&floodfill_key);
    let candidates: Vec<GuardCandidate> = guard_keys
        .iter()
        .enumerate()
        .map(|(index, keypair)| GuardCandidate {
            id: node_id(keypair),
            address: SocketAddr::from(([192, 0, 2, 10 + u8::try_from(index).unwrap()], 4433)),
        })
        .collect();

    // Guards must be separate from public floodfills.
    assert!(matches!(
        GuardSet::new(candidates.clone(), [candidates[0].id, floodfill]),
        Err(OverlayError::InvalidConfig(_))
    ));
    assert!(matches!(
        GuardSet::new(Vec::new(), [floodfill]),
        Err(OverlayError::InvalidConfig(_))
    ));
    let mut duplicate = candidates.clone();
    duplicate.push(candidates[0].clone());
    assert!(matches!(
        GuardSet::new(duplicate, [floodfill]),
        Err(OverlayError::InvalidConfig(_))
    ));

    let guard_set = GuardSet::new(candidates.clone(), [floodfill]).unwrap();
    assert!(guard_set.is_guard(&candidates[0].id));
    assert!(guard_set.is_floodfill(&floodfill));
    assert!(!guard_set.is_guard(&floodfill));
    let mut allocator = GuardAllocator::new(guard_set);

    let session_a = AnonymousSessionId::new(1);
    let session_b = AnonymousSessionId::new(2);
    let guard_a = allocator.allocate(session_a).unwrap();
    let guard_b = allocator.allocate(session_b).unwrap();
    assert_ne!(guard_a, guard_b);
    assert_ne!(guard_a, floodfill);
    assert_ne!(guard_b, floodfill);
    // Same session is idempotent, different sessions never reuse a guard.
    assert_eq!(allocator.allocate(session_a).unwrap(), guard_a);
    assert_eq!(allocator.guard_for(&session_a), Some(guard_a));
    assert_eq!(allocator.assigned_count(), 2);

    for seed in 3..6_u64 {
        let _ = allocator.allocate(AnonymousSessionId::new(seed)).unwrap();
    }
    assert_eq!(allocator.assigned_count(), candidates.len());
    assert_eq!(
        allocator.allocate(AnonymousSessionId::new(6)),
        Err(OverlayError::GuardUnavailable(
            "no unused isolated long-lived guard remains"
        ))
    );

    // Subnet-diversity Sybil/eclipse hook rejects repeated /16 guards.
    let diversity_candidates = vec![
        GuardCandidate {
            id: candidates[0].id,
            address: "198.51.0.1:4433".parse().unwrap(),
        },
        GuardCandidate {
            id: candidates[1].id,
            address: "198.51.0.2:4433".parse().unwrap(),
        },
        GuardCandidate {
            id: candidates[2].id,
            address: "203.0.113.1:4433".parse().unwrap(),
        },
    ];
    let lower = GuardCandidate {
        id: node_id(&key(91)),
        address: "198.51.0.3:4433".parse().unwrap(),
    };
    let mut diversity_guards = diversity_candidates.clone();
    diversity_guards.push(lower);
    let guard_set = GuardSet::new(diversity_guards, [floodfill]).unwrap();
    let mut allocator = GuardAllocator::new(guard_set);
    let mut hook = SubnetDiversityHook::new(1).unwrap();
    let first = allocator
        .allocate_with_hook(AnonymousSessionId::new(10), &mut hook)
        .unwrap();
    assert_eq!(first, diversity_candidates[0].id);
    let second = allocator
        .allocate_with_hook(AnonymousSessionId::new(11), &mut hook)
        .unwrap();
    // Same /16 rejected; next permitted guard is the other /16.
    assert_eq!(second, diversity_candidates[2].id);
    assert!(matches!(
        allocator.allocate_with_hook(AnonymousSessionId::new(12), &mut hook),
        Err(OverlayError::GuardUnavailable(_))
    ));
    assert!(SubnetDiversityHook::new(0).is_err());
    let v4 = SubnetDiversityHook::prefix_key("192.168.1.5".parse().unwrap());
    let v6 = SubnetDiversityHook::prefix_key("2001:db8:1::5".parse().unwrap());
    assert_eq!(v4.0, 4);
    assert_eq!(v6.0, 6);
}

struct FixedRng {
    value: u64,
}

impl RandomSource for FixedRng {
    fn next_u64(&mut self) -> u64 {
        self.value
    }
}

#[test]
fn randomized_build_delay_hooks_are_injectable_and_deterministic() {
    assert!(RandomizedBuildDelay::new(10, 5).is_err());
    assert!(RandomizedBuildDelay::new(0, 0).is_err());
    let delay = RandomizedBuildDelay::new(50, 500).unwrap();
    let mut rng_a = DeterministicRng::new(1234);
    let mut rng_b = DeterministicRng::new(1234);
    let sequence_a: Vec<u64> = (0..8).map(|_| delay.sample(&mut rng_a)).collect();
    let sequence_b: Vec<u64> = (0..8).map(|_| delay.sample(&mut rng_b)).collect();
    assert_eq!(sequence_a, sequence_b);
    assert!(sequence_a.iter().all(|value| (50..=500).contains(value)));
    assert!(sequence_a.iter().any(|value| *value != sequence_a[0]));

    // Injectable fixed source gives deterministic bounded modulo samples.
    let mut fixed = FixedRng { value: u64::MAX };
    let sampled = delay.sample(&mut fixed);
    assert_eq!(sampled, 65);
    let point = RandomizedBuildDelay::new(300, 300).unwrap();
    assert_eq!(point.sample(&mut DeterministicRng::new(7)), 300);
}

#[test]
fn f2f_darknet_rejects_non_allowlisted_peers() {
    let trusted = key(100);
    let untrusted = key(101);
    let trusted_did = net_auth::DidKey::from_verifying_key(trusted.public_key().clone());
    let untrusted_did = net_auth::DidKey::from_verifying_key(untrusted.public_key().clone());
    let darknet = F2fDarknet::new(vec![trusted_did.clone()]);
    assert_eq!(darknet.trusted_count(), 1);
    assert!(darknet.is_allowed(&trusted_did));
    assert!(!darknet.is_allowed(&untrusted_did));
    darknet.authorize_peer(&trusted_did).unwrap();
    assert_eq!(
        darknet.authorize_peer(&untrusted_did),
        Err(OverlayError::F2fRejected)
    );
    let allowed_binding = net_overlay::SignedPeerBinding::mint(
        &trusted,
        1,
        vec!["192.0.2.1:4433".parse().unwrap()],
        vec![],
    )
    .unwrap();
    darknet.authorize_binding(&allowed_binding).unwrap();
    let rejected_binding = net_overlay::SignedPeerBinding::mint(
        &untrusted,
        1,
        vec!["192.0.2.2:4433".parse().unwrap()],
        vec![],
    )
    .unwrap();
    assert_eq!(
        darknet.authorize_binding(&rejected_binding),
        Err(OverlayError::F2fRejected)
    );
}

#[test]
fn profile_c_disables_0rtt_dht_persistence_and_metadata_fallbacks() {
    let policy = profile_c_policy();
    assert_eq!(policy, ProfileCPolicy::anonymous());
    assert!(policy.anonymous_sessions);
    assert!(!policy.allow_0rtt);
    assert!(!policy.dht_persistence);
    assert!(!policy.metadata_fallback_allowed);
    assert!(!policy.cover_traffic_claimed);

    let plan = plan_rendezvous(Envelope::E2, RoutingProfile::GarlicMixnet, true).unwrap();
    assert!(!plan.dht_enabled && !plan.dht_persistence);
    assert!(!plan.targeted_dht && !plan.lan_multicast && !plan.lan_ibss);
    assert!(!plan.relay_fallback);
    for mode in [
        net_overlay::AnnounceMode::TargetedDht,
        net_overlay::AnnounceMode::LanMulticast,
        net_overlay::AnnounceMode::LanIbss,
        net_overlay::AnnounceMode::FlatGlobalFlood,
    ] {
        assert!(matches!(
            plan.authorize_announce(mode),
            Err(OverlayError::PolicyRejected(_))
        ));
    }
    assert!(matches!(
        plan_rendezvous(Envelope::E3, RoutingProfile::GarlicMixnet, false),
        Err(OverlayError::PolicyRejected(_))
    ));
    assert!(matches!(
        plan_rendezvous(Envelope::E1, RoutingProfile::GarlicMixnet, false),
        Err(OverlayError::PolicyRejected(_))
    ));

    let transcript_policy = TranscriptPolicy {
        required_envelope: Envelope::E2,
        suite_floor: SuiteId::V1,
        allowed_suites: vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    };
    let mut config =
        SessionConfig::new(Envelope::E2, transcript_policy, AuthPolicy::default()).unwrap();
    config.allowed_planes = vec![Plane::Blobs];
    assert!(config.allow_0rtt);
    let enforced = enforce_profile_c_session(&mut config).unwrap();
    assert_eq!(enforced, policy);
    assert!(config.profile_anonymous);
    assert!(!config.allow_0rtt);

    // Phase 5 session engine rejects 0-RTT under Profile C policy.
    let mut engine = SessionEngine::new(config).unwrap();
    let time = TimeConfidence::new(500, 10).unwrap();
    engine.add_path(PathId::new(1)).unwrap();
    engine
        .begin_handshake(&time, 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    let peer = key(102);
    let exporter = sha384(b"phase9-profile-c-exporter").unwrap();
    engine
        .complete_handshake(
            &time,
            peer.public_key().clone(),
            SuiteId::V1,
            exporter,
            false,
        )
        .unwrap();
    assert_eq!(
        engine.check_0rtt(
            &time,
            &ZeroRttOperation::BlobRangeRequest {
                offset: 0,
                length: 16,
            },
            hash16("phase9-blob-request")
        ),
        Err(TransportError::ZeroRttForbidden("disabled by policy"))
    );

    let mut e3_config = SessionConfig::new(
        Envelope::E3,
        TranscriptPolicy {
            required_envelope: Envelope::E3,
            suite_floor: SuiteId::V1,
            allowed_suites: vec![SuiteId::V1],
            allow_classical_transport_pq: false,
        },
        AuthPolicy::default(),
    )
    .unwrap();
    assert!(matches!(
        enforce_profile_c_session(&mut e3_config),
        Err(OverlayError::PolicyRejected(_))
    ));
}

#[test]
fn tunnel_cell_and_garlic_frame_parsing_is_strict() {
    let cell = TunnelCell {
        circuit_id: 7,
        sequence: 42,
        command: TunnelCommand::Data,
        payload: vec![1, 2, 3, 4],
    };
    let encoded = cell.encode().unwrap();
    assert_eq!(TunnelCell::decode(&encoded).unwrap(), cell);
    assert!(matches!(
        TunnelCell::decode(&encoded[..encoded.len() - 1]),
        Err(OverlayError::InvalidEncoding(_))
    ));
    let mut bad_magic = encoded.clone();
    bad_magic[0] ^= 0xff;
    assert!(TunnelCell::decode(&bad_magic).is_err());
    let mut bad_version = encoded.clone();
    bad_version[4] ^= 0xff;
    assert!(TunnelCell::decode(&bad_version).is_err());
    let mut bad_command = encoded;
    bad_command[4 + 1 + 4 + 8] = 99;
    assert!(TunnelCell::decode(&bad_command).is_err());
    let oversized = TunnelCell {
        circuit_id: 1,
        sequence: 1,
        command: TunnelCommand::Data,
        payload: vec![0_u8; net_overlay::MAX_TUNNEL_CELL_PAYLOAD + 1],
    };
    assert!(oversized.encode().is_err());
    assert!(TunnelCell::decode(&[0_u8; 4096]).is_err());
    for tag in 1..=8_u8 {
        let command = TunnelCommand::from_u8(tag).unwrap();
        assert_eq!(command.to_u8(), tag);
    }
    assert!(TunnelCommand::from_u8(0).is_err());

    let bundle = GarlicBundle {
        cloves: vec![
            GarlicClove {
                stream_id: 1,
                payload: b"chat-a".to_vec(),
            },
            GarlicClove {
                stream_id: 2,
                payload: b"blob-a".to_vec(),
            },
            GarlicClove {
                stream_id: 1,
                payload: b"chat-b".to_vec(),
            },
        ],
    };
    let bundle_bytes = bundle.encode().unwrap();
    assert_eq!(GarlicBundle::decode(&bundle_bytes).unwrap(), bundle);
    assert!(matches!(
        GarlicBundle::decode(&bundle_bytes[..bundle_bytes.len() - 1]),
        Err(OverlayError::InvalidEncoding(_))
    ));
    assert!(GarlicBundle { cloves: vec![] }.encode().is_err());
    assert!(matches!(
        GarlicBundle::decode(&[1, 0, 0]),
        Err(OverlayError::InvalidEncoding(_))
    ));
    let big_clove = GarlicBundle {
        cloves: vec![GarlicClove {
            stream_id: 1,
            payload: vec![0_u8; net_overlay::MAX_CLOVE_PAYLOAD + 1],
        }],
    };
    assert!(big_clove.encode().is_err());
}

#[test]
fn session_multiplexing_and_tunnel_state_ordering() {
    let mut mux = SessionMux::new();
    let chat = mux.open_session("chat").unwrap();
    let blobs = mux.open_session("blobs").unwrap();
    assert_ne!(chat, blobs);
    assert_eq!(mux.session_name(chat), Some("chat"));
    assert!(mux.open_session("chat").is_err());
    assert!(mux.open_session("").is_err());
    let bundle = mux
        .bundle(&[
            (chat, b"one".to_vec()),
            (blobs, b"two".to_vec()),
            (chat, b"-more".to_vec()),
        ])
        .unwrap();
    let decoded = GarlicBundle::decode(&bundle.encode().unwrap()).unwrap();
    let streams = mux.demultiplex(&decoded).unwrap();
    let mut expected = BTreeMap::new();
    expected.insert(chat, b"one-more".to_vec());
    expected.insert(blobs, b"two".to_vec());
    assert_eq!(streams, expected);
    assert!(mux.bundle(&[(999, b"x".to_vec())]).is_err());
    let unknown = GarlicBundle {
        cloves: vec![GarlicClove {
            stream_id: 999,
            payload: b"x".to_vec(),
        }],
    };
    assert!(mux.demultiplex(&unknown).is_err());

    let ids = [
        MeshNodeId::from_bytes([1; 8]),
        MeshNodeId::from_bytes([2; 8]),
        MeshNodeId::from_bytes([3; 8]),
    ];
    let mut tunnel = Tunnel::new(TunnelId::new(1), TunnelDirection::Outbound);
    assert_eq!(tunnel.state(), TunnelState::Idle);
    assert!(matches!(
        tunnel.on_created(0),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert!(matches!(
        tunnel.begin_teardown(),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert!(matches!(
        tunnel.start_build([ids[0], ids[0], ids[1]]),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert_eq!(
        tunnel.start_build(ids).unwrap(),
        TunnelState::Building { next_hop: 0 }
    );
    assert!(matches!(
        tunnel.start_build(ids),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert!(matches!(
        tunnel.on_created(1),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert_eq!(
        tunnel.on_created(0).unwrap(),
        TunnelState::Building { next_hop: 1 }
    );
    assert!(tunnel.on_timeout().is_ok());
    assert_eq!(tunnel.state(), TunnelState::Failed);
    assert!(tunnel.on_created(1).is_err());

    let mut tunnel = Tunnel::new(TunnelId::new(2), TunnelDirection::Inbound);
    tunnel.start_build(ids).unwrap();
    tunnel.on_created(0).unwrap();
    tunnel.on_created(1).unwrap();
    assert_eq!(tunnel.on_created(2).unwrap(), TunnelState::Established);
    assert!(tunnel.is_established());
    assert!(tunnel.on_timeout().is_err());
    assert_eq!(
        tunnel.begin_teardown().unwrap(),
        TunnelState::TearingDown { next_hop: 0 }
    );
    assert!(matches!(
        tunnel.on_destroyed(2),
        Err(OverlayError::TunnelInvalid(_))
    ));
    tunnel.on_destroyed(0).unwrap();
    tunnel.on_destroyed(1).unwrap();
    assert_eq!(tunnel.on_destroyed(2).unwrap(), TunnelState::Closed);
    assert!(tunnel.begin_teardown().is_err());
    assert!(!tunnel.is_established());

    // Deterministic event-sequence property: no premature Established/Closed.
    let mut state = 0x51ed_2701_u64;
    for _ in 0..128 {
        let mut machine = Tunnel::new(TunnelId::new(9), TunnelDirection::Outbound);
        let mut started = false;
        let mut created = 0_u8;
        let mut teardown = false;
        let mut destroyed = 0_u8;
        let mut established = false;
        let mut failed = false;
        for _ in 0..16 {
            state ^= state.wrapping_shl(13);
            state ^= state.wrapping_shr(7);
            state ^= state.wrapping_shl(17);
            match state % 6 {
                0 => {
                    let result = machine.start_build(ids);
                    if started {
                        assert!(result.is_err());
                    } else {
                        assert!(result.is_ok());
                        started = true;
                    }
                }
                1 => {
                    let result = machine.on_created(created);
                    if started && !failed && !established && !teardown && created < 3 {
                        result.unwrap();
                        created = created.saturating_add(1);
                        if created == 3 {
                            established = true;
                        }
                    } else {
                        assert!(result.is_err());
                    }
                }
                2 => {
                    let result = machine.begin_teardown();
                    if !failed && established && !teardown {
                        result.unwrap();
                        teardown = true;
                    } else {
                        assert!(result.is_err());
                    }
                }
                3 => {
                    let result = machine.on_destroyed(destroyed);
                    if !failed && teardown && destroyed < 3 {
                        result.unwrap();
                        destroyed = destroyed.saturating_add(1);
                    } else {
                        assert!(result.is_err());
                    }
                }
                4 => {
                    let before = machine.state();
                    let result = machine.on_timeout();
                    let should_ok = matches!(
                        before,
                        TunnelState::Building { .. } | TunnelState::TearingDown { .. }
                    );
                    assert_eq!(result.is_ok(), should_ok);
                    if result.is_ok() {
                        failed = true;
                    }
                }
                _ => {
                    assert_eq!(machine.is_established(), established && !teardown);
                }
            }
            if machine.state() == TunnelState::Established {
                assert!(established && created == 3 && !teardown);
            }
            if machine.state() == TunnelState::Closed {
                assert!(teardown && destroyed == 3);
            }
        }
    }
}

#[test]
fn tunnel_simulation_unidirectional_traffic_dropped_hops_and_latency_policy() {
    let relays: Vec<MeshNodeId> = (110..117_u8).map(|seed| node_id(&key(seed))).collect();
    let latency = LatencyPolicy::new(10, 50).unwrap();
    assert!(!latency.sla_guaranteed);
    assert!(LatencyPolicy::new(60, 50).is_err());
    assert_eq!(latency.expected_range_ms(3), (30, 150));
    assert!(select_three_hops(&relays[..2]).is_err());
    let hops = select_three_hops(&relays).unwrap();
    assert_eq!(hops.len(), 3);
    let alternate = select_three_hops(&relays[3..6]).unwrap();

    let mut sim = TunnelSimulation::new(relays, latency).unwrap();
    let outbound_id = TunnelId::new(1);
    let inbound_id = TunnelId::new(2);
    sim.build_tunnel(outbound_id, TunnelDirection::Outbound, hops)
        .unwrap();
    sim.build_tunnel(inbound_id, TunnelDirection::Inbound, alternate)
        .unwrap();
    assert_eq!(
        sim.tunnel_state(outbound_id),
        Some(TunnelState::Established)
    );
    assert_eq!(sim.telemetry().outbound_established, 1);
    assert_eq!(sim.telemetry().inbound_established, 1);
    assert_eq!(sim.tunnel_latency_range_ms(outbound_id), Some((30, 150)));

    let mut mux = SessionMux::new();
    let stream = mux.open_session("chat").unwrap();
    let bundle = mux
        .bundle(&[(stream, b"outbound-private".to_vec())])
        .unwrap();
    let delivered = sim.send_garlic(outbound_id, &bundle).unwrap();
    assert_eq!(
        delivered,
        DeliveryOutcome::Delivered {
            tunnel_id: outbound_id,
            direction: TunnelDirection::Outbound,
            terminal: hops[2],
        }
    );
    let inbound_bundle = mux
        .bundle(&[(stream, b"inbound-private".to_vec())])
        .unwrap();
    let delivered = sim.send_garlic(inbound_id, &inbound_bundle).unwrap();
    assert_eq!(
        delivered,
        DeliveryOutcome::Delivered {
            tunnel_id: inbound_id,
            direction: TunnelDirection::Inbound,
            terminal: alternate[2],
        }
    );
    assert_eq!(sim.telemetry().cells_sent, 2);
    assert_eq!(sim.telemetry().cells_delivered, 2);
    assert_eq!(sim.telemetry().cells_dropped, 0);

    // Dropping the middle hop loses outbound cells without affecting inbound.
    sim.drop_relay(hops[1]);
    assert!(sim.is_dropped(&hops[1]));
    let dropped = sim.send_garlic(outbound_id, &bundle).unwrap();
    assert_eq!(
        dropped,
        DeliveryOutcome::Dropped {
            tunnel_id: outbound_id,
            at_hop: 1,
        }
    );
    assert_eq!(sim.telemetry().cells_dropped, 1);
    assert!(matches!(
        sim.send_garlic(inbound_id, &inbound_bundle).unwrap(),
        DeliveryOutcome::Delivered { .. }
    ));
    // Restoring the hop recovers delivery.
    sim.restore_relay(&hops[1]);
    assert!(matches!(
        sim.send_garlic(outbound_id, &bundle).unwrap(),
        DeliveryOutcome::Delivered { .. }
    ));

    // Teardown ordering and closed-state rejection.
    sim.teardown_tunnel(outbound_id).unwrap();
    assert_eq!(sim.tunnel_state(outbound_id), Some(TunnelState::Closed));
    assert!(matches!(
        sim.send_garlic(outbound_id, &bundle),
        Err(OverlayError::TunnelInvalid(_))
    ));
    assert!(matches!(
        sim.teardown_tunnel(TunnelId::new(999)),
        Err(OverlayError::RecordNotFound)
    ));
    assert!(matches!(
        sim.build_tunnel(outbound_id, TunnelDirection::Outbound, hops),
        Err(OverlayError::InvalidConfig(_))
    ));
    sim.drop_relay(hops[0]);
    assert!(matches!(
        sim.build_tunnel(TunnelId::new(3), TunnelDirection::Outbound, hops),
        Err(OverlayError::RouteUnavailable)
    ));
}
