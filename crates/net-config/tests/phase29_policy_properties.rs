// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 deterministic property-style tests for config policy monotonicity
//! and configuration roundtrips.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "bounded deterministic PRNG sweeps check restrict-only policy invariants"
)]

use net_config::{ConfigDocument, ConfigPolicy, PresetName, RoutingProfileName};

#[test]
fn deterministic_config_and_policy_merge_sweep() {
    let defaults = ConfigDocument::defaults();
    let toml = defaults.to_toml().expect("defaults serialize");
    let parsed = ConfigDocument::from_toml(&toml).expect("defaults parse");
    assert_eq!(parsed, defaults);

    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = || {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        state
    };
    for _ in 0..600 {
        let parent_peers = u32::try_from(next() % 128).unwrap() + 1;
        let child_peers = u32::try_from(next() % 128).unwrap() + 1;
        let parent_hop = u8::try_from(next() % 15).unwrap() + 1;
        let child_hop = u8::try_from(next() % 15).unwrap() + 1;
        let parent_fuel = next() % 10_000 + 1;
        let child_fuel = next() % 10_000 + 1;
        let parent = ConfigPolicy {
            allowed_presets: Some(vec![PresetName::FastTransfer, PresetName::Field]),
            allowed_routing_profiles: Some(vec![
                RoutingProfileName::DirectMultipath,
                RoutingProfileName::GarlicMixnet,
            ]),
            max_peers: Some(parent_peers),
            max_hop_count: Some(parent_hop),
            max_fuel: Some(parent_fuel),
            min_suite_floor: Some(1),
            ..ConfigPolicy::default()
        };
        let child = ConfigPolicy {
            max_peers: Some(child_peers),
            max_hop_count: Some(child_hop),
            max_fuel: Some(child_fuel),
            min_suite_floor: Some(2),
            ..ConfigPolicy::default()
        };
        parent.validate().unwrap();
        child.validate().unwrap();
        assert_eq!(parent.merge_restrictive(&parent).unwrap(), parent);
        match parent.merge_restrictive(&child) {
            Ok(merged) => {
                assert!(child_peers <= parent_peers);
                assert!(child_hop <= parent_hop);
                assert!(child_fuel <= parent_fuel);
                assert_eq!(merged.max_peers, Some(child_peers));
                assert_eq!(merged.max_hop_count, Some(child_hop));
                assert_eq!(merged.max_fuel, Some(child_fuel));
                assert_eq!(merged.min_suite_floor, Some(2));
                let mut document = ConfigDocument::defaults();
                let touched = merged.enforce_on(&mut document).unwrap();
                assert!(touched.iter().any(|key| key == "network.max_peers"));
                assert!(document.network.max_peers <= child_peers);
                assert!(document.routing.max_hop_count <= child_hop);
                assert!(document.plugins.max_fuel <= child_fuel);
                let roundtrip = ConfigDocument::from_toml(&document.to_toml().unwrap()).unwrap();
                assert_eq!(roundtrip, document);
            }
            Err(error) => {
                assert!(
                    child_peers > parent_peers
                        || child_hop > parent_hop
                        || child_fuel > parent_fuel,
                    "unexpected policy merge error: {error}"
                );
            }
        }
    }
}
