// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live signed-update control-plane tests through `netd`, local IPC, and
//! `netctl`: signed plan/apply, persistent slots/counters/state key, replay and
//! channel rejection, invalid artifact failure, admin authorization, and
//! confirmation-gated binary execution with a large artifact path.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise real daemon update slots, counters, signatures, and CLI local IPC"
)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::thread::JoinHandle;

use net_crypto::{SignatureKeyPair, XmssSha256H10KeyPair, identity_from_seed};
use net_update::{
    ReleaseManifest, ReleaseTrustRoot, SignedReleaseManifest, StatefulScheme, StatefulSignature,
    UpdateChannel,
};
use netctl::{CliErrorKind, Command, GlobalOptions, LocalApiClient, SessionCredentials, execute};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, DaemonState, LocalEndpoint, LocalServer, MemoryJournal,
    MockHostNetwork, NodeRole, UpdateControlConfig, parse_trust_root_json, parse_update_channel,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ql36-{}-{seq}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

fn test_endpoint(dir: &Path, tag: &str) -> LocalEndpoint {
    #[cfg(unix)]
    {
        let suffix = if tag.len() > 4 { &tag[..4] } else { tag };
        LocalEndpoint::new(dir.join(format!("n-{suffix}.sock")).display().to_string())
    }
    #[cfg(not(unix))]
    {
        let hint = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default");
        LocalEndpoint::new(format!(
            "quantlinks-p36-{}-{hint}-{tag}",
            std::process::id()
        ))
    }
}

fn serve_n(
    server: &Arc<LocalServer<DaemonState>>,
    count: usize,
) -> JoinHandle<Result<(), DaemonError>> {
    let worker = Arc::clone(server);
    std::thread::spawn(move || {
        for _ in 0..count {
            worker.accept_one()?;
        }
        Ok(())
    })
}

fn sha384(bytes: &[u8]) -> Vec<u8> {
    net_crypto::hash::sha384(bytes).unwrap().to_vec()
}

fn signing_keys() -> (SignatureKeyPair, XmssSha256H10KeyPair, ReleaseTrustRoot) {
    let ml = identity_from_seed(&[61_u8; 32]).unwrap();
    let xmss = XmssSha256H10KeyPair::from_seed(&[62_u8; 96]).unwrap();
    let root = ReleaseTrustRoot::new(
        ml.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .unwrap();
    (ml, xmss, root)
}

fn signed_manifest_json(
    release_id: &str,
    counter: u64,
    channel: UpdateChannel,
    artifact: &[u8],
    ml: &SignatureKeyPair,
    xmss: &mut XmssSha256H10KeyPair,
) -> String {
    let manifest =
        ReleaseManifest::new_full(release_id, counter, channel, sha384(artifact), None).unwrap();
    let payload = manifest.signing_bytes().unwrap();
    let ml_signature = net_update::sign_manifest_ml_dsa(&manifest, ml).unwrap();
    let stateful_signature = xmss.sign_detached(&payload).unwrap();
    let signed = SignedReleaseManifest::new(
        manifest,
        ml_signature,
        StatefulSignature::new(StatefulScheme::XmssSha256H10, stateful_signature),
    );
    serde_json::to_string(&signed).unwrap()
}

fn start_daemon(
    state_dir: &Path,
    root: ReleaseTrustRoot,
    channel: UpdateChannel,
    seed_override: Option<[u8; 32]>,
) -> Daemon {
    let mut update = UpdateControlConfig::under_state_dir(state_dir, root, channel);
    if let Some(seed) = seed_override {
        update = update.with_state_seed(seed);
    }
    Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(state_dir)
        .with_signing_seed([7_u8; 32])
        .with_update_control(update),
    )
    .unwrap()
}

fn session_client(daemon: &Daemon, dir: &Path, endpoint: &LocalEndpoint) -> LocalApiClient {
    let session_path = dir.join("netd-session.json");
    daemon.write_session_file(&session_path).unwrap();
    let credentials = SessionCredentials::load(&session_path).unwrap();
    LocalApiClient::new(endpoint.clone(), credentials)
}

#[test]
fn trust_root_json_and_channel_parse_for_daemon_configuration() {
    let (_ml, xmss, root) = signing_keys();
    let document = serde_json::json!({
        "ml_dsa_public_key_hex": hex_encode(&root.ml_dsa_public_key),
        "lms_public_key_hex": null,
        "xmss_public_key_hex": hex_encode(&xmss.verifying_key_bytes()),
    });
    let parsed = parse_trust_root_json(&document.to_string()).unwrap();
    assert_eq!(parsed, root);
    assert!(parse_trust_root_json("{\"bad\":true}").is_err());
    assert_eq!(
        parse_update_channel("stable").unwrap(),
        UpdateChannel::Stable
    );
    assert_eq!(parse_update_channel("beta").unwrap(), UpdateChannel::Beta);
    assert_eq!(
        parse_update_channel("nightly").unwrap(),
        UpdateChannel::Nightly
    );
    assert!(parse_update_channel("unknown").is_err());
    let config =
        UpdateControlConfig::under_state_dir(std::env::temp_dir(), root, UpdateChannel::Stable)
            .with_state_seed([9_u8; 32]);
    let debug = format!("{config:?}");
    assert!(debug.contains("state_seed_present: true"));
    assert!(!debug.contains("[9, 9, 9, 9"));
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

#[test]
fn live_update_plan_apply_persists_slots_counter_and_state_key_across_restart() {
    let dir = temp_dir("persist");
    let state_dir = dir.join("state");
    let artifact_one = vec![0x31_u8; 1_200_000];
    let artifact_two = b"second-release-artifact".to_vec();
    let artifact_three = b"third-release-artifact".to_vec();
    let artifact_one_path = dir.join("artifact-one.bin");
    std::fs::write(&artifact_one_path, &artifact_one).unwrap();
    let (ml, mut xmss, root) = signing_keys();
    let manifest_one = signed_manifest_json(
        "v1.0.0",
        1,
        UpdateChannel::Stable,
        &artifact_one,
        &ml,
        &mut xmss,
    );
    let manifest_two = signed_manifest_json(
        "v2.0.0",
        2,
        UpdateChannel::Stable,
        &artifact_two,
        &ml,
        &mut xmss,
    );
    let manifest_three = signed_manifest_json(
        "v3.0.0",
        3,
        UpdateChannel::Stable,
        &artifact_three,
        &ml,
        &mut xmss,
    );

    let daemon = start_daemon(&state_dir, root.clone(), UpdateChannel::Stable, None);
    let endpoint = test_endpoint(&dir, "persist");
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
    let client = session_client(&daemon, &dir, &endpoint);
    let mut globals = GlobalOptions::default();

    let plan = Command::UpdatePlan {
        signed_manifest_json: manifest_one.clone(),
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let planned = execute(&plan, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(planned.payload["release_id"], "v1.0.0");
    assert_eq!(planned.payload["stored_counter"], 0);
    assert_eq!(planned.payload["proposed_counter"], 1);
    assert_eq!(planned.payload["action"], "full");
    assert!(planned.payload["current_release"].is_null());
    assert!(
        planned
            .human
            .contains("update plan: release_id=v1.0.0 channel=stable action=full")
    );
    assert!(planned.human.contains("current_release: none"));

    let apply = Command::UpdateApply {
        signed_manifest_json: manifest_one.clone(),
        artifact_path: Some(artifact_one_path.clone()),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-one"),
    };
    assert!(matches!(
        execute(&apply, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    globals.confirm = true;
    let handle = serve_n(&server, 1);
    let applied = execute(&apply, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(applied.payload["activated"], true);
    assert_eq!(applied.payload["slot"], "b");
    assert_eq!(applied.payload["stored_counter"], 1);
    assert_eq!(applied.payload["release"]["release_id"], "v1.0.0");
    assert_eq!(applied.payload["release"]["counter"], 1);
    assert!(applied.payload["previous"].is_null());
    assert!(
        applied
            .human
            .contains("update applied: activated=true slot=b stored_counter=1")
    );
    assert_eq!(
        std::fs::read(state_dir.join("update/slots/slot-b/artifact.bin")).unwrap(),
        artifact_one
    );
    assert!(state_dir.join("update/counter.json").is_file());
    assert!(state_dir.join("update/state-key.bin").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(state_dir.join("update/state-key.bin"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Replay with a fresh idempotency key is rejected by the anti-rollback counter.
    let replay = Command::UpdateApply {
        signed_manifest_json: manifest_one,
        artifact_path: Some(artifact_one_path),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-one-replay"),
    };
    let handle = serve_n(&server, 1);
    let replay_error = execute(&replay, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert_eq!(replay_error.kind, CliErrorKind::Api);
    assert!(
        replay_error.message.contains("rollback/replay rejected"),
        "{}",
        replay_error.message
    );

    let artifact_two_path = dir.join("artifact-two.bin");
    std::fs::write(&artifact_two_path, &artifact_two).unwrap();
    let plan_two = Command::UpdatePlan {
        signed_manifest_json: manifest_two.clone(),
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let planned_two = execute(&plan_two, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(planned_two.payload["stored_counter"], 1);
    assert_eq!(
        planned_two.payload["current_release"]["release_id"],
        "v1.0.0"
    );
    let apply_two = Command::UpdateApply {
        signed_manifest_json: manifest_two.clone(),
        artifact_path: Some(artifact_two_path),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-two"),
    };
    let handle = serve_n(&server, 1);
    let applied_two = execute(&apply_two, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(applied_two.payload["slot"], "a");
    assert_eq!(applied_two.payload["stored_counter"], 2);
    assert_eq!(applied_two.payload["release"]["release_id"], "v2.0.0");
    assert_eq!(applied_two.payload["previous"]["release_id"], "v1.0.0");
    assert_eq!(applied_two.payload["previous"]["slot"], "b");

    // Restart with the persisted files and state key; replay of v2 is rejected.
    drop(server);
    drop(client);
    drop(daemon);
    let daemon = start_daemon(&state_dir, root, UpdateChannel::Stable, None);
    let endpoint = test_endpoint(&dir, "persist-restart");
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
    let client = session_client(&daemon, &dir, &endpoint);
    let replay_two = Command::UpdateApply {
        signed_manifest_json: manifest_two,
        artifact_path: Some(dir.join("artifact-two.bin")),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-two-replay"),
    };
    let handle = serve_n(&server, 1);
    let replay_two_error = execute(&replay_two, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        replay_two_error
            .message
            .contains("rollback/replay rejected"),
        "{}",
        replay_two_error.message
    );
    let artifact_three_path = dir.join("artifact-three.bin");
    std::fs::write(&artifact_three_path, &artifact_three).unwrap();
    let plan_three = Command::UpdatePlan {
        signed_manifest_json: manifest_three.clone(),
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let planned_three = execute(&plan_three, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(planned_three.payload["stored_counter"], 2);
    assert_eq!(
        planned_three.payload["current_release"]["release_id"],
        "v2.0.0"
    );
    let apply_three = Command::UpdateApply {
        signed_manifest_json: manifest_three,
        artifact_path: Some(artifact_three_path),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-three"),
    };
    let handle = serve_n(&server, 1);
    let applied_three = execute(&apply_three, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(applied_three.payload["slot"], "b");
    assert_eq!(applied_three.payload["stored_counter"], 3);
    assert_eq!(applied_three.payload["previous"]["release_id"], "v2.0.0");

    drop(server);
    drop(client);
    drop(daemon);
    cleanup(&dir);
}

#[test]
fn update_rejects_channel_signature_artifact_and_readonly_session() {
    let dir = temp_dir("reject");
    let state_dir = dir.join("state");
    let artifact = b"release-artifact-bytes".to_vec();
    let wrong_artifact = b"tampered-artifact-bytes".to_vec();
    let artifact_path = dir.join("artifact.bin");
    std::fs::write(&artifact_path, &artifact).unwrap();
    let (ml, mut xmss, root) = signing_keys();
    let beta_manifest = signed_manifest_json(
        "v1.0.0-beta",
        1,
        UpdateChannel::Beta,
        &artifact,
        &ml,
        &mut xmss,
    );
    let stable_manifest = signed_manifest_json(
        "v1.0.0",
        1,
        UpdateChannel::Stable,
        &artifact,
        &ml,
        &mut xmss,
    );
    let daemon = start_daemon(&state_dir, root, UpdateChannel::Stable, Some([71_u8; 32]));
    let endpoint = test_endpoint(&dir, "reject");
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
    let client = session_client(&daemon, &dir, &endpoint);
    let mut globals = GlobalOptions::default();

    let beta_plan = Command::UpdatePlan {
        signed_manifest_json: beta_manifest,
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let beta_error = execute(&beta_plan, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        beta_error.message.contains("channel rejected"),
        "{}",
        beta_error.message
    );

    let mut tampered_value: serde_json::Value = serde_json::from_str(&stable_manifest).unwrap();
    tampered_value["manifest"]["release_id"] = serde_json::Value::String(String::from("v9.9.9"));
    let tampered_json = serde_json::to_string(&tampered_value).unwrap();
    let tampered_plan = Command::UpdatePlan {
        signed_manifest_json: tampered_json,
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let signature_error = execute(&tampered_plan, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        signature_error.message.contains("signature")
            || signature_error.message.contains("verification failed"),
        "{}",
        signature_error.message
    );

    let bad_json = Command::UpdatePlan {
        signed_manifest_json: String::from("{\"manifest\":{}}"),
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let json_error = execute(&bad_json, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        json_error.message.contains("invalid signed manifest JSON"),
        "{}",
        json_error.message
    );

    let wrong_artifact_path = dir.join("wrong.bin");
    std::fs::write(&wrong_artifact_path, &wrong_artifact).unwrap();
    globals.confirm = true;
    let apply = Command::UpdateApply {
        signed_manifest_json: stable_manifest.clone(),
        artifact_path: Some(wrong_artifact_path),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("apply-wrong"),
    };
    let handle = serve_n(&server, 1);
    let artifact_error = execute(&apply, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        artifact_error.message.contains("artifact mismatch"),
        "{}",
        artifact_error.message
    );
    assert!(!state_dir.join("update/counter.json").exists());

    // A read-only attenuated chain cannot plan or apply updates.
    let session_path = dir.join("netd-session.json");
    let credentials = SessionCredentials::load(&session_path).unwrap();
    let token = credentials.bearer_token().to_string();
    let read_only = credentials.read_only_chain().to_vec();
    let readonly_credentials =
        SessionCredentials::from_parts(token, read_only.clone(), read_only).unwrap();
    let readonly_client = LocalApiClient::new(endpoint, readonly_credentials);
    let plan = Command::UpdatePlan {
        signed_manifest_json: stable_manifest,
        manifest_url: String::new(),
    };
    let handle = serve_n(&server, 1);
    let denied = execute(&plan, &readonly_client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert_eq!(denied.kind, CliErrorKind::Unauthorized);
    assert_eq!(denied.exit_code(), 5);
    assert!(denied.message.contains("session:config"));

    drop(server);
    drop(client);
    drop(readonly_client);
    drop(daemon);
    cleanup(&dir);
}

#[test]
fn netctl_binary_runs_confirmed_update_plan_and_apply_over_local_ipc() {
    let dir = temp_dir("binary");
    let state_dir = dir.join("state");
    let artifact = b"binary-update-artifact-bytes".to_vec();
    let artifact_path = dir.join("artifact.bin");
    std::fs::write(&artifact_path, &artifact).unwrap();
    let (ml, mut xmss, root) = signing_keys();
    let manifest = signed_manifest_json(
        "v4.0.0",
        4,
        UpdateChannel::Stable,
        &artifact,
        &ml,
        &mut xmss,
    );
    let manifest_path = dir.join("signed-manifest.json");
    std::fs::write(&manifest_path, &manifest).unwrap();
    let daemon = start_daemon(&state_dir, root, UpdateChannel::Stable, Some([72_u8; 32]));
    let endpoint = test_endpoint(&dir, "binary");
    let session_path = dir.join("session.json");
    daemon.write_session_file(&session_path).unwrap();
    let token = SessionCredentials::load(&session_path)
        .unwrap()
        .bearer_token()
        .to_string();
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());

    let handle = serve_n(&server, 1);
    let plan_output = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("update")
        .arg("plan")
        .arg("--manifest")
        .arg(&manifest_path)
        .output()
        .unwrap();
    handle.join().unwrap().unwrap();
    assert!(
        plan_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&plan_output.stderr)
    );
    let plan_text = String::from_utf8_lossy(&plan_output.stdout);
    assert!(!plan_text.contains(&token));
    let plan_json: serde_json::Value = serde_json::from_str(&plan_text).unwrap();
    assert_eq!(plan_json["release_id"], "v4.0.0");
    assert_eq!(plan_json["stored_counter"], 0);

    let denied = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("update")
        .arg("apply")
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--artifact")
        .arg(&artifact_path)
        .output()
        .unwrap();
    assert_eq!(denied.status.code(), Some(2));
    let denied_json: serde_json::Value = serde_json::from_slice(&denied.stderr).unwrap();
    assert_eq!(denied_json["error"]["kind"], "confirmation_required");

    let handle = serve_n(&server, 1);
    let applied = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("--confirm")
        .arg("update")
        .arg("apply")
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--artifact")
        .arg(&artifact_path)
        .output()
        .unwrap();
    handle.join().unwrap().unwrap();
    assert!(
        applied.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let applied_text = String::from_utf8_lossy(&applied.stdout);
    assert!(!applied_text.contains(&token));
    let applied_json: serde_json::Value = serde_json::from_str(&applied_text).unwrap();
    assert_eq!(applied_json["activated"], true);
    assert_eq!(applied_json["slot"], "b");
    assert_eq!(applied_json["stored_counter"], 4);
    assert_eq!(applied_json["release"]["release_id"], "v4.0.0");
    assert_eq!(
        std::fs::read(state_dir.join("update/slots/slot-b/artifact.bin")).unwrap(),
        artifact
    );

    drop(server);
    cleanup(&dir);
}
