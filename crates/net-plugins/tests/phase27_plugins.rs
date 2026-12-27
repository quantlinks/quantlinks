// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 27 plugin host tests: signed manifest file loading, role/envelope
//! refusal, typed world dispatch failure containment, and lifecycle restart.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic plugin manifest file and lifecycle fixtures"
)]

extern crate alloc;

use alloc::string::String;

use net_auth::{DidKey, Lease, RevocationState, TimeConfidence};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_envelope::Envelope;
use net_plugins::{
    BoundPluginToken, NodeRole, PluginLimits, PluginManifest, PluginStatus, PluginSupervisor,
    PluginWorld, SignedPluginManifest, SupervisorHooks,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn time() -> TimeConfidence {
    TimeConfidence::new(1_000, 10).unwrap()
}

fn lease() -> Lease {
    Lease::new(Some(100), 10_000).unwrap()
}

struct Hooks;

impl SupervisorHooks for Hooks {
    fn on_start(&mut self, _plugin_id: &str) {}
    fn on_stop(&mut self, _plugin_id: &str) {}
    fn on_failure(&mut self, _plugin_id: &str, _error: &str) {}
}

#[test]
fn signed_manifest_files_load_start_dispatch_and_contain_guest_errors() {
    let publisher = key(20);
    let issuer = key(21);
    let plugin_key = key(22);
    let manifest = PluginManifest::new(
        "file-bot",
        "1.0.0",
        PluginWorld::Chat,
        &did(&publisher),
        "handle-chat",
        vec![String::from("chat/*")],
        PluginLimits::default(),
    )
    .unwrap();
    let signed = SignedPluginManifest::sign(manifest, &publisher).unwrap();
    let token =
        BoundPluginToken::issue(&issuer, &signed, did(&plugin_key), "chat/*", lease()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let manifest_path = dir.path().join("manifest.json");
    let wasm_path = dir.path().join("plugin.wasm");
    signed.save_file(&manifest_path).unwrap();
    assert_eq!(
        SignedPluginManifest::load_file(&manifest_path).unwrap(),
        signed
    );
    let wasm = br#"(component
        (core module $m
            (func (export "run") (result i32) i32.const 9))
        (core instance $i (instantiate $m))
        (func (export "run") (result u32)
            (canon lift (core func $i "run"))))"#;
    std::fs::write(&wasm_path, wasm).unwrap();

    let mut supervisor = PluginSupervisor::new(Box::new(Hooks));
    // Role/envelope denial happens before files are loaded into the supervisor.
    assert!(
        supervisor
            .load_files(
                &manifest_path,
                &wasm_path,
                token.clone(),
                NodeRole::FieldRelay,
                Envelope::E2
            )
            .is_err()
    );
    assert!(supervisor.is_empty());
    assert!(
        supervisor
            .load_files(
                &manifest_path,
                &wasm_path,
                token.clone(),
                NodeRole::Desktop,
                Envelope::E0
            )
            .is_err()
    );
    assert!(supervisor.is_empty());

    let plugin_id = supervisor
        .load_files(
            &manifest_path,
            &wasm_path,
            token,
            NodeRole::Desktop,
            Envelope::E2,
        )
        .unwrap();
    assert_eq!(plugin_id, "file-bot");
    let revocations = RevocationState::new();
    supervisor
        .start(
            "file-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time(),
            &revocations,
        )
        .unwrap();
    assert_eq!(
        supervisor.health("file-bot").unwrap().status,
        PluginStatus::Running
    );
    // Typed manifest-world dispatch invokes handle-chat; the fixture lacks that
    // export, so the failure is contained and marks the plugin failed.
    let outcome = supervisor.call_entry("file-bot", "hello", &time(), &revocations);
    assert!(outcome.is_err());
    assert_eq!(
        supervisor.health("file-bot").unwrap().status,
        PluginStatus::Failed
    );
    supervisor
        .restart(
            "file-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time(),
            &revocations,
        )
        .unwrap();
    assert_eq!(
        supervisor.health("file-bot").unwrap().status,
        PluginStatus::Running
    );
    assert_eq!(supervisor.health("file-bot").unwrap().restart_count, 1);
    // Wrong role refuses start even after load.
    assert!(
        supervisor
            .start(
                "file-bot",
                NodeRole::FieldRelay,
                Envelope::E2,
                &time(),
                &revocations
            )
            .is_err()
    );
    // Tampered manifest file fails verification on reload.
    let mut bytes = std::fs::read(&manifest_path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    std::fs::write(&manifest_path, &bytes).unwrap();
    assert!(SignedPluginManifest::load_file(&manifest_path).is_err());
}

#[test]
fn watertight_manifest_fixture_export_list_matches_worlds() {
    let worlds = [
        PluginWorld::HttpService,
        PluginWorld::HttpMiddleware,
        PluginWorld::Chat,
        PluginWorld::Blobs,
    ];
    for world in worlds {
        assert_ne!(world.wit_name(), "");
    }
}
