// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Plugin installation flow tests: signed manifest + wasm persistence, bound
//! token-chain verification, sandboxed start, and reload after restart.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::shadow_unrelated,
    reason = "integration tests assert deterministic signed plugin install fixtures"
)]

use net_api::{GetWorkspaceRequest, InstallPluginRequest};
use net_auth::{DidKey, Lease};
use net_config::ConfigDocument;
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_plugins::{
    BoundPluginToken, PluginLimits, PluginManifest, PluginWorld, SignedPluginManifest,
};
use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        use core::fmt::Write as _;
        let _written = write!(&mut out, "{byte:02x}");
    }
    out
}

fn start(dir: &std::path::Path, plugins_enabled: bool) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.plugins.enabled = plugins_enabled;
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_state_dir(dir)
        .with_signing_seed([57_u8; 32]),
    )
    .unwrap()
}

#[test]
fn plugin_install_persists_starts_and_reloads_on_restart() {
    let dir =
        std::env::temp_dir().join(format!("quantlinks-plugin-install-{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = dir.join("fixture");
    std::fs::create_dir_all(&fixture).unwrap();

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
    let lease = Lease::new(Some(100), 10_000).unwrap();
    let token =
        BoundPluginToken::issue(&issuer, &signed, did(&plugin_key), "chat/*", lease).unwrap();
    let manifest_path = fixture.join("manifest.json");
    let wasm_path = fixture.join("plugin.wasm");
    signed.save_file(&manifest_path).unwrap();
    let wasm = br#"(component
        (core module $m
            (func (export "run") (result i32) i32.const 9))
        (core instance $i (instantiate $m))
        (func (export "run") (result u32)
            (canon lift (core func $i "run"))))"#;
    std::fs::write(&wasm_path, wasm).unwrap();
    let chain_hex: Vec<String> = token
        .chain()
        .iter()
        .map(|delegation| hex(&delegation.encode().unwrap()))
        .collect();

    let disabled_daemon = start(&dir.join("disabled"), false);
    let rejected = disabled_daemon.api().install_plugin(InstallPluginRequest {
        session_chain: disabled_daemon.credentials().admin_chain.clone(),
        manifest_path: manifest_path.display().to_string(),
        wasm_path: wasm_path.display().to_string(),
        token_chain_hex: chain_hex.clone(),
        idempotency_key: String::from("plugin-denied"),
    });
    assert!(rejected.is_err());
    drop(disabled_daemon);

    let daemon = start(&dir, true);
    let installed = daemon
        .api()
        .install_plugin(InstallPluginRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            manifest_path: manifest_path.display().to_string(),
            wasm_path: wasm_path.display().to_string(),
            token_chain_hex: chain_hex,
            idempotency_key: String::from("plugin-install-1"),
        })
        .unwrap();
    assert_eq!(installed.plugin_id, "file-bot");
    assert!(installed.started);
    assert!(
        dir.join("plugins")
            .join("file-bot")
            .join("manifest.json")
            .is_file()
    );
    assert!(
        dir.join("plugins")
            .join("file-bot")
            .join("Component.wasm")
            .is_file()
    );
    assert!(
        dir.join("plugins")
            .join("file-bot")
            .join("token.bin")
            .is_file()
    );

    let workspace = daemon
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(workspace.installed_plugins.len(), 1);
    assert_eq!(workspace.installed_plugins[0].plugin_id, "file-bot");
    assert_eq!(workspace.installed_plugins[0].status, "running");

    drop(daemon);
    let restarted = start(&dir, true);
    let workspace = restarted
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: restarted.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(workspace.installed_plugins.len(), 1);
    assert_eq!(workspace.installed_plugins[0].plugin_id, "file-bot");
    assert_eq!(workspace.installed_plugins[0].status, "running");

    drop(restarted);
    std::fs::remove_dir_all(dir).unwrap();
}
