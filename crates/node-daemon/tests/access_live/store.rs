// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable access state across hard restarts of `netd`.

use net_access::protocol::OutboxEntry;
use net_access::store::{AccessStore, RedbStore, Table};

use super::*;

pub(super) fn lan_config() -> String {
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
    document.to_toml().unwrap()
}

#[test]
fn acknowledged_state_survives_sigkill() {
    let mut node = Node::start_with(&lan_config());
    let mut rules = object_rules();
    rules.push(rule(
        IntegrationCapability::InterfaceRead,
        ResourceKind::Interface,
    ));
    rules.push(rule(
        IntegrationCapability::InterfaceConfigure,
        ResourceKind::Interface,
    ));
    let app = node.app(rules);
    let key = node.enroll("news");
    let bytes = content(400_000, 3);
    let object = seal(&key, ContentMode::ServiceTerminated, "news", &bytes);

    let mut client = node.client(&app);
    client
        .upload(&object, Some("unreachable-peer"), |_| true)
        .unwrap();
    let interface = client
        .list_resources(ResourceKind::Interface)
        .unwrap()
        .remove(0);
    let set = std::collections::BTreeMap::from([("mtu".to_owned(), serde_json::json!(200))]);
    client
        .apply_change(
            interface.id.clone(),
            interface.revision,
            set.clone(),
            Some("edit".into()),
        )
        .unwrap();
    node.kill();

    let store = RedbStore::open(&node.dir.join("access/store")).unwrap();
    let records = store.load().unwrap();
    let pending: Vec<OutboxEntry> = records
        .iter()
        .filter(|((table, _), _)| *table == Table::Outbox)
        .map(|(_, value)| serde_json::from_slice(value).unwrap())
        .collect();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].object_id, object.id);
    assert!(!records.keys().any(|(table, _)| *table == Table::Intents));
    drop(store);

    let stray = node.dir.join("access/store/blobs/.leftover.tmp");
    std::fs::write(&stray, b"partial").unwrap();
    node.boot();
    assert!(!stray.exists());
    let mut client = node.client(&app);
    assert_eq!(
        client.download(&object.id, "news", None).unwrap().plaintext,
        bytes
    );
    let replay = client
        .apply_change(interface.id, interface.revision, set, Some("edit".into()))
        .unwrap();
    assert!(replay.replayed);
    let AdminResponse::Snapshot { snapshot } = node.admin(AdminRequest::Snapshot) else {
        panic!("no snapshot");
    };
    assert_eq!(snapshot.grants.len(), 1);
}

#[test]
fn version_one_state_is_migrated_at_startup() {
    let mut node = Node::start();
    let app = node.app(object_rules());
    let AdminResponse::Snapshot { snapshot } = node.admin(AdminRequest::Snapshot) else {
        panic!("no snapshot");
    };
    node.kill();
    let access = node.dir.join("access");
    std::fs::remove_dir_all(access.join("store")).unwrap();
    let server =
        KeyPair::decode_secret(&std::fs::read(access.join("server.key")).unwrap()).unwrap();
    net_access::StateFile::new(access.join("state.json"))
        .save_snapshot(&snapshot, &server)
        .unwrap();
    let key = EncryptionKeyPair::generate().unwrap();
    let keys = std::collections::BTreeMap::from([("news", key.encode_secret().unwrap())]);
    std::fs::write(
        access.join("service-keys.json"),
        serde_json::to_vec(&keys).unwrap(),
    )
    .unwrap();

    node.boot();
    assert!(!access.join("state.json").exists());
    assert!(!access.join("service-keys.json").exists());
    assert!(access.join("state.json.migrated").exists());
    node.kill();
    node.boot();
    node.client(&app).list_objects("news").unwrap();
    let AdminResponse::Services { services } = node.admin(AdminRequest::ListServices) else {
        panic!("no services");
    };
    assert_eq!(services[0].key_id, key.key_id());
}
