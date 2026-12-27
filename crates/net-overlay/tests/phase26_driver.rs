// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 overlay driver tests: encoded RPC roundtrips and live DHT put/get,
//! announce/unannounce, mesh beacon, garlic cell, and revocation-gossip flows
//! over injected packet transport state.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic encoded overlay RPC fixtures"
)]

extern crate alloc;

use alloc::vec;
use core::net::SocketAddr;

use net_auth::RevocationBundle;
use net_crypto::SignatureKeyPair;
use net_crypto::identity::identity_from_seed;
use net_envelope::Envelope;
use net_overlay::{
    DhtRecord, MeshNodeId, MutableRecord, OverlayDriver, OverlayError, OverlayPacket,
    SignedMeshBeacon, SignedPeerBinding, TreeEdge, TunnelCell, TunnelCommand,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

#[test]
fn overlay_packet_codec_roundtrips_and_rejects_malformed_bytes() {
    let key = net_overlay::DhtKey::from_bytes([7; 48]);
    let packets = vec![
        OverlayPacket::Ping(9),
        OverlayPacket::Pong(9),
        OverlayPacket::DhtPut(vec![1, 2, 3]),
        OverlayPacket::DhtGet(key),
        OverlayPacket::DhtValue {
            key,
            record: Some(vec![4, 5]),
        },
        OverlayPacket::DhtValue { key, record: None },
        OverlayPacket::Announce(vec![6, 7]),
        OverlayPacket::Unannounce(vec![11, 13]),
        OverlayPacket::MeshBeacon(vec![8, 9]),
        OverlayPacket::TunnelCell(vec![10, 11]),
        OverlayPacket::Revocation(vec![12, 13]),
    ];
    for packet in packets {
        let encoded = packet.encode().unwrap();
        assert_eq!(OverlayPacket::decode(&encoded).unwrap(), packet);
    }
    assert!(OverlayPacket::decode(&[]).is_err());
    assert!(OverlayPacket::decode(&[255, 0, 0]).is_err());
    assert!(OverlayPacket::decode(&[4, 0, 1]).is_err());
}

#[test]
fn overlay_driver_enforces_cutoffs_and_live_dht_flows() {
    let node_a = key(1);
    let node_b = key(2);
    let mut e0 = OverlayDriver::new(Envelope::E0, node_a.public_key(), 8).unwrap();
    let mut e1 = OverlayDriver::new(Envelope::E1, node_a.public_key(), 8).unwrap();
    assert!(e0.dht().is_none());
    assert!(matches!(
        e0.queue_dht_get(net_overlay::DhtKey::from_bytes([1; 48])),
        Err(OverlayError::DhtCutoff(_))
    ));
    assert!(matches!(
        e0.queue_tunnel_cell(&TunnelCell {
            circuit_id: 1,
            sequence: 1,
            command: TunnelCommand::Data,
            payload: vec![1],
        }),
        Err(OverlayError::PolicyRejected(_))
    ));
    assert!(matches!(
        e1.queue_dht_get(net_overlay::DhtKey::from_bytes([1; 48])),
        Err(OverlayError::DhtCutoff(_))
    ));

    let mut a = OverlayDriver::new(Envelope::E2, node_a.public_key(), 8).unwrap();
    let mut b = OverlayDriver::new(Envelope::E2, node_b.public_key(), 8).unwrap();
    let ping_nonce = u64::from(std::process::id());
    a.queue_ping(ping_nonce);
    let ping = a.drain_outbound().remove(0);
    assert_eq!(
        b.handle_packet(ping, 100).unwrap(),
        vec![OverlayPacket::Pong(ping_nonce)]
    );

    let mutable = MutableRecord::sign(1, b"value-1".to_vec(), &node_a).unwrap();
    let record = DhtRecord::Mutable(mutable.clone());
    a.queue_dht_put(&record).unwrap();
    let put_packet = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    let responses = b.handle_packet(put_packet, 100).unwrap();
    assert_eq!(responses.len(), 1);
    assert_eq!(b.dht().unwrap().get_record(&mutable.key()), Some(&record));
    let response = OverlayPacket::decode(&responses[0].encode().unwrap()).unwrap();
    let _handled = a.handle_packet(response, 100).unwrap();
    assert_eq!(a.dht().unwrap().get_record(&mutable.key()), Some(&record));

    a.queue_dht_get(mutable.key()).unwrap();
    let get_packet = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    let response = b.handle_packet(get_packet, 100).unwrap();
    assert_eq!(response.len(), 1);
    assert!(matches!(
        &response[0],
        OverlayPacket::DhtValue { key, record: Some(_) } if *key == mutable.key()
    ));

    let direct = SocketAddr::from(([192, 0, 2, 1], 9_443));
    let relay = SocketAddr::from(([192, 0, 2, 2], 443));
    let binding = SignedPeerBinding::mint(&node_a, 2, vec![direct], vec![relay]).unwrap();
    a.queue_announcement(&binding).unwrap();
    let announce = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(announce, 100).unwrap().is_empty());
    assert_eq!(
        b.binding(&binding.dht_key()).unwrap().identity(),
        binding.identity()
    );
    a.queue_unannounce(&node_a, 3).unwrap();
    let unannounce = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(unannounce, 100).unwrap().is_empty());
    assert!(b.binding(&binding.dht_key()).is_none());

    let binding_again = SignedPeerBinding::mint(&node_a, 4, vec![direct], vec![relay]).unwrap();
    a.queue_announcement(&binding_again).unwrap();
    let announce_again = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(announce_again, 100).unwrap().is_empty());
    assert!(b.binding(&binding_again.dht_key()).is_some());
    let unsigned = OverlayPacket::Unannounce(binding_again.dht_key().as_bytes().to_vec());
    assert!(b.handle_packet(unsigned, 100).is_err());
    assert!(b.binding(&binding_again.dht_key()).is_some());
}

#[test]
fn overlay_driver_streams_mesh_beacons_tunnel_cells_and_revocations() {
    let node_a = key(3);
    let node_b = key(4);
    let mut a = OverlayDriver::new(Envelope::E2, node_a.public_key(), 8).unwrap();
    let mut b = OverlayDriver::new(Envelope::E2, node_b.public_key(), 8).unwrap();
    let origin = MeshNodeId::from_verifying_key(node_a.public_key()).unwrap();
    let edge = TreeEdge {
        node: origin,
        parent: None,
        root: origin,
        hops: 0,
        cost: 0,
        generation: 1,
        updated_ms: 100,
        expires_ms: 1_000,
    };
    let beacon = SignedMeshBeacon::sign(&node_a, edge, vec![]).unwrap();
    let decoded_beacon = SignedMeshBeacon::decode(&beacon.encode().unwrap()).unwrap();
    assert_eq!(decoded_beacon, beacon);
    a.queue_mesh_beacon(&beacon).unwrap();
    let beacon_packet = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(beacon_packet, 200).unwrap().is_empty());
    assert!(b.mesh().edge(&origin, 200).is_some());
    assert!(b.mesh().edge(&origin, 2_000).is_none());

    let cell = TunnelCell {
        circuit_id: 77,
        sequence: 1,
        command: TunnelCommand::Data,
        payload: vec![0xAA; 32],
    };
    a.queue_tunnel_cell(&cell).unwrap();
    let cell_packet = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(cell_packet, 200).unwrap().is_empty());
    assert_eq!(b.received_cells(), &[cell]);

    let bundle = RevocationBundle::issue(&node_a, 1, 100, Vec::new()).unwrap();
    a.queue_revocation(&bundle).unwrap();
    let revocation_packet =
        OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(revocation_packet, 200).unwrap().is_empty());
    assert_eq!(b.revocations().len(), 1);

    let mut tampered = beacon.encode().unwrap();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0x5A;
    }
    assert!(SignedMeshBeacon::decode(&tampered).is_err());
}
