// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Personal identities resolved and reached across two `netd` processes.

use net_access::identity::{DeviceRequest, DirectoryHost, DirectoryTerms};
use net_access::{DeviceDirectory, DeviceEntry};
use net_access_client::{
    AccessClientState, DirectoryResolver, ResolvedDirectory, SealedPersonalObject,
};

use super::delivery::{configure, free_port, linked, mailbox_rules, report};
use super::*;

fn enroll(device: &EncryptionKeyPair, name: &str) -> DeviceEntry {
    let request = DeviceRequest {
        device: DeviceEntry {
            device_id: name.into(),
            encryption_key: device.public_key().unwrap(),
        },
        node: false,
    };
    let shown = request.fingerprint().unwrap();
    let carried: DeviceRequest =
        serde_json::from_slice(&serde_json::to_vec(&request).unwrap()).unwrap();
    carried.confirm(&shown, false).unwrap()
}

fn message(resolved: &ResolvedDirectory, bytes: &[u8]) -> SealedPersonalObject {
    let now = unix_now();
    resolved
        .seal(
            &KeyPair::generate().unwrap(),
            "",
            ObjectMetadata {
                filename: "note.txt".into(),
                media_type: "text/plain".into(),
                length: bytes.len() as u64,
            },
            bytes,
            now - 5,
            now + 3600,
        )
        .unwrap()
}

fn resolved(client: &mut AccessClient, identity: &str, version: u64) -> ResolvedDirectory {
    let resolver = DirectoryResolver::of(client);
    wait_for("directory", || {
        match resolver.resolve_identity(client, identity) {
            Ok(found) if found.version == version => Some(found),
            Ok(_) | Err(AccessError::Invalid(_) | AccessError::Expired) => None,
            Err(error) => panic!("{error}"),
        }
    })
}

fn holds(dir: &std::path::Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            holds(&entry.path(), needle)
        } else if kind.is_file() {
            std::fs::read(entry.path())
                .unwrap_or_default()
                .windows(needle.len())
                .any(|window| window == needle)
        } else {
            false
        }
    })
}

#[test]
fn senders_reach_an_identity_hosted_by_another_node() {
    let (mut alpha, mut beta) = (Node::start(), Node::start());
    let alpha_id = report(&alpha).endpoint.unwrap();
    let beta_id = report(&beta).endpoint.unwrap();
    let (left, right) = (free_port(), free_port());
    configure(&mut alpha, left, right, &beta_id);
    configure(&mut beta, right, left, &alpha_id);
    linked(&alpha);
    linked(&beta);

    let root = KeyPair::generate().unwrap();
    let identity = root.public_key().identifier();
    let (laptop, phone) = (
        EncryptionKeyPair::generate().unwrap(),
        EncryptionKeyPair::generate().unwrap(),
    );
    let first = DeviceDirectory::issue(
        &root,
        DirectoryTerms {
            version: 1,
            expires_at: unix_now() + 3600,
            host: Some(DirectoryHost {
                endpoint: beta_id.clone(),
                mailbox: "ana".into(),
            }),
            devices: vec![enroll(&laptop, "laptop"), enroll(&phone, "phone")],
            node_devices: Vec::new(),
        },
    )
    .unwrap();
    let binding =
        net_access::DirectoryBinding::create(&beta.owner, "ana", root.public_key(), unix_now())
            .unwrap();
    beta.admin(AdminRequest::PublishDeviceDirectory {
        mailbox: "ana".into(),
        directory: first.clone(),
        binding: Some(binding),
        consent: None,
    });
    // The signed host keeps a captured directory off other nodes.
    let misplaced =
        net_access::DirectoryBinding::create(&alpha.owner, "ana", root.public_key(), unix_now())
            .unwrap();
    assert!(
        alpha
            .try_admin(AdminRequest::PublishDeviceDirectory {
                mailbox: "ana".into(),
                directory: first.clone(),
                binding: Some(misplaced),
                consent: None,
            })
            .is_err()
    );

    let mut rules = mailbox_rules("ana");
    rules.push(rule(
        IntegrationCapability::DirectoryResolve,
        ResourceKind::Mailbox,
    ));
    let sender = alpha.app(rules);
    let mut rules = mailbox_rules("ana");
    rules.push(rule(
        IntegrationCapability::DirectoryPublish,
        ResourceKind::Mailbox,
    ));
    rules.push(rule(
        IntegrationCapability::DirectoryResolve,
        ResourceKind::Mailbox,
    ));
    let laptop_app = beta.app(rules.clone());
    let phone_app = beta.app(rules);

    let stranger = alpha.app(mailbox_rules("ana"));
    assert_eq!(
        alpha.client(&stranger).lookup_identity(&identity),
        Err(AccessError::Denied)
    );

    // Sent while both recipient devices are offline.
    let mut client = alpha.client(&sender);
    let found = resolved(&mut client, &identity, 1);
    assert_eq!(found.destination.as_deref(), Some(beta_id.as_str()));
    let secret = b"meet at the north trailhead at dawn".repeat(20);
    let early = message(&found, &secret);
    assert_eq!(early.directory_version, 1);
    early.send(&mut client).unwrap();
    wait_for("delivery", || {
        (report(&alpha).delivered.len() == 1).then_some(())
    });

    let mut inbox = beta.client(&laptop_app);
    assert_eq!(inbox.list_objects("ana").unwrap().len(), 1);
    let opened = inbox
        .download(&early.document.id, "ana", Some(&laptop))
        .unwrap();
    assert_eq!(opened.plaintext, secret);
    assert!(!holds(&beta.dir.join("access"), &secret[..35]));
    assert!(!holds(&alpha.dir.join("access"), &secret[..35]));
    // A download without a device key yields only ciphertext.
    assert!(inbox.download(&early.document.id, "ana", None).is_err());
    assert!(inbox.resolve_directory("ana").unwrap().is_some());
    assert_eq!(client.resolve_directory("ana").unwrap(), None);

    // Removing the phone stops new wraps once the update propagates.
    let second = first.with_removed_device(&root, 2, "phone").unwrap();
    inbox.publish_directory("ana", &second).unwrap();
    let found = resolved(&mut client, &identity, 2);
    let later = message(&found, b"after removal");
    assert_eq!(later.directory_version, 2);
    assert_eq!(later.document.body.key_wraps.len(), 1);
    assert!(later.document.open(&phone, unix_now()).is_err());
    later.send(&mut client).unwrap();
    wait_for("second delivery", || {
        (inbox.list_objects("ana").unwrap().len() == 2).then_some(())
    });
    let mut removed = beta.client(&phone_app);
    assert!(
        removed
            .download(&later.document.id, "ana", Some(&phone))
            .is_err()
    );
    assert_eq!(
        removed
            .download(&early.document.id, "ana", Some(&phone))
            .unwrap()
            .plaintext,
        secret
    );
    assert!(inbox.publish_directory("ana", &first).is_err());

    // Both nodes and the sender remember across restarts, even with the
    // hosting node offline.
    drop((client, inbox, removed));
    beta.kill();
    alpha.kill();
    alpha.boot();
    alpha.state = AccessClientState::open(alpha.dir.join("client")).unwrap();
    let resolver = DirectoryResolver::new(&alpha.state);
    assert_eq!(resolver.greatest_version(&identity).unwrap(), Some(2));
    let mut client = alpha.client(&sender);
    resolved(&mut client, &identity, 2);
    assert_eq!(
        resolver.observe(first, unix_now()),
        Err(AccessError::Rollback)
    );

    // An expired successor retires the old one and fails closed.
    beta.boot();
    let mut inbox = beta.client(&laptop_app);
    assert_eq!(
        inbox.resolve_directory("ana").unwrap(),
        Some(second.clone())
    );
    let mut terms = second.terms();
    terms.version = 3;
    terms.expires_at = unix_now() + 12;
    let brief = DeviceDirectory::issue(&root, terms).unwrap();
    inbox.publish_directory("ana", &brief).unwrap();
    resolved(&mut client, &identity, 3);
    wait_for("expiry", || {
        match resolver.resolve_identity(&mut client, &identity) {
            Err(AccessError::Expired) => Some(()),
            other => {
                assert_eq!(other.unwrap().version, 3);
                None
            }
        }
    });
    assert_eq!(
        resolver.observe(second, unix_now()),
        Err(AccessError::Rollback)
    );
    let AdminResponse::Directories { directories } = alpha.admin(AdminRequest::ListDirectories)
    else {
        panic!("no directories");
    };
    assert_eq!(directories.len(), 1);
    assert!(!directories[0].local);

    std::fs::remove_file(alpha.dir.join("client/directories.json")).unwrap();
    assert!(matches!(
        resolver.observe(brief, unix_now()),
        Err(AccessError::Storage(_))
    ));
}
