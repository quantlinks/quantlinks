// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Lifecycle, workload gating, and owner control regression tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::missing_const_for_fn,
    clippy::assert_is_empty,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::arbitrary_source_item_ordering,
    reason = "integration tests drive live daemons"
)]

mod workflow_support;

use serde_json::json;
use workflow_support::{Net, wait};

#[test]
fn lifecycle_status_controls_and_workload_gating() {
    let net = Net::start("lifecycle", 1);
    let status = net[0].call("lifecycle.status", json!({}));
    assert_eq!(status["state"], "running");
    assert_eq!(status["managed_by"], "foreground");
    assert_eq!(status["can_shut_down"], false);
    assert!(net[0].try_call("lifecycle.shutdown", json!({})).is_err());
    assert!(
        net[0]
            .try_call("lifecycle.clear_emergency_stop", json!({}))
            .is_err()
    );
    let rotated = net[0].call("lifecycle.rotate_logs", json!({}));
    assert!(rotated["files"].is_array());
    assert!(
        net[0]
            .try_call("lifecycle.set_autostart", json!({ "enabled": true }))
            .is_err()
    );

    // Stopping a workload gates its backing feature and start restores it.
    let before = net[0].call("sites.list", json!({}));
    assert!(before["sites"].is_array());
    let stopped = net[0].call("controls.workloads.stop", json!({ "id": "site-gateway" }));
    assert_eq!(stopped["workload"]["state"], "stopped");
    assert_eq!(stopped["workload"]["stoppable"], true);
    assert!(nav_sites(&net).is_err());
    let started = net[0].call("controls.workloads.start", json!({ "id": "site-gateway" }));
    assert_eq!(started["workload"]["state"], "running");
    wait("sites restored", || {
        net[0].try_call("sites.list", json!({})).ok()
    });

    // Control plane cannot be stopped and reports why.
    let refused = net[0].try_call("controls.workloads.stop", json!({ "id": "control-plane" }));
    assert!(refused.is_err());
    let workloads = net[0].call("controls.workloads.list", json!({}));
    let control = workloads["workloads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "control-plane")
        .cloned()
        .unwrap();
    assert_eq!(control["stoppable"], false);
    assert_ne!(control["required_reason"].as_str().unwrap(), "");

    // Delegations validate actions and are dismissed rather than revoked.
    let invalid = net[0].try_call(
        "controls.delegations.add",
        json!({
            "id": "bad",
            "requester": "alice",
            "gender": "",
            "effect": { "action": "launch-missiles", "resource": "x", "expires_at_ms": 0 },
            "provenance": [],
            "scopes": [],
            "disclosure": null
        }),
    );
    assert!(invalid.is_err());
    net[0].call(
        "controls.delegations.add",
        json!({
            "id": "delegation-1",
            "requester": "alice",
            "gender": "feminine",
            "effect": { "action": "read-files", "resource": "docs", "expires_at_ms": 0 },
            "provenance": [{ "role": "root", "signer": "alice" }],
            "scopes": [],
            "disclosure": null
        }),
    );
    let list = net[0].call("controls.delegations.list", json!({}));
    assert_eq!(list["grants_authority"], false);
    assert_eq!(list["removal"], "dismiss");
    let dismissed = net[0].call(
        "controls.delegations.dismiss",
        json!({ "id": "delegation-1" }),
    );
    assert_eq!(dismissed["dismissed"], true);
}

fn nav_sites(net: &Net) -> Result<serde_json::Value, node_daemon::DaemonError> {
    net[0].try_call("sites.list", json!({}))
}
