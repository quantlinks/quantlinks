// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
use net_access::{Request, RevocationEpoch, ServiceStreamMode};
use net_access_client::{AccessClientState, Endpoint, ReconnectingClient};

use super::*;

fn rules() -> Vec<CapabilityRule> {
    let mut rules = object_rules();
    rules.push(rule(
        IntegrationCapability::ServiceRead,
        ResourceKind::Service,
    ));
    rules.push(rule(
        IntegrationCapability::ServiceRegister,
        ResourceKind::Service,
    ));
    rules
}

pub(super) fn revoke(node: &Node, app: &App) -> u64 {
    let AdminResponse::Snapshot { snapshot } = node.admin(AdminRequest::Snapshot) else {
        panic!("no snapshot");
    };
    let mut revoked = snapshot.revoked;
    revoked.push(app.grant.id().unwrap());
    let epoch = snapshot.revocation_epoch + 1;
    let record = RevocationEpoch::create(&node.owner, epoch, revoked, unix_now()).unwrap();
    node.admin(AdminRequest::SubmitRevocation { record });
    epoch
}

fn redial(node: &Node, app: &App) -> Result<AccessClient, AccessError> {
    Endpoint::Local(node.control()).connect(&app.grant, app.key.duplicate().unwrap(), &node.state)
}

fn echo(client: &mut AccessClient) {
    client
        .request(Request::RegisterService {
            service_id: "echo".into(),
            mode: ServiceStreamMode::Echo,
        })
        .unwrap();
}

/// Copies directories and regular files, skipping the socket a killed node leaves on Unix.
fn copy(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn newer_epochs_propagate_and_revocation_cancels_live_channels() {
    let mut node = Node::start();
    let (keeper, victim, other) = (node.app(rules()), node.app(rules()), node.app(rules()));
    let address = node.remote();
    let mut idle = node.client(&keeper);
    let mut local = node.client(&victim);
    let mut remote = node.remote_client(address, &victim);
    echo(&mut idle);
    let device = EncryptionKeyPair::generate().unwrap();
    let object = seal(
        &device,
        ContentMode::PersonalEndpoint,
        "mail",
        &content(1000, 1),
    );
    local.upload(&object, None, |_| true).unwrap();
    let mut reader = local
        .open_object(&object.id, "mail", Some(&device))
        .unwrap();
    reader.read(&mut local, 0, 10).unwrap();

    let epoch = revoke(&node, &other);
    wait_for("epoch propagation", || {
        [&idle, &local, &remote]
            .iter()
            .all(|client| client.revocations().greatest_epoch() == epoch)
            .then_some(())
    });
    assert_eq!(node.state.epoch(&keeper.grant).unwrap(), epoch);
    assert_eq!(idle.revocation_epoch().unwrap().unwrap().epoch, epoch);

    let streams: Vec<_> = [&mut local, &mut remote]
        .into_iter()
        .map(|client| {
            let mut stream = client.open_service("echo").unwrap();
            stream.send(b"hi".to_vec()).unwrap();
            assert_eq!(stream.recv().unwrap().unwrap(), b"hi");
            std::thread::spawn(move || stream.recv())
        })
        .collect();
    let net_access::Response::Ticket { ticket } = remote
        .request(Request::RequestRead {
            object_id: object.id.clone(),
            mailbox: "mail".into(),
            offset: 0,
            length: 0,
        })
        .unwrap()
    else {
        panic!("no ticket");
    };
    let epoch = revoke(&node, &victim);
    for stream in streams {
        assert_eq!(stream.join().unwrap(), Err(AccessError::Revoked));
    }
    wait_for("stored revocation", || {
        (node.state.epoch(&victim.grant).unwrap() == epoch).then_some(())
    });
    assert!(node.state.is_revoked(&victim.grant).unwrap());
    assert_eq!(reader.read(&mut local, 0, 10), Err(AccessError::Revoked));
    assert_eq!(remote.download_ticket(&ticket), Err(AccessError::Revoked));
    assert_eq!(local.list_objects("mail").err(), Some(AccessError::Revoked));
    assert_eq!(idle.list_objects("mail").unwrap().len(), 1);

    node.kill();
    node.boot();
    let reopened = AccessClientState::open(node.dir.join("client")).unwrap();
    assert!(reopened.is_revoked(&victim.grant).unwrap());
    assert_eq!(redial(&node, &victim).err(), Some(AccessError::Revoked));
    // A client without that history learns it from the signed refusal.
    let fresh = AccessClientState::open(node.dir.join("fresh")).unwrap();
    fresh.enroll(&victim.grant).unwrap();
    let address = wait_for("restored listener", || {
        match node.admin(AdminRequest::RemoteStatus) {
            AdminResponse::RemoteStatus { listen, .. } => listen,
            _ => None,
        }
    })
    .parse()
    .unwrap();
    let refused = Endpoint::Remote {
        address,
        server_name: net_access::remote::tls_server_name().into(),
        certificate_der: node.certificate.clone(),
    }
    .connect(&victim.grant, victim.key.duplicate().unwrap(), &fresh);
    assert_eq!(refused.err(), Some(AccessError::Revoked));
    assert!(fresh.is_revoked(&victim.grant).unwrap());
    assert_eq!(node.client(&keeper).revocations().greatest_epoch(), epoch);
}

#[test]
fn rolled_back_server_is_refused_on_reconnect() {
    let mut node = Node::start();
    let (keeper, victim) = (node.app(rules()), node.app(rules()));
    let state_dir = scratch();
    let state = AccessClientState::open(state_dir.join("state")).unwrap();
    state.enroll(&keeper.grant).unwrap();
    let backup = state_dir.join("backup");
    node.kill();
    copy(&node.dir.join("access"), &backup);
    node.boot();

    let mut client = ReconnectingClient::connect(
        Endpoint::Local(node.control()),
        keeper.grant.clone(),
        keeper.key.duplicate().unwrap(),
        &state,
    )
    .unwrap();
    let epoch = revoke(&node, &victim);
    node.kill();
    node.boot();
    let seen = client.retry(|client| client.revocation_epoch()).unwrap();
    assert_eq!(seen.unwrap().epoch, epoch);
    assert_eq!(state.epoch(&keeper.grant).unwrap(), epoch);

    node.kill();
    std::fs::remove_dir_all(node.dir.join("access")).unwrap();
    copy(&backup, &node.dir.join("access"));
    node.boot();
    let result = client.retry(|client| client.list_objects("mail"));
    assert_eq!(result.err(), Some(AccessError::Rollback));
    drop(client);
    drop(state);

    let restarted = AccessClientState::open(state_dir.join("state")).unwrap();
    let again = Endpoint::Local(node.control()).connect(
        &keeper.grant,
        keeper.key.duplicate().unwrap(),
        &restarted,
    );
    assert_eq!(again.err(), Some(AccessError::Rollback));
    std::fs::remove_dir_all(state_dir).unwrap();
}

#[test]
fn missing_or_damaged_tracker_fails_closed() {
    let node = Node::start();
    let app = node.app(rules());
    let directory = node.dir.join("client");
    let file = directory.join("revocation.json");
    let good = std::fs::read(&file).unwrap();
    let mut client = node.client(&app);

    let mut flipped = good.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 1;
    for damaged in [good[..good.len() / 2].to_vec(), flipped, Vec::new()] {
        std::fs::write(&file, damaged).unwrap();
        assert!(matches!(
            AccessClientState::open(&directory),
            Err(AccessError::Storage(_))
        ));
        assert!(matches!(redial(&node, &app), Err(AccessError::Storage(_))));
        assert!(node.state.enroll(&app.grant).is_err());
    }
    // The background watch notices damage on an idle session.
    let tracker = client.revocations().clone();
    wait_for("watch to fail closed", || {
        tracker.guard().check().err().map(drop)
    });
    assert!(client.list_objects("mail").is_err());

    std::fs::remove_file(&file).unwrap();
    assert!(matches!(redial(&node, &app), Err(AccessError::Storage(_))));
    std::fs::write(&file, good).unwrap();
    redial(&node, &app).unwrap();
}
