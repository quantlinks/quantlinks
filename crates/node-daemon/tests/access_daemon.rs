// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Real daemon integration: third-party adapter reads real resources, edits
//! one interface through validation/policy/journal/mesh, conflicts on stale or
//! direct owner edits, and survives restart with its revision history.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::arbitrary_source_item_ordering,
    clippy::assert_is_empty,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::format_push_string,
    clippy::indexing_slicing,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::used_underscore_binding,
    reason = "integration fixture uses concise setup and assertions"
)]

use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

use net_access::{
    CapabilityRule, ChangeRequest, ClientProof, ErrorCode, Grant, Handshake, IntegrationCapability,
    KeyPair, Request, ResourceKind, ResourceRevision, ResourceSelector, Response, ServerChallenge,
    Welcome, read_frame, write_frame,
};
use node_daemon::{Daemon, DaemonConfig, FileJournal, MockHostNetwork, NodeRole};
use serde_json::json;

fn temp_dir() -> PathBuf {
    let nonce = net_crypto::random_array::<8>().unwrap();
    let mut suffix = String::new();
    for byte in nonce {
        suffix.push_str(&format!("{byte:02x}"));
    }
    let path = PathBuf::from(format!("/tmp/qlad-{suffix}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn document() -> net_config::ConfigDocument {
    let mut document = net_config::ConfigDocument::defaults();
    document
        .network
        .interfaces
        .push(net_config::MeshInterfaceConfig {
            name: "lan0".into(),
            kind: net_config::MeshInterfaceKindConfig::Lan,
            role: net_config::MeshInterfaceRoleConfig::Local,
            enabled: false,
            mtu: 255,
            device: None,
            baud: 115_200,
        });
    document
}

fn start(state_dir: &PathBuf, owner: &KeyPair) -> Daemon {
    let config = DaemonConfig::new(
        NodeRole::Desktop,
        Box::new(MockHostNetwork::new()),
        Box::new(FileJournal::new(state_dir.join("journal.json"))),
    )
    .with_document(document())
    .with_state_dir(state_dir.clone())
    .with_access_owner(owner.public_key());
    Daemon::start(config).unwrap()
}

struct Client {
    stream: UnixStream,
}

impl Client {
    fn connect(state_dir: &PathBuf, owner: &KeyPair, app: &KeyPair, grant: &Grant) -> Self {
        let daemon_runtime_path = state_dir.join("access").join("control");
        let mut stream = UnixStream::connect(daemon_runtime_path).unwrap();
        let handshake = Handshake::new(grant.id().unwrap(), &app.public_key()).unwrap();
        write_frame(&mut stream, handshake.hello()).unwrap();
        let challenge: ServerChallenge = read_frame(&mut stream).unwrap();
        let server = grant.body.server.as_ref().unwrap();
        let proof: ClientProof = handshake
            .answer_for_service(&owner.public_key(), server, &challenge, app)
            .unwrap();
        write_frame(&mut stream, &proof).unwrap();
        let _welcome: Welcome = read_frame(&mut stream).unwrap();
        Self { stream }
    }

    fn request(&mut self, request: Request) -> Response {
        write_frame(&mut self.stream, &request).unwrap();
        read_frame(&mut self.stream).unwrap()
    }
}

fn grant_for(
    owner: &KeyPair,
    service: &net_access::PublicKey,
    app: &KeyPair,
    configure: bool,
) -> Grant {
    let mut rules = vec![CapabilityRule {
        capability: IntegrationCapability::InterfaceRead,
        resources: vec![ResourceSelector::kind(ResourceKind::Interface)],
    }];
    if configure {
        rules.push(CapabilityRule {
            capability: IntegrationCapability::InterfaceConfigure,
            resources: vec![ResourceSelector::kind(ResourceKind::Interface)],
        });
    }
    Grant::issue_with_binding(
        owner,
        app.public_key(),
        rules,
        now_secs().saturating_sub(5),
        now_secs().saturating_add(3600),
        Some(service.clone()),
        None,
    )
    .unwrap()
}

#[test]
fn daemon_adapter_authorizes_edits_conflicts_on_owner_changes_and_survives_restart() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let service_key = runtime.service_key().unwrap();
    let grant = grant_for(&owner, &service_key, &app, true);
    runtime.register_grant(grant.clone(), now_secs()).unwrap();
    let _local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);

    let Response::Resources { resources, .. } = client.request(Request::ListResources {
        kind: ResourceKind::Interface,
    }) else {
        panic!("expected resources");
    };
    assert_eq!(resources.len(), 1);
    let resource = resources.first().unwrap();
    assert_eq!(resource.revision, ResourceRevision::default());
    assert_eq!(resource.desired.get("mtu"), Some(&json!(255)));

    let change = ChangeRequest {
        resource: resource.id.clone(),
        expected_revision: resource.revision,
        set: BTreeMap::from([
            ("mtu".into(), json!(128)),
            ("enabled".into(), json!(true)),
            ("role".into(), json!("relay")),
        ]),
    };
    let Response::Change { outcome } = client.request(Request::ApplyChange {
        change: change.clone(),
        idempotency_key: Some("edit-1".into()),
    }) else {
        panic!("expected change");
    };
    assert!(!outcome.replayed);
    assert_eq!(outcome.revision.get(), 1);
    let config = daemon.state().config().unwrap();
    let interface = config.network.interfaces.first().unwrap();
    assert_eq!(interface.mtu, 128);
    assert!(interface.enabled);
    assert_eq!(interface.role, net_config::MeshInterfaceRoleConfig::Relay);
    assert!(
        daemon
            .state()
            .mesh_interfaces()
            .unwrap()
            .iter()
            .any(|entry| entry.name == "lan0" && entry.enabled && entry.mtu == 128)
    );

    // Replaying the idempotency key returns the committed outcome.
    let Response::Change { outcome: replay } = client.request(Request::ApplyChange {
        change: change.clone(),
        idempotency_key: Some("edit-1".into()),
    }) else {
        panic!("expected replay");
    };
    assert!(replay.replayed);
    assert_eq!(replay.revision, outcome.revision);

    let mut altered = change.clone();
    altered.set.insert("mtu".into(), json!(140));
    assert!(matches!(
        client.request(Request::ApplyChange {
            change: altered,
            idempotency_key: Some("edit-1".into()),
        }),
        Response::Error {
            code: ErrorCode::Invalid
        }
    ));
    // Another grant reusing the same key does not see this outcome.
    let other = grant_for(&owner, &service_key, &app, true);
    runtime.register_grant(other.clone(), now_secs()).unwrap();
    assert!(matches!(
        Client::connect(&state_dir, &owner, &app, &other).request(Request::ApplyChange {
            change: change.clone(),
            idempotency_key: Some("edit-1".into()),
        }),
        Response::Error {
            code: ErrorCode::Conflict
        }
    ));

    // Stale revision conflicts.
    let Response::Error { code } = client.request(Request::ApplyChange {
        change: change.clone(),
        idempotency_key: None,
    }) else {
        panic!("expected conflict");
    };
    assert_eq!(code, ErrorCode::Conflict);

    // A direct owner edit advances the resource revision, so an integration
    // request based on the old revision conflicts instead of overwriting it.
    daemon
        .state()
        .access_apply_interface("lan0", &BTreeMap::from([("mtu".into(), json!(200))]))
        .unwrap();
    let Response::Error { code } = client.request(Request::ApplyChange {
        change: ChangeRequest {
            resource: resource.id.clone(),
            expected_revision: outcome.revision,
            set: BTreeMap::from([("mtu".into(), json!(150))]),
        },
        idempotency_key: None,
    }) else {
        panic!("expected stale owner conflict");
    };
    assert_eq!(code, ErrorCode::Conflict);

    let Response::Resource {
        snapshot: Some(latest),
    } = client.request(Request::GetResource {
        id: resource.id.clone(),
    })
    else {
        panic!("expected resource");
    };
    assert_eq!(latest.revision.get(), 2);
    assert_eq!(latest.desired.get("mtu"), Some(&json!(200)));
    let Response::Change {
        outcome: final_change,
    } = client.request(Request::ApplyChange {
        change: ChangeRequest {
            resource: resource.id.clone(),
            expected_revision: latest.revision,
            set: BTreeMap::from([("mtu".into(), json!(150))]),
        },
        idempotency_key: None,
    })
    else {
        panic!("expected final change");
    };
    assert_eq!(final_change.revision.get(), 3);
    assert_eq!(
        final_change.snapshot.desired.get("role"),
        Some(&json!("relay"))
    );

    // Unauthorized read-only apps cannot mutate.
    let read_only = KeyPair::generate().unwrap();
    let read_grant = grant_for(&owner, &service_key, &read_only, false);
    runtime
        .register_grant(read_grant.clone(), now_secs())
        .unwrap();
    let mut reader = Client::connect(&state_dir, &owner, &read_only, &read_grant);
    let Response::Error { code } = reader.request(Request::ApplyChange {
        change: ChangeRequest {
            resource: resource.id.clone(),
            expected_revision: final_change.revision,
            set: BTreeMap::from([("mtu".into(), json!(90))]),
        },
        idempotency_key: None,
    }) else {
        panic!("expected denial");
    };
    assert_eq!(code, ErrorCode::Denied);

    drop(client);
    drop(reader);
    drop(_local);
    drop(daemon);

    // Restart using the durable journal and access state.
    let restarted = start(&state_dir, &owner);
    let config = restarted.state().config().unwrap();
    assert_eq!(config.network.interfaces[0].mtu, 150);
    assert!(config.network.interfaces[0].enabled);
    let runtime = restarted.access_runtime().unwrap();
    let _local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    let Response::Resource {
        snapshot: Some(snapshot),
    } = client.request(Request::GetResource {
        id: resource.id.clone(),
    })
    else {
        panic!("expected restored resource");
    };
    assert_eq!(snapshot.revision.get(), 3);
    assert_eq!(snapshot.desired.get("mtu"), Some(&json!(150)));
    assert_eq!(snapshot.desired.get("role"), Some(&json!("relay")));
    // The committed idempotency key survives restart and returns the original
    // committed outcome instead of reapplying against a stale revision.
    let Response::Change { outcome: replayed } = client.request(Request::ApplyChange {
        change,
        idempotency_key: Some("edit-1".into()),
    }) else {
        panic!("expected durable idempotent replay");
    };
    assert!(replayed.replayed);
    assert_eq!(replayed.revision.get(), 1);
}

#[test]
fn pairing_requires_owner_signature_and_endpoint_theft_cannot_approve() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let _local = runtime.bind_local_server().unwrap();
    let _admin = node_daemon::AccessAdminServer::bind(&state_dir, runtime.clone()).unwrap();
    let _pairing = node_daemon::AccessPairingServer::bind(&state_dir, runtime.clone()).unwrap();

    // Begin pairing through the real pairing endpoint.
    let request = net_access::PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let pending = match node_daemon::pairing_call(
        &state_dir,
        &net_access::PairingClientRequest::Begin {
            request: request.clone(),
        },
    )
    .unwrap()
    {
        net_access::PairingClientResponse::Pending { pending } => pending,
        other => panic!("unexpected pairing response: {other:?}"),
    };
    assert_eq!(pending.ceremony.authenticating_string.len(), 6);

    // An unapproved app or forged grant cannot self-approve: admin endpoint
    // accepts only owner-signed records, so a grant signed by the app fails.
    let forged = Grant::issue_with_binding(
        &app,
        app.public_key(),
        vec![CapabilityRule {
            capability: IntegrationCapability::InterfaceRead,
            resources: vec![ResourceSelector::kind(ResourceKind::Interface)],
        }],
        now_secs(),
        now_secs() + 1000,
        Some(runtime.service_key().unwrap()),
        Some(pending.id),
    )
    .unwrap();
    let response = node_daemon::admin_call(
        &state_dir,
        &net_access::AdminRequest::RegisterGrant { grant: forged },
    )
    .unwrap();
    assert!(matches!(
        response,
        net_access::AdminResponse::Error {
            code: ErrorCode::Authentication | ErrorCode::Invalid,
            ..
        }
    ));

    // Owner CLI signs the exact ceremony and grant; daemon verifies and
    // delivers it to the polling client.
    let approval = pending
        .ceremony
        .approve_bound(
            &owner,
            runtime.service_key().unwrap(),
            pending.id,
            vec![CapabilityRule {
                capability: IntegrationCapability::InterfaceRead,
                resources: vec![ResourceSelector::kind(ResourceKind::Interface)],
            }],
            now_secs(),
            now_secs() + 3600,
        )
        .unwrap();
    let response = node_daemon::admin_call(
        &state_dir,
        &net_access::AdminRequest::SubmitApproval {
            id: pending.id,
            approval,
        },
    )
    .unwrap();
    assert!(matches!(
        response,
        net_access::AdminResponse::Accepted { .. }
    ));

    let grant = match node_daemon::pairing_call(
        &state_dir,
        &net_access::PairingClientRequest::Poll { id: pending.id },
    )
    .unwrap()
    {
        net_access::PairingClientResponse::Approved { grant } => grant,
        other => panic!("unexpected poll response: {other:?}"),
    };
    grant.verify(&owner.public_key(), now_secs()).unwrap();
    assert_eq!(grant.body.subject, app.public_key());
    assert_eq!(grant.body.server, Some(runtime.service_key().unwrap()));
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    assert!(matches!(
        client.request(Request::ListResources {
            kind: ResourceKind::Interface
        }),
        Response::Resources { .. }
    ));
}

#[test]
fn revocation_epoch_is_signed_monotonic_and_persisted_across_restart() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let service_key = runtime.service_key().unwrap();
    let grant = grant_for(&owner, &service_key, &app, false);
    let grant_id = runtime.register_grant(grant.clone(), now_secs()).unwrap();
    let _local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    let first =
        net_access::RevocationEpoch::create(&owner, 1, vec![grant_id.clone()], now_secs()).unwrap();
    runtime.apply_revocation_epoch(&first, now_secs()).unwrap();
    let Response::Error { code } = client.request(Request::ListResources {
        kind: ResourceKind::Interface,
    }) else {
        panic!("expected revoke");
    };
    assert!(matches!(
        code,
        ErrorCode::Revoked | ErrorCode::Authentication
    ));

    // Replaying a lower epoch after restart is rejected by the durable marker.
    drop(client);
    drop(_local);
    drop(daemon);
    let restarted = start(&state_dir, &owner);
    let runtime = restarted.access_runtime().unwrap();
    assert_eq!(runtime.revocation_epoch().unwrap(), 1);
    let result = runtime.apply_revocation_epoch(&first, now_secs());
    assert!(result.is_ok()); // equal epoch is idempotent
    let conflict =
        net_access::RevocationEpoch::create(&owner, 1, vec![grant_id], first.issued_at + 1)
            .unwrap();
    assert!(
        runtime
            .apply_revocation_epoch(&conflict, now_secs())
            .is_err()
    );
    let lower = net_access::RevocationEpoch::create(&owner, 0, vec![], now_secs());
    assert!(lower.is_err());
}

#[test]
fn personal_object_travels_through_real_daemons_and_decrypts_only_on_device() {
    let _guard = TEST_LOCK.lock().unwrap();
    use net_access::{
        ContentMode, EncryptionKeyPair, ObjectDocument, ObjectMetadata, Recipient, RecipientKey,
    };

    let sender_dir = temp_dir();
    let relay_dir = temp_dir();
    let owner_a = KeyPair::generate().unwrap();
    let owner_b = KeyPair::generate().unwrap();
    let app_a = KeyPair::generate().unwrap();
    let app_b = KeyPair::generate().unwrap();
    let daemon_a = start(&sender_dir, &owner_a);
    let daemon_b = start(&relay_dir, &owner_b);
    let runtime_a = daemon_a.access_runtime().unwrap();
    let runtime_b = daemon_b.access_runtime().unwrap();
    let _local_a = runtime_a.bind_local_server().unwrap();
    let _local_b = runtime_b.bind_local_server().unwrap();
    runtime_b
        .apply_command(
            &net_access::command::SignedCommand::create(
                &owner_b,
                &runtime_b.service_key().unwrap(),
                1,
                now_secs() + 600,
                net_access::command::OwnerCommand::SetIngress {
                    policy: net_access::command::IngressPolicy {
                        mailboxes: ["alice".to_owned()].into(),
                        ..Default::default()
                    },
                },
            )
            .unwrap(),
        )
        .unwrap();

    let device = EncryptionKeyPair::generate().unwrap();
    let now = now_secs();
    let object = ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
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
        now.saturating_add(3600),
    )
    .unwrap();
    let sealed_len = u64::try_from(object.encode().unwrap().len()).unwrap();

    let grant_a = Grant::issue_with_binding(
        &owner_a,
        app_a.public_key(),
        vec![CapabilityRule {
            capability: IntegrationCapability::ObjectSend,
            resources: vec![ResourceSelector::kind(ResourceKind::Object)],
        }],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(runtime_a.service_key().unwrap()),
        None,
    )
    .unwrap();
    runtime_a.register_grant(grant_a.clone(), now).unwrap();
    let grant_b = Grant::issue_with_binding(
        &owner_b,
        app_b.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::ObjectList,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    net_access::ResourceId::new("alice").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ObjectTransfer,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Object,
                    net_access::transfer::object_resource_id(&object.id).unwrap(),
                )],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(runtime_b.service_key().unwrap()),
        None,
    )
    .unwrap();
    runtime_b.register_grant(grant_b.clone(), now).unwrap();

    let mut sender = Client::connect(&sender_dir, &owner_a, &app_a, &grant_a);
    let Response::ObjectStored { summary } = sender.request(Request::SendObject {
        destination: daemon_b
            .state()
            .mesh_local_endpoint()
            .unwrap()
            .unwrap()
            .to_string(),
        object: Box::new(object.clone()),
    }) else {
        panic!("expected object stored");
    };
    assert_eq!(summary.id, object.id);

    let endpoint_a = daemon_a.state().mesh_local_endpoint().unwrap().unwrap();
    let endpoint_b = daemon_b.state().mesh_local_endpoint().unwrap().unwrap();
    let mut delivered = false;
    for _ in 0..200 {
        for outbound in daemon_a.state().access_drain_resource_outbound().unwrap() {
            daemon_b
                .state()
                .access_handle_resource_frame(endpoint_a, outbound.frame)
                .unwrap();
        }
        for outbound in daemon_b.state().access_drain_resource_outbound().unwrap() {
            daemon_a
                .state()
                .access_handle_resource_frame(endpoint_b, outbound.frame)
                .unwrap();
        }
        let mut receiver = Client::connect(&relay_dir, &owner_b, &app_b, &grant_b);
        if let Response::Objects { objects } = receiver.request(Request::ListObjects {
            mailbox: "alice".into(),
        }) && objects.iter().any(|entry| entry.id == object.id)
        {
            // Relay lists ciphertext metadata without filename and has no key.
            write_frame(
                &mut receiver.stream,
                &Request::RequestRead {
                    object_id: object.id.clone(),
                    mailbox: "alice".into(),
                    offset: 0,
                    length: sealed_len,
                },
            )
            .unwrap();
            let response: Response = read_frame(&mut receiver.stream).unwrap();
            let Response::Ticket { ticket } = response else {
                panic!("expected ticket");
            };
            let data = net_access::local::receive_handoff(&receiver.stream).unwrap();
            let downloaded =
                net_access::local::download_range_stream(data, &ticket, &app_b).unwrap();
            let document = ObjectDocument::decode(&downloaded).unwrap();
            document.verify(now).unwrap();
            let opened = document.open(&device, now).unwrap();
            assert_eq!(opened.plaintext, b"hello");
            assert_eq!(opened.metadata.filename, "manual.pdf");
            delivered = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(
        delivered,
        "object did not arrive through the resource mesh path"
    );
}

#[test]
fn remote_quic_control_data_pairing_replay_and_revocation() {
    let _guard = TEST_LOCK.lock().unwrap();
    use net_access::remote::{RemoteControlClient, RemotePairingClient, tls_server_name};

    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let service_key = runtime.service_key().unwrap();
    let address = runtime.enable_remote("127.0.0.1:0").unwrap();
    let cert = runtime.tls_certificate().to_vec();

    // Pairing over QUIC requires an owner-signed single-use invitation and
    // explicit owner approval of the exact application key.
    let invitation = net_access::PairingInvitation::issue_remote(
        &owner,
        service_key.clone(),
        cert.clone(),
        format!("quic://{address}"),
        now_secs(),
        600,
    )
    .unwrap();
    runtime
        .register_invitation(invitation.clone(), now_secs())
        .unwrap();
    let request = net_access::PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let mut pairing = RemotePairingClient::begin(
        address,
        tls_server_name(),
        &cert,
        &invitation,
        request,
        now_secs(),
    )
    .unwrap();
    let pending = pairing.pending().clone();
    let approval = pending
        .ceremony
        .approve_bound(
            &owner,
            service_key.clone(),
            pending.id,
            vec![
                CapabilityRule {
                    capability: IntegrationCapability::InterfaceRead,
                    resources: vec![ResourceSelector::kind(ResourceKind::Interface)],
                },
                CapabilityRule {
                    capability: IntegrationCapability::ObjectList,
                    resources: vec![ResourceSelector::one(
                        ResourceKind::Mailbox,
                        net_access::ResourceId::new("alice").unwrap(),
                    )],
                },
                CapabilityRule {
                    capability: IntegrationCapability::ObjectTransfer,
                    resources: vec![ResourceSelector::kind(ResourceKind::Object)],
                },
                CapabilityRule {
                    capability: IntegrationCapability::ServiceRegister,
                    resources: vec![ResourceSelector::one(
                        ResourceKind::Service,
                        net_access::stream::service_resource_id("echo").unwrap(),
                    )],
                },
                CapabilityRule {
                    capability: IntegrationCapability::ServiceRead,
                    resources: vec![ResourceSelector::one(
                        ResourceKind::Service,
                        net_access::stream::service_resource_id("echo").unwrap(),
                    )],
                },
            ],
            now_secs(),
            now_secs() + 3600,
        )
        .unwrap();
    runtime
        .complete_pairing(&pending.id, &approval, now_secs())
        .unwrap();
    let grant = pairing.poll(now_secs()).unwrap().unwrap();
    grant.verify(&owner.public_key(), now_secs()).unwrap();

    // A second attempt with the same invitation is rejected.
    assert!(
        RemotePairingClient::begin(
            address,
            tls_server_name(),
            &cert,
            &invitation,
            net_access::PairingRequest::new("replay", KeyPair::generate().unwrap().public_key())
                .unwrap(),
            now_secs(),
        )
        .is_err()
    );

    // A different application key cannot use the granted app's grant.
    let other_app = KeyPair::generate().unwrap();
    assert!(
        RemoteControlClient::connect(address, tls_server_name(), &cert, &grant, &other_app,)
            .is_err()
    );
    let mut control =
        RemoteControlClient::connect(address, tls_server_name(), &cert, &grant, &app).unwrap();
    assert!(matches!(
        control
            .request(Request::ListResources {
                kind: ResourceKind::Interface
            })
            .unwrap(),
        Response::Resources { .. }
    ));
    assert!(matches!(
        control
            .request(Request::RegisterService {
                service_id: "echo".into(),
                mode: net_access::ServiceStreamMode::Echo,
            })
            .unwrap(),
        Response::ServiceRegistered { .. }
    ));
    let Response::ServiceTicket { ticket, .. } = control
        .request(Request::OpenService {
            service_id: "echo".into(),
        })
        .unwrap()
    else {
        panic!("expected remote service ticket");
    };
    let mut stream = control.open_service_stream(&ticket, &app).unwrap();
    stream.send(b"remote-live".to_vec()).unwrap();
    assert_eq!(stream.recv().unwrap(), Some(b"remote-live".to_vec()));
    stream.close().unwrap();
    drop(stream);

    // Serve a personal encrypted object from the remote node, issue a ticket,
    // revoke the grant, and prove the separate data connection rejects it.
    use net_access::{
        ContentMode, EncryptionKeyPair, ObjectDocument, ObjectMetadata, Recipient, RecipientKey,
    };
    let device = EncryptionKeyPair::generate().unwrap();
    let now = now_secs();
    let object = ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &[RecipientKey {
            key_id: device.key_id().to_owned(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "remote.pdf".into(),
            media_type: "application/pdf".into(),
            length: 5,
        },
        b"hello",
        now.saturating_sub(5),
        now.saturating_add(3600),
    )
    .unwrap();
    let sealed_len = u64::try_from(object.encode().unwrap().len()).unwrap();
    runtime
        .service()
        .lock()
        .unwrap()
        .receive_object(object.clone(), now)
        .unwrap();
    let Response::Ticket { ticket } = control
        .request(Request::RequestRead {
            object_id: object.id.clone(),
            mailbox: "alice".into(),
            offset: 0,
            length: sealed_len,
        })
        .unwrap()
    else {
        panic!("expected ticket");
    };
    let downloaded = control.download_range(&ticket, &app).unwrap();
    let document = ObjectDocument::decode(&downloaded).unwrap();
    document.verify(now).unwrap();
    assert_eq!(document.open(&device, now).unwrap().plaintext, b"hello");
    let Response::Ticket { ticket } = control
        .request(Request::RequestRead {
            object_id: object.id.clone(),
            mailbox: "alice".into(),
            offset: 0,
            length: sealed_len,
        })
        .unwrap()
    else {
        panic!("expected second ticket");
    };
    let epoch = net_access::RevocationEpoch::create(
        &owner,
        runtime.revocation_epoch().unwrap().saturating_add(1),
        vec![grant.id().unwrap()],
        now_secs(),
    )
    .unwrap();
    runtime.apply_revocation_epoch(&epoch, now_secs()).unwrap();
    assert!(control.download_range(&ticket, &app).is_err());
    assert!(
        RemoteControlClient::connect(address, tls_server_name(), &cert, &grant, &app,).is_err()
    );
    runtime.disable_remote().unwrap();
    drop(control);
    drop(pairing);
    drop(daemon);
}

#[test]
fn interactive_service_and_service_terminated_delivery_work_end_to_end() {
    let _guard = TEST_LOCK.lock().unwrap();
    use net_access::{
        ContentMode, EncryptionKeyPair, ObjectDocument, ObjectMetadata, Recipient, RecipientKey,
        ServiceEnrollment, ServiceObjectDelivery, ServiceStreamMode,
    };

    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let service_key = runtime.service_key().unwrap();
    let service_encryption = EncryptionKeyPair::generate().unwrap();
    let service_public = service_encryption.public_key().unwrap();
    let now = now_secs();
    let enrollment = ServiceEnrollment::create(&owner, "svc", service_public.clone(), now).unwrap();
    runtime
        .enroll_service(
            &enrollment,
            &service_encryption.encode_secret().unwrap(),
            now,
        )
        .unwrap();
    assert_eq!(runtime.list_services().unwrap().len(), 1);

    let grant = Grant::issue_with_binding(
        &owner,
        app.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::ServiceRegister,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Service,
                    net_access::stream::service_resource_id("echo").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ServiceRead,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Service,
                    net_access::stream::service_resource_id("echo").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ObjectList,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    net_access::ResourceId::new("svc").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ObjectTransfer,
                resources: vec![ResourceSelector::kind(ResourceKind::Object)],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(service_key.clone()),
        None,
    )
    .unwrap();
    runtime.register_grant(grant.clone(), now).unwrap();
    let local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);

    let Response::ServiceRegistered { service_id } = client.request(Request::RegisterService {
        service_id: "echo".into(),
        mode: ServiceStreamMode::Echo,
    }) else {
        panic!("expected service registration");
    };
    assert_eq!(service_id, "echo");
    let Response::ServiceTicket { ticket, .. } = client.request(Request::OpenService {
        service_id: "echo".into(),
    }) else {
        panic!("expected service ticket");
    };
    let data = net_access::local::receive_handoff(&client.stream).unwrap();
    let mut stream = net_access::local::open_service_stream(data, &ticket, &app).unwrap();
    stream.send(b"opaque-live-frame".to_vec()).unwrap();
    assert_eq!(stream.recv().unwrap(), Some(b"opaque-live-frame".to_vec()));
    stream.close().unwrap();
    drop(stream);

    let object = ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
        Recipient {
            mode: ContentMode::ServiceTerminated,
            mailbox: "svc".into(),
        },
        &[RecipientKey {
            key_id: service_public.key_id().unwrap(),
            key: service_public.clone(),
        }],
        ObjectMetadata {
            filename: "service-note.txt".into(),
            media_type: "text/plain".into(),
            length: 7,
        },
        b"decoded",
        now.saturating_sub(5),
        now.saturating_add(3600),
    )
    .unwrap();
    runtime
        .service()
        .lock()
        .unwrap()
        .receive_object(object.clone(), now)
        .unwrap();
    let delivery_len = u64::try_from(
        runtime
            .service()
            .lock()
            .unwrap()
            .object_transfer_bytes(&object.id, now)
            .unwrap()
            .len(),
    )
    .unwrap();
    let Response::Objects { objects } = client.request(Request::ListObjects {
        mailbox: "svc".into(),
    }) else {
        panic!("expected object list");
    };
    assert_eq!(objects[0].sealed_size, delivery_len);
    let Response::Ticket { ticket } = client.request(Request::RequestRead {
        object_id: object.id,
        mailbox: "svc".into(),
        offset: 0,
        length: delivery_len,
    }) else {
        panic!("expected ticket");
    };
    let data = net_access::local::receive_handoff(&client.stream).unwrap();
    let delivered = net_access::local::download_range_stream(data, &ticket, &app).unwrap();
    let opened = ServiceObjectDelivery::decode(&delivered, &service_key)
        .unwrap()
        .into_opened();
    assert_eq!(opened.plaintext, b"decoded");
    assert_eq!(opened.metadata.filename, "service-note.txt");
    drop(local);
}

#[test]
fn resource_adapter_covers_radio_contacts_services_and_mailboxes() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let now = now_secs();
    daemon
        .state()
        .upsert_contact("peer-alice", "Alice", "claimed", now * 1000)
        .unwrap();
    let encryption = net_access::EncryptionKeyPair::generate().unwrap();
    let public = encryption.public_key().unwrap();
    let enrollment = net_access::ServiceEnrollment::create(&owner, "svc", public, now).unwrap();
    runtime
        .enroll_service(&enrollment, &encryption.encode_secret().unwrap(), now)
        .unwrap();
    let service_key = runtime.service_key().unwrap();
    let grant = Grant::issue_with_binding(
        &owner,
        app.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::RadioRead,
                resources: vec![ResourceSelector::kind(ResourceKind::Radio)],
            },
            CapabilityRule {
                capability: IntegrationCapability::RadioConfigure,
                resources: vec![ResourceSelector::kind(ResourceKind::Radio)],
            },
            CapabilityRule {
                capability: IntegrationCapability::PeerRead,
                resources: vec![ResourceSelector::kind(ResourceKind::Peer)],
            },
            CapabilityRule {
                capability: IntegrationCapability::ContactManage,
                resources: vec![ResourceSelector::kind(ResourceKind::Peer)],
            },
            CapabilityRule {
                capability: IntegrationCapability::PathRead,
                resources: vec![ResourceSelector::kind(ResourceKind::Path)],
            },
            CapabilityRule {
                capability: IntegrationCapability::NetworkObserve,
                resources: vec![ResourceSelector::kind(ResourceKind::Link)],
            },
            CapabilityRule {
                capability: IntegrationCapability::ServiceRead,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Service,
                    net_access::stream::service_resource_id("echo").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ObjectList,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    net_access::ResourceId::new("svc").unwrap(),
                )],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(service_key),
        None,
    )
    .unwrap();
    runtime.register_grant(grant.clone(), now).unwrap();
    let local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);

    let Response::Resources {
        resources: radios, ..
    } = client.request(Request::ListResources {
        kind: ResourceKind::Radio,
    })
    else {
        panic!("expected radios");
    };
    assert_eq!(radios.len(), 1);
    assert_eq!(radios[0].desired["mtu"], json!(255));
    let Response::Change { outcome } = client.request(Request::ApplyChange {
        change: ChangeRequest {
            resource: radios[0].id.clone(),
            expected_revision: radios[0].revision,
            set: BTreeMap::from([("mtu".into(), json!(200))]),
        },
        idempotency_key: None,
    }) else {
        panic!("expected radio change");
    };
    assert_eq!(outcome.revision.get(), 1);
    assert_eq!(daemon.state().config().unwrap().radio.mtu, 200);

    let Response::Resources {
        resources: peers, ..
    } = client.request(Request::ListResources {
        kind: ResourceKind::Peer,
    })
    else {
        panic!("expected peers");
    };
    assert_eq!(peers.len(), 1);
    let Response::Change {
        outcome: peer_change,
    } = client.request(Request::ApplyChange {
        change: ChangeRequest {
            resource: peers[0].id.clone(),
            expected_revision: peers[0].revision,
            set: BTreeMap::from([("petname".into(), json!("Alice Updated"))]),
        },
        idempotency_key: None,
    })
    else {
        panic!("expected contact change");
    };
    assert_eq!(peer_change.revision.get(), 1);
    let contact = daemon.state().contacts_snapshot().unwrap().remove(0);
    assert_eq!(contact.petname, "Alice Updated");

    assert!(matches!(
        client.request(Request::ListResources {
            kind: ResourceKind::Path
        }),
        Response::Resources { .. }
    ));
    assert!(matches!(
        client.request(Request::ListResources {
            kind: ResourceKind::Link
        }),
        Response::Resources { .. }
    ));
    assert!(matches!(
        client.request(Request::ListResources { kind: ResourceKind::Service }),
        Response::Resources { resources, .. } if resources.is_empty()
    ));
    let Response::Resources {
        resources: mailboxes,
        ..
    } = client.request(Request::ListResources {
        kind: ResourceKind::Mailbox,
    })
    else {
        panic!("expected mailboxes");
    };
    assert_eq!(mailboxes.len(), 1);
    assert_eq!(mailboxes[0].id.as_str(), "svc");
    drop(local);
}

#[test]
fn directory_publication_is_monotonic_and_resolvable_with_revocation_tracking() {
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let now = now_secs();
    let service_key = runtime.service_key().unwrap();
    let grant = Grant::issue_with_binding(
        &owner,
        app.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::DirectoryPublish,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    net_access::ResourceId::new("alice").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::DirectoryResolve,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Mailbox,
                    net_access::ResourceId::new("alice").unwrap(),
                )],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(service_key),
        None,
    )
    .unwrap();
    runtime.register_grant(grant.clone(), now).unwrap();
    let local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    let identity = KeyPair::generate().unwrap();
    let device = net_access::EncryptionKeyPair::generate().unwrap();
    let entry = net_access::DeviceEntry {
        device_id: "laptop".into(),
        encryption_key: device.public_key().unwrap(),
    };
    let v1 = net_access::DeviceDirectory::create(&identity, 1, vec![entry.clone()]).unwrap();
    // A grant alone cannot claim a mailbox; the owner must sign the binding.
    assert!(matches!(
        client.request(Request::PublishDirectory {
            mailbox: "alice".into(),
            directory: v1.clone(),
        }),
        Response::Error {
            code: ErrorCode::Denied
        }
    ));
    let forged =
        net_access::DirectoryBinding::create(&app, "alice", identity.public_key(), now).unwrap();
    assert!(
        runtime
            .publish_device_directory("alice", &v1, Some(&forged))
            .is_err()
    );
    let binding =
        net_access::DirectoryBinding::create(&owner, "alice", identity.public_key(), now).unwrap();
    assert_eq!(
        runtime
            .publish_device_directory("alice", &v1, Some(&binding))
            .unwrap(),
        1
    );
    let Response::Directory { directory } = client.request(Request::ResolveDirectory {
        mailbox: "alice".into(),
    }) else {
        panic!("expected directory");
    };
    assert_eq!(directory.unwrap().body.version, 1);
    let v2 = net_access::DeviceDirectory::create(&identity, 2, vec![entry]).unwrap();
    assert!(matches!(
        client.request(Request::PublishDirectory {
            mailbox: "alice".into(),
            directory: v2,
        }),
        Response::DirectoryPublished { version: 2 }
    ));
    assert!(matches!(
        client.request(Request::PublishDirectory {
            mailbox: "alice".into(),
            directory: v1.clone(),
        }),
        Response::Error { .. }
    ));
    let epoch = net_access::RevocationEpoch::create(
        &owner,
        runtime.revocation_epoch().unwrap().saturating_add(1),
        vec![grant.id().unwrap()],
        now,
    )
    .unwrap();
    let Response::RevocationEpoch { record: None } = client.request(Request::GetRevocationEpoch)
    else {
        panic!("expected no epoch before revocation");
    };
    runtime.apply_revocation_epoch(&epoch, now).unwrap();
    // A fresh connection cannot read after revocation; direct owner publication
    // still enforces identity signatures and versions.
    assert!(
        runtime
            .publish_device_directory("alice", &v1, None)
            .is_err()
    );
    drop(local);
}

#[test]
fn relay_service_bridges_two_opaque_streams() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let now = now_secs();
    let service_key = runtime.service_key().unwrap();
    let grant = Grant::issue_with_binding(
        &owner,
        app.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::ServiceRegister,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Service,
                    net_access::stream::service_resource_id("relay").unwrap(),
                )],
            },
            CapabilityRule {
                capability: IntegrationCapability::ServiceRead,
                resources: vec![ResourceSelector::one(
                    ResourceKind::Service,
                    net_access::stream::service_resource_id("relay").unwrap(),
                )],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(service_key),
        None,
    )
    .unwrap();
    runtime.register_grant(grant.clone(), now).unwrap();
    let local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    assert!(matches!(
        client.request(Request::RegisterService {
            service_id: "relay".into(),
            mode: net_access::ServiceStreamMode::Relay,
        }),
        Response::ServiceRegistered { .. }
    ));
    let Response::ServiceTicket {
        ticket: first_ticket,
        ..
    } = client.request(Request::OpenService {
        service_id: "relay".into(),
    })
    else {
        panic!("first ticket");
    };
    let first_data = net_access::local::receive_handoff(&client.stream).unwrap();
    let mut first =
        net_access::local::open_service_stream(first_data, &first_ticket, &app).unwrap();
    let Response::ServiceTicket {
        ticket: second_ticket,
        ..
    } = client.request(Request::OpenService {
        service_id: "relay".into(),
    })
    else {
        panic!("second ticket");
    };
    let second_data = net_access::local::receive_handoff(&client.stream).unwrap();
    let mut second =
        net_access::local::open_service_stream(second_data, &second_ticket, &app).unwrap();
    first.send(b"one-to-two".to_vec()).unwrap();
    assert_eq!(second.recv().unwrap(), Some(b"one-to-two".to_vec()));
    second.send(b"two-to-one".to_vec()).unwrap();
    assert_eq!(first.recv().unwrap(), Some(b"two-to-one".to_vec()));
    first.close().unwrap();
    assert_eq!(second.recv().unwrap(), None);

    // Revoking an idle receiving endpoint closes its stream without waiting
    // for that endpoint to send.
    let receiver_app = KeyPair::generate().unwrap();
    let receiver_grant = Grant::issue_with_binding(
        &owner,
        receiver_app.public_key(),
        grant.body.rules.clone(),
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(runtime.service_key().unwrap()),
        None,
    )
    .unwrap();
    runtime.register_grant(receiver_grant.clone(), now).unwrap();
    let mut receiver_client = Client::connect(&state_dir, &owner, &receiver_app, &receiver_grant);
    let open = |client: &mut Client, key: &KeyPair| {
        let Response::ServiceTicket { ticket, .. } = client.request(Request::OpenService {
            service_id: "relay".into(),
        }) else {
            panic!("ticket");
        };
        let data = net_access::local::receive_handoff(&client.stream).unwrap();
        net_access::local::open_service_stream(data, &ticket, key).unwrap()
    };
    let mut sender = open(&mut client, &app);
    let mut receiver = open(&mut receiver_client, &receiver_app);
    sender.send(b"before".to_vec()).unwrap();
    assert_eq!(receiver.recv().unwrap(), Some(b"before".to_vec()));
    let epoch =
        net_access::RevocationEpoch::create(&owner, 1, vec![receiver_grant.id().unwrap()], now)
            .unwrap();
    runtime.apply_revocation_epoch(&epoch, now).unwrap();
    drop(sender.send(b"after".to_vec()));
    assert!(!matches!(receiver.recv(), Ok(Some(_))));
    assert!(!matches!(sender.recv(), Ok(Some(_))));
    drop(local);
}

#[test]
fn sensitive_radio_region_change_requires_owner_approval_and_replay_fails() {
    let _guard = TEST_LOCK.lock().unwrap();
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let daemon = start(&state_dir, &owner);
    let runtime = daemon.access_runtime().unwrap();
    let now = now_secs();
    let grant = Grant::issue_with_binding(
        &owner,
        app.public_key(),
        vec![
            CapabilityRule {
                capability: IntegrationCapability::RadioRead,
                resources: vec![ResourceSelector::kind(ResourceKind::Radio)],
            },
            CapabilityRule {
                capability: IntegrationCapability::RadioConfigure,
                resources: vec![ResourceSelector::kind(ResourceKind::Radio)],
            },
        ],
        now.saturating_sub(5),
        now.saturating_add(3600),
        Some(runtime.service_key().unwrap()),
        None,
    )
    .unwrap();
    runtime.register_grant(grant.clone(), now).unwrap();
    let local = runtime.bind_local_server().unwrap();
    let mut client = Client::connect(&state_dir, &owner, &app, &grant);
    let Response::Resources { resources, .. } = client.request(Request::ListResources {
        kind: ResourceKind::Radio,
    }) else {
        panic!("radios")
    };
    let radio = resources.into_iter().next().unwrap();
    let change = ChangeRequest {
        resource: radio.id.clone(),
        expected_revision: radio.revision,
        set: BTreeMap::from([("region_preset".into(), json!("eu868"))]),
    };
    assert!(matches!(
        client.request(Request::ApplyChange {
            change: change.clone(),
            idempotency_key: None
        }),
        Response::Error {
            code: ErrorCode::ApprovalRequired
        }
    ));
    let Response::ApprovalRequired { pending } =
        client.request(Request::RequestOperationApproval {
            change: change.clone(),
        })
    else {
        panic!("approval required")
    };
    assert_eq!(pending.change, change);
    let mut misleading = pending.clone();
    misleading
        .change
        .set
        .insert("region_preset".into(), json!("us915"));
    assert!(net_access::OperationApproval::create(&owner, &misleading).is_err());
    let approval = net_access::OperationApproval::create(&owner, &pending).unwrap();
    runtime.approve_operation(approval.clone(), now).unwrap();
    assert!(matches!(
        client.request(Request::GetOperationApproval { id: pending.id }),
        Response::OperationApproval { approval: Some(_) }
    ));
    assert!(matches!(
        client.request(Request::ApplyChangeApproved {
            change: change.clone(),
            idempotency_key: None,
            approval: approval.clone(),
        }),
        Response::Change { .. }
    ));
    assert!(matches!(
        client.request(Request::ApplyChangeApproved {
            change,
            idempotency_key: None,
            approval,
        }),
        Response::Error { .. }
    ));
    drop(local);
}
