// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner presence enforced by a running `netd`.

use std::collections::BTreeMap;

use net_access::IntegrationCapability as C;
use net_access::ResourceKind as K;
use net_access::command::{OwnerCommand, SignedCommand};
use net_access::presence::*;
use net_access::{ChangeRequest, DeviceDirectory, DeviceEntry, ResourceSnapshot};
use net_access_client::Submission;
use serde_json::{Value, json};

use super::*;

fn rules() -> Vec<CapabilityRule> {
    [
        (C::RadioRead, K::Radio),
        (C::RadioConfigure, K::Radio),
        (C::PeerRead, K::Peer),
        (C::ContactManage, K::Peer),
        (C::InterfaceRead, K::Interface),
        (C::InterfaceConfigure, K::Interface),
        (C::DirectoryResolve, K::Mailbox),
        (C::DirectoryPublish, K::Mailbox),
        (C::AccessRequest, K::Node),
    ]
    .into_iter()
    .map(|(capability, kind)| rule(capability, kind))
    .collect()
}

/// Uses the credentials a thief would copy from `netd-session.json`.
fn with_session(node: &Node, action: &str) -> String {
    let path = node.dir.join("netd-session.json");
    let session: Value = wait_for("session file", || {
        serde_json::from_slice(&std::fs::read(&path).ok()?).ok()
    });
    let endpoint = node_daemon::LocalEndpoint::for_state_dir(&node.dir, "desktop");
    let request = node_daemon::LocalRequest::new(
        session["bearer_token"].as_str().unwrap(),
        node_daemon::LocalCall::MutateContact {
            session_chain: serde_json::from_value(session["admin_chain"].clone()).unwrap(),
            action: action.into(),
            peer: "peer-1".into(),
            petname: "Alice".into(),
            claimed_name: "alice".into(),
            endpoint: String::new(),
            idempotency_key: unique(),
        },
    );
    let response = wait_for("local api", || {
        node_daemon::LocalClient::call(&endpoint, &request).ok()
    });
    assert!(response.ok, "{response:?}");
    session["bearer_token"].as_str().unwrap().to_owned()
}

fn one(client: &mut AccessClient, kind: K) -> ResourceSnapshot {
    client.list_resources(kind).unwrap().remove(0)
}

fn change(target: &ResourceSnapshot, field: &str, value: Value) -> ChangeRequest {
    ChangeRequest {
        resource: target.id.clone(),
        expected_revision: target.revision,
        set: BTreeMap::from([(field.to_owned(), value)]),
    }
}

fn waiting<T: std::fmt::Debug>(submitted: Submission<T>) -> PendingOperation {
    match submitted {
        Submission::Pending(status) => status.pending,
        Submission::Done(done) => panic!("applied without approval: {done:?}"),
    }
}

fn decision(node: &Node, listed: &PendingOperation, approved: bool) -> AdminRequest {
    let mut provider = PassphrasePresence::new(Some(|| node.owner.duplicate()));
    let identity = NodeIdentity {
        owner: node.owner.public_key(),
        service: node.service.clone(),
        certificate: node.certificate.clone(),
    };
    let decision = OperationDecision::sign(
        &mut provider,
        &identity,
        listed,
        &listed.digest,
        approved,
        unix_now(),
    )
    .unwrap();
    AdminRequest::SubmitDecision {
        decision: Box::new(decision),
    }
}

fn settle(node: &Node, request: AdminRequest) -> OperationState {
    match node.admin(request) {
        AdminResponse::Decided { operation } => operation.status,
        other => panic!("{other:?}"),
    }
}

fn listed(node: &Node) -> Vec<PendingOperation> {
    match node.admin(AdminRequest::ListPendingOperations) {
        AdminResponse::PendingOperations { pending } => pending,
        other => panic!("{other:?}"),
    }
}

fn entry(name: &str) -> DeviceEntry {
    DeviceEntry {
        device_id: name.into(),
        encryption_key: EncryptionKeyPair::generate().unwrap().public_key().unwrap(),
    }
}

fn strict() -> OwnerCommand {
    OwnerCommand::SetPresence {
        policy: PresencePolicy {
            enrollment: true,
            grant_requests: true,
            invitation_requests: true,
        },
    }
}

#[test]
fn sensitive_changes_wait_for_a_single_owner_decision() {
    let node = Node::start_with(&super::store::lan_config());
    with_session(&node, "upsert");
    let app = node.app(rules());
    let mut client = node.client(&app);

    // Routine changes apply at once.
    let interface = one(&mut client, K::Interface);
    let routine = client
        .submit_change(change(&interface, "mtu", json!(200)), None)
        .unwrap();
    assert!(matches!(routine, Submission::Done(_)));
    let radio = one(&mut client, K::Radio);
    let routine = client
        .submit_change(change(&radio, "mtu", json!(200)), None)
        .unwrap();
    assert!(matches!(routine, Submission::Done(_)));

    let radio = one(&mut client, K::Radio);
    let peer = one(&mut client, K::Peer);
    assert!(
        client
            .submit_change(change(&peer, "note", json!("x")), None)
            .is_err()
    );
    let region = waiting(
        client
            .submit_change(
                change(&radio, "region_preset", json!("eu868")),
                Some("r".into()),
            )
            .unwrap(),
    );
    let trust = waiting(
        client
            .submit_change(change(&peer, "verified", json!(true)), None)
            .unwrap(),
    );
    assert_eq!(one(&mut client, K::Radio).revision, radio.revision);
    assert_eq!(one(&mut client, K::Peer).desired["verified"], json!(false));
    assert_eq!(client.operations().unwrap().len(), 2);

    let shown = listed(&node);
    assert!(shown.contains(&region) && shown.contains(&trust));
    let review = region.review().unwrap();
    assert_eq!(review.revision, radio.revision.get());
    assert_eq!(
        review.lines[0].before,
        radio
            .desired
            .get("region_preset")
            .cloned()
            .unwrap_or_default()
    );
    assert_eq!(review.lines[0].after, json!("eu868"));

    let approval = decision(&node, &region, true);
    assert!(matches!(
        settle(&node, approval.clone()),
        OperationState::Applied { .. }
    ));
    assert_eq!(node.try_admin(approval), Err(AccessError::Conflict));
    let applied = one(&mut client, K::Radio);
    assert_eq!(applied.desired["region_preset"], json!("eu868"));
    assert!(matches!(
        client.operation(&region.body.id).unwrap().status,
        OperationState::Applied { .. }
    ));

    assert_eq!(
        settle(&node, decision(&node, &trust, false)),
        OperationState::Denied
    );
    let dropped = waiting(
        client
            .submit_change(change(&peer, "blocked", json!(true)), None)
            .unwrap(),
    );
    assert_eq!(
        client.cancel_operation(&dropped.body.id).unwrap().status,
        OperationState::Cancelled
    );
    assert!(node.try_admin(decision(&node, &dropped, true)).is_err());

    // The contact moved after the request.
    let stale = waiting(
        client
            .submit_change(change(&peer, "blocked", json!(true)), None)
            .unwrap(),
    );
    client
        .submit_change(change(&peer, "petname", json!("Ally")), None)
        .unwrap();
    assert_eq!(
        settle(&node, decision(&node, &stale, true)),
        OperationState::Failed {
            code: net_access::ErrorCode::Conflict
        }
    );
    let peer = one(&mut client, K::Peer);
    let fresh = waiting(
        client
            .submit_change(change(&peer, "verified", json!(true)), None)
            .unwrap(),
    );
    assert!(matches!(
        settle(&node, decision(&node, &fresh, true)),
        OperationState::Applied { .. }
    ));
    assert_eq!(one(&mut client, K::Peer).desired["verified"], json!(true));

    // The same flow works over the remote carrier.
    let address = node.remote();
    let mut remote = node.remote_client(address, &app);
    let device = waiting(
        remote
            .submit_change(change(&applied, "device", json!("/dev/ttyUSB9")), None)
            .unwrap(),
    );
    assert_eq!(
        settle(&node, decision(&node, &device, false)),
        OperationState::Denied
    );
    assert_eq!(
        remote.operation(&device.body.id).unwrap().status,
        OperationState::Denied
    );
    node.command(OwnerCommand::SetRemote { listen: None });
    assert!(matches!(
        node.admin(AdminRequest::RemoteStatus),
        AdminResponse::RemoteStatus { enabled: false, .. }
    ));
}

#[test]
fn a_stolen_session_file_cannot_grant_or_enroll() {
    let mut node = Node::start();
    node.command(strict());
    let root = KeyPair::generate().unwrap();
    let first = DeviceDirectory::create(&root, 1, vec![entry("laptop")]).unwrap();
    let publication =
        |directory: &DeviceDirectory, binding, consent| AdminRequest::PublishDeviceDirectory {
            mailbox: "ana".into(),
            directory: directory.clone(),
            binding,
            consent,
        };
    let binding =
        net_access::DirectoryBinding::create(&node.owner, "ana", root.public_key(), unix_now())
            .unwrap();
    node.admin(publication(&first, Some(binding), None));
    // The policy survives a restart.
    node.kill();
    drop(std::fs::remove_file(node.dir.join("netd-session.json")));
    node.boot();
    assert!(node.settings().presence.enrollment);
    let token = with_session(&node, "upsert");
    assert!(!token.is_empty(), "the stolen session is live");

    let app = node.app(rules());
    let mut client = node.client(&app);
    let thief = KeyPair::generate().unwrap();
    let now = unix_now();
    let second = first
        .with_added_device(&root, 2, entry("intruder"))
        .unwrap();
    let terms = GrantProposal {
        subject: thief.public_key(),
        label: "thief".into(),
        rules: vec![rule(C::NetworkObserve, K::Node)],
        lifetime_secs: 600,
    };
    let granting = client
        .propose(Proposal::Grant {
            grant: terms.clone(),
        })
        .unwrap()
        .pending;
    let enrolling = waiting(client.submit_directory("ana", &second).unwrap());

    let forged = Grant::issue_with_binding(
        &thief,
        thief.public_key(),
        terms.rules.clone(),
        now,
        now + 600,
        Some(node.service.clone()),
        None,
    )
    .unwrap();
    let loosen = SignedCommand::create(
        &thief,
        &node.service,
        node.settings().sequence + 1,
        now + 60,
        OwnerCommand::SetPresence {
            policy: PresencePolicy::default(),
        },
    )
    .unwrap();
    let enable = SignedCommand::create(
        &thief,
        &node.service,
        node.settings().sequence + 1,
        now + 60,
        OwnerCommand::SetRemote {
            listen: Some("127.0.0.1:0".into()),
        },
    )
    .unwrap();
    let signed = |op: &PendingOperation, artifact| AdminRequest::SubmitDecision {
        decision: Box::new(
            OperationDecision::sign_raw(&thief, op, true, artifact, op.body.expires_at).unwrap(),
        ),
    };
    // A genuine grant with the issuer swapped in.
    let mut swapped = forged.clone();
    swapped.body.issuer = node.owner.public_key();
    let consent = DirectoryConsent::create(&thief, &node.service, "ana", &second, now).unwrap();
    for attempt in [
        AdminRequest::RegisterGrant { grant: forged },
        AdminRequest::RegisterGrant {
            grant: swapped.clone(),
        },
        AdminRequest::SubmitCommand { command: loosen },
        AdminRequest::SubmitCommand { command: enable },
        publication(&second, None, None),
        publication(&second, None, Some(consent)),
        signed(
            &granting,
            Artifact::Grant {
                grant: Box::new(swapped),
            },
        ),
        signed(&enrolling, Artifact::None),
    ] {
        assert!(node.try_admin(attempt).is_err());
    }
    // Nor the old unsigned listener toggle.
    assert!(
        serde_json::from_value::<AdminRequest>(
            json!({"method": "enable-remote", "listen": "0.0.0.0:0"})
        )
        .is_err()
    );
    assert_eq!(listed(&node).len(), 2);
    assert_eq!(client.resolve_directory("ana").unwrap(), Some(first));

    for operation in [&granting, &enrolling] {
        settle(&node, decision(&node, operation, false));
    }
    assert_eq!(
        client
            .propose(Proposal::Enrollment {
                mailbox: "ana".into(),
                directory: Box::new(second.clone())
            })
            .unwrap()
            .status,
        OperationState::Pending
    );

    let granted = client
        .propose(Proposal::Grant { grant: terms })
        .unwrap()
        .pending;
    assert!(matches!(
        settle(&node, decision(&node, &granted, true)),
        OperationState::Applied { .. }
    ));
    let OperationState::Applied {
        result: Executed::Grant { grant },
    } = client.operation(&granted.body.id).unwrap().status
    else {
        panic!("grant")
    };
    node.state.enroll(&grant).unwrap();
    let mut helper = node.client(&App {
        key: thief,
        grant: *grant,
    });
    one(&mut helper, K::Node);

    let invited = client
        .propose(Proposal::Invitation {
            invitation: InvitationProposal {
                endpoint: "127.0.0.1:7443".into(),
                lifetime_secs: 300,
            },
        })
        .unwrap()
        .pending;
    assert!(matches!(
        settle(&node, decision(&node, &invited, true)),
        OperationState::Applied { .. }
    ));
    assert!(
        matches!(node.admin(AdminRequest::ListInvitations), AdminResponse::Invitations { invitations } if invitations.len() == 1)
    );
    let consent =
        DirectoryConsent::create(&node.owner, &node.service, "ana", &second, now).unwrap();
    node.admin(publication(&second, None, Some(consent)));
}
