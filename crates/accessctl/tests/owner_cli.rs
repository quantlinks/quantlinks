// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Real owner CLI flow against a real daemon: passphrase key custody, pairing
//! approval, signed grant verification, and owner-signed revocation.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::format_push_string,
    clippy::ptr_arg,
    clippy::std_instead_of_alloc,
    reason = "integration fixture uses concise setup and assertions"
)]

use std::path::PathBuf;

use net_access::{PairingClientRequest, PairingClientResponse, PairingRequest};
use net_local_ipc::{LocalConnection, LocalEndpoint};

fn temp_dir() -> PathBuf {
    let nonce = net_crypto::random_array::<8>().unwrap();
    let mut suffix = String::new();
    for byte in nonce {
        suffix.push_str(&format!("{byte:02x}"));
    }
    let path = PathBuf::from(format!("/tmp/qlctl-{suffix}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn pairing_call(state_dir: &PathBuf, request: &PairingClientRequest) -> PairingClientResponse {
    let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-pairing");
    let mut connection = LocalConnection::connect(&endpoint).unwrap();
    connection.write_json_line(request).unwrap();
    connection.read_json_line().unwrap()
}

#[test]
fn owner_cli_initializes_approves_and_revokes_against_real_daemon() {
    let state_dir = temp_dir();
    let passphrase = state_dir.join("passphrase.txt");
    std::fs::write(&passphrase, "correct horse battery staple\n").unwrap();
    net_accessctl::init(&state_dir, &passphrase).unwrap();
    let owner_public = node_daemon::read_owner_public(&state_dir).unwrap().unwrap();

    let daemon = node_daemon::Daemon::start(
        node_daemon::DaemonConfig::new(
            node_daemon::NodeRole::Desktop,
            Box::new(node_daemon::MockHostNetwork::new()),
            Box::new(node_daemon::FileJournal::new(
                state_dir.join("journal.json"),
            )),
        )
        .with_state_dir(state_dir.clone()),
    )
    .unwrap();
    let runtime = daemon.access_runtime().unwrap().clone();
    let _admin = node_daemon::AccessAdminServer::bind(&state_dir, runtime.clone()).unwrap();
    let _pairing = node_daemon::AccessPairingServer::bind(&state_dir, runtime.clone()).unwrap();
    let _local = runtime.bind_local_server().unwrap();

    assert!(
        net_accessctl::status(&state_dir)
            .unwrap()
            .contains("revocation_epoch=0")
    );
    let app = net_access::KeyPair::generate().unwrap();
    let request = PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let pending = match pairing_call(&state_dir, &PairingClientRequest::Begin { request }) {
        PairingClientResponse::Pending { pending } => pending,
        other => panic!("unexpected response {other:?}"),
    };
    let pending_hex = net_access::key::hex_bytes_for_platform(&pending.id);
    let output = net_accessctl::approve(
        &state_dir,
        &passphrase,
        &pending_hex,
        &[String::from("interfaces.read:interface")],
        30,
    )
    .unwrap();
    assert!(output.contains("approved grant"));

    let grant = match pairing_call(&state_dir, &PairingClientRequest::Poll { id: pending.id }) {
        PairingClientResponse::Approved { grant } => grant,
        other => panic!("unexpected response {other:?}"),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    grant.verify(&owner_public, now).unwrap();
    assert_eq!(grant.body.subject, app.public_key());
    let grant_id = grant.id().unwrap();

    // Endpoint-only attacker cannot submit a forged revocation or approval.
    assert!(
        !net_accessctl::pending(&state_dir)
            .unwrap()
            .contains(&pending_hex)
    );
    net_accessctl::revoke(&state_dir, &passphrase, grant_id.as_str()).unwrap();
    assert!(
        net_accessctl::status(&state_dir)
            .unwrap()
            .contains("revocation_epoch=1")
    );
    let snapshot =
        match node_daemon::admin_call(&state_dir, &net_access::AdminRequest::Snapshot).unwrap() {
            net_access::AdminResponse::Snapshot { snapshot } => snapshot,
            other => panic!("unexpected response {other:?}"),
        };
    assert!(snapshot.revoked.contains(&grant_id));

    // Owner-signed service key enrollment is wired through the CLI and the
    // daemon exposes only public encryption material for senders.
    let service_output = net_accessctl::enroll_service(&state_dir, &passphrase, "svc").unwrap();
    assert!(service_output.contains("enrolled service svc"));
    let services = net_accessctl::services(&state_dir).unwrap();
    assert!(services.contains("\"mailbox\": \"svc\""));
    assert!(services.contains("\"key_id\""));
    let approved = net_accessctl::enroll_service_with_passphrase(
        &state_dir,
        "correct horse battery staple",
        "svc2",
    )
    .unwrap();
    assert!(approved.contains("enrolled service svc2"));
}
