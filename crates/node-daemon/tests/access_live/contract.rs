// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Interoperation with the independently written client.

use access_conformance::Signer;
use access_conformance::content::{Device, Header, seal_object};
use access_conformance::session::{Credentials, Session};

use super::*;

#[test]
fn independent_client_passes_the_reference_scenario() {
    let steps = access_conformance::scenario::run(std::path::Path::new(env!("CARGO_BIN_EXE_netd")))
        .unwrap();
    assert_eq!(steps.len(), 8);
}

#[test]
fn substitute_daemons_fail_the_reference_scenario() {
    assert!(access_conformance::scenario::run(std::path::Path::new("/usr/bin/true")).is_err());
}

#[test]
fn both_clients_exchange_objects() {
    let node = Node::start();
    let sdk = node.app(object_rules());
    let signer = Signer::generate().unwrap();
    let now = unix_now();
    let grant = Grant::issue_with_binding(
        &node.owner,
        PublicKey::new(signer.public().to_vec()).unwrap(),
        object_rules(),
        now - 5,
        now + 3600,
        Some(node.service.clone()),
        None,
    )
    .unwrap();
    node.admin(AdminRequest::RegisterGrant {
        grant: grant.clone(),
    });
    let mut credentials = Credentials::new(
        &serde_json::to_value(&grant).unwrap(),
        node.owner.public_key().as_bytes(),
    )
    .unwrap();
    assert_eq!(credentials.grant_id(), grant.id().unwrap().as_str());
    let mut other = Session::connect(&node.control(), &signer, &mut credentials).unwrap();
    let mut client = node.client(&sdk);

    let device = EncryptionKeyPair::generate().unwrap();
    let bytes = content(600_000, 5);
    let sealed = seal_object(
        &signer,
        false,
        "mail",
        device.public_key().unwrap().as_bytes(),
        &bytes,
        now,
    )
    .unwrap();
    let id = ObjectDocument::decode(&sealed).unwrap().id;
    other.upload(&sealed, "mail").unwrap();
    assert_eq!(
        client
            .download(&id, "mail", Some(&device))
            .unwrap()
            .plaintext,
        bytes
    );

    let recipient = Device::generate().unwrap();
    let key = net_access::EncryptionKey::new(recipient.public().to_vec()).unwrap();
    let object = ObjectDocument::seal(
        &sdk.key,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "mail".into(),
        },
        &[RecipientKey {
            key_id: key.key_id().unwrap(),
            key,
        }],
        ObjectMetadata {
            filename: "back.bin".into(),
            media_type: "application/octet-stream".into(),
            length: 1000,
        },
        &bytes[..1000],
        now,
        now + 600,
    )
    .unwrap();
    client.upload(&object, None, |_| true).unwrap();
    let reserved = other
        .reserve_read(object.id.as_bytes(), "mail", 0, 0)
        .unwrap();
    let fetched = other.read(reserved).unwrap();
    assert_eq!(Header::object(&fetched, now).unwrap().id(), id_of(&object));
    assert_eq!(recipient.open(&fetched, now).unwrap(), bytes[..1000]);
    other.close().unwrap();
}

fn id_of(object: &ObjectDocument) -> &[u8] {
    object.id.as_bytes()
}

#[test]
fn narrowed_clients_stay_narrow_after_reconnecting() {
    use net_access_client::{Endpoint, ReconnectingClient};
    let mut node = Node::start();
    let app = node.app(vec![
        rule(IntegrationCapability::ObjectList, ResourceKind::Mailbox),
        rule(
            IntegrationCapability::DirectoryResolve,
            ResourceKind::Mailbox,
        ),
    ]);
    let mut client = ReconnectingClient::connect(
        Endpoint::Local(node.control()),
        app.grant.clone(),
        app.key.duplicate().unwrap(),
        &node.state,
    )
    .unwrap();
    assert!(client.client().unwrap().list_objects("mail").is_ok());
    client
        .attenuate(vec![rule(
            IntegrationCapability::DirectoryResolve,
            ResourceKind::Mailbox,
        )])
        .unwrap();
    assert_eq!(
        client.client().unwrap().list_objects("mail").err(),
        Some(AccessError::Denied)
    );
    node.kill();
    node.boot();
    assert_eq!(
        client.retry(|c| c.list_objects("mail")).err(),
        Some(AccessError::Denied)
    );
    assert!(client.retry(|c| c.resolve_directory("mail")).is_ok());
}
