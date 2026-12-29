// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable signed access, revocation, resource, and object state tests.

#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_alloc,
    clippy::format_push_string,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    reason = "tests use concise fixture setup and assertions"
)]

use std::collections::{BTreeMap, BTreeSet};

use net_access::{
    AccessService, CapabilityRule, ContentMode, EncryptionKeyPair, Grant, IntegrationCapability,
    KeyPair, ObjectDocument, ObjectMetadata, ObjectStore, Recipient, RecipientKey, ResourceId,
    ResourceKind, ResourceSchema, ResourceSelector, ResourceStore, StateFile,
};
use serde_json::json;

fn path() -> std::path::PathBuf {
    let nonce = net_crypto::random_array::<8>().unwrap();
    let name = net_crypto::hash::sha384(&nonce)
        .unwrap()
        .iter()
        .take(8)
        .fold(String::new(), |mut value, byte| {
            value.push_str(&format!("{byte:02x}"));
            value
        });
    std::env::temp_dir().join(format!("ql-access-state-{name}.json"))
}

#[test]
fn restart_restores_grants_revocations_resources_and_objects() {
    let now = 100;
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let iface = ResourceId::new("iface-1").unwrap();
    let mut resources = ResourceStore::default();
    resources
        .register(
            ResourceKind::Interface,
            iface.clone(),
            ResourceSchema {
                managed_fields: BTreeSet::from(["enabled".to_owned()]),
                secret_fields: BTreeSet::new(),
            },
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .unwrap();
    let change = net_access::ChangeRequest {
        resource: iface,
        expected_revision: net_access::ResourceRevision::default(),
        set: BTreeMap::from([("enabled".to_owned(), json!(true))]),
    };
    resources.apply(&change, Some("change-1")).unwrap();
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
            filename: "file.bin".into(),
            media_type: "application/octet-stream".into(),
            length: 3,
        },
        b"abc",
        now,
        now + 1000,
    )
    .unwrap();
    let mut objects = ObjectStore::default();
    objects.put(object, now).unwrap();
    let rules = vec![CapabilityRule {
        capability: IntegrationCapability::NetworkObserve,
        resources: vec![ResourceSelector::kind(ResourceKind::Node)],
    }];
    let first = Grant::issue(&owner, app.public_key(), rules.clone(), now, now + 1000).unwrap();
    let second = Grant::issue(&owner, app.public_key(), rules, now, now + 1000).unwrap();
    let first_id = first.id().unwrap();
    let second_id = second.id().unwrap();
    let mut service = AccessService::new(owner.duplicate().unwrap(), resources, objects).unwrap();
    service.register_grant(first, now).unwrap();
    service.register_grant(second, now).unwrap();
    service.revoke_grant(&first_id).unwrap();
    let state = StateFile::new(path());
    state.save(&service, &owner).unwrap();
    let restored = state.load(owner.duplicate().unwrap(), now + 10).unwrap();
    let snapshot = restored.snapshot().unwrap();
    assert!(snapshot.revoked.contains(&first_id));
    assert!(!snapshot.revoked.contains(&second_id));
    assert_eq!(snapshot.resources.len(), 1);
    assert_eq!(snapshot.objects.len(), 1);
    assert_eq!(snapshot.resources[0].snapshot.revision.get(), 1);
    drop(std::fs::remove_file(state.path()));
}

#[test]
fn tampered_state_fails_authentication() {
    let now = 100;
    let owner = KeyPair::generate().unwrap();
    let service = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        ObjectStore::default(),
    )
    .unwrap();
    let state = StateFile::new(path());
    state.save(&service, &owner).unwrap();
    let text = std::fs::read_to_string(state.path()).unwrap();
    let tampered = text.replacen("\"version\":1", "\"version\":2", 1);
    assert_ne!(text, tampered);
    std::fs::write(state.path(), tampered).unwrap();
    assert!(state.load(owner.duplicate().unwrap(), now).is_err());
    drop(std::fs::remove_file(state.path()));
}

#[test]
fn tickets_from_an_earlier_process_generation_are_rejected() {
    let now = 100;
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let object = ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &[RecipientKey {
            key_id: EncryptionKeyPair::generate().unwrap().key_id().to_owned(),
            key: EncryptionKeyPair::generate().unwrap().public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "file.bin".into(),
            media_type: "application/octet-stream".into(),
            length: 3,
        },
        b"abc",
        now,
        now + 1000,
    )
    .unwrap();
    let grant = Grant::issue(
        &owner,
        app.public_key(),
        vec![CapabilityRule {
            capability: IntegrationCapability::ObjectTransfer,
            resources: vec![ResourceSelector::one(
                ResourceKind::Object,
                net_access::transfer::object_resource_id(&object.id).unwrap(),
            )],
        }],
        now,
        now + 1000,
    )
    .unwrap();
    let grant_id = grant.id().unwrap();
    let mut first = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        ObjectStore::default(),
    )
    .unwrap();
    first.register_grant(grant.clone(), now).unwrap();
    let mut objects = ObjectStore::default();
    objects.put(object.clone(), now).unwrap();
    let mut second = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        objects,
    )
    .unwrap();
    second.register_grant(grant, now).unwrap();
    let ticket = net_access::TransferTicket::issue(
        &owner,
        first.boot_epoch(),
        grant_id,
        app.public_key(),
        object.id,
        "alice".into(),
        0,
        1,
        net_access::TransferPurpose::Read,
        now,
        60,
    )
    .unwrap();
    assert!(second.consume_ticket(&ticket, now + 1).is_err());
}

#[test]
#[allow(clippy::format_collect, reason = "test path fixture")]
fn interrupted_state_write_leaves_previous_snapshot_and_ignores_staging_files() {
    let path = std::env::temp_dir().join(format!(
        "ql-access-crash-{}.json",
        net_crypto::random_array::<8>()
            .unwrap()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ));
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let now = 100;
    let grant = Grant::issue(
        &owner,
        app.public_key(),
        vec![CapabilityRule {
            capability: IntegrationCapability::NetworkObserve,
            resources: vec![ResourceSelector::kind(ResourceKind::Node)],
        }],
        now,
        now + 1000,
    )
    .unwrap();
    let grant_id = grant.id().unwrap();
    let mut service = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        ObjectStore::default(),
    )
    .unwrap();
    service.register_grant(grant, now).unwrap();
    let state = StateFile::new(&path);
    state.save(&service, &owner).unwrap();
    // Crash while staging next snapshot: hidden temp file remains, committed
    // state is still the previous complete snapshot.
    let staging = path.with_file_name(format!(
        ".access-state-crash-{}.tmp",
        net_crypto::random_array::<8>().unwrap()[0]
    ));
    std::fs::write(&staging, b"{\"partial\":").unwrap();
    let loaded = state.load(owner.duplicate().unwrap(), now + 1).unwrap();
    assert!(loaded.snapshot().unwrap().revoked.is_empty());
    // A torn final file is rejected instead of partially restored.
    std::fs::write(&path, b"{\"partial\":").unwrap();
    assert!(state.load(owner.duplicate().unwrap(), now + 1).is_err());
    // A lower revocation epoch than the durable marker is rejected even if the
    // signed state file itself is valid and restored from backup.
    service.revoke_grant(&grant_id).unwrap();
    state.save(&service, &owner).unwrap();
    let old = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        ObjectStore::default(),
    )
    .unwrap();
    state.save(&old, &owner).unwrap();
    // `save` refuses to lower the separate epoch marker by leaving it intact.
    assert!(state.load(owner.duplicate().unwrap(), now + 2).is_err());
    drop(std::fs::remove_file(&path));
    drop(std::fs::remove_file(&staging));
}

#[test]
fn state_written_before_newer_fields_existed_still_loads() {
    let path = path();
    let owner = KeyPair::generate().unwrap();
    let service = AccessService::new(
        owner.duplicate().unwrap(),
        ResourceStore::default(),
        ObjectStore::default(),
    )
    .unwrap();
    let encoded = serde_json::to_string(&service.snapshot().unwrap()).unwrap();
    let legacy = encoded.replace(
        ",\"device_directories\":[],\"revocation_record\":null,\"operations\":[]",
        "",
    );
    assert_ne!(legacy, encoded);
    let mut message = b"quantlinks.integration.state.v1\0".to_vec();
    message.extend_from_slice(legacy.as_bytes());
    let signature = serde_json::to_string(&owner.sign(&message).unwrap()).unwrap();
    std::fs::write(
        &path,
        format!("{{\"snapshot\":{legacy},\"signature\":{signature}}}"),
    )
    .unwrap();
    let loaded = StateFile::new(&path).load(owner, 100).unwrap();
    assert_eq!(loaded.revocation_epoch(), 0);
    drop(std::fs::remove_file(&path));
}
