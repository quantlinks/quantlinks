// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Wave-3 radio resource transfer: sealed Link frames complete offer/chunk/ack
//! over authenticated mesh radio framing.
#![allow(
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "radio resource tests assert deterministic mesh link transfer fixtures"
)]

use net_crypto::identity_from_seed;
use net_mesh::{EndpointId, InterfaceId, LINK_PROTOCOL_VERSION, PacketKind};
use net_resource::ResourceFrame;
use node_daemon::mesh::{
    MeshInterface, MeshInterfaceKind, MeshInterfaceRegistry, MeshInterfaceRole, MeshRuntime,
    announcement_packet, decode_mesh_radio_frame, encode_mesh_radio_frame,
};
use node_daemon::mesh_link::{LinkEvent, MeshLinkRuntime};
use node_daemon::resource::ResourceRuntime;

fn radio_registry() -> MeshInterfaceRegistry {
    let mut registry = MeshInterfaceRegistry::new();
    registry
        .register(MeshInterface {
            id: InterfaceId(1),
            name: String::from("rnode0"),
            kind: MeshInterfaceKind::Rnode,
            role: MeshInterfaceRole::Relay,
            enabled: true,
            mtu: 255,
        })
        .unwrap();
    registry
}

fn endpoint(identity: &net_crypto::SignatureKeyPair) -> EndpointId {
    EndpointId::from_public_key(identity.public_key().as_bytes()).unwrap()
}

fn pump_mesh(
    from_mesh: &mut MeshRuntime,
    to_mesh: &mut MeshRuntime,
    now_ms: u64,
) -> Vec<node_daemon::mesh::MeshDispatch> {
    let mut delivered = Vec::new();
    for transmission in from_mesh.drain_outbound() {
        delivered.push(
            to_mesh
                .ingest_radio_frame(&transmission.bytes, now_ms)
                .unwrap(),
        );
        for forwarded in to_mesh.drain_outbound() {
            drop(from_mesh.ingest_radio_frame(&forwarded.bytes, now_ms));
        }
    }
    delivered
}

fn handshake(
    initiator_id: &net_crypto::SignatureKeyPair,
    responder_id: &net_crypto::SignatureKeyPair,
    initiator_mesh: &mut MeshRuntime,
    responder_mesh: &mut MeshRuntime,
    initiator_links: &mut MeshLinkRuntime,
    responder_links: &mut MeshLinkRuntime,
    now_ms: u64,
) {
    let initiator_ep = endpoint(initiator_id);
    let responder_ep = endpoint(responder_id);
    let chunks = initiator_links
        .initiate(initiator_id, responder_ep)
        .unwrap();
    for chunk in chunks {
        initiator_mesh
            .originate_link(responder_ep, chunk, now_ms)
            .unwrap();
    }
    for dispatch in pump_mesh(initiator_mesh, responder_mesh, now_ms) {
        for packet in dispatch.delivered {
            if packet.kind != PacketKind::Link {
                continue;
            }
            if let LinkEvent::HandshakeReply {
                chunks: reply_chunks,
                ..
            } = responder_links
                .handle_inbound(initiator_ep, &packet.payload, responder_id)
                .unwrap()
            {
                for chunk in reply_chunks {
                    responder_mesh
                        .originate_link(initiator_ep, chunk, now_ms)
                        .unwrap();
                }
            }
        }
    }
    for dispatch in pump_mesh(responder_mesh, initiator_mesh, now_ms) {
        for packet in dispatch.delivered {
            if packet.kind != PacketKind::Link {
                continue;
            }
            let _event = initiator_links
                .handle_inbound(responder_ep, &packet.payload, initiator_id)
                .unwrap();
        }
    }
    assert!(initiator_links.has_session(responder_ep));
    assert!(responder_links.has_session(initiator_ep));
}

fn send_resources(
    from_resources: &mut ResourceRuntime,
    from_links: &mut MeshLinkRuntime,
    from_mesh: &mut MeshRuntime,
    now_ms: u64,
) {
    for outbound in from_resources.drain_outbound() {
        let payload = outbound.frame.encode().unwrap();
        let sealed = from_links.seal(outbound.destination, &payload).unwrap();
        from_mesh
            .originate_link(outbound.destination, sealed, now_ms)
            .unwrap();
    }
}

fn receive_resources(
    dispatch: node_daemon::mesh::MeshDispatch,
    local_id: &net_crypto::SignatureKeyPair,
    links: &mut MeshLinkRuntime,
    resources: &mut ResourceRuntime,
) {
    for packet in dispatch.delivered {
        if packet.kind != PacketKind::Link
            || packet.payload.first().copied() != Some(LINK_PROTOCOL_VERSION)
        {
            continue;
        }
        if let LinkEvent::Data { remote, payload } = links
            .handle_inbound(packet.source, &packet.payload, local_id)
            .unwrap()
        {
            let frame = ResourceFrame::decode(&payload).unwrap();
            resources.handle_frame(remote, frame).unwrap();
        }
    }
}

#[test]
fn radio_resource_offer_chunk_ack_complete_over_link_frames() {
    let alice_id = identity_from_seed(&[71_u8; 32]).unwrap();
    let bob_id = identity_from_seed(&[72_u8; 32]).unwrap();
    let alice_ep = endpoint(&alice_id);
    let bob_ep = endpoint(&bob_id);
    let mut alice_mesh = MeshRuntime::with_local_endpoint(alice_ep, radio_registry()).unwrap();
    let mut bob_mesh = MeshRuntime::with_local_endpoint(bob_ep, radio_registry()).unwrap();
    let mut alice_links = MeshLinkRuntime::new();
    let mut bob_links = MeshLinkRuntime::new();
    let mut alice_resources = ResourceRuntime::open(None).unwrap();
    let mut bob_resources = ResourceRuntime::open(None).unwrap();

    alice_mesh.originate_announce(vec![1, 0]).unwrap();
    for dispatch in pump_mesh(&mut alice_mesh, &mut bob_mesh, 100) {
        assert!(
            dispatch
                .delivered
                .iter()
                .any(|packet| packet.kind == PacketKind::Announce)
        );
    }
    bob_mesh.originate_announce(vec![1, 0]).unwrap();
    drop(pump_mesh(&mut bob_mesh, &mut alice_mesh, 110));

    let (initiator_id, responder_id, initiator_is_alice) = if alice_ep < bob_ep {
        (&alice_id, &bob_id, true)
    } else {
        (&bob_id, &alice_id, false)
    };
    if initiator_is_alice {
        handshake(
            initiator_id,
            responder_id,
            &mut alice_mesh,
            &mut bob_mesh,
            &mut alice_links,
            &mut bob_links,
            120,
        );
    } else {
        handshake(
            initiator_id,
            responder_id,
            &mut bob_mesh,
            &mut alice_mesh,
            &mut bob_links,
            &mut alice_links,
            120,
        );
    }

    let content = b"wave3 radio resource payload".to_vec();
    let resource_id = alice_resources
        .start_outgoing(bob_ep, content.clone())
        .unwrap();

    for step in 0..32_u64 {
        let now_ms = 200 + step;
        send_resources(
            &mut alice_resources,
            &mut alice_links,
            &mut alice_mesh,
            now_ms,
        );
        for dispatch in pump_mesh(&mut alice_mesh, &mut bob_mesh, now_ms) {
            for packet in &dispatch.delivered {
                if packet.kind == PacketKind::Link {
                    assert_eq!(packet.payload.first().copied(), Some(LINK_PROTOCOL_VERSION));
                }
            }
            receive_resources(dispatch, &bob_id, &mut bob_links, &mut bob_resources);
        }
        if bob_resources
            .statuses()
            .iter()
            .any(|row| row.state == "pending")
        {
            bob_resources.accept_offer(&resource_id).unwrap();
        }
        send_resources(&mut bob_resources, &mut bob_links, &mut bob_mesh, now_ms);
        for dispatch in pump_mesh(&mut bob_mesh, &mut alice_mesh, now_ms) {
            receive_resources(dispatch, &alice_id, &mut alice_links, &mut alice_resources);
        }
        let bob_done = bob_resources.completed_payload(&resource_id) == Some(content.as_slice());
        let alice_done = alice_resources
            .statuses()
            .iter()
            .any(|row| row.resource_id == resource_id && row.state == "complete");
        if bob_done && alice_done {
            break;
        }
    }

    assert_eq!(
        bob_resources.completed_payload(&resource_id).unwrap(),
        content.as_slice()
    );
    assert!(
        alice_resources
            .statuses()
            .iter()
            .any(|row| row.resource_id == resource_id && row.state == "complete")
    );

    let announce = announcement_packet(alice_ep, 99, vec![1]).unwrap();
    let frame = encode_mesh_radio_frame(alice_ep, &announce).unwrap();
    let (sender, _) = decode_mesh_radio_frame(&frame).unwrap();
    assert_eq!(sender, alice_ep);
}
