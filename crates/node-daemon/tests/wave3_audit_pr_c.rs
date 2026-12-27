// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Wave-3 audit PR C: durable emergency-stop latch, support owner pinning,
//! and related daemon fail-closed checks.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon safety fixtures"
)]

extern crate alloc;

use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::PathBuf;

use net_api::{
    ApplyConfigRequest, CreateSupportInviteRequest, EmergencyStopRequest, SendMessageRequest,
    SetConnectivityPausedRequest, ShareSupportBundleRequest,
};
use net_crypto::provider::Provider;
use net_crypto::{AwsLcProvider, Suite, identity_from_seed};
use net_support::{SignedSupportInvite, SupportInvite, SupportTransportMessage};
use node_daemon::{Daemon, DaemonConfig, FileJournal, MockHostNetwork, NodeRole};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-wave3-{}-{seq}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(dir: &std::path::Path) -> Daemon {
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(FileJournal::new(dir.join("network-journal.json"))),
        )
        .with_state_dir(dir)
        .with_signing_seed([9_u8; 32]),
    )
    .unwrap()
}

#[test]
fn emergency_stop_latch_survives_restart_and_blocks_resume() {
    let dir = temp_dir("estop");
    let daemon = start(&dir);
    daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from("operator halt"),
            idempotency_key: String::from("em-wave3"),
        })
        .unwrap();
    assert!(dir.join("emergency-stop.json").is_file());
    assert!(
        daemon
            .api()
            .set_connectivity_paused(SetConnectivityPausedRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                paused: false,
                reason: String::new(),
                idempotency_key: String::from("resume-after-stop"),
            })
            .is_err()
    );
    assert!(
        daemon
            .api()
            .send_message(SendMessageRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                destination: String::from("peer"),
                body: String::from("hello"),
                expires_in_secs: 30,
            })
            .is_err()
    );
    drop(daemon);

    let restarted = start(&dir);
    assert!(
        restarted
            .api()
            .apply_config(ApplyConfigRequest {
                session_chain: restarted.credentials().admin_chain.clone(),
                expected_generation: 0,
                desired_toml: String::from("[vpn]\nenabled = false\n"),
                idempotency_key: String::from("apply-after-restart"),
            })
            .is_err()
    );
    assert!(
        restarted
            .api()
            .set_connectivity_paused(SetConnectivityPausedRequest {
                session_chain: restarted.credentials().admin_chain.clone(),
                paused: false,
                reason: String::new(),
                idempotency_key: String::from("resume-after-restart"),
            })
            .is_err()
    );
    restarted.state().clear_emergency_stop_latch().unwrap();
    drop(restarted);
    let cleared = start(&dir);
    cleared
        .api()
        .set_connectivity_paused(SetConnectivityPausedRequest {
            session_chain: cleared.credentials().admin_chain.clone(),
            paused: false,
            reason: String::new(),
            idempotency_key: String::from("resume-after-clear"),
        })
        .unwrap();
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn support_share_rejects_unpinned_invite_signer() {
    let dir = temp_dir("support-owner");
    let daemon = start(&dir);
    let attacker = identity_from_seed(&[44_u8; 32]).unwrap();
    let invite = SignedSupportInvite::create(
        SupportInvite {
            id: net_support::SupportId::from_bytes([1; 16]),
            inbox: net_support::SupportId::from_bytes([2; 16]),
            recipient: net_support::SupportId::from_bytes([3; 16]),
            verification_code: 111_222,
            expires_at_ms: u64::MAX,
            revoked: false,
            used: false,
        },
        &attacker,
    )
    .unwrap();
    let wire = SupportTransportMessage::Invite(invite).encode().unwrap();
    let kem = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
    let rejected = daemon
        .api()
        .share_support_bundle(ShareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            invite_message_hex: hex(&wire),
            recipient_kem_public_key_hex: hex(kem.public_key().as_bytes()),
            plaintext: b"reviewed".to_vec(),
            package_expires_at_ms: 0,
            grant_expires_at_ms: 0,
            now_ms: 0,
        });
    assert!(rejected.is_err());

    daemon
        .state()
        .pin_support_owner_identity(attacker.public_key().as_bytes())
        .unwrap();
    daemon
        .api()
        .prepare_support_bundle(net_api::PrepareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    let pinned_invite = SignedSupportInvite::create(
        SupportInvite {
            id: net_support::SupportId::from_bytes([4; 16]),
            inbox: net_support::SupportId::from_bytes([2; 16]),
            recipient: net_support::SupportId::from_bytes([3; 16]),
            verification_code: 111_222,
            expires_at_ms: u64::MAX,
            revoked: false,
            used: false,
        },
        &attacker,
    )
    .unwrap();
    let pinned_wire = SupportTransportMessage::Invite(pinned_invite)
        .encode()
        .unwrap();
    daemon
        .api()
        .share_support_bundle(ShareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            invite_message_hex: hex(&pinned_wire),
            recipient_kem_public_key_hex: hex(kem.public_key().as_bytes()),
            plaintext: b"reviewed".to_vec(),
            package_expires_at_ms: 0,
            grant_expires_at_ms: 0,
            now_ms: 0,
        })
        .unwrap();
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_support_share_still_round_trips_with_node_identity() {
    let dir = temp_dir("support-local");
    let daemon = start(&dir);
    let created = daemon
        .api()
        .create_support_invite(CreateSupportInviteRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            recipient_hex: hex(&[0xbb; 16]),
            verification_code: 654_321,
            ttl_seconds: 3_600,
        })
        .unwrap();
    daemon
        .api()
        .prepare_support_bundle(net_api::PrepareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    let kem = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
    daemon
        .api()
        .share_support_bundle(ShareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            invite_message_hex: created.invite_message_hex,
            recipient_kem_public_key_hex: hex(kem.public_key().as_bytes()),
            plaintext: Vec::new(),
            package_expires_at_ms: 0,
            grant_expires_at_ms: 0,
            now_ms: 0,
        })
        .unwrap();
    let _removed = std::fs::remove_dir_all(&dir);
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        use core::fmt::Write as _;
        let _written = write!(&mut out, "{byte:02x}");
    }
    out
}
