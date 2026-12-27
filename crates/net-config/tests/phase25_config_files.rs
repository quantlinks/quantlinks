// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 file-backed configuration layer and persistence tests.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::manual_assert,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic file-layer config fixtures"
)]

extern crate alloc;

use alloc::format;
use std::path::PathBuf;

use net_config::{
    ConfigDocument, ConfigLayerPaths, ConfigPatch, ConfigPolicy, CryptoPatch, DnsMode,
    NetworkPatch, PresetName, SignedConfigPolicy, load_config_document_file,
    load_config_patch_file, load_layered_config, load_signed_policy_file,
    write_config_document_file,
};
use net_crypto::{SignatureKeyPair, identity_from_seed};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p25-config-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

#[test]
fn layered_files_apply_signed_policy_user_and_session_with_bounded_strict_parsing() {
    let dir = temp_dir("layers");
    let policy_path = dir.join("policy.json");
    let user_path = dir.join("config.toml");
    let session_path = dir.join("session.toml");

    let mut policy = ConfigPolicy::default();
    policy.max_peers = Some(32);
    policy.disable_plugins = Some(true);
    let signed = SignedConfigPolicy::sign(policy, &key(4)).unwrap();
    std::fs::write(&policy_path, signed.encode().unwrap()).unwrap();

    let user =
        "[network]\nmax_peers = 16\n[crypto]\nsuite_floor = 2\n[vpn]\ndns_mode = \"local-split\"\n";
    std::fs::write(&user_path, user).unwrap();
    let session = "[node]\npreset = \"private-browse\"\n";
    std::fs::write(&session_path, session).unwrap();

    let paths = ConfigLayerPaths::new(
        Some(policy_path.clone()),
        Some(user_path.clone()),
        Some(session_path),
    );
    let effective = load_layered_config(ConfigDocument::defaults(), &paths).unwrap();
    assert_eq!(effective.document().network.max_peers, 16);
    assert_eq!(effective.document().crypto.suite_floor, 2);
    assert_eq!(effective.document().vpn.dns_mode, DnsMode::LocalSplit);
    assert_eq!(effective.policy().disable_plugins, Some(true));
    assert_eq!(effective.document().node.preset, PresetName::PrivateBrowse);
    assert!(!effective.provenance().is_empty());
    assert_eq!(load_signed_policy_file(&policy_path).unwrap(), Some(signed));
    assert_eq!(
        load_config_document_file(&dir.join("missing.toml")).unwrap(),
        None
    );
    let patch: ConfigPatch = load_config_patch_file(&user_path).unwrap().unwrap();
    assert_eq!(
        patch.network,
        Some(NetworkPatch {
            max_peers: Some(16),
            ..NetworkPatch::default()
        })
    );
    assert_eq!(
        patch.crypto,
        Some(CryptoPatch {
            suite_floor: Some(2),
            ..CryptoPatch::default()
        })
    );

    // Policy loosening by a user patch is rejected.
    let loosening = dir.join("loosen.toml");
    std::fs::write(&loosening, "[network]\nmax_peers = 64\n").unwrap();
    let bad_paths = ConfigLayerPaths::new(Some(policy_path.clone()), Some(loosening), None);
    let clamped = load_layered_config(ConfigDocument::defaults(), &bad_paths).unwrap();
    assert_eq!(clamped.document().network.max_peers, 32);

    // Malformed existing files are errors, not silently ignored.
    let bad_toml = dir.join("bad.toml");
    std::fs::write(&bad_toml, "[network\n").unwrap();
    assert!(load_config_document_file(&bad_toml).is_err());
    let unknown = dir.join("unknown.toml");
    std::fs::write(&unknown, "[network]\nunknown_knob = true\n").unwrap();
    assert!(load_config_patch_file(&unknown).is_err());
    let bad_policy = dir.join("bad-policy.json");
    std::fs::write(&bad_policy, b"{\"not\":\"signed\"}").unwrap();
    assert!(load_signed_policy_file(&bad_policy).is_err());

    let mut doc = ConfigDocument::defaults();
    doc.network.listen_port = 9443;
    let out_path = dir.join("nested").join("config.toml");
    write_config_document_file(&out_path, &doc).unwrap();
    assert_eq!(
        load_config_document_file(&out_path).unwrap(),
        Some(doc.clone())
    );
    doc.network.listen_port = 9444;
    write_config_document_file(&out_path, &doc).unwrap();
    assert_eq!(load_config_document_file(&out_path).unwrap(), Some(doc));
    std::fs::remove_dir_all(dir).unwrap();
}
