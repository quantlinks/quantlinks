// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Contacts and chat workflow tests.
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

fn list(value: &Value, key: &str) -> Vec<Value> {
    value[key].as_array().unwrap().clone()
}

fn messages(node: &Node, conversation: &str) -> Vec<Value> {
    list(
        &node.call(
            "chat.messages.list",
            json!({ "conversation_id": conversation }),
        ),
        "messages",
    )
}

fn await_messages(node: &Node, conversation: &str, count: usize) -> Vec<Value> {
    wait("messages", || {
        let found = messages(node, conversation);
        (found.len() >= count).then_some(found)
    })
}

fn send(node: &Node, to: &str, text: &str) -> Value {
    node.call("chat.send", json!({ "conversation_id": to, "text": text }))
}

fn legacy_send(node: &Node, to: &str, body: &str) -> bool {
    node.daemon()
        .api()
        .send_message(net_api::SendMessageRequest {
            session_chain: node.daemon().credentials().admin_chain.clone(),
            destination: to.into(),
            body: body.into(),
            expires_in_secs: 0,
        })
        .is_ok()
}

fn legacy_list(node: &Node) -> Vec<net_api::MessageRecord> {
    node.daemon()
        .api()
        .list_messages(net_api::ListMessagesRequest {
            session_chain: node.daemon().credentials().admin_chain.clone(),
        })
        .unwrap()
        .messages
}

fn legacy_contact(node: &Node, action: &str, peer: &str, endpoint: &str, key: &str) -> bool {
    node.daemon()
        .api()
        .mutate_contact(net_api::MutateContactRequest {
            session_chain: node.daemon().credentials().admin_chain.clone(),
            action: action.into(),
            peer: peer.into(),
            petname: "Legacy".into(),
            claimed_name: String::new(),
            endpoint: endpoint.into(),
            idempotency_key: key.into(),
        })
        .is_ok()
}

fn fake(byte: &str) -> String {
    byte.repeat(16)
}

#[test]
fn contacts_links_rebinding_and_verification() {
    let mut net = Net::start("chat-contacts", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());

    let link = net[1].call("contacts.link.get", json!({}));
    assert_eq!(link["endpoint"], b.as_str());
    let link = link["link"].as_str().unwrap().to_owned();
    assert!(link.starts_with("p2p://contact?"));
    let snapshot = net[1].call("system.snapshot", json!({}));
    assert_eq!(snapshot["contacts"]["self_link"], link.as_str());
    assert_eq!(snapshot["contacts"]["self_endpoint"], b.as_str());
    let preview = net[0].call("contacts.link.preview", json!({ "link": link }));
    assert_eq!(preview["endpoint"], b.as_str());
    assert_eq!(preview["claimed_name"], "node1");
    assert_eq!(preview["existing"]["id"], b.as_str());

    net[0].call("contacts.remove", json!({ "id": b }));
    let added = net[0].call("contacts.add", json!({ "link": link, "petname": "Bee" }));
    assert_eq!(added["created"], true);
    assert_eq!(added["contact"]["endpoint"], b.as_str());
    assert_eq!(added["contact"]["label"], "Bee");
    let again = net[0].call("contacts.add", json!({ "endpoint": b }));
    assert_eq!(again["created"], false);
    assert_eq!(again["contact"]["label"], "Bee");
    assert!(
        net[0]
            .try_call("contacts.add", json!({ "endpoint": a }))
            .is_err()
    );
    assert!(
        net[0]
            .try_call("contacts.add", json!({ "link": "p2p://contact?peer=bob" }))
            .is_err()
    );

    // Both sides compute the same safety number.
    let mine = net[0].call("contacts.safety.get", json!({ "id": b }))["safety_number"].clone();
    let theirs = net[1].call("contacts.safety.get", json!({ "id": a }))["safety_number"].clone();
    assert_eq!(mine, theirs);
    assert!(
        net[0]
            .try_call(
                "contacts.verify",
                json!({ "id": b, "safety_number": "00000" })
            )
            .is_err()
    );
    let verified = net[0].call("contacts.verify", json!({ "id": b, "safety_number": mine }));
    assert_eq!(verified["contact"]["verified"], true);

    // Services arrive from the contact and are found by endpoint.
    net[0].call("contacts.services.refresh", json!({ "id": b }));
    wait("services", || {
        let found = net[0].call("contacts.services.get", json!({ "endpoint": b }));
        (!list(&found, "services").is_empty()).then_some(())
    });

    // Rebinding needs confirmation and clears verification.
    let other = fake("ab");
    let refused = net[0]
        .try_call("contacts.rebind", json!({ "id": b, "endpoint": other }))
        .unwrap_err();
    assert!(refused.to_string().contains("rebind_required"));
    assert!(
        net[0]
            .state()
            .upsert_contact(&b, "Bee", "", &other, 5)
            .is_err()
    );
    let moved = net[0].call(
        "contacts.rebind",
        json!({ "id": b, "endpoint": other, "confirm": true }),
    );
    assert_eq!(moved["contact"]["verified"], false);
    assert_eq!(moved["contact"]["endpoint"], other.as_str());
    assert_eq!(moved["previous_endpoint"], b.as_str());

    // The legacy path enforces the same rule.
    let (c, d) = (fake("cd"), fake("ef"));
    assert!(legacy_contact(&net[0], "upsert", "carol", &c, "k1"));
    assert!(legacy_contact(&net[0], "verify", "carol", "", "k2"));
    assert!(!legacy_contact(&net[0], "upsert", "carol", &d, "k3"));
    let clash = format!("p2p://contact?peer=carol&endpoint={d}");
    let preview = net[0].call("contacts.link.preview", json!({ "link": clash }));
    assert_eq!(preview["rebind_required"], true);
    assert!(
        net[0]
            .try_call("contacts.add", json!({ "link": clash }))
            .is_err()
    );
    assert!(legacy_contact(&net[0], "rebind", "carol", &d, "k4"));
    let carol = net[0].call("contacts.get", json!({ "id": d }));
    assert_eq!(carol["contact"]["verified"], false);
    assert_eq!(carol["contact"]["peer"], "carol");

    // One-time migration of the browser cache.
    net[0]
        .state()
        .upsert_contact("dave", "Dave", "", "", 5)
        .unwrap();
    assert!(
        net[0]
            .try_call("contacts.safety.get", json!({ "id": "dave" }))
            .is_err()
    );
    let cache = json!({ "endpoints": { "dave": b, "carol": c, "ghost": c } });
    let migrated = net[0].call("contacts.migrate", cache.clone());
    assert_eq!(list(&migrated, "migrated").len(), 1);
    assert_eq!(list(&migrated, "skipped").len(), 2);
    net[0].restart();
    let repeat = net[0].call("contacts.migrate", cache);
    assert_eq!(repeat["already_migrated"], true);
    let all = list(&net[0].call("contacts.list", json!({})), "contacts");
    assert_eq!(all.len(), 3);
    assert!(
        all.iter()
            .all(|c| c["endpoint"].as_str().unwrap().len() == 32)
    );
}

#[test]
fn chat_delivery_replies_read_state_and_deletion() {
    let mut net = Net::start("chat-flow", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    let cursor = net[1].call("chat.events.poll", json!({}))["cursor"].clone();

    let limits = net[0].call("chat.limits.get", json!({}));
    assert_eq!(limits["min_attachment_bytes"], 1);
    let long = "x".repeat(limits["max_text_bytes"].as_u64().unwrap() as usize + 1);
    assert!(
        net[0]
            .try_call("chat.send", json!({ "peer": b, "text": long }))
            .is_err()
    );
    assert!(
        net[0]
            .try_call("chat.send", json!({ "peer": b, "text": "  " }))
            .is_err()
    );
    assert!(
        net[0]
            .try_call(
                "chat.send",
                json!({ "peer": b, "attachment_ids": ["nope"] })
            )
            .is_err()
    );

    // Drafts and expiry are per thread and survive restart.
    net[0].call(
        "chat.draft.set",
        json!({ "conversation_id": b, "text": "hello" }),
    );
    net[0].call(
        "chat.expiry.set",
        json!({ "conversation_id": b, "expiry_secs": 3600 }),
    );
    assert!(
        net[0]
            .try_call(
                "chat.expiry.set",
                json!({ "conversation_id": b, "expiry_secs": 5 })
            )
            .is_err()
    );
    net[0].restart();
    net.wait_online();
    let draft = net[0].call("chat.draft.get", json!({ "conversation_id": b }));
    assert_eq!(draft["draft"]["text"], "hello");
    let mine = net[0].call(
        "chat.conversations.get",
        json!({ "conversation_id": "self" }),
    );
    assert_eq!(mine["conversation"]["expiry_secs"], 0);

    let request = json!({ "conversation_id": b, "text": "hello", "idempotency_key": "one" });
    let first = net[0].call("chat.send", request.clone());
    let repeat = net[0].call("chat.send", request);
    assert_eq!(first["message_id"], repeat["message_id"]);
    assert_eq!(repeat["duplicate"], true);
    assert!(
        net[0]
            .try_call(
                "chat.send",
                json!({ "conversation_id": b, "text": "other", "idempotency_key": "one" })
            )
            .is_err()
    );
    let lifetime =
        first["expires_ms"].as_u64().unwrap() - first["message"]["created_ms"].as_u64().unwrap();
    assert!((3_600_000..3_602_000).contains(&lifetime));
    let draft = net[0].call("chat.draft.get", json!({ "conversation_id": b }));
    assert_eq!(draft["draft"]["text"], "");

    // Identical bodies are distinct messages.
    let second = send(&net[0], &b, "hello");
    assert_ne!(first["message_id"], second["message_id"]);

    let got = await_messages(&net[1], &a, 2);
    assert_eq!(got[0]["id"], first["message_id"]);
    assert_eq!(got[0]["sender"], a.as_str());
    assert_eq!(got[0]["authenticated"], true);
    assert_eq!(got[0]["read"], false);
    assert_eq!(net[1].call("chat.unread.get", json!({}))["unread"], 2);
    assert_eq!(
        net[1].call("system.snapshot", json!({}))["chat"]["unread"],
        2
    );
    let events = net[1].call("chat.events.poll", json!({ "cursor": cursor }));
    assert_eq!(events["reset"], false);
    assert_eq!(
        list(&events, "events")
            .iter()
            .filter(|e| e["kind"] == "message")
            .count(),
        2
    );

    wait("delivery receipt", || {
        (messages(&net[0], &b)[0]["status"] == "delivered").then_some(())
    });
    let marked = net[1].call(
        "chat.mark_read",
        json!({ "conversation_id": a, "up_to_seq": got[0]["seq"] }),
    );
    assert_eq!(marked["marked"], 1);
    assert_eq!(marked["unread"], 1);
    wait("read receipt", || {
        (messages(&net[0], &b)[0]["status"] == "read").then_some(())
    });

    // Replies stay inside their conversation.
    assert!(
        net[1]
            .try_call(
                "chat.send",
                json!({ "conversation_id": "self", "text": "x", "reply_to": got[0]["id"] })
            )
            .is_err()
    );
    net[1].call(
        "chat.send",
        json!({ "conversation_id": a, "text": "hi back", "reply_to": got[0]["id"] }),
    );
    let thread = await_messages(&net[0], &b, 3);
    assert_eq!(thread[2]["reply"]["id"], first["message_id"]);
    assert_eq!(thread[2]["reply"]["excerpt"], "hello");

    let page = net[0].call(
        "chat.messages.list",
        json!({ "conversation_id": b, "limit": 2 }),
    );
    assert_eq!(page["has_more"], true);
    assert_eq!(list(&page, "messages")[0]["id"], second["message_id"]);
    let found = net[0].call("chat.messages.list", json!({ "query": "BACK" }));
    assert_eq!(list(&found, "messages").len(), 1);

    net[1].restart();
    let after = net[1].call("chat.events.poll", json!({ "cursor": cursor }));
    assert_eq!(after["reset"], true);
    assert_eq!(net[1].call("chat.unread.get", json!({}))["unread"], 1);

    let gone = net[0].call(
        "chat.messages.delete",
        json!({ "message_id": first["message_id"] }),
    );
    assert_eq!(gone["deleted"], 1);
    assert_eq!(messages(&net[0], &b)[1]["reply"]["missing"], true);
    let gone = net[0].call("chat.conversations.delete", json!({ "conversation_id": b }));
    assert_eq!(gone["deleted"], 2);
    assert!(
        list(
            &net[0].call("chat.conversations.list", json!({})),
            "conversations"
        )
        .is_empty()
    );
    net[0].call("chat.conversations.open", json!({ "conversation_id": b }));
    assert_eq!(
        list(
            &net[0].call("chat.conversations.list", json!({})),
            "conversations"
        )
        .len(),
        1
    );
}

#[test]
fn claimed_names_grant_nothing_and_blocks_apply() {
    let net = Net::start_with("chat-policy", 2, |_| {});
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    let impostor_target = fake("aa");
    net[1].call(
        "contacts.add",
        json!({ "endpoint": impostor_target, "petname": "node0", "claimed_name": "node0" }),
    );
    send(&net[0], &b, "trust me");
    let got = await_messages(&net[1], &a, 1);
    assert_eq!(got[0]["can_add_contact"], true);
    assert!(messages(&net[1], &impostor_target).is_empty());

    let added = net[1].call("chat.add_contact", json!({ "conversation_id": a }));
    assert_eq!(added["contact"]["endpoint"], a.as_str());
    assert_eq!(added["contact"]["claimed_name"], "node0");

    net[1].call("chat.block", json!({ "conversation_id": a }));
    assert!(messages(&net[1], &a).is_empty());
    assert!(legacy_list(&net[1]).is_empty());
    assert!(
        net[1]
            .try_call("chat.send", json!({ "peer": a, "text": "no" }))
            .is_err()
    );
    assert!(!legacy_send(&net[1], &a, "no"));
    assert!(!legacy_send(&net[1], &a.to_uppercase(), "no"));

    send(&net[0], &b, "while blocked");
    std::thread::sleep(std::time::Duration::from_millis(800));
    net[1].call("policy.unblock", json!({ "peer": a }));
    let kept = messages(&net[1], &a);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["text"], "trust me");
}

#[test]
fn exchange_bundles_tombstones_and_legacy_threads() {
    let mut net = Net::start("chat-bundle", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    // Take the nodes off the network so messages wait for hand delivery.
    for index in 0..2 {
        let other = if index == 0 { b.clone() } else { a.clone() };
        net[index].call("contacts.remove", json!({ "id": other }));
        net[index].stop();
        net[index].config.messaging.udp_bind = None;
        net[index].config.messaging.udp_peers.clear();
        net[index].config.messaging.udp_peer_ids.clear();
        net[index].start();
    }
    let (empty, bytes) = net[0].call_bytes("chat.exchange.export", json!({}), &[]);
    assert_eq!(empty["messages"], 0);
    assert!(bytes.is_empty());

    let sent = send(&net[0], &b, "by hand");
    let (summary, bundle) = net[0].call_bytes("chat.exchange.export", json!({}), &[]);
    assert_eq!(summary["messages"], 1);
    assert_eq!(
        net[0].call_bytes("chat.exchange.last", json!({}), &[]).1,
        bundle
    );
    assert!(
        net[0]
            .state()
            .workflow("chat.exchange.import", json!({}), &bundle)
            .is_err()
    );

    let tampered = String::from_utf8(bundle.clone())
        .unwrap()
        .replace("node0", "nodeX");
    assert!(
        net[1]
            .state()
            .workflow("chat.exchange.import", json!({}), tampered.as_bytes())
            .is_err()
    );
    let (preview, _) = net[1].call_bytes("chat.exchange.preview", json!({}), &bundle);
    assert_eq!(preview["sender"], a.as_str());
    assert!(messages(&net[1], &a).is_empty());
    let (imported, _) = net[1].call_bytes("chat.exchange.import", json!({}), &bundle);
    assert_eq!(imported["received"], 1);
    let got = messages(&net[1], &a);
    assert_eq!(got[0]["id"], sent["message_id"]);
    assert_eq!(got[0]["authenticated"], true);

    // The receipt travels back the same way.
    let (_, receipt) = net[1].call_bytes("chat.exchange.export", json!({}), &[]);
    net[0].call_bytes("chat.exchange.import", json!({}), &receipt);
    assert_eq!(messages(&net[0], &b)[0]["status"], "delivered");

    // A tombstone keeps a deleted message from returning.
    net[1].call("chat.conversations.delete", json!({ "conversation_id": a }));
    net[1].restart();
    let (again, _) = net[1].call_bytes("chat.exchange.import", json!({}), &bundle);
    assert_eq!(again["received"], 0);
    assert!(messages(&net[1], &a).is_empty());

    // Unsigned frames land in an unverified thread, even when they claim an endpoint.
    assert!(legacy_send(&net[0], &b, "unsigned"));
    let frames = net[0]
        .daemon()
        .api()
        .transmit_messages(net_api::TransmitMessagesRequest {
            session_chain: net[0].daemon().credentials().admin_chain.clone(),
            now_ms: 0,
            max_frames: 10,
        })
        .unwrap()
        .frames;
    net[1]
        .daemon()
        .api()
        .ingest_message_frames(net_api::IngestMessageFramesRequest {
            session_chain: net[1].daemon().credentials().admin_chain.clone(),
            frames,
            now_ms: 0,
        })
        .unwrap();
    let legacy = messages(&net[1], "unverified:node0");
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0]["authenticated"], false);
    assert!(messages(&net[1], &a).is_empty());
    assert!(
        net[1]
            .try_call(
                "chat.add_contact",
                json!({ "conversation_id": "unverified:node0" })
            )
            .is_err()
    );

    // History stored before conversations existed is unverified and read.
    net[1].stop();
    let path = net[1].dir.join("store-forward").join("messages.json");
    let mut stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    stored.as_object_mut().unwrap().remove("chat");
    std::fs::write(&path, stored.to_string()).unwrap();
    net[1].start();
    let legacy = messages(&net[1], "unverified:node0");
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0]["read"], true);
    let view = net[1].call(
        "chat.conversations.get",
        json!({ "conversation_id": "unverified:node0" }),
    );
    assert_eq!(view["conversation"]["kind"], "unverified");

    // Legacy name blocks hide matching messages.
    assert_eq!(legacy_list(&net[1]).len(), 1);
    net[1].call("policy.block", json!({ "peer": "node0" }));
    assert!(legacy_list(&net[1]).is_empty());
    assert!(!legacy_send(&net[1], "node0", "no"));
}

#[test]
fn attachments_travel_with_messages() {
    let net = Net::start("chat-files", 2);
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    let upload = |name: &str| {
        net[0]
            .call_bytes(
                "transfers.upload",
                json!({ "name": name, "mime": "text/plain" }),
                name.as_bytes(),
            )
            .0["attachment_id"]
            .clone()
    };
    let (one, two) = (upload("one.txt"), upload("two.txt"));
    assert!(
        net[0]
            .try_call(
                "chat.send",
                json!({ "conversation_id": "self", "attachment_ids": [one] })
            )
            .is_err()
    );
    net[0].call(
        "chat.draft.set",
        json!({ "conversation_id": b, "attachment_ids": [one, two] }),
    );
    let request = json!({
        "conversation_id": b,
        "attachment_ids": [one, two],
        "idempotency_key": "files",
    });
    let sent = net[0].call("chat.send", request.clone());
    let created = list(&sent, "attachments");
    assert_eq!(created.len(), 2);
    assert_eq!(created[0]["attachment_id"], one);
    assert!(!created[0]["transfer_id"].as_str().unwrap().is_empty());
    assert_eq!(
        net[0].call("chat.send", request)["attachments"],
        sent["attachments"]
    );
    assert_eq!(sent["message"]["attachments"][1]["name"], "two.txt");

    let offered = wait("offers", || {
        let got = messages(&net[1], &a);
        let files = got.first()?["attachments"].as_array()?.clone();
        (files.len() == 2 && files.iter().all(|f| f["can_accept"] == true)).then_some(files)
    });
    assert_eq!(offered[0]["name"], "one.txt");
    net[1].call(
        "transfers.accept",
        json!({ "id": offered[0]["transfer_id"] }),
    );
    net[1].call(
        "transfers.decline",
        json!({ "id": offered[1]["transfer_id"] }),
    );
    let received = wait("received file", || {
        let files = messages(&net[1], &a)[0]["attachments"].clone();
        (files[0]["state"] == "available" && files[1]["state"] == "declined").then_some(files)
    });
    let file = received[0]["attachment_id"].clone();
    let (_, bytes) = net[1].call_bytes("transfers.read", json!({ "attachment_id": file }), &[]);
    assert_eq!(bytes, b"one.txt");

    net[1].call("transfers.remove", json!({ "attachment_id": file }));
    let files = messages(&net[1], &a)[0]["attachments"].clone();
    assert_eq!(files[0]["removed"], true);
    assert_eq!(files[0]["attachment_id"], Value::Null);

    let gone = net[0].call(
        "chat.conversations.delete",
        json!({ "conversation_id": b, "remove_files": true }),
    );
    assert_eq!(gone["files_released"], true);
    assert_eq!(list(&gone["files"], "removed").len(), 2);
}

fn directory(value: &Value, id: &str) -> Value {
    value["peers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|peer| peer["id"] == id || peer["endpoint"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn peers_list_saved_contacts_live_peers_and_conversation_only() {
    let net = Net::start_with("peers-dir", 2, |_| {});
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    net[0].wait_online(&b);

    let live = wait("live peer in directory", || {
        let listed = net[0].call("peers.list", json!({}));
        let row = directory(&listed, &b);
        (row["contact"] == false && row["discovered"] == true && row["online"] == true)
            .then_some(row)
    });
    assert_eq!(live["presence"], "online");

    send(&net[0], &b, "hello directory");
    let chatted = wait("conversation-only peer", || {
        let listed = net[0].call("peers.list", json!({}));
        let row = directory(&listed, &b);
        row["last_message"]
            .as_str()
            .is_some_and(|text| text.contains("hello directory"))
            .then_some(row)
    });
    assert_eq!(chatted["contact"], false);

    net[0].call("contacts.add", json!({ "endpoint": b, "petname": "Bee" }));
    let saved = wait("saved contact in directory", || {
        let listed = net[0].call("peers.list", json!({}));
        let row = directory(&listed, &b);
        (row["contact"] == true).then_some(row)
    });
    assert_eq!(saved["label"], "Bee");
    assert_eq!(saved["discovered"], false);
    assert!(directory(&net[0].call("peers.list", json!({})), &a).is_null());

    net[0].call("contacts.block", json!({ "id": b }));
    let blocked = wait("blocked contact stays listed", || {
        let listed = net[0].call("peers.list", json!({}));
        let row = directory(&listed, &b);
        (row["blocked"] == true).then_some(row)
    });
    assert_eq!(blocked["contact"], true);
    assert_eq!(blocked["online"], false);
}

#[test]
fn peers_list_merges_unverified_aliases_into_the_saved_contact() {
    let mut net = Net::start_with("peers-alias", 2, |_| {});
    let (a, b) = (net[0].id.clone(), net[1].id.clone());
    // Keep frames queued so the receiver stores an unverified name thread.
    for index in 0..2 {
        net[index].stop();
        net[index].config.messaging.udp_bind = None;
        net[index].config.messaging.udp_peers.clear();
        net[index].config.messaging.udp_peer_ids.clear();
        net[index].start();
    }

    assert!(legacy_send(&net[0], &b, "unsigned alias"));
    let frames = net[0]
        .daemon()
        .api()
        .transmit_messages(net_api::TransmitMessagesRequest {
            session_chain: net[0].daemon().credentials().admin_chain.clone(),
            now_ms: 0,
            max_frames: 10,
        })
        .unwrap()
        .frames;
    assert!(!frames.is_empty());
    net[1]
        .daemon()
        .api()
        .ingest_message_frames(net_api::IngestMessageFramesRequest {
            session_chain: net[1].daemon().credentials().admin_chain.clone(),
            frames,
            now_ms: 0,
        })
        .unwrap();
    assert_eq!(messages(&net[1], "unverified:node0").len(), 1);

    // A second historical thread keyed by the endpoint itself.
    net[1].stop();
    let path = net[1].dir.join("store-forward").join("messages.json");
    let mut stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    if let Some(meta) = stored
        .get_mut("chat")
        .and_then(|chat| chat.get_mut("meta"))
        .and_then(Value::as_object_mut)
    {
        for entry in meta.values_mut() {
            if entry.get("conversation").and_then(Value::as_str) == Some("unverified:node0") {
                entry["conversation"] = json!(format!("unverified:{a}"));
            }
        }
    }
    std::fs::write(&path, stored.to_string()).unwrap();
    net[1].start();
    assert_eq!(messages(&net[1], &format!("unverified:{a}")).len(), 1);

    let before = net[1].call("peers.list", json!({}));
    let before_row = directory(&before, &a);
    assert_eq!(before_row["contact"], false);
    assert!(
        before_row["last_message"]
            .as_str()
            .is_some_and(|text| text.contains("unsigned alias"))
    );

    // Put the history back on the claimed name, then save a contact whose
    // stored peer is a typo and whose claimed name matches that thread.
    net[1].stop();
    let mut stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    if let Some(meta) = stored
        .get_mut("chat")
        .and_then(|chat| chat.get_mut("meta"))
        .and_then(Value::as_object_mut)
    {
        for entry in meta.values_mut() {
            if entry.get("conversation").and_then(Value::as_str) == Some(&format!("unverified:{a}"))
            {
                entry["conversation"] = json!("unverified:node0");
            }
        }
    }
    std::fs::write(&path, stored.to_string()).unwrap();
    net[1].start();
    assert!(legacy_contact(
        &net[1],
        "upsert",
        "node0-typo",
        &a,
        "alias-1"
    ));
    net[1].stop();
    let contacts_path = net[1].dir.join("contacts.json");
    let mut contacts: Value =
        serde_json::from_slice(&std::fs::read(&contacts_path).unwrap()).unwrap();
    if let Some(rows) = contacts.get_mut("contacts").and_then(Value::as_array_mut) {
        for contact in rows {
            if contact.get("peer").and_then(Value::as_str) == Some("node0-typo") {
                contact["claimed_name"] = json!("node0");
            }
        }
    }
    std::fs::write(&contacts_path, contacts.to_string()).unwrap();
    net[1].start();

    let listed = wait("merged directory row", || {
        let listed = net[1].call("peers.list", json!({}));
        let rows = listed["peers"].as_array().unwrap();
        let matches: Vec<_> = rows
            .iter()
            .filter(|peer| {
                let id = peer["id"].as_str().unwrap_or("");
                id == a
                    || id == "node0"
                    || id == "node0-typo"
                    || id.starts_with("unverified:")
                    || peer["label"] == "Legacy"
            })
            .cloned()
            .collect();
        (matches.len() == 1 && matches[0]["contact"] == true).then_some(listed)
    });
    let rows = listed["peers"].as_array().unwrap();
    let merged = directory(&listed, &a);
    assert_eq!(merged["label"], "Legacy");
    assert_eq!(merged["discovered"], false);
    assert!(
        merged["last_message"]
            .as_str()
            .is_some_and(|text| text.contains("unsigned alias"))
    );
    assert!(rows.iter().all(|peer| {
        let id = peer["id"].as_str().unwrap_or("");
        id != "node0" && id != "node0-typo" && !id.starts_with("unverified:")
    }));
}
