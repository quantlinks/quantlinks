// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 28 tests: reference update server serves signed manifests/artifacts
//! over local HTTP; net-update HTTP client fetches and applies them; traversal
//! and method abuse fail closed.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise real loopback update server and updater fixtures"
)]

use core::net::SocketAddr;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use net_crypto::{SignatureKeyPair, XmssSha256H10KeyPair, identity_from_seed};
use net_release::update_server::UpdateServer;
use net_release::{
    build_manifest, parse_signed_manifest, sbom_from_cargo_metadata, signed_manifest_json,
};
use net_update::{
    ApplyOutcome, MemoryCounterStore, MockHealthProbe, MockSlotManager, ReleaseManifest,
    ReleaseTrustRoot, SignedReleaseManifest, StatefulScheme, UpdateChannel, UpdateEngine,
    fetch_release_files,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p28-release-{}-{seq}-{tag}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn ml_key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn xmss_key(seed: u8) -> XmssSha256H10KeyPair {
    XmssSha256H10KeyPair::from_seed(&[seed; 96]).unwrap()
}

fn trust_root(ml: &SignatureKeyPair, xmss: &XmssSha256H10KeyPair) -> ReleaseTrustRoot {
    ReleaseTrustRoot::new(
        ml.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .unwrap()
}

fn signed_manifest(
    manifest: ReleaseManifest,
    ml: &SignatureKeyPair,
    xmss: &mut XmssSha256H10KeyPair,
) -> SignedReleaseManifest {
    let payload = manifest.signing_bytes().unwrap();
    let ml_signature = net_crypto::sign(ml.secret_key(), &payload)
        .unwrap()
        .as_bytes()
        .to_vec();
    let stateful_signature = xmss.sign_detached(&payload).unwrap();
    SignedReleaseManifest::new(
        manifest,
        ml_signature,
        net_update::StatefulSignature::new(StatefulScheme::XmssSha256H10, stateful_signature),
    )
}

fn raw_request(addr: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn update_server_serves_signed_release_consumed_by_updater_and_rejects_abuse() {
    let dir = temp_dir("server");
    let root = dir.join("update-root");
    fs::create_dir_all(&root).unwrap();
    let artifact = b"real signed release artifact bytes for phase 28".to_vec();
    let artifact_name = "quantlinks-linux-x86_64.tar.gz";
    fs::write(root.join(artifact_name), &artifact).unwrap();
    let sbom = sbom_from_cargo_metadata(
        r#"{"packages":[{"name":"netd","version":"0.1.0","license":"AGPL-3.0-only"}]}"#,
    )
    .unwrap();
    let manifest = build_manifest(&artifact, &sbom, "v0.1.0", 1, UpdateChannel::Stable).unwrap();
    let ml = ml_key(51);
    let mut xmss = xmss_key(52);
    let signed = signed_manifest(manifest, &ml, &mut xmss);
    let manifest_text = signed_manifest_json(&signed).unwrap();
    fs::write(root.join("manifest.json"), &manifest_text).unwrap();

    let server = UpdateServer::bind(&root, "127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.local_addr().unwrap();
    let serving = server.clone();
    let thread = thread::spawn(move || serving.serve_n(8).unwrap());

    let base = format!("http://{addr}");
    let (manifest_bytes, artifact_bytes) =
        fetch_release_files(&base, "manifest.json", artifact_name, 1_048_576, 1_048_576).unwrap();
    assert_eq!(artifact_bytes, artifact);
    let fetched = parse_signed_manifest(core::str::from_utf8(&manifest_bytes).unwrap()).unwrap();
    assert_eq!(fetched.manifest.release_id, "v0.1.0");

    let traversal = raw_request(
        addr,
        "GET /../Cargo.toml HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert!(traversal.starts_with("HTTP/1.1 404") || traversal.starts_with("HTTP/1.1 403"));
    let post = raw_request(
        addr,
        "POST /manifest.json HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert!(post.starts_with("HTTP/1.1 405"));
    // Limit enforcement fails closed even though the server returns the body.
    assert!(fetch_release_files(&base, "manifest.json", artifact_name, 1_048_576, 4).is_err());
    let health = raw_request(addr, "GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(health.starts_with("HTTP/1.1 200"));
    assert!(health.contains("\"role\":\"update-server\""));
    let metrics = raw_request(addr, "GET /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(metrics.starts_with("HTTP/1.1 200"));
    assert!(metrics.contains("\"stats\""));
    assert!(metrics.contains("host_cpu_count"));
    thread.join().unwrap();
    assert_eq!(server.stats().requests, 8);
    assert_eq!(server.stats().successful, 6);

    let engine_root = trust_root(&ml, &xmss);
    let mut engine = UpdateEngine::new(
        engine_root,
        UpdateChannel::Stable,
        Box::new(MockSlotManager::new()),
        Box::new(MockHealthProbe::new(true)),
        Box::new(MemoryCounterStore::new()),
        ml_key(53),
    );
    let outcome = engine.apply(&fetched, &artifact_bytes).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Activated { .. }));
    assert_eq!(engine.stored_counter().unwrap(), 1);
    let _cleanup = fs::remove_dir_all(dir);
}

#[test]
fn update_server_binary_help_and_static_root_smoke() {
    let bin = env!("CARGO_BIN_EXE_quantlinks-update-server");
    let output = Command::new(bin).arg("--help").output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("quantlinks-update-server"));
    let smoke = Command::new(bin).arg("--smoke").output().unwrap();
    assert!(smoke.status.success());
    let smoke_text = String::from_utf8_lossy(&smoke.stdout);
    assert!(smoke_text.contains("\"role\":\"update-server\""));
    assert!(smoke_text.contains("\"status\":\"ready\""));
    let dir = temp_dir("smoke");
    let root = dir.join("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("health.txt"), b"ok").unwrap();
    // The binary validates root and prints its listen address when started;
    // we exercise the root-required failure path without blocking.
    let missing = Command::new(bin)
        .args([
            "--root",
            "/definitely/missing/path",
            "--listen",
            "127.0.0.1:0",
        ])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let _root_ref = Path::new(&root);
    let _cleanup = fs::remove_dir_all(dir);
}
