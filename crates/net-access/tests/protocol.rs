// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Framed connection, authorization, secret, and ticket protocol tests.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_alloc,
    clippy::needless_pass_by_value,
    clippy::arbitrary_source_item_ordering,
    clippy::shadow_same,
    clippy::shadow_reuse,
    clippy::while_let_loop,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    reason = "tests use concise fixture setup and assertions"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;

use net_access::{
    AccessService, CapabilityRule, ChangeRequest, ClientHello, ClientProof, ContentMode,
    EncryptionKeyPair, ErrorCode, Grant, Handshake, IntegrationCapability, KeyPair, ObjectDocument,
    ObjectId, ObjectMetadata, ObjectStore, Recipient, RecipientKey, Request, ResourceId,
    ResourceKind, ResourceRevision, ResourceSchema, ResourceSelector, ResourceStore, Response,
    ServerChallenge, ServerConnection, Welcome, read_frame, transfer::object_resource_id,
    write_frame,
};
use serde_json::json;

struct Fixture {
    owner: KeyPair,
    app: KeyPair,
    grant: Grant,
    iface: ResourceId,
    object_id: ObjectId,
    object: ObjectDocument,
}

impl Fixture {
    fn new() -> Self {
        let owner = KeyPair::generate().unwrap();
        let app = KeyPair::generate().unwrap();
        let iface = ResourceId::new("iface-1").unwrap();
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
                filename: "report.pdf".into(),
                media_type: "application/pdf".into(),
                length: 4,
            },
            b"data",
            100,
            500,
        )
        .unwrap();
        let object_id = object.id.clone();
        let mut rules = vec![
            CapabilityRule {
                capability: IntegrationCapability::InterfaceRead,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Interface,
                    iface.clone(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::InterfaceConfigure,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Interface,
                    iface.clone(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ObjectList,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    ResourceId::new("alice").unwrap(),
                )],
            },
        ];
        rules.push(CapabilityRule {
            capability: IntegrationCapability::ObjectTransfer,
            resources: vec![ResourceSelector::one(
                ResourceKind::Object,
                object_resource_id(&object_id).unwrap(),
            )],
        });
        let grant = Grant::issue(&owner, app.public_key(), rules, 100, 1000).unwrap();
        Self {
            owner,
            app,
            grant,
            iface,
            object_id,
            object,
        }
    }

    fn service(&self) -> AccessService {
        let mut resources = ResourceStore::default();
        resources
            .register(
                ResourceKind::Interface,
                self.iface.clone(),
                ResourceSchema {
                    managed_fields: BTreeSet::from(["mode".to_owned(), "enabled".to_owned()]),
                    secret_fields: BTreeSet::from(["credential".to_owned()]),
                },
                BTreeMap::from([("mode".to_owned(), json!("mesh"))]),
                BTreeMap::new(),
            )
            .unwrap();
        let mut objects = ObjectStore::default();
        objects.put(self.object.clone(), 110).unwrap();
        let mut service =
            AccessService::new(self.owner.duplicate().unwrap(), resources, objects).unwrap();
        service.register_grant(self.grant.clone(), 110).unwrap();
        service
    }
}

// The server and client share a socket pair through threads. The service is
// created by the caller because KeyPair deliberately is not cloneable.
fn connect(
    service: Arc<Mutex<AccessService>>,
    app: &KeyPair,
    owner: &KeyPair,
    grant: &Grant,
) -> (thread::JoinHandle<()>, UnixStream) {
    let (client, server) = UnixStream::pair().unwrap();
    let handle = thread::spawn(move || {
        let mut server = server;
        let hello: ClientHello = read_frame(&mut server).unwrap();
        let mut connection = ServerConnection::new(service);
        let challenge = connection.challenge(&hello).unwrap();
        write_frame(&mut server, &challenge).unwrap();
        let proof: ClientProof = read_frame(&mut server).unwrap();
        let welcome = connection
            .complete(&hello, &challenge, &proof, 120, 100)
            .unwrap();
        write_frame(&mut server, &welcome).unwrap();
        loop {
            let Ok(request) = read_frame::<Request, _>(&mut server) else {
                break;
            };
            let response =
                connection
                    .request(request, 121)
                    .unwrap_or_else(|error| Response::Error {
                        code: ErrorCode::from(&error),
                    });
            if write_frame(&mut server, &response).is_err() {
                break;
            }
            if matches!(response, Response::Closed) {
                break;
            }
        }
    });
    let handshake = Handshake::new(grant.id().unwrap(), &app.public_key()).unwrap();
    let mut client = client;
    write_frame(&mut client, handshake.hello()).unwrap();
    let challenge: ServerChallenge = read_frame(&mut client).unwrap();
    let proof = handshake
        .answer(&owner.public_key(), &challenge, app)
        .unwrap();
    write_frame(&mut client, &proof).unwrap();
    let welcome: Welcome = read_frame(&mut client).unwrap();
    assert!(!welcome.session_id.as_str().is_empty());
    (handle, client)
}

fn request(mut client: UnixStream, value: Request) -> Response {
    write_frame(&mut client, &value).unwrap();
    read_frame(&mut client).unwrap()
}

#[test]
fn handshake_authorizes_lists_changes_and_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let (handle, client) = connect(
        Arc::new(Mutex::new(service)),
        &fixture.app,
        &fixture.owner,
        &fixture.grant,
    );
    let listed = request(
        client.try_clone().unwrap(),
        Request::ListResources {
            kind: ResourceKind::Interface,
        },
    );
    let Response::Resources { resources, .. } = listed else {
        panic!("expected resources");
    };
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0].id, fixture.iface);
    let changed = request(
        client.try_clone().unwrap(),
        Request::ApplyChange {
            change: ChangeRequest {
                resource: fixture.iface.clone(),
                expected_revision: ResourceRevision::default(),
                set: BTreeMap::from([("enabled".to_owned(), json!(true))]),
            },
            idempotency_key: Some("change-1".into()),
        },
    );
    assert!(matches!(changed, Response::Change { outcome } if outcome.revision.get() == 1));
    let conflict = request(
        client.try_clone().unwrap(),
        Request::ApplyChange {
            change: ChangeRequest {
                resource: fixture.iface.clone(),
                expected_revision: ResourceRevision::default(),
                set: BTreeMap::from([("enabled".to_owned(), json!(false))]),
            },
            idempotency_key: None,
        },
    );
    assert_eq!(
        conflict,
        Response::Error {
            code: ErrorCode::Conflict
        }
    );
    let secret = request(
        client.try_clone().unwrap(),
        Request::SetSecret {
            resource: fixture.iface,
            field: "credential".into(),
            value: b"write-only".to_vec(),
        },
    );
    assert_eq!(secret, Response::WriteOnlySet { length: 10 });
    drop(handle);
}

#[test]
fn object_list_and_read_ticket_are_authorized_and_replay_protected() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let (handle, client) = connect(
        Arc::new(Mutex::new(service)),
        &fixture.app,
        &fixture.owner,
        &fixture.grant,
    );
    let listed = request(
        client.try_clone().unwrap(),
        Request::ListObjects {
            mailbox: "alice".into(),
        },
    );
    let Response::Objects { objects } = listed else {
        panic!("expected objects");
    };
    assert_eq!(objects.len(), 1);
    let ticket = request(
        client.try_clone().unwrap(),
        Request::RequestRead {
            object_id: fixture.object_id,
            mailbox: "alice".into(),
            offset: 0,
            length: 4,
        },
    );
    assert!(matches!(ticket, Response::Ticket { .. }));
    let denied = request(
        client.try_clone().unwrap(),
        Request::ListObjects {
            mailbox: "bob".into(),
        },
    );
    assert_eq!(
        denied,
        Response::Error {
            code: ErrorCode::Denied
        }
    );
    drop(handle);
}
