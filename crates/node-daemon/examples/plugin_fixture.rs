// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Emits signed plugin manifest, wasm component, and token-chain hex for live
//! system-integration install coverage.
#![allow(
    clippy::expect_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    reason = "small deterministic fixture binary used by live system-integration coverage"
)]

use core::fmt::Write as _;
use std::path::PathBuf;

use net_auth::{DidKey, Lease};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_plugins::{
    BoundPluginToken, PluginLimits, PluginManifest, PluginWorld, SignedPluginManifest,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).expect("deterministic key")
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        let _written = write!(&mut out, "{byte:02x}");
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let output = args
        .get(1)
        .map(PathBuf::from)
        .expect("usage: plugin_fixture <output-dir>");
    std::fs::create_dir_all(&output).expect("create fixture dir");

    let publisher = key(20);
    let issuer = key(21);
    let plugin_key = key(22);
    let manifest = PluginManifest::new(
        "sysint-plugin",
        "1.0.0",
        PluginWorld::Chat,
        &did(&publisher),
        "handle-chat",
        vec![String::from("chat/*")],
        PluginLimits::default(),
    )
    .expect("manifest");
    let signed = SignedPluginManifest::sign(manifest, &publisher).expect("sign manifest");
    signed
        .save_file(&output.join("manifest.json"))
        .expect("save manifest");
    let wasm = br#"(component
        (core module $m
            (func (export "run") (result i32) i32.const 9))
        (core instance $i (instantiate $m))
        (func (export "run") (result u32)
            (canon lift (core func $i "run"))))"#;
    std::fs::write(output.join("plugin.wasm"), wasm).expect("write wasm");

    let lease = Lease::new(None, 4_000_000_000).expect("lease");
    let token = BoundPluginToken::issue(&issuer, &signed, did(&plugin_key), "chat/*", lease)
        .expect("issue token");
    let chain_hex = token
        .chain()
        .iter()
        .map(|delegation| hex(&delegation.encode().expect("encode delegation")))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(output.join("token.hex"), chain_hex).expect("write token chain");
}
