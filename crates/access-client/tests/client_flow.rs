// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Public client SDK end-to-end: local pairing, scoped resource access, ranged
//! object download, local device decryption, and atomic save.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::format_push_string,
    clippy::std_instead_of_alloc,
    clippy::too_many_lines,
    reason = "integration fixture uses concise setup and assertions"
)]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use net_access::{
    CapabilityRule, ContentMode, EncryptionKeyPair, IntegrationCapability, KeyPair, ObjectDocument,
    ObjectMetadata, PairingRequest, Recipient, RecipientKey, ResourceKind, ResourceSelector,
};
use net_access_client::{
    AccessClient, LocalAccessClient, LocalPairingSession, verify_and_save_object,
};
use net_local_ipc::LocalEndpoint;

fn temp_dir() -> PathBuf {
    let nonce = net_crypto::random_array::<8>().unwrap();
    let mut suffix = String::new();
    for byte in nonce {
        suffix.push_str(&format!("{byte:02x}"));
    }
    let path = PathBuf::from(format!("/tmp/qlcli-{suffix}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn client_pairs_downloads_decrypts_and_saves_without_daemon_credentials() {
    let state_dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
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
    let sealed = serde_json::to_vec(&object).unwrap();
    let sealed_len = u64::try_from(sealed.len()).unwrap();

    let daemon = node_daemon::Daemon::start(
        node_daemon::DaemonConfig::new(
            node_daemon::NodeRole::Desktop,
            Box::new(node_daemon::MockHostNetwork::new()),
            Box::new(node_daemon::FileJournal::new(
                state_dir.join("journal.json"),
            )),
        )
        .with_state_dir(state_dir.clone())
        .with_access_owner(owner.public_key()),
    )
    .unwrap();
    let runtime = daemon.access_runtime().unwrap().clone();
    let _pairing = node_daemon::AccessPairingServer::bind(&state_dir, runtime.clone()).unwrap();
    let _control = runtime.bind_local_server().unwrap();
    runtime
        .service()
        .lock()
        .unwrap()
        .receive_object(object.clone(), now)
        .unwrap();

    let request = PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let mut pairing = LocalPairingSession::begin(
        LocalEndpoint::for_state_dir(&state_dir, "access-pairing"),
        request,
    )
    .unwrap();
    let pending = pairing.pending().clone();
    let approval = pending
        .ceremony
        .approve_bound(
            &owner,
            runtime.service_key().unwrap(),
            pending.id,
            vec![
                CapabilityRule {
                    capability: IntegrationCapability::NetworkObserve,
                    resources: vec![ResourceSelector::kind(ResourceKind::Node)],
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
                    resources: vec![ResourceSelector::one(
                        ResourceKind::Object,
                        net_access::transfer::object_resource_id(&object.id).unwrap(),
                    )],
                },
            ],
            now,
            now + 3600,
        )
        .unwrap();
    runtime
        .complete_pairing(&pending.id, &approval, now)
        .unwrap();
    let grant = pairing.poll(now).unwrap().unwrap();
    grant.verify(&owner.public_key(), now).unwrap();

    let local = LocalAccessClient::connect(&runtime.local_control_path(), &grant, app).unwrap();
    let mut client = AccessClient::Local(local);
    let resources = client.list_resources(ResourceKind::Node).unwrap();
    assert_eq!(resources.len(), 1);

    let downloaded = client
        .download_range(&object.id, "alice", 0, sealed_len)
        .unwrap();
    assert_eq!(downloaded, sealed);
    let destination = state_dir.join("saved").join("manual.pdf");
    let saved = verify_and_save_object(&downloaded, Some(&device), now, &destination).unwrap();
    assert_eq!(saved.destination, destination);
    assert_eq!(std::fs::read(&destination).unwrap(), b"hello");
    assert_eq!(saved.opened.unwrap().metadata.filename, "manual.pdf");
}
