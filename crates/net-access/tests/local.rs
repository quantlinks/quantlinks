// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end local control, ticket, and data-range download test.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_alloc,
    clippy::format_push_string,
    clippy::too_many_lines,
    clippy::redundant_clone,
    clippy::assert_is_empty,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    reason = "tests use concise fixture setup and assertions"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use net_access::local::{LocalEndpoint, LocalServer, download_range, unix_now};
use net_access::{
    AccessService, CapabilityRule, ClientProof, ContentMode, EncryptionKeyPair, Grant, Handshake,
    IntegrationCapability, KeyPair, ObjectDocument, ObjectMetadata, ObjectStore, Recipient,
    RecipientKey, Request, ResourceId, ResourceKind, ResourceSchema, ResourceSelector,
    ResourceStore, Response, ServerChallenge, Welcome, read_frame, transfer::object_resource_id,
    write_frame,
};

fn paths() -> LocalEndpoint {
    let nonce = net_crypto::random_array::<8>().unwrap();
    let mut suffix = String::new();
    for byte in nonce {
        suffix.push_str(&format!("{byte:02x}"));
    }
    let base = std::env::temp_dir();
    LocalEndpoint {
        control: base.join(format!("ql-access-{suffix}-control")),
        data: base.join(format!("ql-access-{suffix}-data")),
    }
}

#[test]
fn paired_client_downloads_and_decrypts_a_range_from_local_service() {
    let now = unix_now();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let device = EncryptionKeyPair::generate().unwrap();
    let sender = KeyPair::generate().unwrap();
    let object = ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &[RecipientKey {
            key_id: device.key_id().to_owned(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "manual.pdf".into(),
            media_type: "application/pdf".into(),
            length: 5,
        },
        b"hello",
        now.saturating_sub(5),
        now.saturating_add(500),
    )
    .unwrap();
    let sealed = serde_json::to_vec(&object).unwrap();
    let object_id = object.id.clone();
    let rules = vec![
        CapabilityRule {
            capability: IntegrationCapability::ObjectList,
            resources: vec![ResourceSelector::one(
                ResourceKind::Mailbox,
                ResourceId::new("alice").unwrap(),
            )],
        },
        CapabilityRule {
            capability: IntegrationCapability::ObjectTransfer,
            resources: vec![ResourceSelector::one(
                ResourceKind::Object,
                object_resource_id(&object_id).unwrap(),
            )],
        },
    ];
    let grant = Grant::issue(
        &owner,
        app.public_key(),
        rules,
        now.saturating_sub(10),
        now.saturating_add(1000),
    )
    .unwrap();
    let grant_id = grant.id().unwrap();
    let mut resources = ResourceStore::default();
    resources
        .register(
            ResourceKind::Node,
            ResourceId::new("node").unwrap(),
            ResourceSchema {
                managed_fields: BTreeSet::new(),
                secret_fields: BTreeSet::new(),
            },
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .unwrap();
    let mut objects = ObjectStore::default();
    objects.put(object, now).unwrap();
    let mut service = AccessService::new(owner.duplicate().unwrap(), resources, objects).unwrap();
    service.register_grant(grant, now).unwrap();
    let shared = Arc::new(Mutex::new(service));
    let endpoint = paths();
    let server = LocalServer::bind(endpoint.clone(), Arc::clone(&shared)).unwrap();

    let mut control = UnixStream::connect(&endpoint.control).unwrap();
    let handshake = Handshake::new(grant_id, &app.public_key()).unwrap();
    write_frame(&mut control, handshake.hello()).unwrap();
    let challenge: ServerChallenge = read_frame(&mut control).unwrap();
    let proof: ClientProof = handshake
        .answer(&owner.public_key(), &challenge, &app)
        .unwrap();
    write_frame(&mut control, &proof).unwrap();
    let welcome: Welcome = read_frame(&mut control).unwrap();
    assert!(!welcome.session_id.as_str().is_empty());

    write_frame(
        &mut control,
        &Request::ListObjects {
            mailbox: "alice".into(),
        },
    )
    .unwrap();
    let listed: Response = read_frame(&mut control).unwrap();
    assert!(matches!(listed, Response::Objects { objects } if objects.len() == 1));
    write_frame(
        &mut control,
        &Request::RequestRead {
            object_id: object_id.clone(),
            mailbox: "alice".into(),
            offset: 0,
            length: u64::try_from(sealed.len()).unwrap(),
        },
    )
    .unwrap();
    let response: Response = read_frame(&mut control).unwrap();
    let Response::Ticket { ticket } = response else {
        panic!("expected ticket");
    };
    let downloaded = download_range(&endpoint, &ticket, &app).unwrap();
    assert_eq!(downloaded, sealed);
    assert!(download_range(&endpoint, &ticket, &app).is_err());

    let document: ObjectDocument = serde_json::from_slice(&downloaded).unwrap();
    document.verify(now).unwrap();
    let opened = document.open(&device, now).unwrap();
    assert_eq!(opened.plaintext, b"hello");
    assert_eq!(opened.metadata.filename, "manual.pdf");
    drop(server);
}
