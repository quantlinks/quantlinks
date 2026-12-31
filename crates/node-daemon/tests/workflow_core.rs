// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Workflow channel, identity policy, clock, and gate tests.
#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::arbitrary_source_item_ordering,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration tests drive live daemons"
)]

mod workflow_support;

use serde_json::json;
use workflow_support::{Net, wait};

fn answered(node: &workflow_support::Node, id: &serde_json::Value) -> Option<serde_json::Value> {
    node.requests()
        .into_iter()
        .find(|r| r["kind"] == "probe" && r["target"] == *id)
}

#[test]
fn channel_delivers_across_restart_and_honors_blocks() {
    let mut net = Net::start("core", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    let (sent, _) = net[0].call_bytes("system.probe", json!({ "peer": b }), &vec![7; 400_000]);
    let reply = wait("answer", || answered(&net[0], &sent["id"]));
    assert_eq!(reply["detail"]["bytes"], 400_000);
    assert_eq!(reply["actor"], b.as_str());

    net[1].stop();
    let queued = net[0].call("system.probe", json!({ "peer": b }));
    net[0].restart();
    net[1].start();
    wait("queued answer", || answered(&net[0], &queued["id"]));

    let policy = net[1].call("policy.block", json!({ "peer": a }));
    assert_eq!(policy["blocked"][0]["peer"], a.as_str());
    assert!(net[1].state().contacts_snapshot().unwrap()[0].blocked);
    assert!(
        net[1]
            .try_call("system.probe", json!({ "peer": a }))
            .is_err()
    );
    net[1].restart();
    assert_eq!(
        net[1].call("policy.list", json!({}))["blocked"][0]["peer"],
        a.as_str()
    );
    net[1].call("policy.unblock", json!({ "peer": a }));
    net[1].wait_online(&a);
}

#[test]
fn policy_clock_and_gates() {
    let mut net = Net::start("policy", 1);
    let stranger = "ab".repeat(16);
    net[0].call("policy.block", json!({ "peer": stranger }));
    net[0].call("policy.block", json!({ "peer": "legacy-name" }));
    assert_eq!(
        net[0].call("policy.list", json!({}))["blocked"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    net[0].call("policy.unblock", json!({ "peer": stranger }));
    net[0].call("policy.unblock", json!({ "peer": "legacy-name" }));
    assert_eq!(net[0].call("policy.list", json!({}))["blocked"], json!([]));
    assert!(
        net[0]
            .try_call(
                "policy.auto_accept",
                json!({ "peer": stranger, "enabled": true })
            )
            .is_err()
    );

    let before = net[0].call("system.status", json!({}))["now_ms"]
        .as_u64()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let after = net[0].call("system.status", json!({}))["now_ms"]
        .as_u64()
        .unwrap();
    assert!(after > before);

    net[0].gates = false;
    net[0].restart();
    let status = net[0].call("system.status", json!({}));
    assert_eq!(status["gates"]["vpn"]["open"], false);
    assert!(
        !status["gates"]["media"]["reason"]
            .as_str()
            .unwrap()
            .is_empty()
    );
}
