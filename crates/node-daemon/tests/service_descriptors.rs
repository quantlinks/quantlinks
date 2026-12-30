// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed service descriptor tests: local catalog generation, announcement
//! record verification, stale sequence rejection, contact-profile projection,
//! expiry filtering, and durable learned-catalog persistence.
#![allow(
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon service descriptor fixtures"
)]

use core::sync::atomic::{AtomicU64, Ordering};

use net_api::{GetWorkspaceRequest, MutateContactRequest, MutateWorkspaceExtrasRequest};
use net_config::ConfigDocument;
use net_crypto::identity_from_seed;
use net_envelope::Envelope;
use net_mesh::EndpointId;
use net_overlay::{
    DhtRecord, OverlayDriver, OverlayPacket, ServiceDescriptor, ServiceKind, SignedServiceCatalog,
    service_catalog_key_for,
};
use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> std::path::PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("quantlinks-services-{}-{seq}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(dir: &std::path::Path) -> Daemon {
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(ConfigDocument::defaults())
        .with_state_dir(dir)
        .with_signing_seed([41_u8; 32]),
    )
    .unwrap()
}

fn mutate_contact(
    daemon: &Daemon,
    action: &str,
    peer: &str,
    petname: &str,
    key: &str,
) -> net_api::MutateContactResponse {
    daemon
        .api()
        .mutate_contact(MutateContactRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            action: String::from(action),
            peer: String::from(peer),
            petname: String::from(petname),
            claimed_name: String::new(),
            endpoint: String::new(),
            idempotency_key: String::from(key),
        })
        .unwrap()
}

fn workspace(daemon: &Daemon) -> net_api::GetWorkspaceResponse {
    daemon
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap()
}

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
fn local_catalog_advertises_chat_transfer_and_sites_in_contact_profile() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let now = 2_000_000_000;
    let local = daemon.state().local_service_catalog(now).unwrap().unwrap();
    local.verify().unwrap();
    let owner_did = local.identity().to_did_string();
    let sequence = local.sequence();
    assert!(sequence >= 1);
    assert!(
        local
            .descriptors()
            .iter()
            .any(|entry| entry.id == "chat" && entry.kind == ServiceKind::Chat)
    );
    assert!(
        local
            .descriptors()
            .iter()
            .any(|entry| entry.id == "file-transfer" && entry.kind == ServiceKind::FileTransfer)
    );

    let created = daemon
        .api()
        .mutate_workspace_extras(MutateWorkspaceExtrasRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            action: String::from("share_create"),
            id: String::new(),
            kind: String::from("site"),
            target: String::from("notes"),
            label: String::from("Moon notes"),
            name: String::new(),
            conflict_policy: String::new(),
            expires_at_ms: 0,
            resolution: String::new(),
            idempotency_key: String::from("service-share-create"),
        })
        .unwrap();
    let share_id = created.share_links[0].id.clone();
    let added = mutate_contact(&daemon, "upsert", &owner_did, "This node", "self-upsert");
    assert_eq!(added.contacts.len(), 1);
    let refreshed = mutate_contact(
        &daemon,
        "refresh_services",
        &owner_did,
        "",
        "service-refresh-1",
    );
    assert!(refreshed.changed);
    assert_eq!(refreshed.contacts.len(), 1);
    let services = &refreshed.contacts[0].services;
    assert!(
        services
            .iter()
            .any(|entry| entry.id == "chat" && entry.locator == "desktop")
    );
    assert!(
        services
            .iter()
            .any(|entry| entry.id == "file-transfer" && entry.owner_did == owner_did)
    );
    let site = services
        .iter()
        .find(|entry| entry.kind == "site")
        .expect("site descriptor");
    assert_eq!(site.id, format!("site-{share_id}"));
    assert_eq!(site.label, "Moon notes");
    assert_eq!(site.locator, format!("p2p://share/{share_id}"));
    assert_eq!(site.owner_did, owner_did);
    assert!(site.sequence >= sequence);

    // Repeated reads keep the cached catalog sequence stable.
    let catalog_again = daemon
        .state()
        .local_service_catalog(now + 10)
        .unwrap()
        .unwrap();
    assert_eq!(catalog_again.sequence(), site.sequence);
    let snapshot = workspace(&daemon);
    assert_eq!(snapshot.contacts[0].services.len(), services.len());

    // The signed catalog is a valid targeted DHT announcement record.
    let mut driver = OverlayDriver::new(Envelope::E2, local.identity().verifying_key(), 8).unwrap();
    driver.queue_service_announcement(&catalog_again).unwrap();
    let packet = OverlayPacket::decode(&driver.drain_outbound()[0].encode().unwrap()).unwrap();
    assert!(matches!(packet, OverlayPacket::ServiceAnnounce(_)));
    let mut receiver =
        OverlayDriver::new(Envelope::E2, local.identity().verifying_key(), 8).unwrap();
    assert!(receiver.handle_packet(packet, now).unwrap().is_empty());
    assert_eq!(
        receiver
            .service_catalog(local.identity().verifying_key())
            .unwrap()
            .sequence(),
        catalog_again.sequence()
    );

    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn remote_signed_catalogs_ingest_filter_expiry_and_persist_with_rollback_rejection() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let remote = identity_from_seed(&[77_u8; 32]).unwrap();
    let remote_did =
        net_auth::DidKey::from_verifying_key(remote.public_key().clone()).to_did_string();
    let remote_endpoint = EndpointId::from_public_key(remote.public_key().as_bytes())
        .unwrap()
        .to_string();

    let v1 = SignedServiceCatalog::mint(
        &remote,
        1,
        vec![
            descriptor("chat", ServiceKind::Chat, "Messages", "mira", 1_000, 0),
            descriptor(
                "expired-site",
                ServiceKind::Site,
                "Old site",
                "p2p://share/old",
                1_000,
                2_000,
            ),
        ],
    )
    .unwrap();
    let v2 = SignedServiceCatalog::mint(
        &remote,
        2,
        vec![
            descriptor("chat", ServiceKind::Chat, "Messages", "mira", 2_000, 0),
            descriptor(
                "file-transfer",
                ServiceKind::FileTransfer,
                "File transfer",
                &remote_endpoint,
                2_000,
                0,
            ),
        ],
    )
    .unwrap();
    let encoded_v1 = DhtRecord::Mutable(v1.record().clone()).encode().unwrap();
    let encoded_v2 = DhtRecord::Mutable(v2.record().clone()).encode().unwrap();
    assert_eq!(
        daemon
            .state()
            .ingest_service_descriptor_record(&encoded_v1)
            .unwrap(),
        remote_did
    );
    // Grow into the contact profile via endpoint-based identity matching.
    mutate_contact(&daemon, "upsert", &remote_endpoint, "Mira", "remote-upsert");
    let before = workspace(&daemon);
    assert_eq!(before.contacts[0].services.len(), 1);
    assert_eq!(before.contacts[0].services[0].id, "chat");
    assert_eq!(before.contacts[0].services[0].sequence, 1);
    assert_eq!(before.contacts[0].services[0].owner_did, remote_did);

    assert_eq!(
        daemon
            .state()
            .ingest_service_descriptor_record(&encoded_v2)
            .unwrap(),
        remote_did
    );
    let updated = workspace(&daemon);
    assert_eq!(updated.contacts[0].services.len(), 2);
    assert_eq!(updated.contacts[0].services[0].sequence, 2);
    assert!(
        updated.contacts[0]
            .services
            .iter()
            .any(|entry| entry.kind == "file-transfer" && entry.locator == remote_endpoint)
    );

    // Old sequences and malformed/unsigned records fail closed.
    assert!(
        daemon
            .state()
            .ingest_service_descriptor_record(&encoded_v1)
            .is_err()
    );
    assert!(
        daemon
            .state()
            .ingest_service_descriptor_record(b"not-a-record")
            .is_err()
    );
    let unsigned = DhtRecord::Mutable(
        net_overlay::MutableRecord::sign(3, b"value".to_vec(), &remote).unwrap(),
    )
    .encode()
    .unwrap();
    assert!(
        daemon
            .state()
            .ingest_service_descriptor_record(&unsigned)
            .is_err()
    );

    // DID-based contact matching uses the same verified catalog.
    mutate_contact(
        &daemon,
        "upsert",
        &remote_did,
        "Mira DID",
        "remote-did-upsert",
    );
    let by_did = workspace(&daemon);
    assert_eq!(by_did.contacts.len(), 2);
    assert!(
        by_did
            .contacts
            .iter()
            .all(|contact| contact.services.len() == 2)
    );

    // Unknown contacts cannot be refreshed; known contacts can.
    assert!(
        daemon
            .api()
            .mutate_contact(MutateContactRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                action: String::from("refresh_services"),
                peer: String::from("unknown-peer"),
                petname: String::new(),
                claimed_name: String::new(),
                endpoint: String::new(),
                idempotency_key: String::from("refresh-unknown"),
            })
            .is_err()
    );
    let refreshed = mutate_contact(
        &daemon,
        "refresh_services",
        &remote_did,
        "",
        "remote-services-refresh",
    );
    assert_eq!(refreshed.contacts[0].services.len(), 2);

    drop(daemon);
    let restarted = start(&dir);
    let persisted = workspace(&restarted);
    assert!(
        persisted
            .contacts
            .iter()
            .all(|contact| contact.services.len() == 2)
    );
    let catalog_key = service_catalog_key_for(remote.public_key()).unwrap();
    assert_eq!(v2.dht_key(), catalog_key);

    drop(restarted);
    std::fs::remove_dir_all(dir).unwrap();
}
