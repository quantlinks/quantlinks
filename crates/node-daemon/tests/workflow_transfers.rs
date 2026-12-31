// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Consent-gated transfers and the lifecycle of saved files.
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

fn bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8 ^ seed).collect()
}

fn offer(from: &Node, to: &str, name: &str, body: &[u8]) -> Value {
    from.call_bytes(
        "transfers.send",
        json!({ "peer": to, "name": name, "mime": "text/plain", "purpose": "file" }),
        body,
    )
    .0
}

fn upload(node: &Node, name: &str, body: &[u8]) -> Value {
    node.call_bytes(
        "transfers.upload",
        json!({ "name": name, "mime": "application/octet-stream" }),
        body,
    )
    .0["attachment_id"]
        .clone()
}

fn get(node: &Node, id: &Value) -> Value {
    node.call("transfers.get", json!({ "id": id }))
}

fn until(node: &Node, id: &Value, state: &str) -> Value {
    wait(state, || {
        let view = get(node, id);
        (view["state"] == state).then_some(view)
    })
}

/// The receiver's view of a transfer the sender started.
fn arrived(node: &Node, sent: &Value) -> Value {
    wait("offer", || {
        node.call("transfers.list", json!({}))["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["ref"] == sent["ref"])
            .cloned()
    })
}

fn blobs(node: &Node) -> usize {
    std::fs::read_dir(node.dir.join("attachment-blobs")).map_or(0, Iterator::count)
}

fn files(node: &Node) -> Vec<Value> {
    node.call("transfers.files.list", json!({}))["files"]
        .as_array()
        .unwrap()
        .clone()
}

fn legacy_upload(node: &Node, kind: &str, hex: &str, key: &str) -> bool {
    node.daemon()
        .api()
        .mutate_workspace_extras(net_api::MutateWorkspaceExtrasRequest {
            session_chain: node.daemon().credentials().admin_chain.clone(),
            action: "attachment_upload".into(),
            kind: kind.into(),
            target: "peer-key".into(),
            label: "note.txt".into(),
            name: "text/plain".into(),
            resolution: json!({ "content_hex": hex, "message_id": "", "share_link": "" })
                .to_string(),
            idempotency_key: key.into(),
            ..Default::default()
        })
        .is_ok()
}

#[test]
fn offers_wait_for_consent_and_survive_restart() {
    let mut net = Net::start("tf-consent", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    let body = bytes(40_000, 1);

    let sent = offer(&net[0], &b, "notes.txt", &body);
    assert_eq!(sent["state"], "pending");
    assert_eq!(sent["attachment_id"], Value::Null);
    let request = net[1].wait_request("file_offer");
    assert_eq!(request["actor"], a.as_str());
    assert_eq!(request["detail"]["name"], "notes.txt");
    let incoming = request["target"].clone();
    let view = get(&net[1], &incoming);
    assert_eq!(view["state"], "pending");
    assert_eq!(view["bytes_transferred"], 0);
    assert_eq!(view["can_accept"], true);
    assert!(
        net[1]
            .try_call("transfers.read", json!({ "id": incoming }))
            .is_err()
    );

    net[1].restart();
    net[0].restart();
    assert_eq!(get(&net[1], &incoming)["state"], "pending");
    net[1].accept("file_offer");
    let done = until(&net[1], &incoming, "complete");
    assert_eq!(done["verification"], "verified");
    until(&net[0], &sent["id"], "complete");
    let file = net[1].call(
        "transfers.files.get",
        json!({ "attachment_id": done["attachment_id"] }),
    );
    assert_eq!(file["direction"], "received");
    assert_eq!(file["peer"], a.as_str());

    net[1].restart();
    let (info, read) = net[1].call_bytes("transfers.read", json!({ "id": incoming }), &[]);
    assert_eq!(info["name"], "notes.txt");
    assert_eq!(read, body);

    let out = net[1].dir.parent().unwrap().to_path_buf();
    let path = out.to_str().unwrap();
    let saved = net[1].call("transfers.save", json!({ "id": incoming, "path": path }));
    assert_eq!(
        std::fs::read(saved["path"].as_str().unwrap()).unwrap(),
        body
    );
    assert!(
        net[1]
            .try_call("transfers.save", json!({ "id": incoming, "path": path }))
            .is_err()
    );
    net[1].call(
        "transfers.save",
        json!({ "id": incoming, "path": path, "overwrite": true }),
    );
    let inside = net[1].dir.join("x").display().to_string();
    assert!(
        net[1]
            .try_call("transfers.save", json!({ "id": incoming, "path": inside }))
            .is_err()
    );

    // Corruption at rest is caught on restart.
    net[1].stop();
    let blob = net[1]
        .dir
        .join("attachment-blobs")
        .join(done["digest"].as_str().unwrap());
    std::fs::write(blob, bytes(40_000, 9)).unwrap();
    net[1].start();
    let broken = get(&net[1], &incoming);
    assert_eq!(broken["state"], "failed");
    assert_eq!(broken["verification"], "failed");
    assert!(files(&net[1]).is_empty());
}

#[test]
fn decline_cancel_auto_accept_and_block() {
    let net = Net::start("tf-policy", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());

    let sent = offer(&net[0], &b, "one.txt", b"one");
    net[1].decline("file_offer");
    let declined = until(&net[0], &sent["id"], "declined");
    assert_eq!(declined["ended_by"], "peer");

    let sent = offer(&net[0], &b, "two.txt", b"two");
    let incoming = arrived(&net[1], &sent)["id"].clone();
    net[1].wait_request("file_offer");
    net[0].call("transfers.cancel", json!({ "id": sent["id"] }));
    until(&net[1], &incoming, "cancelled");
    wait("cancel acknowledged", || {
        (get(&net[0], &sent["id"])["cancel_pending"] == false).then_some(())
    });
    wait("request settled", || {
        (!net[1]
            .requests()
            .iter()
            .any(|r| r["kind"] == "file_offer" && r["state"] == "pending"))
        .then_some(())
    });

    net[1].call("policy.auto_accept", json!({ "peer": a, "enabled": true }));
    let sent = offer(&net[0], &b, "three.txt", b"three");
    let incoming = arrived(&net[1], &sent)["id"].clone();
    assert_eq!(until(&net[1], &incoming, "complete")["auto_accepted"], true);
    net[1].call("policy.auto_accept", json!({ "peer": a, "enabled": false }));

    let sent = offer(&net[0], &b, "four.txt", b"four");
    let incoming = arrived(&net[1], &sent)["id"].clone();
    net[1].call("policy.block", json!({ "peer": a }));
    let blocked = until(&net[1], &incoming, "cancelled");
    assert_eq!(blocked["reason"], "blocked");
    assert!(
        net[1]
            .state()
            .workflow(
                "transfers.send",
                json!({ "peer": a, "name": "x", "mime": "text/plain", "purpose": "file" }),
                b"x",
            )
            .is_err()
    );
    assert!(
        net[0].call("transfers.clear", json!({}))["cleared"]
            .as_u64()
            .unwrap()
            >= 2
    );
}

#[test]
fn attachments_link_only_to_messages_from_the_same_sender() {
    let net = Net::start("tf-link", 3);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    net[1].call("policy.auto_accept", json!({ "peer": a, "enabled": true }));
    net[1].call(
        "policy.auto_accept",
        json!({ "peer": net[2].id, "enabled": true }),
    );

    let message =
        net[0].call("chat.send", json!({ "peer": b, "text": "hello" }))["message_id"].clone();
    let (sent, _) = net[0].call_bytes(
        "transfers.send",
        json!({
            "peer": b, "name": "note.ogg", "mime": "audio/ogg",
            "purpose": "voice_note", "message_id": message,
        }),
        b"voice",
    );
    assert!(sent["attachment_id"].is_string());
    let (forged, _) = net[2].call_bytes(
        "transfers.send",
        json!({
            "peer": b, "name": "forged.ogg", "mime": "audio/ogg",
            "purpose": "voice_note", "message_id": message,
        }),
        b"forged",
    );
    let real = arrived(&net[1], &sent)["id"].clone();
    let fake = arrived(&net[1], &forged)["id"].clone();
    until(&net[1], &real, "complete");
    until(&net[1], &fake, "complete");
    let linked = wait("link", || {
        let found = net[1].call("transfers.for_message", json!({ "message_id": message }));
        (found["attachments"].as_array().unwrap().len() == 1).then_some(found)
    });
    assert_eq!(linked["attachments"][0]["transfer_id"], real);
    assert_eq!(get(&net[1], &fake)["message_id"], Value::Null);
    let batch = net[1].call(
        "transfers.message.list",
        json!({ "message_ids": [message] }),
    );
    assert_eq!(
        batch["messages"][message.as_str().unwrap()][0]["purpose"],
        "voice_note"
    );

    // Removing a file leaves a placeholder on its message.
    let removed = net[1].call("transfers.remove", json!({ "id": real }));
    assert_eq!(removed["placeholders"], json!([message]));
    let found = net[1].call("transfers.for_message", json!({ "message_id": message }));
    assert_eq!(found["attachments"][0]["removed"], true);
    assert_eq!(found["attachments"][0]["available"], false);

    // Deleting a message through chat removes its file.
    let file = upload(&net[0], "pic.png", b"picture");
    let chat = net[0].call(
        "chat.send",
        json!({ "peer": b, "text": "look", "attachment_ids": [file] }),
    );
    let transfer = chat["attachments"][0]["transfer_id"].clone();
    until(&net[0], &transfer, "complete");
    let id = chat["message_id"].clone();
    wait("chat link", || {
        let found = net[1].call("transfers.for_message", json!({ "message_id": id }));
        (found["attachments"][0]["state"] == "complete").then_some(())
    });
    assert_eq!(files(&net[1]).len(), 2);
    net[1].call("chat.messages.delete", json!({ "message_id": id }));
    assert_eq!(files(&net[1]).len(), 1);
}

#[test]
fn shared_bytes_live_until_the_last_reference() {
    let mut net = Net::start("tf-files", 1);
    let stranger = "ab".repeat(16);
    let body = bytes(3 * 1024 * 1024, 5);
    let first = upload(&net[0], "big.bin", &body);
    let second = upload(&net[0], "copy.bin", &body);
    assert_eq!(blobs(&net[0]), 1);
    let (_, read) = net[0].call_bytes("transfers.read", json!({ "attachment_id": first }), &[]);
    assert_eq!(read.len(), body.len());

    let attach = |node: &Node, file: &Value, message: &str| {
        node.call(
            "transfers.send",
            json!({ "peer": stranger, "attachment_id": file, "message_id": message }),
        )
    };
    let one = attach(&net[0], &first, "m1");
    assert_eq!(one["purpose"], "attachment");
    assert_eq!(attach(&net[0], &first, "m1")["id"], one["id"]);
    attach(&net[0], &first, "m2");
    attach(&net[0], &second, "m3");

    let released = net[0].call(
        "transfers.release",
        json!({ "message_ids": ["m1"], "remove_files": true }),
    );
    assert_eq!(released["kept"], json!([first]));
    assert_eq!(released["cancelled"], json!([one["id"]]));
    let released = net[0].call(
        "transfers.release",
        json!({ "message_ids": ["m2"], "remove_files": true }),
    );
    assert_eq!(released["removed"], json!([first]));
    assert_eq!(blobs(&net[0]), 1);
    let released = net[0].call(
        "transfers.release",
        json!({ "message_ids": ["m3"], "remove_files": false }),
    );
    assert_eq!(released["kept"], json!([second]));
    net[0].restart();
    assert_eq!(files(&net[0]).len(), 1);
    net[0].call("transfers.remove", json!({ "attachment_id": second }));
    assert_eq!(blobs(&net[0]), 0);

    let refuse = |args: Value, body: &[u8]| {
        assert!(
            net[0]
                .state()
                .workflow("transfers.upload", args, body)
                .is_err()
        );
    };
    refuse(json!({ "name": "empty", "mime": "text/plain" }), b"");
    refuse(json!({ "name": "../x", "mime": "text/plain" }), b"x");
    refuse(json!({ "name": "x", "mime": "nope" }), b"x");
    refuse(
        json!({ "name": "x", "mime": "text/plain" }),
        &vec![1; 8 * 1024 * 1024 + 1],
    );

    assert!(legacy_upload(&net[0], "outbound", "616263", "k1"));
    assert!(!legacy_upload(&net[0], "received", "616263", "k2"));
    assert!(!legacy_upload(&net[0], "outbound", "", "k3"));
    assert!(legacy_upload(
        &net[0],
        "outbound",
        &"ab".repeat(2 * 1024 * 1024 + 10),
        "k4"
    ));
}
