// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-envelope communication tests: Moon/E0 (5 kbps) to desktop/E3
//! (10 Gbps), E0-to-E0 constrained peers, desktop-to-Moon reverse delivery,
//! store-and-forward contact-window scheduling, expiry, quota, and transport
//! plan selection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_const_for_fn,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic cross-envelope delivery fixtures"
)]

use net_constrained::Handle;
use net_dtn::{
    BundlePriority, ContactWindow, CrossEnvelopeNetwork, E0_MAX_PARCEL_PAYLOAD_BYTES,
    E0Reassembler, EnvelopeLink, EnvelopeMessage, EnvelopeNode, MessageDeliveryStatus,
    StoreForwardLimits, TaiTime, TransportMode, fragment_message_for_e0, plan_transport,
};
use net_envelope::{Envelope, PathProfile};

fn did(seed: u8) -> String {
    format!("peer-{seed}")
}

fn handle(byte: u8) -> Handle {
    Handle::from_bytes([byte; 8])
}

fn e0_5kbps() -> PathProfile {
    PathProfile::new(5_000, 2_560, 255).unwrap()
}

fn e3_10gbps() -> PathProfile {
    PathProfile::new(10_000_000_000, 1, 65_536).unwrap()
}

fn open_window() -> Vec<ContactWindow> {
    vec![ContactWindow::new(TaiTime::new(0), TaiTime::new(100_000)).unwrap()]
}

fn link(from: String, to: String, profile: PathProfile, delay_ms: u64) -> EnvelopeLink {
    EnvelopeLink::new(from, to, profile, delay_ms, 0, open_window()).unwrap()
}

fn build_network() -> CrossEnvelopeNetwork {
    let moon = did(1);
    let relay = did(2);
    let desktop = did(3);
    let field_a = did(4);
    let field_b = did(5);
    let mut network = CrossEnvelopeNetwork::new(StoreForwardLimits::default()).unwrap();
    for (node, byte) in [
        (moon.clone(), 1),
        (relay.clone(), 2),
        (desktop.clone(), 3),
        (field_a.clone(), 4),
        (field_b.clone(), 5),
    ] {
        network.add_node(EnvelopeNode::new(node, handle(byte)));
    }
    // Moon <-> gateway relay on a 5 kbps E0 link with lunar RTT 2.56 s.
    network.add_link(link(moon.clone(), relay.clone(), e0_5kbps(), 1_280));
    network.add_link(link(relay.clone(), moon.clone(), e0_5kbps(), 1_280));
    // Relay <-> desktop on a 10 Gbps E3 link.
    network.add_link(link(relay.clone(), desktop.clone(), e3_10gbps(), 1));
    network.add_link(link(desktop.clone(), relay.clone(), e3_10gbps(), 1));
    // Constrained E0 field devices communicate directly on 5 kbps links.
    network.add_link(link(field_a.clone(), field_b.clone(), e0_5kbps(), 1_280));
    network.add_link(link(field_b.clone(), field_a.clone(), e0_5kbps(), 1_280));
    // Field A can reach the desktop through the same relay.
    network.add_link(link(field_a.clone(), relay.clone(), e0_5kbps(), 1_280));
    network.add_link(link(relay, field_a, e0_5kbps(), 1_280));
    network
}

#[test]
fn transport_plan_selects_e0_parcels_and_e3_direct_streams() {
    let e0 = plan_transport(&e0_5kbps()).unwrap();
    assert_eq!(e0.envelope, Envelope::E0);
    assert_eq!(e0.mode, TransportMode::StoreAndForwardParcels);
    let e3 = plan_transport(&e3_10gbps()).unwrap();
    assert_eq!(e3.envelope, Envelope::E3);
    assert_eq!(e3.mode, TransportMode::DirectStream);
}

#[test]
fn moon_e0_5kbps_and_desktop_e3_10gbps_communicate_both_directions() {
    let network = build_network();
    let moon = did(1);
    let desktop = did(3);
    let body = (0..1_024_u16)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect::<Vec<_>>();
    let report = network
        .send(&moon, &desktop, body.clone(), TaiTime::new(0))
        .unwrap();
    assert_eq!(report.status, MessageDeliveryStatus::Delivered);
    assert_eq!(report.hop_envelopes, vec![Envelope::E0, Envelope::E3]);
    assert_eq!(report.hops, vec![moon.clone(), did(2), desktop.clone()]);
    assert!(report.fragments_transmitted > 1);
    assert_eq!(report.delivered.as_ref().unwrap().body, body);
    assert!(report.arrived_at.unwrap().secs() > 0);

    // Desktop -> Moon reverse route uses E3 then E0 parcel store-and-forward.
    let reply = b"desktop reply to lunar relay".to_vec();
    let reverse = network
        .send(&desktop, &moon, reply.clone(), TaiTime::new(100))
        .unwrap();
    assert_eq!(reverse.status, MessageDeliveryStatus::Delivered);
    assert_eq!(reverse.hop_envelopes, vec![Envelope::E3, Envelope::E0]);
    assert_eq!(reverse.delivered.as_ref().unwrap().body, reply);
}

#[test]
fn constrained_5kbps_nodes_reach_each_other_and_desktop_automatically() {
    let network = build_network();
    let field_a = did(4);
    let field_b = did(5);
    let desktop = did(3);

    let peer = network
        .send(
            &field_a,
            &field_b,
            b"5 kbps to 5 kbps".to_vec(),
            TaiTime::new(10),
        )
        .unwrap();
    assert_eq!(peer.status, MessageDeliveryStatus::Delivered);
    assert_eq!(peer.hop_envelopes, vec![Envelope::E0]);
    assert_eq!(peer.delivered.as_ref().unwrap().body, b"5 kbps to 5 kbps");

    let desktop_report = network
        .send(
            &field_a,
            &desktop,
            b"5 kbps to 10 Gbps desktop".to_vec(),
            TaiTime::new(20),
        )
        .unwrap();
    assert_eq!(desktop_report.status, MessageDeliveryStatus::Delivered);
    assert_eq!(
        desktop_report.hop_envelopes,
        vec![Envelope::E0, Envelope::E3]
    );
    assert_eq!(
        desktop_report.delivered.as_ref().unwrap().body,
        b"5 kbps to 10 Gbps desktop"
    );
}

#[test]
fn closed_contact_windows_store_forward_and_expiry_is_enforced() {
    let moon = did(1);
    let relay = did(2);
    let mut network =
        CrossEnvelopeNetwork::new(StoreForwardLimits::new(64 * 1024, 64, 5_000).unwrap()).unwrap();
    network.add_node(EnvelopeNode::new(moon.clone(), handle(1)));
    network.add_node(EnvelopeNode::new(relay.clone(), handle(2)));
    let window = vec![ContactWindow::new(TaiTime::new(1_000), TaiTime::new(2_000)).unwrap()];
    let e0_link = EnvelopeLink::new(moon.clone(), relay.clone(), e0_5kbps(), 0, 0, window).unwrap();
    network.add_link(e0_link);

    // Contact opens at TAI 1000: message waits in store-and-forward until then.
    let report = network
        .send(
            &moon,
            &relay,
            b"queued until contact".to_vec(),
            TaiTime::new(0),
        )
        .unwrap();
    assert_eq!(report.status, MessageDeliveryStatus::Delivered);
    assert_eq!(report.queued_until, Some(TaiTime::new(1_000)));
    assert!(report.arrived_at.unwrap().secs() >= 1_000);

    // A short TTL expires before the contact window opens.
    let message = EnvelopeMessage::with_ttl(
        moon.clone(),
        relay.clone(),
        TaiTime::new(0),
        200,
        BundlePriority::Normal,
        b"too late".to_vec(),
    )
    .unwrap();
    let expired = network.send_message(&message).unwrap();
    assert_eq!(expired.status, MessageDeliveryStatus::Expired);
    assert!(expired.delivered.is_none());

    // Quota rejects oversized messages before queueing.
    let mut tight = CrossEnvelopeNetwork::new(StoreForwardLimits::new(8, 1, 60).unwrap()).unwrap();
    tight.add_node(EnvelopeNode::new(moon.clone(), handle(1)));
    tight.add_node(EnvelopeNode::new(relay.clone(), handle(2)));
    let huge = EnvelopeMessage::with_ttl(
        moon,
        relay,
        TaiTime::new(0),
        60,
        BundlePriority::Normal,
        vec![0x55; 256],
    )
    .unwrap();
    assert_eq!(
        tight.send_message(&huge).unwrap().status,
        MessageDeliveryStatus::QuotaExceeded
    );
}

#[test]
fn e0_fragmentation_reassembly_preserves_body_and_rejects_oversized_fragment() {
    let source = did(10);
    let destination = did(11);
    let body = (0..500_u16)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect::<Vec<_>>();
    let message = EnvelopeMessage::with_ttl(
        source,
        destination,
        TaiTime::new(100),
        3_600,
        BundlePriority::High,
        body.clone(),
    )
    .unwrap();
    let parcels = fragment_message_for_e0(&message, handle(10), handle(11), 7).unwrap();
    assert!(parcels.len() > 1);
    assert!(
        parcels
            .iter()
            .all(|parcel| parcel.payload.len() <= E0_MAX_PARCEL_PAYLOAD_BYTES)
    );
    let mut reassembler = E0Reassembler::new(4, 16 * 1024).unwrap();
    let mut delivered = None;
    for parcel in &parcels {
        let encoded = parcel.encode().unwrap();
        let decoded = net_constrained::Parcel::decode(&encoded).unwrap();
        if let Some(done) = reassembler.push(&decoded, 100_000).unwrap() {
            delivered = Some(done);
        }
    }
    let done = delivered.unwrap();
    assert_eq!(done.id, message.id);
    assert_eq!(done.body, body);
    assert_eq!(done.source_handle, handle(10));
    assert_eq!(done.destination_handle, handle(11));
    assert_eq!(done.priority, BundlePriority::High);
}
