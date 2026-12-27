// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Messaging transport configuration tests: UDP bind/peers validation,
//! defaults, patch/provenance, and restart-required plan classification.
#![allow(
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic messaging transport config fixtures"
)]

use net_config::{
    ChangeClass, ConfigDocument, ConfigLayer, ConfigPatch, ConfigPlanner, ConfigResolver,
    MessagingPatch,
};

#[test]
fn messaging_defaults_schema_roundtrip_and_validation() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    assert_eq!(defaults.messaging.udp_bind, None);
    assert!(defaults.messaging.udp_peers.is_empty());
    assert!(defaults.messaging.udp_peer_ids.is_empty());
    assert!(defaults.messaging.bridge_radio);
    assert_eq!(defaults.messaging.poll_interval_ms, 20);
    assert_eq!(defaults.messaging.max_frames_per_poll, 256);

    let parsed = ConfigDocument::from_toml(
        r#"
[messaging]
udp_bind = "127.0.0.1:9443"
udp_peers = ["127.0.0.1:9444", "example.test:9445"]
udp_peer_ids = ["00000000000000000000000000000001", "00000000000000000000000000000002"]
bridge_radio = false
poll_interval_ms = 50
max_frames_per_poll = 64
"#,
    )
    .unwrap();
    assert_eq!(parsed.messaging.udp_bind.as_deref(), Some("127.0.0.1:9443"));
    assert_eq!(parsed.messaging.udp_peers.len(), 2);
    assert_eq!(parsed.messaging.udp_peer_ids.len(), 2);
    assert!(!parsed.messaging.bridge_radio);
    assert_eq!(parsed.messaging.poll_interval_ms, 50);
    assert_eq!(parsed.messaging.max_frames_per_poll, 64);
    assert_eq!(
        ConfigDocument::from_toml(&parsed.to_toml().unwrap()).unwrap(),
        parsed
    );

    let schema = serde_json::to_value(ConfigDocument::json_schema()).unwrap();
    assert!(schema["properties"].get("messaging").is_some());
    assert_eq!(
        schema["$defs"]["MessagingConfig"]["properties"]["poll_interval_ms"]["maximum"],
        5_000
    );
    for bad in [
        "[messaging]\nudp_bind = \"bad\"\n",
        "[messaging]\nudp_peers = [\"no-port\"]\n",
        "[messaging]\nudp_peers = [\"127.0.0.1:9444\"]\n",
        "[messaging]\nudp_peers = [\"127.0.0.1:9444\"]\nudp_peer_ids = [\"zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\"]\n",
        "[messaging]\npoll_interval_ms = 0\n",
        "[messaging]\nmax_frames_per_poll = 1025\n",
        "[messaging]\nunknown_key = 1\n",
    ] {
        assert!(ConfigDocument::from_toml(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn messaging_patch_plan_and_provenance() {
    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut patch = ConfigPatch::default();
    patch.messaging = Some(MessagingPatch {
        udp_bind: Some(String::from("127.0.0.1:9500")),
        udp_peers: Some(vec![String::from("127.0.0.1:9501")]),
        udp_peer_ids: Some(vec![String::from("00000000000000000000000000000001")]),
        bridge_radio: Some(false),
        poll_interval_ms: Some(10),
        max_frames_per_poll: Some(128),
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch.clone())
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&current, &desired, 1, 1).unwrap();
    assert!(plan.blast_radius.messaging_changed);
    assert!(plan.blast_radius.restart_required);
    assert!(plan.changes.iter().any(|change| {
        change.class == ChangeClass::Messaging && change.key == "messaging.udp_bind"
    }));
    let entry = desired.explain("messaging.udp_bind").unwrap().unwrap();
    assert_eq!(entry.value, "127.0.0.1:9500");
    assert_eq!(entry.provenance[0].layer, ConfigLayer::CompiledDefaults);
    assert!(
        entry
            .provenance
            .iter()
            .any(|item| item.layer == ConfigLayer::UserConfiguration)
    );
    let mut doc = ConfigDocument::defaults();
    let _touched = patch.apply_to(&mut doc).unwrap();
    assert_eq!(doc.messaging, desired.document().messaging);
}
