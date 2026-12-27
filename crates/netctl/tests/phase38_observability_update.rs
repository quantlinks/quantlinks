// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live update source fetch, support-bundle workflow, and diagnostics snapshot
//! tests through the daemon local API and `netctl`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise real daemon update fetch, redacted support bundles, and diagnostics fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use net_crypto::{XmssSha256H10KeyPair, identity_from_seed};
use net_update::{
    ReleaseManifest, ReleaseTrustRoot, SignedReleaseManifest, StatefulScheme, StatefulSignature,
    UpdateChannel,
};
use netctl::{Command, GlobalOptions, LocalApiClient, SessionCredentials, execute};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, DaemonState, LocalEndpoint, LocalServer, MemoryJournal,
    MockHostNetwork, NodeRole, UpdateControlConfig,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ql38-{}-{seq}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

fn test_endpoint(dir: &Path) -> LocalEndpoint {
    #[cfg(unix)]
    {
        LocalEndpoint::new(dir.join("n.sock").display().to_string())
    }
    #[cfg(not(unix))]
    {
        let hint = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default");
        LocalEndpoint::new(format!("quantlinks-ql38-{}-{hint}", std::process::id()))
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

fn signing_keys() -> (
    net_crypto::SignatureKeyPair,
    XmssSha256H10KeyPair,
    ReleaseTrustRoot,
) {
    let ml = identity_from_seed(&[91_u8; 32]).unwrap();
    let xmss = XmssSha256H10KeyPair::from_seed(&[92_u8; 96]).unwrap();
    let root = ReleaseTrustRoot::new(
        ml.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .unwrap();
    (ml, xmss, root)
}

fn signed_manifest_json(
    artifact: &[u8],
    ml: &net_crypto::SignatureKeyPair,
    xmss: &mut XmssSha256H10KeyPair,
) -> String {
    let digest = net_crypto::hash::sha384(artifact).unwrap().to_vec();
    let manifest =
        ReleaseManifest::new_full("v8.0.0", 8, UpdateChannel::Stable, digest, None).unwrap();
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

fn serve_update_files(
    manifest: String,
    artifact: Vec<u8>,
    expected_requests: usize,
) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://127.0.0.1:{}", addr.port());
    let thread = std::thread::spawn(move || {
        for _ in 0..expected_requests {
            let (mut stream, _peer) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&request);
            let path = text
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let (status, body): (&str, Vec<u8>) = if path == "/manifest.json" {
                ("200 OK", manifest.as_bytes().to_vec())
            } else if path == "/artifact.bin" {
                ("200 OK", artifact.clone())
            } else {
                ("404 Not Found", b"not found".to_vec())
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _header_written = stream.write_all(response.as_bytes());
            let _body_written = stream.write_all(&body);
            let _flushed = stream.flush();
        }
    });
    (base, thread)
}

#[test]
fn update_source_fetch_support_bundle_and_diagnostics_work_end_to_end() {
    let dir = temp_dir("stack");
    let state_dir = dir.join("state");
    let artifact = b"remote signed update artifact".to_vec();
    let (ml, mut xmss, root) = signing_keys();
    let manifest = signed_manifest_json(&artifact, &ml, &mut xmss);
    let (base, update_server) = serve_update_files(manifest, artifact.clone(), 3);

    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(&state_dir)
        .with_signing_seed([93_u8; 32])
        .with_update_control(
            UpdateControlConfig::under_state_dir(&state_dir, root, UpdateChannel::Stable)
                .with_state_seed([94_u8; 32])
                .with_source_base_url(base.clone()),
        ),
    )
    .unwrap();
    let endpoint = test_endpoint(&dir);
    let session_path = dir.join("session.json");
    daemon.write_session_file(&session_path).unwrap();
    let credentials = SessionCredentials::load(&session_path).unwrap();
    let client = LocalApiClient::new(endpoint.clone(), credentials);
    let server = Arc::new(daemon.local_server(endpoint).unwrap());
    let mut globals = GlobalOptions::default();

    // Plan and apply fetch manifest and artifact from the allowlisted source.
    let plan_command = Command::UpdatePlan {
        signed_manifest_json: String::new(),
        manifest_url: format!("{base}/manifest.json"),
    };
    let handle = serve_n(&server, 1);
    let planned = execute(&plan_command, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(planned.payload["release_id"], "v8.0.0");
    assert_eq!(planned.payload["proposed_counter"], 8);

    globals.confirm = true;
    let apply_command = Command::UpdateApply {
        signed_manifest_json: String::new(),
        manifest_url: format!("{base}/manifest.json"),
        artifact_path: None,
        artifact_url: format!("{base}/artifact.bin"),
        idempotency_key: String::from("fetch-apply"),
    };
    let handle = serve_n(&server, 1);
    let applied = execute(&apply_command, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(applied.payload["activated"], true);
    assert_eq!(applied.payload["slot"], "b");
    assert_eq!(
        std::fs::read(state_dir.join("update/slots/slot-b/artifact.bin")).unwrap(),
        artifact
    );
    update_server.join().unwrap();

    // A URL outside the configured source is rejected.
    let outside = Command::UpdatePlan {
        signed_manifest_json: String::new(),
        manifest_url: String::from("http://127.0.0.1:9/manifest.json"),
    };
    let handle = serve_n(&server, 1);
    let denied = execute(&outside, &client, &globals).unwrap_err();
    handle.join().unwrap().unwrap();
    assert!(
        denied
            .message
            .contains("outside the configured update source"),
        "{}",
        denied.message
    );

    // Trigger a log line containing secret material, then verify support bundle
    // redaction and review-before-write gating.
    let handle = serve_n(&server, 1);
    let stopped = execute(
        &Command::EmergencyStop {
            reason: String::from("Bearer supersecretvalue123456"),
            idempotency_key: String::from("em-secret"),
        },
        &client,
        &globals,
    )
    .unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(stopped.payload["completed"], true);

    let handle = serve_n(&server, 1);
    let preview = execute(&Command::SupportBundlePrepare, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(preview.payload["ready_for_approval"], true);
    let digest = preview.payload["digest_hex"].as_str().unwrap().to_string();
    assert_ne!(digest, "");
    let bundle_write = Command::SupportBundleWrite {
        reviewer: String::from("alice"),
        expected_digest_hex: digest.clone(),
        idempotency_key: String::from("bundle-secret"),
    };
    let handle = serve_n(&server, 1);
    let written = execute(&bundle_write, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(written.payload["reviewer"], "alice");
    assert_eq!(written.payload["digest_hex"], digest);
    let output_dir = PathBuf::from(written.payload["output_dir"].as_str().unwrap());
    assert!(output_dir.join("bundle-manifest.json").is_file());
    assert!(output_dir.join("service.json").is_file());
    assert!(output_dir.join("logs.json").is_file());
    let logs_text = std::fs::read_to_string(output_dir.join("logs.json")).unwrap();
    assert!(!logs_text.contains("supersecretvalue123456"));
    assert!(logs_text.contains("REDACTED"));

    // Diagnostics report oracle, host, runtime, and update metrics.
    let handle = serve_n(&server, 1);
    let diagnostics = execute(&Command::Diagnostics, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(diagnostics.payload["service"]["role"], "headless-relay");
    assert_eq!(diagnostics.payload["service"]["update_configured"], true);
    assert_eq!(diagnostics.payload["update"]["active_release_id"], "v8.0.0");
    assert_eq!(diagnostics.payload["update"]["source_configured"], true);
    let metrics = diagnostics.payload["metrics"].as_array().unwrap();
    assert!(
        metrics
            .iter()
            .any(|metric| metric["name"] == "host_cpu_usage_permille")
    );
    assert!(
        metrics
            .iter()
            .any(|metric| metric["name"] == "host_memory_total_bytes")
    );
    assert!(
        metrics
            .iter()
            .any(|metric| metric["name"] == "process_memory_bytes")
    );
    assert!(
        metrics
            .iter()
            .any(|metric| metric["name"] == "daemon_config_generation")
    );

    drop(server);
    drop(client);
    drop(daemon);
    cleanup(&dir);
}
