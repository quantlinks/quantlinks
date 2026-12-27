// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Feature acceptance coverage for every configuration section.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test asserts every schema-backed config section is exposed"
)]

use net_config::ConfigDocument;

const CONFIG_SECTIONS: [&str; 15] = [
    "node",
    "network",
    "crypto",
    "routing",
    "vpn",
    "media",
    "plugins",
    "resilience",
    "radio",
    "store_forward",
    "messaging",
    "contribution",
    "dns",
    "telemetry",
    "secrets",
];

#[test]
fn every_config_section_has_schema_and_roundtrip_coverage() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    let toml = defaults.to_toml().unwrap();
    let parsed = ConfigDocument::from_toml(&toml).unwrap();
    assert_eq!(parsed, defaults);
    let schema = serde_json::to_value(ConfigDocument::json_schema()).unwrap();
    let properties = schema
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .unwrap();
    for section in CONFIG_SECTIONS {
        assert!(
            properties.contains_key(section),
            "config schema missing section {section}"
        );
        assert!(
            toml.contains(section),
            "default config TOML omits section {section}"
        );
    }
    assert_eq!(properties.len(), CONFIG_SECTIONS.len() + 1);
}
