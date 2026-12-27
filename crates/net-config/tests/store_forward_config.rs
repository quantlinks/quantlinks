// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Store-and-forward configuration tests: explicit location, storage quota,
//! message expiry defaults/validation, patches, provenance, and plan diffs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic store-and-forward config fixtures"
)]

use net_config::{
    ChangeClass, ConfigDocument, ConfigLayer, ConfigPatch, ConfigPlanner, ConfigResolver,
    StoreForwardPatch,
};

#[test]
fn store_forward_defaults_schema_and_roundtrip() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    let store = &defaults.store_forward;
    assert_eq!(store.location, None);
    assert_eq!(store.max_bytes, 64 * 1024 * 1024);
    assert_eq!(store.max_entries, 4_096);
    assert_eq!(store.message_expiry_secs, 30 * 24 * 60 * 60);
    assert_eq!(store.max_sneakernet_bundles, 64);
    assert_eq!(store.max_sneakernet_bytes, 4 * 1024 * 1024);

    let parsed = ConfigDocument::from_toml(
        r#"
[store_forward]
location = "/var/lib/quantlinks/store-forward"
max_bytes = 1048576
max_entries = 128
message_expiry_secs = 3600
max_sneakernet_bundles = 8
max_sneakernet_bytes = 65536
"#,
    )
    .unwrap();
    assert_eq!(
        parsed.store_forward.location.as_deref(),
        Some("/var/lib/quantlinks/store-forward")
    );
    assert_eq!(parsed.store_forward.max_bytes, 1_048_576);
    assert_eq!(parsed.store_forward.max_entries, 128);
    assert_eq!(parsed.store_forward.message_expiry_secs, 3_600);
    assert_eq!(parsed.store_forward.max_sneakernet_bundles, 8);
    assert_eq!(parsed.store_forward.max_sneakernet_bytes, 65_536);
    let roundtrip = ConfigDocument::from_toml(&parsed.to_toml().unwrap()).unwrap();
    assert_eq!(roundtrip, parsed);

    let schema = serde_json::to_value(ConfigDocument::json_schema()).unwrap();
    assert!(schema["properties"].get("store_forward").is_some());
    assert_eq!(
        schema["$defs"]["StoreForwardConfig"]["properties"]["max_bytes"]["minimum"],
        1
    );
    assert_eq!(
        schema["$defs"]["StoreForwardConfig"]["properties"]["max_bytes"]["maximum"],
        1_099_511_627_776_u64
    );
    assert_eq!(
        schema["$defs"]["StoreForwardConfig"]["properties"]["message_expiry_secs"]["maximum"],
        31_536_000
    );
}

#[test]
fn store_forward_validation_rejects_invalid_location_and_bounds() {
    for bad in [
        "[store_forward]\nlocation = \"\"\n",
        "[store_forward]\nlocation = \"bad\\npath\"\n",
        "[store_forward]\nmax_bytes = 0\n",
        "[store_forward]\nmax_entries = 0\n",
        "[store_forward]\nmessage_expiry_secs = 0\n",
        "[store_forward]\nmessage_expiry_secs = 31536001\n",
        "[store_forward]\nmax_sneakernet_bundles = 0\n",
        "[store_forward]\nmax_sneakernet_bytes = 0\n",
        "[store_forward]\nunknown_key = 1\n",
    ] {
        assert!(
            ConfigDocument::from_toml(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn store_forward_patch_plan_and_provenance() {
    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut patch = ConfigPatch::default();
    patch.store_forward = Some(StoreForwardPatch {
        location: Some(String::from("sf-data")),
        max_bytes: Some(8 * 1024 * 1024),
        max_entries: Some(256),
        message_expiry_secs: Some(86_400),
        max_sneakernet_bundles: Some(4),
        max_sneakernet_bytes: Some(128 * 1024),
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch.clone())
        .resolve()
        .unwrap();
    let document = desired.document();
    assert_eq!(document.store_forward.location.as_deref(), Some("sf-data"));
    assert_eq!(document.store_forward.max_bytes, 8 * 1024 * 1024);
    assert_eq!(document.store_forward.max_entries, 256);
    assert_eq!(document.store_forward.message_expiry_secs, 86_400);
    assert_eq!(document.store_forward.max_sneakernet_bundles, 4);
    assert_eq!(document.store_forward.max_sneakernet_bytes, 128 * 1024);

    let plan = ConfigPlanner::plan(&current, &desired, 2, 2).unwrap();
    assert!(plan.blast_radius.store_forward_changed);
    assert!(!plan.blast_radius.restart_required);
    assert!(plan.envelopes_affected.contains(&String::from("e0")));
    assert!(plan.envelopes_affected.contains(&String::from("e3")));
    assert!(plan.changes.iter().any(|change| {
        change.class == ChangeClass::StoreForward && change.key == "store_forward.location"
    }));
    let entry = desired.explain("store_forward.max_bytes").unwrap().unwrap();
    assert_eq!(entry.value, "8388608");
    assert_eq!(entry.provenance[0].layer, ConfigLayer::CompiledDefaults);
    assert!(
        entry
            .provenance
            .iter()
            .any(|item| item.layer == ConfigLayer::UserConfiguration)
    );

    let mut document = ConfigDocument::defaults();
    let _touched = patch.apply_to(&mut document).unwrap();
    assert_eq!(document.store_forward, desired.document().store_forward);
}
