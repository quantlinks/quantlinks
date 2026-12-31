// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Preset expansion, consistency, typed settings, and profile parsing tests.
#![allow(
    clippy::assert_is_empty,
    clippy::redundant_clone,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic preset fixtures"
)]

use net_config::preset::{
    ALL_PRESETS, NetworkMode, check_preset_transition, expand_preset, preset_from_key, preset_spec,
    preset_violations, repair_preset,
};
use net_config::settings::{
    SettingsMap, changed_settings, edit_settings, parse_profile_patch, setting_specs, settings_map,
    settings_patch_toml,
};
use net_config::{ConfigDocument, ConfigError, ConfigPatch, PresetName, RoutingProfileName};
use serde_json::{Value, json};

fn edits(key: &str, value: Value) -> SettingsMap {
    SettingsMap::from([(String::from(key), value)])
}

#[test]
fn every_preset_expands_consistently() {
    assert!(preset_violations(&ConfigDocument::defaults()).is_empty());
    for preset in ALL_PRESETS {
        let mut document = ConfigDocument::defaults();
        document.network.max_peers = 9;
        document.vpn.enabled = true;
        document.media.ptt_enabled = true;
        document.media.video_enabled = true;
        document.node.link_rate_bps = Some(10_000_000_000);
        let adjusted = expand_preset(&mut document, preset);
        document.validate().unwrap();
        assert!(preset_violations(&document).is_empty());
        assert_eq!(document.network.max_peers, 9);
        let spec = preset_spec(preset);
        assert_eq!(preset_from_key(preset.key()), Some(preset));
        assert_eq!(
            NetworkMode::from_key(spec.network_mode.key()),
            Some(spec.network_mode)
        );
        assert_eq!(spec.protects, preset.to_intent_preset().protects());
        assert_eq!(spec.exposes, preset.to_intent_preset().exposes());
        assert_eq!(document.vpn.enabled, spec.vpn_supported);
        assert_eq!(document.media.video_enabled, spec.video_supported);
        if preset == PresetName::Anonymous {
            assert!(document.routing.allow_garlic && document.routing.allow_relay);
            assert_eq!(document.node.link_rate_bps, None);
            assert!(adjusted.iter().any(|v| v.code == "link_rate_unsupported"));
        }
    }
    assert_eq!(preset_from_key("nope"), None);
    assert_eq!(NetworkMode::Lan.default_preset(), PresetName::LanMesh);
    assert!(!preset_spec(PresetName::Field).ptt_supported);
    assert!(preset_spec(PresetName::DeepSpace).ptt_supported);
}

#[test]
fn transitions_reject_only_new_violations() {
    let current = ConfigDocument::defaults();
    let mut next = current.clone();
    next.node.preset = PresetName::Anonymous;
    assert!(check_preset_transition(&current, &next).is_err());

    let mut legacy = current.clone();
    legacy
        .network
        .allowed_routing_profiles
        .push(RoutingProfileName::CompactSpanningMesh);
    legacy.validate().unwrap();
    let mut edited = legacy.clone();
    edited.network.max_peers = 10;
    check_preset_transition(&legacy, &edited).unwrap();
    edited.routing.default_profile = RoutingProfileName::CompactSpanningMesh;
    assert!(check_preset_transition(&legacy, &edited).is_err());
    assert!(!repair_preset(&mut edited).is_empty());
    assert!(preset_violations(&edited).is_empty());
}

#[test]
fn typed_edits_set_and_clear() {
    let mut document = ConfigDocument::defaults();
    document.node.display_name = Some(String::from("a"));
    document.vpn.exit_node = "a".repeat(32);
    document.network.max_peers = 5;
    let mut batch = edits("node.display_name", Value::Null);
    batch.extend(edits("vpn.exit_node", Value::Null));
    batch.extend(edits("network.max_peers", Value::Null));
    let cleared = edit_settings(&document, &batch).unwrap();
    assert_eq!(cleared, ConfigDocument::defaults());
    assert_eq!(changed_settings(&document, &cleared).unwrap().len(), 3);

    assert!(matches!(
        edit_settings(&document, &edits("vpn.nope", json!(true))),
        Err(ConfigError::UnknownKey(_))
    ));
    assert!(edit_settings(&document, &edits("vpn.enabled", json!("yes"))).is_err());
    assert!(edit_settings(&document, &edits("routing.max_hop_count", json!(300))).is_err());
    assert!(edit_settings(&document, &edits("plugins.max_fuel", json!(u64::MAX))).is_err());
}

#[test]
fn specs_cover_every_setting() {
    let specs = setting_specs().unwrap();
    let map = settings_map(&ConfigDocument::defaults()).unwrap();
    assert_eq!(specs.len() + 1, map.len());
    let find = |key: &str| specs.iter().find(|spec| spec.key == key).unwrap();
    assert_eq!(find("node.preset").kind, "enum");
    assert_eq!(find("node.preset").options.len(), 6);
    assert!(find("radio.region_preset").nullable);
    assert_eq!(find("radio.region_preset").options.len(), 6);
    assert_eq!(find("secrets.node_key_handle").max_length, Some(128));
    assert_eq!(find("network.interfaces").kind, "objects");
    assert_eq!(find("network.allowed_routing_profiles").kind, "list");
    assert_eq!(find("network.max_peers").maximum, Some(4096));
    assert_eq!(find("radio.tx_power_dbm").minimum, Some(-20));
    assert_eq!(find("vpn.enabled").kind, "boolean");
}

#[test]
fn profiles_use_a_real_parser() {
    for bad in [
        "node = { role = \"ci\" }",
        "[node] # comment\nrole = \"ci\"",
        "secrets = {}",
        "[secrets]",
        "role = \"ci\"",
        "\"node.role\" = \"ci\"",
        "[vpn]\nenabled = maybe",
        "[vpn]\nunknown = true",
        "[network]\nmax_peers = 0",
        "# only a comment",
        "version = 2\n[vpn]\nenabled = true",
    ] {
        assert!(parse_profile_patch(bad).is_err(), "{bad}");
    }
    for good in [
        "[vpn] # comment\nroutes = [\n  \"10.0.0.0/8\",\n]",
        "[routing]\nallow_garlic = true",
        "[radio]\nenabled = true",
        "[messaging]\nudp_peers = [\"127.0.0.1:9\"]",
    ] {
        parse_profile_patch(good).unwrap();
    }
    let document = ConfigDocument::defaults();
    let keys = vec![
        String::from("vpn.enabled"),
        String::from("node.display_name"),
    ];
    let text = settings_patch_toml(&document, &keys).unwrap();
    let patch = ConfigPatch::from_toml(&text).unwrap();
    assert_eq!(patch.vpn.unwrap().enabled, Some(false));
    assert!(patch.node.is_none());
}
