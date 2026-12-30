// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! VPN group consent, signed sync, authority, and restart behavior.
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

use serde_json::{Value, json};
use workflow_support::{Net, Node, wait};

fn network(node: &Node, id: &str) -> Option<Value> {
    node.try_call("vpn.list", json!({}))
        .ok()?
        .get("networks")?
        .as_array()?
        .iter()
        .find(|entry| entry["network"] == id || entry["id"] == id)
        .cloned()
}

fn start_vpn(tag: &str) -> Net {
    Net::start_with(tag, 2, |config| {
        config.vpn.enabled = true;
    })
}

#[test]
fn vpn_invite_consent_sync_authority_and_restart() {
    let mut net = start_vpn("vpn");
    net.befriend();
    let (owner, guest) = (net[0].id.clone(), net[1].id.clone());
    let created = net[0].call("vpn.create", json!({ "name": "Team mesh" }));
    let id = created["network"].as_str().unwrap().to_owned();
    net[0].call(
        "vpn.invite",
        json!({ "network": id, "peer": guest, "grant": true }),
    );
    let request = net[1].wait_request("vpn_invite");
    assert_eq!(request["actor"], owner.as_str());
    net[1].accept("vpn_invite");
    wait("guest joined", || {
        network(&net[1], &id).filter(|n| n["member_count"] == 2)
    });
    wait("owner sees member", || {
        network(&net[0], &id).filter(|n| n["member_count"] == 2)
    });

    // The owner is not implicitly granted connection access.
    let mine = network(&net[0], &id).unwrap();
    assert_eq!(mine["may_connect"], false);
    assert_eq!(mine["owner"], owner.as_str());
    let guest_view = network(&net[1], &id).unwrap();
    assert_eq!(guest_view["owner"], owner.as_str());
    let guest_member = guest_view["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["peer"] == guest.as_str() && m["connect"] == true)
        .cloned();
    assert!(guest_member.is_some());

    // Ordinary members cannot administer the group.
    let refused = net[1].try_call(
        "vpn.set_grant",
        json!({ "network": id, "peer": owner, "granted": true }),
    );
    assert!(refused.is_err());

    // Owner self-grant and service start make the owner eligible to connect.
    net[0].call(
        "vpn.set_grant",
        json!({ "network": id, "peer": owner, "granted": true }),
    );
    net[0].call("vpn.set_service", json!({ "network": id, "running": true }));
    wait("grant synced", || {
        network(&net[1], &id).filter(|n| n["service_running"] == true)
    });

    // Ownership transfer needs the successor's signed acceptance.
    net[0].call(
        "vpn.propose_transfer",
        json!({ "network": id, "successor": guest }),
    );
    net[1].wait_request("vpn_transfer");
    net[1].accept("vpn_transfer");
    wait("transfer accepted", || {
        network(&net[1], &id).filter(|n| n["owner"] == guest.as_str())
    });
    wait("owner sees transfer", || {
        network(&net[0], &id).filter(|n| n["owner"] == guest.as_str())
    });

    // Signed history and membership survive a daemon restart without network.
    net[0].stop();
    net[0].start();
    let restored = network(&net[0], &id).expect("network restored");
    assert_eq!(restored["member_count"], 2);
    assert_eq!(restored["owner"], guest.as_str());

    // Revocation advances the epoch and ends the peer's access.
    let before = restored["epoch"].as_u64().unwrap();
    net[1].call("vpn.remove_member", json!({ "network": id, "peer": owner }));
    wait("removed after reconnect", || {
        network(&net[0], &id)
            .filter(|n| n["member_count"] == 1 && n["epoch"].as_u64().unwrap() > before)
    });
    let peer = network(&net[1], &id).unwrap();
    assert_eq!(peer["member_count"], 1);
}

#[test]
fn vpn_blocks_and_policy_acceptance() {
    let net = start_vpn("vpn-policy");
    net.befriend();
    let (owner, guest) = (net[0].id.clone(), net[1].id.clone());
    let id = net[0].call("vpn.create", json!({ "name": "Policy mesh" }))["network"]
        .as_str()
        .unwrap()
        .to_owned();
    net[0].call(
        "vpn.invite",
        json!({ "network": id, "peer": guest, "grant": true }),
    );
    net[1].wait_request("vpn_invite");
    net[1].accept("vpn_invite");
    wait("joined", || {
        network(&net[1], &id).filter(|n| n["member_count"] == 2)
    });

    // A redirecting policy needs each connector's acceptance.
    net[0].call(
        "vpn.set_policy",
        json!({
            "network": id,
            "gateways": [{ "member": owner, "routes": ["2001:db8::/32"], "exit": false }],
            "mode": "split",
        }),
    );
    net[1].wait_request("vpn_policy");
    net[1].accept("vpn_policy");
    wait("policy accepted", || {
        network(&net[1], &id).filter(|n| n["accepted_policy"] == true)
    });

    // Blocking hides the identity locally and refuses future invitations.
    net[1].call("policy.block", json!({ "peer": owner }));
    let before = net[1].requests().len();
    net[0].call("vpn.set_service", json!({ "network": id, "running": true }));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(net[1].requests().len(), before);
    assert!(
        net[0]
            .try_call("vpn.connect", json!({ "network": id }))
            .is_err()
            || network(&net[0], &id).unwrap()["connected"] == false
    );
    drop(net[1].call("policy.unblock", json!({ "peer": owner })));
}

#[test]
fn vpn_enabled_defaults_off_and_blocks_operations_until_enabled() {
    let net = Net::start("vpn-disabled", 2);
    let status = net[0].call("vpn.status", json!({}));
    assert_eq!(status["state"], "unavailable");
    assert_eq!(status["capabilities"]["groups"], false);
    assert!(status["reason"].as_str().unwrap().contains("vpn.enabled"));
    let refused = net[0].try_call("vpn.create", json!({ "name": "Off mesh" }));
    assert!(refused.is_err());
}
