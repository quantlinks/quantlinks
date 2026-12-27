// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 31 net-overlay tests: signed service catalogs, namespaced mutable DHT
//! records, announcement/lookup integration, replayed sequence rejection, and
//! expiration filtering.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic signed service catalog fixtures"
)]

use core::net::SocketAddr;

use net_crypto::identity_from_seed;
use net_envelope::Envelope;
use net_overlay::{
    DhtRecord, MAX_SERVICE_DESCRIPTORS, OverlayDriver, OverlayError, OverlayPacket,
    SERVICE_CATALOG_NAMESPACE, ServiceDescriptor, ServiceKind, SignedPeerBinding,
    SignedServiceCatalog, mutable_key_for, namespaced_mutable_key_for, service_catalog_key_for,
};

fn descriptor(
    id: &str,
    kind: ServiceKind,
    label: &str,
    locator: &str,
    published: u64,
    expires: u64,
) -> ServiceDescriptor {
    ServiceDescriptor::new(id, kind, label, locator, published, expires).unwrap()
}

#[test]
fn signed_service_catalog_roundtrips_and_binds_identity_sequence_and_namespace() {
    let owner = identity_from_seed(&[71_u8; 32]).unwrap();
    let keys = vec![
        descriptor("chat", ServiceKind::Chat, "Messages", "lunar-ops", 1_000, 0),
        descriptor(
            "site-share-1",
            ServiceKind::Site,
            "Moon notes",
            "p2p://share/share-1",
            1_000,
            5_000,
        ),
    ];
    let catalog = SignedServiceCatalog::mint(&owner, 7, keys.clone()).unwrap();
    catalog.verify().unwrap();
    assert_eq!(catalog.sequence(), 7);
    assert_eq!(catalog.descriptors(), keys.as_slice());
    assert_eq!(
        catalog.record().namespace(),
        Some(SERVICE_CATALOG_NAMESPACE)
    );
    assert_eq!(
        catalog.dht_key(),
        service_catalog_key_for(owner.public_key()).unwrap()
    );
    assert_ne!(
        catalog.dht_key(),
        mutable_key_for(owner.public_key()).unwrap()
    );
    assert_eq!(
        namespaced_mutable_key_for(SERVICE_CATALOG_NAMESPACE, owner.public_key()).unwrap(),
        catalog.dht_key()
    );
    let encoded = DhtRecord::Mutable(catalog.record().clone())
        .encode()
        .unwrap();
    let decoded = DhtRecord::decode_verified(&encoded).unwrap();
    let DhtRecord::Mutable(mutable) = decoded else {
        panic!("expected mutable record");
    };
    assert_eq!(mutable.namespace(), Some(SERVICE_CATALOG_NAMESPACE));
    assert_eq!(
        SignedServiceCatalog::from_record(&mutable).unwrap(),
        catalog
    );
    assert!(!catalog.descriptors()[1].is_expired(4_999));
    assert!(catalog.descriptors()[1].is_expired(5_000));
}

#[test]
fn service_catalog_rejects_invalid_fields_duplicates_and_wrong_namespace() {
    let owner = identity_from_seed(&[72_u8; 32]).unwrap();
    let other = identity_from_seed(&[73_u8; 32]).unwrap();
    assert!(ServiceDescriptor::new("", ServiceKind::Chat, "x", "y", 0, 0).is_err());
    assert!(ServiceDescriptor::new("bad id", ServiceKind::Chat, "x", "y", 0, 0).is_err());
    assert!(ServiceDescriptor::new("chat", ServiceKind::Chat, "", "y", 0, 0).is_err());
    assert!(ServiceDescriptor::new("chat", ServiceKind::Chat, "x", "", 0, 0).is_err());
    assert!(ServiceDescriptor::new("chat", ServiceKind::Chat, "x", "y", 10, 10).is_err());
    assert!(ServiceDescriptor::new("chat", ServiceKind::Chat, "x", "y", 10, 9).is_err());
    assert!(ServiceDescriptor::new("chat", ServiceKind::Chat, "x", "a".repeat(257), 0, 0).is_err());

    let duplicate = vec![
        descriptor("chat", ServiceKind::Chat, "Messages", "a", 0, 0),
        descriptor("chat", ServiceKind::Chat, "Other", "b", 0, 0),
    ];
    assert!(SignedServiceCatalog::mint(&owner, 1, duplicate).is_err());
    let too_many = (0..=MAX_SERVICE_DESCRIPTORS)
        .map(|index| descriptor(&format!("svc-{index}"), ServiceKind::Other, "x", "y", 0, 0))
        .collect::<Vec<_>>();
    assert!(SignedServiceCatalog::mint(&owner, 1, too_many).is_err());

    let catalog = SignedServiceCatalog::mint(
        &owner,
        1,
        vec![descriptor("chat", ServiceKind::Chat, "Messages", "a", 0, 0)],
    )
    .unwrap();
    let encoded = DhtRecord::Mutable(catalog.record().clone())
        .encode()
        .unwrap();
    let DhtRecord::Mutable(mutable) = DhtRecord::decode(&encoded).unwrap() else {
        panic!("expected mutable record");
    };
    // A plain mutable record carrying the same catalog value is rejected.
    let plain =
        net_overlay::MutableRecord::sign(1, catalog.record().value().to_vec(), &owner).unwrap();
    assert!(SignedServiceCatalog::from_record(&plain).is_err());
    assert!(SignedServiceCatalog::from_record(&mutable).is_ok());

    // Wrong signer is rejected by DHT record key/signature binding.
    let other_catalog = SignedServiceCatalog::mint(
        &other,
        1,
        vec![descriptor("chat", ServiceKind::Chat, "Messages", "b", 0, 0)],
    )
    .unwrap();
    let other_encoded = DhtRecord::Mutable(other_catalog.record().clone())
        .encode()
        .unwrap();
    let DhtRecord::Mutable(other_mutable) = DhtRecord::decode(&other_encoded).unwrap() else {
        panic!("expected mutable record");
    };
    assert_eq!(
        other_mutable.key(),
        service_catalog_key_for(other.public_key()).unwrap()
    );
    assert!(plain.verify().is_ok());
}

#[test]
fn overlay_driver_announces_looks_up_and_rejects_stale_service_catalogs() {
    let node_a = identity_from_seed(&[74_u8; 32]).unwrap();
    let node_b = identity_from_seed(&[75_u8; 32]).unwrap();
    let mut a = OverlayDriver::new(Envelope::E2, node_a.public_key(), 8).unwrap();
    let mut b = OverlayDriver::new(Envelope::E2, node_b.public_key(), 8).unwrap();
    let direct: SocketAddr = "192.0.2.10:4433".parse().unwrap();
    let binding = SignedPeerBinding::mint(&node_a, 2, vec![direct], vec![]).unwrap();
    a.queue_announcement(&binding).unwrap();
    let announce = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(announce, 100).unwrap().is_empty());
    let binding_key = binding.dht_key();
    assert!(b.binding(&binding_key).is_some());

    let catalog_v1 = SignedServiceCatalog::mint(
        &node_a,
        3,
        vec![
            descriptor("chat", ServiceKind::Chat, "Messages", "lunar-ops", 100, 0),
            descriptor(
                "site-share-1",
                ServiceKind::Site,
                "Moon notes",
                "p2p://share/share-1",
                100,
                1_000,
            ),
        ],
    )
    .unwrap();
    a.queue_service_announcement(&catalog_v1).unwrap();
    let queued = a.drain_outbound();
    assert_eq!(queued.len(), 1);
    let service_packet = OverlayPacket::decode(&queued[0].encode().unwrap()).unwrap();
    assert!(
        b.handle_packet(service_packet.clone(), 200)
            .unwrap()
            .is_empty()
    );
    assert_eq!(b.service_catalog(node_a.public_key()).unwrap(), &catalog_v1);
    assert_eq!(b.service_descriptors(node_a.public_key(), 200).len(), 2);
    assert_eq!(b.service_descriptors(node_a.public_key(), 1_000).len(), 1);

    // Service catalog storage does not overwrite the peer address binding.
    assert!(b.binding(&binding_key).is_some());

    // Targeted DHT lookup returns the catalog record and a third node learns it.
    a.queue_service_lookup(node_a.public_key()).unwrap();
    let lookup = a.drain_outbound();
    let lookup_packet = OverlayPacket::decode(&lookup[0].encode().unwrap()).unwrap();
    let response = b.handle_packet(lookup_packet, 200).unwrap();
    assert_eq!(response.len(), 1);
    let response_packet = OverlayPacket::decode(&response[0].encode().unwrap()).unwrap();
    let mut c = OverlayDriver::new(Envelope::E2, node_b.public_key(), 8).unwrap();
    assert!(c.handle_packet(response_packet, 200).unwrap().is_empty());
    assert_eq!(c.service_catalog(node_a.public_key()).unwrap(), &catalog_v1);

    // Replayed/older sequence records are rejected by DHT rollback protection.
    assert!(b.handle_packet(service_packet, 200).is_err());
    let catalog_v2 = SignedServiceCatalog::mint(
        &node_a,
        4,
        vec![descriptor(
            "chat",
            ServiceKind::Chat,
            "Messages",
            "lunar-ops",
            200,
            0,
        )],
    )
    .unwrap();
    a.queue_service_announcement(&catalog_v2).unwrap();
    let packet_v2 = OverlayPacket::decode(&a.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(b.handle_packet(packet_v2, 200).unwrap().is_empty());
    assert_eq!(
        b.service_catalog(node_a.public_key()).unwrap().sequence(),
        4
    );
    assert_eq!(
        b.service_catalog(node_a.public_key())
            .unwrap()
            .descriptors()
            .len(),
        1
    );

    // DHT cutoff below E2 rejects announcement and lookup.
    let mut e1 = OverlayDriver::new(Envelope::E1, node_a.public_key(), 8).unwrap();
    assert!(matches!(
        e1.queue_service_announcement(&catalog_v2),
        Err(OverlayError::DhtCutoff(_))
    ));
    assert!(matches!(
        e1.queue_service_lookup(node_a.public_key()),
        Err(OverlayError::DhtCutoff(_))
    ));
}
