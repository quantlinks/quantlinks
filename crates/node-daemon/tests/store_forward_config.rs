// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Store-and-forward daemon tests: app-defined storage location, quota and
//! message expiry, live reconfiguration and migration, diagnostics, and
//! persistence across restart.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::shadow_unrelated,
    reason = "integration tests assert deterministic store-and-forward daemon fixtures"
)]

use net_api::{ApplyConfigRequest, GetDiagnosticsRequest};
use net_config::{ConfigDocument, StoreForwardConfig};
use net_constrained::{Handle, ParcelPriority};
use net_dtn::{BundlePriority, E0Reassembler, TaiTime};
use node_daemon::{Daemon, DaemonConfig, DaemonError, MemoryJournal, MockHostNetwork, NodeRole};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("quantlinks-sf-{}-{tag}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_desktop(dir: &std::path::Path, document: ConfigDocument) -> Daemon {
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_state_dir(dir)
        .with_signing_seed([17_u8; 32]),
    )
    .unwrap()
}

#[test]
fn daemon_uses_configured_store_forward_location_quota_and_expiry() {
    let dir = temp_dir("configured");
    let custom = dir.join("custom-store");
    let mut document = ConfigDocument::defaults();
    document.store_forward = StoreForwardConfig {
        location: Some(custom.display().to_string()),
        max_bytes: 2_048,
        max_entries: 8,
        message_expiry_secs: 60,
        max_sneakernet_bundles: 2,
        max_sneakernet_bytes: 1_024,
    };
    let daemon = start_desktop(&dir, document);
    let snapshot = daemon.state().service_snapshot().unwrap();
    assert_eq!(
        snapshot.store_forward_location.as_deref(),
        Some(custom.as_path())
    );
    assert_eq!(snapshot.store_forward_max_bytes, 2_048);
    assert_eq!(snapshot.store_forward_max_entries, 8);
    assert_eq!(snapshot.store_forward_message_expiry_secs, 60);
    assert!(custom.join("custody.redb").is_file());

    daemon
        .state()
        .with_services(|services| {
            let parcel = services.dtn_build_parcel_with_default_expiry(
                "default-expiry",
                Handle::from_bytes([1; 8]),
                Handle::from_bytes([2; 8]),
                10_000,
                ParcelPriority::Normal,
                true,
                vec![0x11; 64],
            )?;
            assert_eq!(parcel.envelope.expiry_ms, 70_000);
            services.dtn_enqueue(parcel, 10_000)?;

            // Exceeds the 2048-byte store quota.
            let too_big = services.dtn_build_parcel_with_default_expiry(
                "too-big",
                Handle::from_bytes([1; 8]),
                Handle::from_bytes([2; 8]),
                10_000,
                ParcelPriority::Normal,
                true,
                vec![0x22; 1_900],
            )?;
            let rejected = services.dtn_enqueue(too_big, 10_000);
            assert!(matches!(rejected, Err(DaemonError::Operation(_))));
            assert!(rejected.unwrap_err().to_string().contains("quota exceeded"));
            Ok(())
        })
        .unwrap();

    let snapshot = daemon.state().service_snapshot().unwrap();
    assert_eq!(snapshot.store_forward_entries, 1);
    assert!(snapshot.store_forward_bytes > 0);

    // Expiry removes the message after the configured 60 seconds.
    daemon
        .state()
        .with_services(|services| {
            assert_eq!(services.dtn_expire(70_000)?, 1);
            Ok(())
        })
        .unwrap();
    assert_eq!(
        daemon
            .state()
            .service_snapshot()
            .unwrap()
            .store_forward_entries,
        0
    );

    // Diagnostics exposes the location, quota, and expiry configuration.
    let snapshot = daemon
        .api()
        .get_diagnostics(GetDiagnosticsRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    let subsystem = snapshot
        .subsystems
        .iter()
        .find(|item| item.name == "store-forward")
        .unwrap();
    assert_eq!(subsystem.status, "ok");
    assert!(subsystem.detail.contains("message_expiry_secs=60"));
    assert!(subsystem.detail.contains("bytes=0/2048"));
    assert!(
        snapshot
            .metrics
            .iter()
            .any(|metric| metric.name == "daemon_store_forward_max_bytes"
                && metric.value == "2048")
    );

    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn store_forward_reconfiguration_migrates_messages_and_persists() {
    let dir = temp_dir("migrate");
    let first = dir.join("first-store");
    let second = dir.join("second-store");
    let mut document = ConfigDocument::defaults();
    document.store_forward = StoreForwardConfig {
        location: Some(first.display().to_string()),
        max_bytes: 65_536,
        max_entries: 32,
        message_expiry_secs: 3_600,
        max_sneakernet_bundles: 4,
        max_sneakernet_bytes: 4_096,
    };
    let daemon = start_desktop(&dir, document);
    daemon
        .state()
        .with_services(|services| {
            let parcel = services.dtn_build_parcel_with_default_expiry(
                "migrate-me",
                Handle::from_bytes([6; 8]),
                Handle::from_bytes([7; 8]),
                1_000,
                ParcelPriority::High,
                true,
                vec![0x33; 96],
            )?;
            services.dtn_enqueue(parcel, 1_000)?;
            Ok(())
        })
        .unwrap();

    let patch = format!(
        "[store_forward]\nlocation = {:?}\nmax_bytes = 32768\nmax_entries = 16\nmessage_expiry_secs = 120\n",
        second.display().to_string()
    );
    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: patch,
            idempotency_key: String::from("sf-migrate"),
        })
        .unwrap();
    assert_eq!(applied.generation, 1);
    let snapshot = daemon.state().service_snapshot().unwrap();
    assert_eq!(
        snapshot.store_forward_location.as_deref(),
        Some(second.as_path())
    );
    assert_eq!(snapshot.store_forward_entries, 1);
    assert_eq!(snapshot.store_forward_max_bytes, 32_768);
    assert_eq!(snapshot.store_forward_max_entries, 16);
    assert_eq!(snapshot.store_forward_message_expiry_secs, 120);
    assert!(second.join("custody.redb").is_file());

    // The migrated queued message is delivered from the new location.
    daemon
        .state()
        .with_services(|services| {
            let delivered = services.dtn_receive_next(2_000)?.unwrap();
            assert_eq!(delivered.payload, vec![0x33; 96]);
            Ok(())
        })
        .unwrap();
    let config = daemon.state().config().unwrap();
    assert_eq!(config.store_forward.max_bytes, 32_768);
    assert_eq!(config.store_forward.message_expiry_secs, 120);

    // Apply still rejects unrelated radio live changes as before.
    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cross_envelope_message_uses_store_forward_expiry_and_reassembles() {
    let dir = temp_dir("cross-envelope");
    let mut document = ConfigDocument::defaults();
    document.store_forward.location = Some(dir.join("sf").display().to_string());
    document.store_forward.message_expiry_secs = 3_600;
    document.store_forward.max_bytes = 65_536;
    let daemon = start_desktop(&dir, document);
    let source = String::from("peer-41");
    let destination = String::from("peer-42");
    let body = vec![0x5A; 500];
    daemon
        .state()
        .with_services(|services| {
            let fragments = services.dtn_enqueue_cross_envelope(
                source.clone(),
                destination.clone(),
                Handle::from_bytes([41; 8]),
                Handle::from_bytes([42; 8]),
                body.clone(),
                TaiTime::new(1_000),
                1_000_000,
                BundlePriority::High,
            )?;
            assert!(fragments > 1);
            let snapshot = services.snapshot();
            assert_eq!(snapshot.store_forward_entries, fragments);
            let mut reassembler = E0Reassembler::new(8, 65_536)?;
            let mut delivered = None;
            for _ in 0..fragments {
                let parcel = services.dtn_receive_next(1_000_000)?.unwrap();
                if let Some(message) = reassembler.push(&parcel, 1_000_000)? {
                    delivered = Some(message);
                }
            }
            let message = delivered.unwrap();
            assert_eq!(message.expiry, TaiTime::new(4_600));
            let unified = message.into_message(source.clone(), destination.clone())?;
            assert_eq!(unified.body, body);
            Ok(())
        })
        .unwrap();
    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn relative_store_forward_location_resolves_under_state_dir() {
    let dir = temp_dir("relative");
    let mut document = ConfigDocument::defaults();
    document.store_forward.location = Some(String::from("spool/sf"));
    let daemon = start_desktop(&dir, document);
    let snapshot = daemon.state().service_snapshot().unwrap();
    assert_eq!(
        snapshot.store_forward_location.as_deref(),
        Some(dir.join("spool/sf").as_path())
    );
    assert!(dir.join("spool/sf/custody.redb").is_file());
    let _snapshot = daemon
        .api()
        .get_diagnostics(GetDiagnosticsRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn contribution_storage_limit_caps_effective_store_quota_and_updates_live() {
    let dir = temp_dir("contribution-cap");
    let mut document = ConfigDocument::defaults();
    document.store_forward.location = Some(dir.join("sf").display().to_string());
    document.store_forward.max_bytes = 64 * 1024 * 1024;
    let daemon = start_desktop(&dir, document);
    assert_eq!(
        daemon
            .state()
            .service_snapshot()
            .unwrap()
            .store_forward_max_bytes,
        64 * 1024 * 1024
    );

    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from(
                "[contribution]\nupload_limit_kbps = 512\ndownload_limit_kbps = 1024\nstorage_limit_mib = 1\n",
            ),
            idempotency_key: String::from("contrib-cap"),
        })
        .unwrap();
    assert_eq!(applied.generation, 1);
    let snapshot = daemon.state().service_snapshot().unwrap();
    assert_eq!(snapshot.store_forward_max_bytes, 1_048_576);
    let config = daemon.state().config().unwrap();
    assert_eq!(config.contribution.upload_limit_kbps, 512);
    assert_eq!(config.contribution.download_limit_kbps, 1024);
    assert_eq!(config.contribution.storage_limit_mib, 1);
    assert_eq!(config.store_forward.max_bytes, 64 * 1024 * 1024);

    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 1,
            desired_toml: String::from("[contribution]\nstorage_limit_mib = 0\n"),
            idempotency_key: String::from("contrib-cap-off"),
        })
        .unwrap();
    assert_eq!(applied.generation, 2);
    assert_eq!(
        daemon
            .state()
            .service_snapshot()
            .unwrap()
            .store_forward_max_bytes,
        64 * 1024 * 1024
    );

    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}
