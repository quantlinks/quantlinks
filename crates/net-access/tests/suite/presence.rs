// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner presence: field policy, decisions, and authorization.

use net_access::IntegrationCapability as C;
use net_access::ResourceKind as K;
use net_access::command::{OwnerCommand, SignedCommand};
use net_access::identity::DirectoryTerms;
use net_access::presence::*;
use serde_json::{Value, json};

use super::*;

const RADIO: [&str; 8] = [
    "region_preset",
    "frequency_hz",
    "bandwidth_khz",
    "tx_power_dbm",
    "spreading_factor",
    "coding_rate",
    "device",
    "kind",
];

struct Fixture {
    owner: KeyPair,
    service: Shared,
    invited: Arc<Mutex<Vec<PairingInvitation>>>,
}

fn strict() -> PresencePolicy {
    PresencePolicy {
        enrollment: true,
        grant_requests: true,
        invitation_requests: true,
    }
}

fn fixture() -> Fixture {
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let invited: Arc<Mutex<Vec<PairingInvitation>>> = Arc::default();
    let sink = invited.clone();
    {
        let mut guard = service.lock().unwrap();
        guard.set_invitation_admission(move |invitation, _| {
            sink.lock().unwrap().push(invitation);
            Ok(())
        });
        let values = |fields: &[&str]| -> BTreeMap<String, Value> {
            fields.iter().map(|f| (f.to_string(), json!(1))).collect()
        };
        // Misdeclared as routine: the fixed rules still apply.
        let mut radio = RADIO.to_vec();
        radio.push("mtu");
        guard
            .resources_mut()
            .register(
                K::Radio,
                ResourceId::new("radio").unwrap(),
                ResourceSchema::declare(&radio, &["guarded"]).with_secrets(&["psk"]),
                values(&radio),
                BTreeMap::new(),
            )
            .unwrap();
        guard
            .resources_mut()
            .register(
                K::Peer,
                ResourceId::new("peer").unwrap(),
                ResourceSchema::declare(&["petname", "verified", "blocked"], &[]),
                values(&["petname", "verified", "blocked"]),
                BTreeMap::new(),
            )
            .unwrap();
    }
    Fixture {
        owner,
        service,
        invited,
    }
}

fn status(result: Result<Response, AccessError>) -> OperationStatus {
    match result.unwrap() {
        Response::Operation { operation } => *operation,
        other => panic!("{other:?}"),
    }
}

fn proposal(proposal: Proposal) -> Request {
    Request::ProposeOperation {
        proposal: Box::new(proposal),
    }
}

fn apply(change: &ChangeRequest) -> Request {
    Request::ApplyChange {
        change: change.clone(),
        idempotency_key: None,
    }
}

fn get(pending: &PendingOperation) -> Request {
    Request::GetOperation {
        id: pending.body.id.clone(),
    }
}

fn cancel(pending: &PendingOperation) -> Request {
    Request::CancelOperation {
        id: pending.body.id.clone(),
    }
}

fn ask(subject: &KeyPair) -> GrantProposal {
    GrantProposal {
        subject: subject.public_key(),
        label: "helper".into(),
        rules: vec![rule(C::NetworkObserve, K::Node)],
        lifetime_secs: 600,
    }
}

fn invite() -> Request {
    proposal(Proposal::Invitation {
        invitation: InvitationProposal {
            endpoint: "192.0.2.1:7000".into(),
            lifetime_secs: 300,
        },
    })
}

fn entry(name: &str) -> DeviceEntry {
    DeviceEntry {
        device_id: name.into(),
        encryption_key: EncryptionKeyPair::generate().unwrap().public_key().unwrap(),
    }
}

impl Fixture {
    fn client(&self) -> ServerConnection {
        session(&self.service, &self.owner, all_rules())
    }

    fn command(&self, action: OwnerCommand) -> Result<u64, AccessError> {
        let mut service = self.service.lock().unwrap();
        let sequence = service.settings().sequence + 1;
        let command = SignedCommand::create(
            &self.owner,
            &service.server_key(),
            sequence,
            NOW + 60,
            action,
        )
        .unwrap();
        service.apply_command(&command, NOW)
    }

    fn policy(&self, policy: PresencePolicy) {
        self.command(OwnerCommand::SetPresence { policy }).unwrap();
    }

    fn resource(&self, id: &str) -> ResourceSnapshot {
        let id = ResourceId::new(id).unwrap();
        self.service
            .lock()
            .unwrap()
            .resource_records()
            .into_iter()
            .map(|record| record.snapshot)
            .find(|snapshot| snapshot.id == id)
            .unwrap()
    }

    fn change(&self, id: &str, field: &str, value: i64) -> ChangeRequest {
        let snapshot = self.resource(id);
        ChangeRequest {
            resource: snapshot.id,
            expected_revision: snapshot.revision,
            set: BTreeMap::from([(field.to_owned(), json!(value))]),
        }
    }

    fn queue(&self, client: &mut ServerConnection, value: i64) -> PendingOperation {
        status(client.request(apply(&self.change("radio", "tx_power_dbm", value)), NOW)).pending
    }

    fn node(&self) -> NodeIdentity {
        NodeIdentity {
            owner: self.owner.public_key(),
            service: self.service.lock().unwrap().server_key(),
            certificate: vec![7; 64],
        }
    }

    fn decision(&self, pending: &PendingOperation, approved: bool) -> OperationDecision {
        let mut provider = PassphrasePresence::new(Some(|| self.owner.duplicate()));
        OperationDecision::sign(
            &mut provider,
            &self.node(),
            pending,
            &pending.digest,
            approved,
            NOW,
        )
        .unwrap()
    }

    fn decide(&self, decision: OperationDecision, now: u64) -> Result<OperationState, AccessError> {
        self.service
            .lock()
            .unwrap()
            .decide(decision, now)
            .map(|settled| settled.status)
    }

    fn open(&self) -> usize {
        self.service.lock().unwrap().pending_operations(NOW).len()
    }

    fn host(&self) -> (KeyPair, DeviceDirectory) {
        let root = KeyPair::generate().unwrap();
        let directory = DeviceDirectory::issue(
            &root,
            DirectoryTerms {
                version: 1,
                expires_at: NOW + 5000,
                host: None,
                devices: vec![entry("phone")],
                node_devices: Vec::new(),
            },
        )
        .unwrap();
        let binding =
            DirectoryBinding::create(&self.owner, "home", root.public_key(), NOW).unwrap();
        self.service
            .lock()
            .unwrap()
            .publish_device_directory_owner("home", &directory, Some(&binding))
            .unwrap();
        (root, directory)
    }
}

fn publish(directory: &DeviceDirectory) -> Request {
    Request::PublishDirectory {
        mailbox: "home".into(),
        directory: directory.clone(),
    }
}

#[test]
fn sensitive_fields_wait_for_the_owner() {
    let f = fixture();
    let mut client = f.client();
    let fields = RADIO.iter().map(|field| ("radio", *field)).chain([
        ("radio", "guarded"),
        ("peer", "verified"),
        ("peer", "blocked"),
    ]);
    for (id, field) in fields {
        let change = f.change(id, field, 20);
        let pending = status(client.request(apply(&change), NOW)).pending;
        assert_eq!(f.resource(id).revision, change.expected_revision);
        let review = pending.review().unwrap();
        assert_eq!(
            (review.resource.as_str(), review.revision),
            (id, change.expected_revision.get())
        );
        assert_eq!(review.lines[0].field, field);
        assert_eq!(review.lines[0].after, json!(20));
        status(client.request(cancel(&pending), NOW));
    }
    // A routine field cannot smuggle a sensitive one along, and unknown
    // or secret fields are refused outright.
    let mut mixed = f.change("peer", "petname", 3);
    mixed.set.insert("verified".into(), json!(true));
    status(client.request(apply(&mixed), NOW));
    for (id, field) in [("radio", "psk"), ("radio", "region"), ("peer", "trusted")] {
        let change = f.change(id, field, 3);
        assert!(matches!(
            client.request(apply(&change), NOW),
            Err(AccessError::Invalid(_))
        ));
        assert!(
            client
                .request(proposal(Proposal::Change { change }), NOW)
                .is_err()
        );
    }
    for (id, field) in [("radio", "mtu"), ("peer", "petname")] {
        let change = f.change(id, field, 9);
        assert!(matches!(
            client.request(apply(&change), NOW),
            Ok(Response::Change { .. })
        ));
    }
}

#[test]
fn undeclared_sensitivity_fails_closed() {
    let mut schema = ResourceSchema::declare(&["a"], &["b"]);
    let change = |field: &str| ChangeRequest {
        resource: ResourceId::new("x").unwrap(),
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([(field.to_owned(), json!(1))]),
    };
    assert_eq!(schema.needs_approval(K::Interface, &change("a")), Ok(false));
    assert_eq!(schema.needs_approval(K::Interface, &change("b")), Ok(true));
    schema.sensitivity.clear();
    assert_eq!(schema.needs_approval(K::Interface, &change("a")), Ok(true));
    assert!(schema.needs_approval(K::Interface, &change("c")).is_err());
}

#[test]
fn decisions_apply_once_to_the_reviewed_operation() {
    let f = fixture();
    let mut client = f.client();
    let change = f.change("radio", "tx_power_dbm", 14);
    let keyed = Request::ApplyChange {
        change: change.clone(),
        idempotency_key: Some("k".into()),
    };
    let pending = status(client.request(keyed.clone(), NOW)).pending;
    assert_eq!(status(client.request(keyed.clone(), NOW)).pending, pending);
    assert_eq!(f.queue(&mut client, 14), pending);
    let reused = Request::ApplyChange {
        change: f.change("radio", "tx_power_dbm", 15),
        idempotency_key: Some("k".into()),
    };
    assert!(client.request(reused, NOW).is_err());

    // The reviewer sees a different value than the digest covers.
    let mut shown = pending.clone();
    if let Operation::Change { change, .. } = &mut shown.body.operation {
        change.set.insert("tx_power_dbm".into(), json!(2));
    }
    assert!(shown.review().is_err());
    let sign = |provider: &mut dyn PresenceProvider, op: &PendingOperation, digest: &str, now| {
        OperationDecision::sign(provider, &f.node(), op, digest, true, now)
    };
    let present = || PassphrasePresence::new(Some(|| f.owner.duplicate()));
    assert!(sign(&mut present(), &shown, &pending.digest, NOW).is_err());
    assert_eq!(
        sign(&mut present(), &pending, &"0".repeat(96), NOW),
        Err(AccessError::Conflict)
    );
    assert_eq!(
        sign(
            &mut present(),
            &pending,
            &pending.digest,
            pending.body.expires_at
        ),
        Err(AccessError::Expired)
    );
    let mut absent = PassphrasePresence::new(None::<fn() -> Result<KeyPair, AccessError>>);
    assert!(sign(&mut absent, &pending, &pending.digest, NOW).is_err());
    let mut stranger = PassphrasePresence::new(Some(KeyPair::generate));
    assert!(sign(&mut stranger, &pending, &pending.digest, NOW).is_err());

    let good = f.decision(&pending, true);
    let mut altered = good.clone();
    altered.body.revision += 1;
    assert_eq!(f.decide(altered, NOW), Err(AccessError::Authentication));
    let raw = |key: &KeyPair, op: &PendingOperation, until| {
        OperationDecision::sign_raw(key, op, true, Artifact::None, until).unwrap()
    };
    let until = pending.body.expires_at;
    assert!(
        f.decide(raw(&KeyPair::generate().unwrap(), &pending, until), NOW)
            .is_err()
    );
    let mut other_revision = pending.clone();
    other_revision.body.revision += 1;
    assert!(
        f.decide(raw(&f.owner, &other_revision, until), NOW)
            .is_err()
    );
    let mut other_digest = pending.clone();
    other_digest.digest = "0".repeat(96);
    assert!(f.decide(raw(&f.owner, &other_digest, until), NOW).is_err());
    let mut other_node = pending.clone();
    other_node.body.service = KeyPair::generate().unwrap().public_key().identifier();
    assert_eq!(
        f.decide(raw(&f.owner, &other_node, until), NOW),
        Err(AccessError::BindingMismatch)
    );
    assert_eq!(
        f.decide(raw(&f.owner, &pending, until + 1), NOW),
        Err(AccessError::Expired)
    );
    assert_eq!(
        f.decide(raw(&f.owner, &pending, NOW + 5), NOW + 5),
        Err(AccessError::Expired)
    );
    assert_eq!(f.resource("radio").revision, change.expected_revision);

    assert!(matches!(
        f.decide(good.clone(), NOW),
        Ok(OperationState::Applied { .. })
    ));
    assert_eq!(f.resource("radio").desired["tx_power_dbm"], json!(14));
    assert!(matches!(
        status(client.request(get(&pending), NOW)).status,
        OperationState::Applied {
            result: Executed::Change { .. }
        }
    ));
    assert_eq!(f.decide(good, NOW), Err(AccessError::Conflict));
    assert!(matches!(
        client.request(keyed, NOW),
        Ok(Response::Change { outcome }) if outcome.replayed
    ));
    assert!(matches!(
        client.request(Request::ListOperations, NOW),
        Ok(Response::Operations { operations }) if operations[0].stage == Stage::Applied
    ));
}

#[test]
fn denied_cancelled_expired_stale_and_revoked_operations_fail_closed() {
    let f = fixture();
    let mut client = f.client();
    let start = f.resource("radio").desired;

    let denied = f.queue(&mut client, 2);
    let mut flipped = f.decision(&denied, false);
    let denial = flipped.clone();
    flipped.body.approved = true;
    assert!(f.decide(flipped, NOW).is_err());
    assert_eq!(f.decide(denial, NOW), Ok(OperationState::Denied));
    assert_eq!(
        f.decide(f.decision(&denied, true), NOW),
        Err(AccessError::Conflict)
    );

    let cancelled = f.queue(&mut client, 3);
    assert_eq!(
        status(client.request(cancel(&cancelled), NOW)).status,
        OperationState::Cancelled
    );
    assert_eq!(
        client.request(cancel(&cancelled), NOW),
        Err(AccessError::Conflict)
    );
    assert!(f.decide(f.decision(&cancelled, true), NOW).is_err());

    let expired = f.queue(&mut client, 4);
    let late = expired.body.expires_at;
    assert_eq!(
        f.decide(f.decision(&expired, true), late),
        Err(AccessError::Expired)
    );
    assert_eq!(
        status(client.request(get(&expired), late)).status,
        OperationState::Expired
    );
    assert_eq!(
        client.request(cancel(&expired), late),
        Err(AccessError::Expired)
    );

    let stale = f.queue(&mut client, 5);
    assert_eq!(f.resource("radio").desired, start);
    client
        .request(apply(&f.change("radio", "mtu", 8)), NOW)
        .unwrap();
    assert_eq!(
        f.decide(f.decision(&stale, true), NOW),
        Ok(OperationState::Failed {
            code: ErrorCode::Conflict
        })
    );
    assert_eq!(
        client.request(
            apply(&ChangeRequest {
                resource: stale.body.resource.clone(),
                expected_revision: ResourceRevision::default(),
                set: BTreeMap::from([("kind".to_owned(), json!(1))]),
            }),
            NOW
        ),
        Err(AccessError::Conflict)
    );

    let revoked = f.queue(&mut client, 6);
    assert_eq!(f.open(), 1);
    f.service
        .lock()
        .unwrap()
        .revoke_grant(&revoked.body.grant_id)
        .unwrap();
    assert_eq!(f.open(), 0);
    assert!(f.decide(f.decision(&revoked, true), NOW).is_err());
    assert_eq!(f.resource("radio").desired["tx_power_dbm"], json!(1));
}

#[test]
fn clients_are_capped() {
    let f = fixture();
    let app = KeyPair::generate().unwrap();
    let first = grant(&f.service, &f.owner, &app, all_rules());
    let second = grant(&f.service, &f.owner, &app, all_rules());
    let mut one = connect(&f.service, &first, &app).unwrap();
    let mut two = connect(&f.service, &second, &app).unwrap();
    let held: Vec<_> = [0_i64; MAX_PENDING_PER_CLIENT]
        .into_iter()
        .zip(0..)
        .map(|(_, n)| f.queue(&mut one, 10 + n))
        .collect();
    let extra = apply(&f.change("peer", "verified", 4));
    assert!(one.request(extra.clone(), NOW).is_err());
    // A second grant for the same application shares the cap.
    assert!(two.request(extra.clone(), NOW).is_err());
    status(one.request(cancel(&held[0]), NOW));
    status(two.request(extra, NOW));
    for client in 1..MAX_PENDING_OPERATIONS / MAX_PENDING_PER_CLIENT {
        let mut more = f.client();
        for n in 0..MAX_PENDING_PER_CLIENT {
            f.queue(&mut more, i64::try_from(100 * client + n).unwrap());
        }
    }
    let mut last = f.client();
    assert!(
        last.request(apply(&f.change("peer", "blocked", 4)), NOW)
            .is_err()
    );
}

#[test]
fn approval_requests_follow_the_authorization_matrix() {
    let f = fixture();
    f.policy(strict());
    let (root, directory) = f.host();
    let next = directory
        .with_added_device(&root, 2, entry("laptop"))
        .unwrap();
    let cases = [
        (
            proposal(Proposal::Change {
                change: f.change("radio", "mtu", 3),
            }),
            C::RadioConfigure,
        ),
        (
            proposal(Proposal::Enrollment {
                mailbox: "home".into(),
                directory: Box::new(next.clone()),
            }),
            C::DirectoryPublish,
        ),
        (
            proposal(Proposal::Grant { grant: ask(&root) }),
            C::AccessRequest,
        ),
        (invite(), C::AccessRequest),
    ];
    for candidate in all_rules() {
        let mut client = session(&f.service, &f.owner, vec![candidate.clone()]);
        for (request, needed) in &cases {
            assert_eq!(
                allowed(&client.request(request.clone(), NOW)),
                candidate.capability == *needed,
                "{candidate:?}"
            );
        }
        assert!(allowed(&client.request(Request::ListOperations, NOW)));
    }

    let mut mine = f.client();
    let mut theirs = f.client();
    let pending = f.queue(&mut mine, 30);
    assert_eq!(theirs.request(get(&pending), NOW), Err(AccessError::Denied));
    assert_eq!(
        theirs.request(cancel(&pending), NOW),
        Err(AccessError::Denied)
    );
    assert!(matches!(
        theirs.request(Request::ListOperations, NOW),
        Ok(Response::Operations { operations }) if operations.is_empty()
    ));

    let app = KeyPair::generate().unwrap();
    let grant = grant(&f.service, &f.owner, &app, all_rules());
    let handshake = Handshake::new(grant.id().unwrap(), &app.public_key())
        .unwrap()
        .offering(&[]);
    let mut legacy = ServerConnection::new(f.service.clone());
    let challenge = legacy.challenge(handshake.hello()).unwrap();
    let proof = handshake
        .answer(&grant.body.issuer, &challenge, &app)
        .unwrap();
    legacy
        .complete(handshake.hello(), &challenge, &proof, NOW, 3600)
        .unwrap();
    for (request, _) in &cases {
        assert_eq!(
            legacy.request(request.clone(), NOW),
            Ok(Response::Error {
                code: ErrorCode::Unsupported
            })
        );
    }
    assert_eq!(
        legacy.request(apply(&f.change("radio", "device", 3)), NOW),
        Err(AccessError::ApprovalRequired)
    );
    assert_eq!(
        legacy.request(publish(&next), NOW),
        Err(AccessError::ApprovalRequired)
    );
    assert_eq!(
        legacy.request(Request::ListOperations, NOW),
        Ok(Response::Error {
            code: ErrorCode::Unsupported
        })
    );

    f.service
        .lock()
        .unwrap()
        .revoke_grant(&pending.body.grant_id)
        .unwrap();
    for request in [
        get(&pending),
        cancel(&pending),
        Request::ListOperations,
        invite(),
    ] {
        assert!(!allowed(&mine.request(request, NOW)));
    }
}

#[test]
fn enrollment_policy_covers_client_and_admin_paths() {
    let f = fixture();
    let mut client = f.client();
    let (root, first) = f.host();
    let second = first.with_added_device(&root, 2, entry("laptop")).unwrap();
    assert_eq!(
        client.request(publish(&second), NOW),
        Ok(Response::DirectoryPublished { version: 2 })
    );
    f.policy(strict());

    let third = second.with_added_device(&root, 3, entry("tablet")).unwrap();
    let rival = second.with_added_device(&root, 3, entry("watch")).unwrap();
    let pending = status(client.request(publish(&third), NOW)).pending;
    let losing = status(client.request(publish(&rival), NOW)).pending;
    let review = pending.review().unwrap();
    assert!(
        review
            .lines
            .iter()
            .any(|line| line.field == "add device tablet")
    );
    assert!(matches!(
        f.decide(f.decision(&pending, true), NOW),
        Ok(OperationState::Applied {
            result: Executed::Enrollment { version: 3 }
        })
    ));
    assert_eq!(
        f.decide(f.decision(&losing, true), NOW),
        Ok(OperationState::Failed {
            code: ErrorCode::Conflict
        })
    );

    // The unsigned admin path cannot get around the policy.
    let fourth = third.with_added_device(&root, 4, entry("desk")).unwrap();
    let fifth = fourth.with_removed_device(&root, 5, "desk").unwrap();
    let node = f.node().service;
    let now = channel::unix_now();
    let mut service = f.service.lock().unwrap();
    assert_eq!(
        service.publish_device_directory_owner("home", &fourth, None),
        Err(AccessError::ApprovalRequired)
    );
    let wrong = DirectoryConsent::create(&f.owner, &node, "home", &fifth, now).unwrap();
    assert!(
        service
            .publish_directory_consented("home", &fourth, None, Some(&wrong))
            .is_err()
    );
    let forged = DirectoryConsent::create(&root, &node, "home", &fourth, now).unwrap();
    assert!(
        service
            .publish_directory_consented("home", &fourth, None, Some(&forged))
            .is_err()
    );
    let consent = DirectoryConsent::create(&f.owner, &node, "home", &fourth, now).unwrap();
    assert_eq!(
        service.publish_directory_consented("home", &fourth, None, Some(&consent)),
        Ok(4)
    );
    drop(service);
    // Removing a device stays immediate.
    assert_eq!(
        client.request(publish(&fifth), NOW),
        Ok(Response::DirectoryPublished { version: 5 })
    );
}

#[test]
fn grants_and_invitations_need_policy_and_matching_artifacts() {
    let f = fixture();
    let mut client = f.client();
    let helper = KeyPair::generate().unwrap();
    let request = proposal(Proposal::Grant {
        grant: ask(&helper),
    });
    assert_eq!(
        client.request(request.clone(), NOW),
        Err(AccessError::Denied)
    );
    assert_eq!(client.request(invite(), NOW), Err(AccessError::Denied));
    assert!(
        f.command(OwnerCommand::SetRemote {
            listen: Some("nowhere".into())
        })
        .is_err()
    );
    f.policy(strict());

    let pending = status(client.request(request.clone(), NOW)).pending;
    let until = pending.body.expires_at;
    let wider = Grant::issue_with_binding(
        &f.owner,
        helper.public_key(),
        all_rules(),
        NOW,
        NOW + 600,
        Some(f.node().service),
        None,
    )
    .unwrap();
    for artifact in [
        Artifact::None,
        Artifact::Grant {
            grant: Box::new(wider),
        },
    ] {
        let decision =
            OperationDecision::sign_raw(&f.owner, &pending, true, artifact, until).unwrap();
        assert_eq!(f.decide(decision, NOW), Err(AccessError::Authentication));
    }
    let mut swapped = f.decision(&pending, true);
    swapped.artifact = f.decision(&pending, true).artifact;
    assert_eq!(f.decide(swapped, NOW), Err(AccessError::Authentication));
    let Ok(OperationState::Applied {
        result: Executed::Grant { grant },
    }) = f.decide(f.decision(&pending, true), NOW)
    else {
        panic!("grant")
    };
    connect(&f.service, &grant, &helper).unwrap();

    let pending = status(client.request(invite(), NOW)).pending;
    let Ok(OperationState::Applied {
        result: Executed::Invitation { invitation },
    }) = f.decide(f.decision(&pending, true), NOW)
    else {
        panic!("invitation")
    };
    assert_eq!(*f.invited.lock().unwrap(), [*invitation]);

    // Turning the policy off strands what was already proposed.
    let pending = status(client.request(request, NOW)).pending;
    f.policy(PresencePolicy::default());
    assert_eq!(
        f.decide(f.decision(&pending, true), NOW),
        Ok(OperationState::Failed {
            code: ErrorCode::Denied
        })
    );
}
