// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 8 net-overlay tests: DHT records/seq/rollback/cutoffs, unannounce
//! timeout/transitions, rendezvous/Profile A, and Profile B mesh simulations.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::assert_is_empty,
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
    reason = "integration tests assert deterministic DHT, unannounce, and mesh simulation fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use core::net::{IpAddr, Ipv4Addr, SocketAddr};

use net_auth::DidKey;
use net_crypto::identity::identity_from_seed;
use net_crypto::{ShortHandle, SignatureKeyPair};
use net_envelope::{Envelope, RoutingProfile};
use net_overlay::{
    AnnounceMode, DhtNode, DhtRecord, ImmutableRecord, LanMode, LanMulticast, LinkMetric,
    LowestLatencyRelay, MAX_DHT_RECORDS, MeshNodeId, MeshSimulation, MeshTreeCrdt, MutableRecord,
    NatType, OverlayError, PathCandidate, PeerBinding, PeerContact, ProfileAConfig, RendezvousPlan,
    RoutingTable, SignedMeshBeacon, SignedPeerBinding, SuspendController, SuspendOutcome,
    SuspendPhase, TreeEdge, UnannounceRequest, binding_summary, cgnat_policy, cgnat_relay_address,
    choose_parent, ensure_dht_envelope, greedy_route, immutable_key_for, mutable_key_for,
    plan_rendezvous, select_profile_a_paths, select_profile_a_with_relay, tree_distance,
    xor_distance,
};
use net_transport_proto::PathId;

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn node_id(key: &SignatureKeyPair) -> MeshNodeId {
    MeshNodeId::from_verifying_key(key.public_key()).unwrap()
}

#[test]
fn dht_records_seq_rollback_immutable_and_cutoff_guard() {
    assert!(matches!(
        DhtNode::new(Envelope::E0, key(1).public_key(), 4),
        Err(OverlayError::DhtCutoff(_))
    ));
    assert!(matches!(
        DhtNode::new(Envelope::E1, key(1).public_key(), 4),
        Err(OverlayError::DhtCutoff(_))
    ));
    assert!(ensure_dht_envelope(Envelope::E2).is_ok());
    assert!(ensure_dht_envelope(Envelope::E3).is_ok());
    assert!(ensure_dht_envelope(Envelope::E1).is_err());

    let author = key(10);
    let record1 = MutableRecord::sign(10, b"addr-v1".to_vec(), &author).unwrap();
    assert_eq!(record1.key(), mutable_key_for(author.public_key()).unwrap());
    assert_eq!(record1.signer(), &did(&author));
    record1.verify().unwrap();
    let encoded = DhtRecord::Mutable(record1.clone()).encode().unwrap();
    let decoded = DhtRecord::decode_verified(&encoded).unwrap();
    assert_eq!(decoded, DhtRecord::Mutable(record1.clone()));
    assert!(matches!(
        DhtRecord::decode(&encoded[..encoded.len() - 1]),
        Err(OverlayError::InvalidEncoding(_))
    ));
    // Tamper signature or value: verification fails closed.
    let mut raw_value = record1.value().to_vec();
    raw_value[0] ^= 1;
    let tampered = MutableRecord::sign(10, raw_value, &author).unwrap();
    let mut tampered_bytes = DhtRecord::Mutable(tampered).encode().unwrap();
    let value_pos = tampered_bytes.len() - 8;
    tampered_bytes[value_pos] ^= 0x55;
    if let Ok(record) = DhtRecord::decode(&tampered_bytes) {
        assert!(record.verify().is_err());
    }
    let mut bad_signature_bytes = encoded.clone();
    if let Some(last) = bad_signature_bytes.last_mut() {
        *last ^= 0xff;
    }
    let bad_signature = DhtRecord::decode(&bad_signature_bytes).unwrap();
    assert_eq!(bad_signature.verify(), Err(OverlayError::SignatureInvalid));

    // Wrong signer-derived key is rejected.
    let other = key(11);
    let wrong_signer_record = MutableRecord::sign(10, b"v".to_vec(), &other).unwrap();
    let mut wrong_bytes = DhtRecord::Mutable(wrong_signer_record).encode().unwrap();
    wrong_bytes[1] ^= 0x01;
    let wrong_record = DhtRecord::decode(&wrong_bytes).unwrap();
    assert_eq!(wrong_record.verify(), Err(OverlayError::RecordKeyMismatch));

    let mut node = DhtNode::new(Envelope::E2, author.public_key(), 4).unwrap();
    let mutable_record = DhtRecord::Mutable(record1.clone());
    assert_eq!(
        node.put_record(mutable_record.clone()).unwrap(),
        net_overlay::PutOutcome::Stored
    );
    assert_eq!(
        node.put_record(mutable_record),
        Err(OverlayError::SeqRollback {
            existing: 10,
            incoming: 10
        })
    );
    let lower = DhtRecord::Mutable(MutableRecord::sign(9, b"old".to_vec(), &author).unwrap());
    assert_eq!(
        node.put_record(lower),
        Err(OverlayError::SeqRollback {
            existing: 10,
            incoming: 9
        })
    );
    let newer = DhtRecord::Mutable(MutableRecord::sign(11, b"new".to_vec(), &author).unwrap());
    assert_eq!(
        node.put_record(newer).unwrap(),
        net_overlay::PutOutcome::Replaced
    );
    let stored = node.get_record(&record1.key()).unwrap();
    assert_eq!(stored.value(), b"new");

    let immutable = ImmutableRecord::new(b"content-addressed".to_vec()).unwrap();
    assert_eq!(
        immutable.key(),
        immutable_key_for(b"content-addressed").unwrap()
    );
    immutable.verify().unwrap();
    let immutable_record = DhtRecord::Immutable(immutable.clone());
    assert_eq!(
        node.put_record(immutable_record.clone()).unwrap(),
        net_overlay::PutOutcome::Stored
    );
    assert_eq!(
        node.put_record(immutable_record).unwrap(),
        net_overlay::PutOutcome::Idempotent
    );
    let mut bad_immutable_bytes = DhtRecord::Immutable(immutable.clone()).encode().unwrap();
    let last = bad_immutable_bytes.len() - 1;
    bad_immutable_bytes[last] ^= 0x01;
    let bad_immutable = DhtRecord::decode(&bad_immutable_bytes).unwrap();
    assert_eq!(bad_immutable.verify(), Err(OverlayError::RecordKeyMismatch));

    // Seq monotonicity property over deterministic pseudo-random sequences.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut node = DhtNode::new(Envelope::E3, author.public_key(), 4).unwrap();
    let mut current_seq = 0_u64;
    let first = DhtRecord::Mutable(MutableRecord::sign(0, b"start".to_vec(), &author).unwrap());
    node.put_record(first).unwrap();
    for _ in 0..32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let incoming = state % (current_seq + 4);
        let record = DhtRecord::Mutable(
            MutableRecord::sign(incoming, incoming.to_be_bytes().to_vec(), &author).unwrap(),
        );
        let outcome = node.put_record(record);
        if incoming <= current_seq {
            assert_eq!(
                outcome,
                Err(OverlayError::SeqRollback {
                    existing: current_seq,
                    incoming
                })
            );
        } else {
            assert_eq!(outcome, Ok(net_overlay::PutOutcome::Replaced));
            current_seq = incoming;
        }
        let stored_seq = match node.get_record(&record1.key()).unwrap() {
            DhtRecord::Mutable(record) => record.seq(),
            DhtRecord::Immutable(_) => panic!("unexpected immutable record"),
        };
        assert_eq!(stored_seq, current_seq);
    }
}

#[test]
fn dht_record_store_rejects_new_keys_when_full() {
    let mut node = DhtNode::new(Envelope::E2, key(1).public_key(), 4).unwrap();
    for index in 0..MAX_DHT_RECORDS {
        let record = ImmutableRecord::new(format!("cap-{index}").into_bytes()).unwrap();
        node.put_record(DhtRecord::Immutable(record)).unwrap();
    }
    assert_eq!(node.record_count(), MAX_DHT_RECORDS);
    let overflow = ImmutableRecord::new(b"cap-overflow".to_vec()).unwrap();
    assert_eq!(
        node.put_record(DhtRecord::Immutable(overflow)),
        Err(OverlayError::PolicyRejected("DHT record store is full"))
    );
    let existing = ImmutableRecord::new(b"cap-0".to_vec()).unwrap();
    assert_eq!(
        node.put_record(DhtRecord::Immutable(existing)).unwrap(),
        net_overlay::PutOutcome::Idempotent
    );
}

#[test]
fn routing_table_closest_peers_and_bucket_capacity() {
    let local_key = mutable_key_for(key(1).public_key()).unwrap();
    let mut table = RoutingTable::new(local_key, 2).unwrap();
    assert!(table.is_empty());
    let mut contacts = Vec::new();
    for seed in 10..18_u8 {
        let record = MutableRecord::sign(1, vec![seed], &key(seed)).unwrap();
        contacts.push(PeerContact {
            key: record.key(),
            address: SocketAddr::new(
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, seed)),
                4000 + u16::from(seed),
            ),
        });
    }
    for contact in &contacts {
        let _ = table.add_peer(contact.clone());
    }
    assert!(table.len() <= 16);
    let target = contacts[0].key;
    let closest = table.find_closest(&target, 3).unwrap();
    assert_eq!(closest.len(), 3);
    assert_eq!(closest[0].key, target);
    for pair in closest.windows(2) {
        assert!(xor_distance(&target, &pair[0].key) <= xor_distance(&target, &pair[1].key));
    }
    assert!(!table.add_peer(PeerContact {
        key: local_key,
        address: "127.0.0.1:1".parse().unwrap(),
    }));
    assert!(table.remove_peer(&target));
    assert!(table.find_closest(&target, 0).is_err());
    assert!(RoutingTable::new(local_key, 0).is_err());
}

#[test]
fn unannounce_single_attempt_timeout_and_transitions_do_not_stall() {
    assert!(SuspendController::new(0).is_err());
    let mut controller = SuspendController::new(250).unwrap();
    let dht_key = mutable_key_for(key(20).public_key()).unwrap();
    let request = controller.begin_suspend(dht_key, 1_000).unwrap();
    assert_eq!(
        request,
        UnannounceRequest {
            key: dht_key,
            deadline_ms: 1_250,
            attempt: 1
        }
    );
    assert_eq!(controller.attempts_made(), 1);
    assert_eq!(
        controller.begin_suspend(dht_key, 1_001),
        Err(OverlayError::UnannounceAlreadyAttempted)
    );
    assert_eq!(
        controller.advance(1_249),
        SuspendPhase::Attempting { deadline_ms: 1_250 }
    );
    controller.observe_outcome(SuspendOutcome::Pending, 1_249);
    assert_eq!(controller.last_outcome(), None);
    assert_eq!(controller.advance(1_250), SuspendPhase::Suspended);
    assert_eq!(controller.last_outcome(), Some(SuspendOutcome::TimedOut));
    // No retries after timeout.
    assert_eq!(controller.advance(9_999), SuspendPhase::Suspended);
    assert_eq!(controller.attempts_made(), 1);

    // Standby/contact transitions succeed immediately even while attempting.
    controller.enter_standby();
    assert_eq!(controller.phase(), SuspendPhase::Standby);
    let second = controller.begin_suspend(dht_key, 2_000).unwrap();
    assert_eq!(second.attempt, 1);
    assert_eq!(controller.attempts_made(), 2);
    controller.enter_contact_window();
    assert_eq!(controller.phase(), SuspendPhase::Awake);
    // Old deadline cannot override the new contact-window phase.
    assert_eq!(controller.advance(100_000), SuspendPhase::Awake);
    assert_eq!(controller.attempts_made(), 2);

    // Immediate ack/fail outcomes resolve without retries.
    let mut ack_controller = SuspendController::new(100).unwrap();
    let _ = ack_controller.begin_suspend(dht_key, 50).unwrap();
    ack_controller.observe_outcome(SuspendOutcome::Acked, 60);
    assert_eq!(ack_controller.phase(), SuspendPhase::Suspended);
    assert_eq!(ack_controller.last_outcome(), Some(SuspendOutcome::Acked));
    let mut fail_controller = SuspendController::new(100).unwrap();
    let _ = fail_controller.begin_suspend(dht_key, 50).unwrap();
    fail_controller.observe_outcome(SuspendOutcome::Failed, 60);
    assert_eq!(fail_controller.last_outcome(), Some(SuspendOutcome::Failed));
    assert!(request.is_expired(1_250));
}

#[test]
fn peer_binding_rendezvous_profile_a_and_flooding_guards() {
    let identity = key(30);
    let direct: SocketAddr = "192.0.2.10:4433".parse().unwrap();
    let relay: SocketAddr = "[2001:db8::1]:4433".parse().unwrap();
    let binding = SignedPeerBinding::mint(&identity, 5, vec![direct], vec![relay]).unwrap();
    binding.verify().unwrap();
    assert_eq!(binding.sequence(), 5);
    assert_eq!(binding.identity(), &did(&identity));
    assert_eq!(
        binding.dht_key(),
        mutable_key_for(identity.public_key()).unwrap()
    );
    let handle = ShortHandle::from_root_key(identity.public_key()).unwrap();
    assert_eq!(binding.handle(), handle.as_bytes());
    assert!(binding_summary(&binding).contains("did:key:z"));
    assert_eq!(binding.addresses(), &[direct]);
    assert_eq!(binding.relay_addresses(), &[relay]);
    let encoded_peer = binding.record();
    let decoded_binding = SignedPeerBinding::from_record(encoded_peer).unwrap();
    assert_eq!(decoded_binding, binding);
    let value_bytes = binding.record().value();
    let decoded_value = PeerBinding::decode_value(value_bytes).unwrap();
    assert_eq!(decoded_value.identity, did(&identity));
    assert_eq!(decoded_value.handle, *binding.handle());
    assert_eq!(decoded_value.addresses, vec![direct]);
    assert_eq!(decoded_value.relay_addresses, vec![relay]);
    let mut bad_handle = PeerBinding {
        identity: did(&identity),
        handle: *binding.handle(),
        addresses: vec![direct],
        relay_addresses: vec![],
    };
    assert!(bad_handle.encode_value().is_ok());
    bad_handle.handle[0] ^= 0xff;
    let bad_encoded = bad_handle.encode_value().unwrap();
    assert!(matches!(
        PeerBinding::decode_value(&bad_encoded),
        Err(OverlayError::RecordKeyMismatch)
    ));
    assert!(PeerBinding::decode_value(b"bad").is_err());
    let empty_binding = PeerBinding {
        identity: did(&identity),
        handle: *binding.handle(),
        addresses: vec![],
        relay_addresses: vec![],
    };
    assert!(matches!(
        PeerBinding::decode_value(&empty_binding.encode_value().unwrap()),
        Err(OverlayError::InvalidEncoding(_))
    ));

    // Envelope/profile planning and flat-flood rejection.
    assert!(matches!(
        plan_rendezvous(Envelope::E1, RoutingProfile::DirectMultipath, true),
        Err(OverlayError::DhtCutoff(_))
    ));
    let profile_a = plan_rendezvous(Envelope::E2, RoutingProfile::DirectMultipath, false).unwrap();
    assert!(profile_a.dht_enabled && profile_a.targeted_dht && profile_a.relay_fallback);
    assert!(!profile_a.lan_multicast);
    profile_a
        .authorize_announce(AnnounceMode::TargetedDht)
        .unwrap();
    assert!(matches!(
        profile_a.authorize_announce(AnnounceMode::FlatGlobalFlood),
        Err(OverlayError::PolicyRejected(_))
    ));
    assert!(matches!(
        profile_a.authorize_announce(AnnounceMode::LanMulticast),
        Err(OverlayError::PolicyRejected(_))
    ));
    let profile_b_lan =
        plan_rendezvous(Envelope::E2, RoutingProfile::CompactSpanningMesh, true).unwrap();
    assert!(profile_b_lan.lan_multicast && profile_b_lan.lan_ibss);
    assert!(!profile_b_lan.dht_enabled);
    profile_b_lan
        .authorize_announce(AnnounceMode::LanMulticast)
        .unwrap();
    profile_b_lan
        .authorize_announce(AnnounceMode::LanIbss)
        .unwrap();
    assert!(matches!(
        profile_b_lan.authorize_announce(AnnounceMode::TargetedDht),
        Err(OverlayError::PolicyRejected(_))
    ));
    let profile_b_narrowband =
        plan_rendezvous(Envelope::E1, RoutingProfile::CompactSpanningMesh, true).unwrap();
    assert!(!profile_b_narrowband.dht_enabled && profile_b_narrowband.lan_multicast);
    assert!(matches!(
        plan_rendezvous(Envelope::E1, RoutingProfile::CompactSpanningMesh, false),
        Err(OverlayError::DhtCutoff(_))
    ));
    assert!(matches!(
        plan_rendezvous(Envelope::E0, RoutingProfile::CompactSpanningMesh, true),
        Err(OverlayError::DhtCutoff(_))
    ));
    let profile_c = plan_rendezvous(Envelope::E2, RoutingProfile::GarlicMixnet, false).unwrap();
    assert!(!profile_c.dht_enabled && !profile_c.dht_persistence);
    assert!(!profile_c.lan_multicast && !profile_c.relay_fallback);
    assert!(matches!(
        plan_rendezvous(Envelope::E3, RoutingProfile::GarlicMixnet, false),
        Err(OverlayError::PolicyRejected(_))
    ));
    // Guard rejects targeted DHT if manually requested below E2.
    let forged_e1_plan = RendezvousPlan {
        profile: RoutingProfile::DirectMultipath,
        envelope: Envelope::E1,
        dht_enabled: true,
        dht_persistence: true,
        targeted_dht: true,
        lan_multicast: false,
        lan_ibss: false,
        relay_fallback: true,
    };
    assert!(matches!(
        forged_e1_plan.authorize_announce(AnnounceMode::TargetedDht),
        Err(OverlayError::DhtCutoff(_))
    ));

    // Profile A direct multipath path selection + relay fallback hook.
    let candidates = vec![
        PathCandidate {
            path_id: PathId::new(1),
            envelope: Envelope::E2,
            rtt_ms: 80,
            bandwidth_bps: 10_000_000,
            loss_ppm: 100,
            direct: true,
            ecn: true,
        },
        PathCandidate {
            path_id: PathId::new(2),
            envelope: Envelope::E3,
            rtt_ms: 20,
            bandwidth_bps: 100_000_000,
            loss_ppm: 0,
            direct: true,
            ecn: true,
        },
        PathCandidate {
            path_id: PathId::new(3),
            envelope: Envelope::E2,
            rtt_ms: 10,
            bandwidth_bps: 100_000_000,
            loss_ppm: 0,
            direct: false,
            ecn: true,
        },
        PathCandidate {
            path_id: PathId::new(4),
            envelope: Envelope::E1,
            rtt_ms: 1,
            bandwidth_bps: 1_000_000,
            loss_ppm: 0,
            direct: true,
            ecn: true,
        },
    ];
    let config = ProfileAConfig {
        max_paths: 2,
        ..ProfileAConfig::default()
    };
    let selected = select_profile_a_paths(&candidates, &config).unwrap();
    assert_eq!(selected.primary, Some(PathId::new(2)));
    assert_eq!(selected.multipath, vec![PathId::new(2), PathId::new(1)]);
    assert!(selected.relay.is_none());
    assert!(selected.has_path());

    let relays = vec![
        net_overlay::RelayCandidate {
            relay: did(&key(31)),
            address: "198.51.100.1:4433".parse().unwrap(),
            latency_ms: 90,
            bandwidth_bps: 5_000_000,
        },
        net_overlay::RelayCandidate {
            relay: did(&key(32)),
            address: "198.51.100.2:4433".parse().unwrap(),
            latency_ms: 30,
            bandwidth_bps: 20_000_000,
        },
    ];
    let mut hook = LowestLatencyRelay;
    let direct_unusable = vec![candidates[2], candidates[3]];
    let fallback =
        select_profile_a_with_relay(&direct_unusable, &config, &relays, &mut hook).unwrap();
    assert!(fallback.primary.is_none());
    assert_eq!(fallback.relay.as_ref().unwrap().latency_ms, 30);
    assert!(fallback.has_path());
    assert!(matches!(
        select_profile_a_with_relay(&direct_unusable, &config, &[], &mut hook),
        Err(OverlayError::RouteUnavailable)
    ));
    let bad_config = ProfileAConfig {
        max_paths: 0,
        ..ProfileAConfig::default()
    };
    assert!(matches!(
        select_profile_a_paths(&candidates, &bad_config),
        Err(OverlayError::InvalidConfig(_))
    ));
}

#[test]
fn mesh_soft_state_tree_greedy_routing_lan_and_cgnat() {
    let keys: Vec<SignatureKeyPair> = (40..44_u8).map(key).collect();
    let ids: Vec<MeshNodeId> = keys.iter().map(node_id).collect();
    let mut root_id = ids[0];
    for id in &ids[1..] {
        if *id < root_id {
            root_id = *id;
        }
    }
    let root_index = ids.iter().position(|id| *id == root_id).unwrap();
    let root_key = &keys[root_index];
    let root_id = ids[root_index];
    let child_a = ids[(root_index + 1) % ids.len()];
    let child_b = ids[(root_index + 2) % ids.len()];
    let child_c = ids[(root_index + 3) % ids.len()];

    let now = 1_000_u64;
    let edge = |node: MeshNodeId, parent: Option<MeshNodeId>, hops: u32, cost: u64| TreeEdge {
        node,
        parent,
        root: root_id,
        hops,
        cost,
        generation: 1,
        updated_ms: now,
        expires_ms: now + 1_000,
    };
    let mut state = MeshTreeCrdt::new();
    assert!(state.insert_edge(edge(root_id, None, 0, 0)));
    assert!(state.insert_edge(edge(child_a, Some(root_id), 1, 10)));
    assert!(state.insert_edge(edge(child_b, Some(child_a), 2, 20)));
    assert!(state.insert_edge(edge(child_c, Some(root_id), 1, 30)));
    assert!(state.is_spanning_tree(&ids, now));
    assert_eq!(state.parent_of(&child_b, now), Some(child_a));
    assert_eq!(state.children_of(&child_c, now), Vec::<MeshNodeId>::new());
    assert_eq!(state.root_of(&child_b, now), Some(root_id));
    assert_eq!(tree_distance(&state, now, child_b, child_c), Some(3));

    let beacon = SignedMeshBeacon::sign(root_key, edge(root_id, None, 0, 0), vec![]).unwrap();
    beacon.verify().unwrap();
    let mut tampered_beacon = beacon;
    tampered_beacon.signature[0] ^= 0xff;
    assert_eq!(
        tampered_beacon.verify(),
        Err(OverlayError::SignatureInvalid)
    );
    assert!(SignedMeshBeacon::sign(root_key, edge(child_a, None, 0, 0), vec![]).is_err());

    // Greedy routing follows the tree to the destination and fails cleanly if roots differ.
    let route = greedy_route(&state, now, child_b, child_c, 8).unwrap();
    assert!(route.delivered);
    assert_eq!(route.path, vec![child_b, child_a, root_id, child_c]);
    let same = greedy_route(&state, now, child_b, child_b, 8).unwrap();
    assert!(same.delivered && same.path == vec![child_b]);
    assert!(greedy_route(&state, now, child_b, child_c, 0).is_err());
    let mut separated = state.clone();
    let _ = separated.insert_edge(edge(child_c, None, 0, 0));
    let mut isolated_separated = separated.clone();
    let _ = isolated_separated.insert_edge(TreeEdge {
        node: child_c,
        parent: None,
        root: child_c,
        hops: 0,
        cost: 0,
        generation: 2,
        updated_ms: now,
        expires_ms: now + 1_000,
    });
    assert!(matches!(
        greedy_route(&isolated_separated, now, child_b, child_c, 8),
        Err(OverlayError::RouteUnavailable)
    ));

    // Soft-state expiry prunes edges and link/hop-dependent parent selection responds.
    let mut expiring = state.clone();
    let later = now + 2_000;
    expiring.prune(later);
    assert!(expiring.is_empty());
    let mut neighbors = BTreeMap::new();
    neighbors.insert(
        child_a,
        LinkMetric {
            latency_ms: 5,
            loss_ppm: 0,
            bandwidth_kbps: 100_000,
        },
    );
    neighbors.insert(
        child_c,
        LinkMetric {
            latency_ms: 200,
            loss_ppm: 10_000,
            bandwidth_kbps: 1_000,
        },
    );
    let mut known = MeshTreeCrdt::new();
    known.insert_edge(TreeEdge {
        node: root_id,
        parent: None,
        root: root_id,
        hops: 0,
        cost: 0,
        generation: 1,
        updated_ms: now,
        expires_ms: later,
    });
    known.insert_edge(TreeEdge {
        node: child_a,
        parent: Some(root_id),
        root: root_id,
        hops: 1,
        cost: 5_000,
        generation: 1,
        updated_ms: now,
        expires_ms: later,
    });
    known.insert_edge(TreeEdge {
        node: child_c,
        parent: Some(root_id),
        root: root_id,
        hops: 1,
        cost: 200_000,
        generation: 1,
        updated_ms: now,
        expires_ms: later,
    });
    let self_id = child_b;
    let chosen = choose_parent(self_id, &neighbors, &known, now);
    assert_eq!(chosen.root, root_id);
    assert_eq!(chosen.parent, Some(child_a));
    assert_eq!(chosen.hops, 2);

    // Receiver-driven LAN multicast vs IBSS delivery.
    let mut lan = LanMulticast::new(LanMode::Multicast);
    lan.subscribe(child_a, "room-1");
    let candidates = vec![child_a, child_b, child_c];
    assert_eq!(lan.receivers("room-1", &candidates), vec![child_a]);
    lan.unsubscribe(&child_a, "room-1");
    assert!(lan.receivers("room-1", &candidates).is_empty());
    let mut ibss = LanMulticast::new(LanMode::Ibss);
    ibss.subscribe(child_a, "room-1");
    assert_eq!(ibss.receivers("room-1", &candidates), candidates);
    assert_eq!(ibss.mode(), LanMode::Ibss);

    // CGNAT fallback behavior.
    let open = cgnat_policy(NatType::Open);
    assert!(open.advertise_direct && !open.relay_via_parent && open.allow_hole_punch);
    let cone = cgnat_policy(NatType::Cone);
    assert!(cone.advertise_direct && cone.allow_hole_punch);
    let cgnat = cgnat_policy(NatType::SymmetricCgnat);
    assert!(!cgnat.advertise_direct && cgnat.relay_via_parent && !cgnat.allow_hole_punch);
    let parent_addr: SocketAddr = "198.51.100.9:4433".parse().unwrap();
    assert_eq!(
        cgnat_relay_address(NatType::SymmetricCgnat, Some(parent_addr)).unwrap(),
        Some(parent_addr)
    );
    assert_eq!(
        cgnat_relay_address(NatType::SymmetricCgnat, None),
        Err(OverlayError::RouteUnavailable)
    );
    assert_eq!(
        cgnat_relay_address(NatType::Open, Some(parent_addr)).unwrap(),
        None
    );
    assert_eq!(ids.len(), 4);
}

#[test]
fn mesh_simulation_converges_under_churn_and_partition() {
    let mut sim = MeshSimulation::new(500, 100).unwrap();
    let mut ids = Vec::new();
    for seed in 50..54_u8 {
        let keypair = key(seed);
        let id = sim
            .add_node(
                keypair,
                if seed == 53 {
                    NatType::SymmetricCgnat
                } else {
                    NatType::Open
                },
            )
            .unwrap();
        ids.push(id);
    }
    let metric = LinkMetric {
        latency_ms: 10,
        loss_ppm: 0,
        bandwidth_kbps: 10_000,
    };
    sim.set_link(ids[0], ids[1], metric).unwrap();
    sim.set_link(ids[1], ids[2], metric).unwrap();
    sim.set_link(ids[2], ids[3], metric).unwrap();
    sim.set_link(ids[3], ids[0], metric).unwrap();
    for _ in 0..8 {
        let _ = sim.tick().unwrap();
    }
    let mut expected_root = ids[0];
    for id in &ids[1..] {
        if *id < expected_root {
            expected_root = *id;
        }
    }
    let merged = sim.merged_state().unwrap();
    let active_ids = sim.node_ids();
    assert!(merged.is_spanning_tree(&active_ids, sim.now_ms()));
    for id in &active_ids {
        assert_eq!(merged.root_of(id, sim.now_ms()), Some(expected_root));
    }

    // Churn: remove a node and add a replacement; stale state expires and reconverges.
    let removed = ids[2];
    assert!(sim.remove_node(&removed));
    let replacement = sim.add_node(key(60), NatType::Open).unwrap();
    sim.set_link(ids[1], replacement, metric).unwrap();
    sim.set_link(replacement, ids[3], metric).unwrap();
    for _ in 0..12 {
        let _ = sim.tick().unwrap();
    }
    let active_ids = sim.node_ids();
    let merged = sim.merged_state().unwrap();
    assert!(!active_ids.contains(&removed));
    assert!(merged.edge(&removed, sim.now_ms()).is_none());
    assert!(merged.is_spanning_tree(&active_ids, sim.now_ms()));
    let mut churn_root = active_ids[0];
    for id in &active_ids[1..] {
        if *id < churn_root {
            churn_root = *id;
        }
    }
    for id in &active_ids {
        assert_eq!(merged.root_of(id, sim.now_ms()), Some(churn_root));
    }

    // Partition: split the ring into two components, converge separately, then heal.
    let mut partitioned = MeshSimulation::new(400, 100).unwrap();
    let mut part_ids = Vec::new();
    for seed in 70..74_u8 {
        part_ids.push(partitioned.add_node(key(seed), NatType::Open).unwrap());
    }
    partitioned
        .set_link(part_ids[0], part_ids[1], metric)
        .unwrap();
    partitioned
        .set_link(part_ids[1], part_ids[2], metric)
        .unwrap();
    partitioned
        .set_link(part_ids[2], part_ids[3], metric)
        .unwrap();
    partitioned
        .set_link(part_ids[3], part_ids[0], metric)
        .unwrap();
    for _ in 0..8 {
        let _ = partitioned.tick().unwrap();
    }
    // Cut edges crossing {0,1} and {2,3}.
    partitioned.remove_link(&part_ids[1], &part_ids[2]);
    partitioned.remove_link(&part_ids[3], &part_ids[0]);
    for _ in 0..10 {
        let _ = partitioned.tick().unwrap();
    }
    let split = partitioned.merged_state().unwrap();
    let now = partitioned.now_ms();
    let left_root = part_ids[0].min(part_ids[1]);
    let right_root = part_ids[2].min(part_ids[3]);
    assert_eq!(split.root_of(&part_ids[0], now), Some(left_root));
    assert_eq!(split.root_of(&part_ids[1], now), Some(left_root));
    assert_eq!(split.root_of(&part_ids[2], now), Some(right_root));
    assert_eq!(split.root_of(&part_ids[3], now), Some(right_root));
    // Heal links and reconverge to one global root.
    partitioned
        .set_link(part_ids[1], part_ids[2], metric)
        .unwrap();
    partitioned
        .set_link(part_ids[3], part_ids[0], metric)
        .unwrap();
    for _ in 0..12 {
        let _ = partitioned.tick().unwrap();
    }
    let merged = partitioned.merged_state().unwrap();
    let mut global_root = part_ids[0];
    for id in &part_ids[1..] {
        if *id < global_root {
            global_root = *id;
        }
    }
    assert!(merged.is_spanning_tree(&part_ids, partitioned.now_ms()));
    for id in &part_ids {
        assert_eq!(merged.root_of(id, partitioned.now_ms()), Some(global_root));
    }
}
