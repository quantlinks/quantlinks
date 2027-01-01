// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Media session consent, teardown, push-to-talk, and process reporting.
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

fn session(node: &Node, id: &str) -> Option<Value> {
    node.try_call("media.list", json!({ "include_ended": true }))
        .ok()?
        .get("sessions")?
        .as_array()?
        .iter()
        .find(|entry| entry["id"] == id)
        .cloned()
}

fn start_media(tag: &str) -> Net {
    let net = Net::start_with(tag, 2, |config| {
        config.media.ptt_enabled = true;
        config.media.video_enabled = true;
        config.media.max_video_fps = 2;
        config.media.max_video_bitrate_bps = 400_000;
    });
    net.befriend();
    net
}

#[test]
fn media_consent_teardown_and_process_reporting() {
    let net = start_media("media");
    let guest = net[1].id.clone();
    let requested = net[0].call(
        "media.request",
        json!({ "peer": guest, "modes": ["voice-note"] }),
    );
    let id = requested["id"].as_str().unwrap().to_owned();
    assert_eq!(requested["state"], "pending");
    assert!(requested["reason"].as_str().unwrap_or("").is_empty());

    net[1].wait_request("media_request");
    net[1].accept("media_request");
    wait("active on caller", || {
        session(&net[0], &id).filter(|s| s["state"] == "active")
    });
    let active = session(&net[1], &id).unwrap();
    assert_eq!(active["state"], "active");
    // No native media process is installed for the test binary: report it
    // instead of pretending capture started.
    assert!(
        active["process_error"]
            .as_str()
            .unwrap_or("")
            .contains("media process")
            || active["media_process_available"] == false
    );

    net[0].call("media.stop", json!({ "session": id }));
    wait("ended on peer", || {
        session(&net[1], &id).filter(|s| s["state"] == "ended")
    });
    assert_eq!(session(&net[0], &id).unwrap()["reason"], "stopped");

    // Declining a request never activates capture.
    let declined = net[0].call(
        "media.request",
        json!({ "peer": guest, "modes": ["voice-note"] }),
    );
    let second = declined["id"].as_str().unwrap().to_owned();
    net[1].decline("media_request");
    wait("declined", || {
        session(&net[0], &second).filter(|s| s["state"] == "declined")
    });

    // A held note records frames into the daemon buffer and stops into a transfer.
    let recording = net[0].call(
        "media.note.record.start",
        json!({ "peer": guest, "mode": "voice-note" }),
    );
    let recording_id = recording["id"].as_str().unwrap().to_owned();
    net[0].call(
        "media.internal_frame",
        json!({ "session": recording_id, "timestamp_ms": 1, "payload_hex": "aabbcc" }),
    );
    let sent = net[0].call("media.note.record.stop", json!({ "session": recording_id }));
    assert!(sent["transfer"].is_string(), "{sent}");
}

#[test]
fn media_flags_blocks_and_ptt_lease() {
    let net = Net::start("media-flags", 2);
    let guest = net[1].id.clone();
    // Both flags default off.
    assert!(
        net[0]
            .try_call("media.request", json!({ "peer": guest, "modes": ["ptt"] }))
            .is_err()
    );
    assert!(
        net[0]
            .try_call(
                "media.request",
                json!({ "peer": guest, "modes": ["live-video"] })
            )
            .is_err()
    );
    net[0].call(
        "media.request",
        json!({ "peer": guest, "modes": ["voice-note"] }),
    );
    net[1].accept("media_request");
    wait("voice note first", || {
        net[0]
            .try_call("media.list", json!({}))
            .ok()
            .and_then(|v| v["sessions"].as_array().cloned())
            .and_then(|list| list.first().cloned())
            .filter(|s| s["state"] == "active")
    });
    net[0].call("policy.unblock", json!({ "peer": guest }));

    let net = start_media("media-ptt");
    let guest = net[1].id.clone();
    let requested = net[0].call("media.request", json!({ "peer": guest, "modes": ["ptt"] }));
    let id = requested["id"].as_str().unwrap().to_owned();
    net[1].accept("media_request");
    wait("ptt active", || {
        session(&net[0], &id).filter(|s| s["state"] == "active")
    });
    let pressed = net[0].call("media.ptt_press", json!({ "session": id }));
    assert_eq!(pressed["ptt_state"], "press");
    wait("remote ptt", || {
        session(&net[1], &id).filter(|s| s["ptt_remote"] == true)
    });
    let released = net[0].call("media.ptt_release", json!({ "session": id }));
    assert_eq!(released["ptt_state"], "idle");
    wait("remote ptt released", || {
        session(&net[1], &id).filter(|s| s["ptt_remote"] == false)
    });

    // Blocking the peer ends the live session.
    net[0].call("policy.block", json!({ "peer": guest }));
    wait("blocked ends media", || {
        session(&net[0], &id).filter(|s| s["state"] == "ended")
    });
}
