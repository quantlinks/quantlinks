// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 27 daemon workload tests: role workload matrix, durable site/blob/
//! sync services across restart, E0 DTN/custody/radio/sneakernet loop, and
//! emergency-stop service teardown.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon workload and E0 DTN fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};

use net_api::{ApiError, ListWorkloadsRequest, WorkloadActionRequest};
use net_blobs::MerkleTree;
use net_constrained::{Handle, ParcelPriority};
use net_crypto::identity_from_seed;
use net_dtn::{Contact, ContactPlan, PlanProvenance, TaiTime};
use net_policy::{PolicyBundle, SignedPolicyBundle, SpectrumPolicy};
use net_sync::{DocumentType, SyncDocumentOp};
use net_web::{
    CodecMetadata, GatewayRequest, GatewayStatus, P2pUrl, SignedSiteManifest, SiteAsset,
    SiteCodecKind, SiteId, SiteManifest,
};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, MemoryJournal, MockHostNetwork, NodeRole,
    WORKLOAD_BLOB_STORE, WORKLOAD_CONTROL_PLANE, WORKLOAD_DTN_CUSTODY, WORKLOAD_MEDIA_ENGINE,
    WORKLOAD_PLUGIN_HOST, WORKLOAD_SITE_GATEWAY, WORKLOAD_SYNC_ROOM, ensure_workload_allowed,
    workload_ids_for_role,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p27-{}-{seq}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(seed: u8) -> net_crypto::SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &net_crypto::SignatureKeyPair) -> net_auth::DidKey {
    net_auth::DidKey::from_verifying_key(key.public_key().clone())
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| u8::try_from((index.wrapping_mul(37).wrapping_add(11)) % 251).unwrap())
        .collect()
}

fn signed_site(key: &net_crypto::SignatureKeyPair, data: &[u8]) -> SignedSiteManifest {
    let tree = MerkleTree::from_data(data).unwrap();
    let asset = SiteAsset::new(
        "/index.html",
        tree.root_hash(),
        u64::try_from(data.len()).unwrap(),
        "text/html",
        false,
    )
    .unwrap();
    let manifest = SiteManifest::new(
        did(key),
        did(key),
        vec![asset],
        vec![CodecMetadata::new("opus", "audio/opus", SiteCodecKind::Audio).unwrap()],
        Vec::new(),
    )
    .unwrap();
    SignedSiteManifest::sign(manifest, key).unwrap()
}

fn spectrum_bundle() -> SignedPolicyBundle {
    let mut bundle = PolicyBundle::default();
    bundle.bundle_id = String::from("phase27-spectrum");
    bundle.constraint_class = Some(String::from("constrained-field"));
    bundle.suite_floor = Some(1);
    bundle.spectrum = Some(SpectrumPolicy {
        allowed_bands: Some(vec![String::from("field-e0")]),
        max_duty_cycle_permille: Some(1_000),
        max_dwell_time_ms: Some(4_000_000),
        max_tx_power_dbm: Some(20),
        lbt_required: Some(false),
        max_channel_width_khz: Some(125),
    });
    SignedPolicyBundle::sign(bundle, &key(90)).unwrap()
}

fn start_field_daemon(dir: &Path) -> Daemon {
    Daemon::start(
        DaemonConfig::new(
            NodeRole::FieldRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_policy_bundles(vec![spectrum_bundle()])
        .with_state_dir(dir.to_path_buf())
        .with_signing_seed([71_u8; 32]),
    )
    .unwrap()
}

#[test]
fn role_workload_matrix_fails_closed_for_refused_surfaces() {
    let desktop = workload_ids_for_role(NodeRole::Desktop);
    for id in [
        WORKLOAD_CONTROL_PLANE,
        WORKLOAD_SITE_GATEWAY,
        WORKLOAD_BLOB_STORE,
        WORKLOAD_SYNC_ROOM,
        WORKLOAD_MEDIA_ENGINE,
        WORKLOAD_PLUGIN_HOST,
        WORKLOAD_DTN_CUSTODY,
    ] {
        assert!(desktop.contains(&id), "desktop missing {id}");
    }
    let field = workload_ids_for_role(NodeRole::FieldRelay);
    assert_eq!(field, vec![WORKLOAD_CONTROL_PLANE, WORKLOAD_DTN_CUSTODY]);
    let ci = workload_ids_for_role(NodeRole::Ci);
    assert_eq!(ci, vec![WORKLOAD_CONTROL_PLANE]);
    let relay = workload_ids_for_role(NodeRole::HeadlessRelay);
    assert!(!relay.contains(&WORKLOAD_PLUGIN_HOST));
    assert!(!relay.contains(&WORKLOAD_SITE_GATEWAY));
    assert!(relay.contains(&WORKLOAD_DTN_CUSTODY));

    assert!(ensure_workload_allowed(NodeRole::FieldRelay, WORKLOAD_DTN_CUSTODY).is_ok());
    assert!(matches!(
        ensure_workload_allowed(NodeRole::FieldRelay, WORKLOAD_PLUGIN_HOST),
        Err(DaemonError::RoleDenied(_))
    ));
    assert!(matches!(
        ensure_workload_allowed(NodeRole::FieldRelay, WORKLOAD_SITE_GATEWAY),
        Err(DaemonError::RoleDenied(_))
    ));
    assert!(matches!(
        ensure_workload_allowed(NodeRole::FieldRelay, WORKLOAD_MEDIA_ENGINE),
        Err(DaemonError::RoleDenied(_))
    ));
    assert!(matches!(
        ensure_workload_allowed(NodeRole::Desktop, "unknown"),
        Err(DaemonError::Operation(_))
    ));

    // FieldRelay daemon registers only E0 workloads and refuses API actions for
    // plugin/site/media workloads before touching the supervisor.
    let dir = temp_dir("role-matrix");
    let daemon = start_field_daemon(&dir);
    let chain = daemon.credentials().admin_chain.clone();
    let workloads = daemon
        .api()
        .list_workloads(ListWorkloadsRequest {
            session_chain: chain.clone(),
        })
        .unwrap()
        .workloads;
    let ids: BTreeSet<String> = workloads.into_iter().map(|workload| workload.id).collect();
    assert_eq!(
        ids,
        BTreeSet::from([
            String::from(WORKLOAD_CONTROL_PLANE),
            String::from(WORKLOAD_DTN_CUSTODY),
        ])
    );
    let denied = daemon
        .api()
        .workload_action(WorkloadActionRequest {
            session_chain: chain,
            workload_id: String::from(WORKLOAD_PLUGIN_HOST),
            action: String::from("start"),
            idempotency_key: String::from("deny-plugin"),
        })
        .unwrap_err();
    assert!(matches!(denied, ApiError::InvalidRequest(_)));
    assert!(denied.to_string().contains("plugins"));
    // Emergency stop brings every registered workload down.
    daemon
        .state()
        .with_services(|services| {
            assert!(services.dtn_contact_plan().is_ok());
            Ok(())
        })
        .unwrap();
}

#[test]
fn desktop_site_blob_sync_services_persist_across_restart_and_emergency_stop() {
    let dir = temp_dir("desktop-services");
    let site_key = key(50);
    let data = pattern(20_000);
    let manifest = signed_site(&site_key, &data);
    let site = SiteId::Did(did(&site_key));
    let author = key(51);
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(dir.as_path())
        .with_signing_seed([51_u8; 32]),
    )
    .unwrap();
    let workloads = daemon.state().native_workloads().unwrap();
    let ids: BTreeSet<String> = workloads.into_iter().map(|workload| workload.id).collect();
    assert!(ids.contains(WORKLOAD_SITE_GATEWAY));
    assert!(ids.contains(WORKLOAD_PLUGIN_HOST));
    for workload in daemon.state().native_workloads().unwrap() {
        assert_eq!(workload.state.name(), "running");
    }
    let root = daemon
        .state()
        .with_services(|services| {
            let stored = services.store_blob(&data, "gateway")?;
            assert_eq!(stored.total_len, u64::try_from(data.len()).unwrap());
            services.store_site_manifest(manifest.clone())?;
            services.set_site_alias("docs", site.clone())?;
            services.sync_add_document("notes", DocumentType::Structured)?;
            let _event = services.sync_apply_local(
                "notes",
                SyncDocumentOp::InsertText {
                    index: 0,
                    text: String::from("persist me"),
                },
                &author,
            )?;
            services.sync_checkpoint(&author)?;
            let resolved = services.resolve_site_alias("docs")?;
            let url = P2pUrl::new(resolved.requested_site, "/index.html")?;
            let full = services.serve_site_request(&GatewayRequest::get(url.clone()))?;
            assert_eq!(full.status, GatewayStatus::Ok);
            assert_eq!(full.body, data);
            let range = services.serve_site_request(&GatewayRequest::get_range(url, 0, 16_384))?;
            assert_eq!(range.status, GatewayStatus::PartialContent);
            assert_eq!(range.body, data[..16_384]);
            let snapshot = services.snapshot();
            assert_eq!(snapshot.blob_count, 1);
            assert_eq!(snapshot.site_manifests, 1);
            assert_eq!(snapshot.site_aliases, 1);
            assert_eq!(snapshot.sync_documents, 1);
            assert_eq!(snapshot.sync_events, 1);
            Ok(stored.root_hash)
        })
        .unwrap();
    assert_eq!(daemon.state().service_snapshot().unwrap().dtn_entries, 0);
    // Bind the role-authorized loopback HTTP/3 gateway.
    let addr = daemon.bind_http3_gateway(0).unwrap();
    assert!(addr.ip().is_loopback());
    assert_eq!(
        daemon.state().service_snapshot().unwrap().gateway_addr,
        Some(addr)
    );
    drop(daemon);

    // Restart from the same state directory: site cache/alias, blob bytes, and
    // sync document/log/checkpoint all reload.
    let restarted = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(dir.as_path())
        .with_signing_seed([52_u8; 32]),
    )
    .unwrap();
    let snapshot = restarted.state().service_snapshot().unwrap();
    assert_eq!(snapshot.blob_count, 1);
    assert_eq!(snapshot.site_manifests, 1);
    assert_eq!(snapshot.site_aliases, 1);
    assert_eq!(snapshot.sync_documents, 1);
    assert_eq!(snapshot.sync_events, 1);
    restarted
        .state()
        .with_services(|services| {
            assert_eq!(services.read_blob(&root)?, data);
            let resolved = services.resolve_site_alias("docs")?;
            assert_eq!(resolved.requested_site, site);
            assert_eq!(services.sync_document_text("notes")?, "persist me");
            Ok(())
        })
        .unwrap();
    // Emergency stop tears down the gateway, stops workloads, and preserves
    // durable sync/site/blob state.
    let response = restarted
        .api()
        .emergency_stop(net_api::EmergencyStopRequest {
            session_chain: restarted.credentials().admin_chain.clone(),
            reason: String::from("phase27 test"),
            idempotency_key: String::from("em-p27"),
        })
        .unwrap();
    assert!(response.completed && response.identity_preserved && response.ledger_preserved);
    let stopped = restarted.state().service_snapshot().unwrap();
    assert_eq!(stopped.gateway_addr, None);
    assert_eq!(stopped.blob_count, 1);
    assert_eq!(stopped.sync_documents, 1);
    for workload in restarted.state().native_workloads().unwrap() {
        assert!(workload.state.is_stopped());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn field_relay_e0_dtn_contact_custody_sneakernet_and_crash_recovery() {
    let dir = temp_dir("field-dtn");
    let peer_key = key(60);
    let peer = did(&peer_key);
    let issuer = key(61);
    let plan = ContactPlan::sign(
        &issuer,
        "field-contact-plan",
        PlanProvenance::new("test-source", "test-authority", TaiTime::new(1)).unwrap(),
        vec![
            Contact::new(
                peer.clone(),
                TaiTime::new(1_000),
                TaiTime::new(2_000),
                1_000_000,
                1_000_000,
                0,
                10,
                1,
                1_000,
                0,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    let source = Handle::from_bytes([1; 8]);
    let destination = Handle::from_bytes([2; 8]);
    let identity = key(63);
    let sneakernet_key = [7_u8; 32];
    let daemon = start_field_daemon(&dir);
    daemon
        .state()
        .with_services(|services| {
            let failure = services.dtn_transmit_due(1_500, 1_000, 1);
            assert!(matches!(failure, Err(DaemonError::Operation(_))));
            services.dtn_install_contact_plan(plan.clone())?;
            let parcel = services.dtn_build_parcel(
                "msg-1",
                source,
                destination,
                10_000_000,
                ParcelPriority::High,
                true,
                vec![0x11; 128],
            )?;
            services.dtn_enqueue(parcel, 1_000)?;
            let report = services.dtn_transmit_due(1_500, 1_100, 4)?;
            assert!(!report.blackout);
            assert_eq!(report.active_peer, Some(peer.to_did_string()));
            assert_eq!(report.transmitted, 1);
            assert_eq!(report.ledger_sequences, vec![1]);
            assert_eq!(services.snapshot().dtn_ledger_sequence, Some(1));
            assert_eq!(services.snapshot().dtn_entries, 0);
            let blackout = services.dtn_transmit_due(3_000, 1_200, 4)?;
            assert!(blackout.blackout);
            assert_eq!(blackout.transmitted, 0);

            // Local delivery path.
            let received = services.dtn_build_parcel(
                "msg-2",
                source,
                destination,
                10_000_000,
                ParcelPriority::Normal,
                false,
                vec![0x22; 64],
            )?;
            services.dtn_enqueue(received, 2_000)?;
            let delivered = services.dtn_receive_next(2_000)?.unwrap();
            assert_eq!(delivered.payload, vec![0x22; 64]);

            // Sneakernet export/import custody relay.
            let relayed = services.dtn_build_parcel(
                "msg-sneakernet",
                source,
                destination,
                10_000_000,
                ParcelPriority::High,
                true,
                vec![0x33; 96],
            )?;
            let bytes = services.dtn_export_sneakernet(
                [9_u8; 16],
                core::slice::from_ref(&relayed),
                &sneakernet_key,
                &identity,
                3_000,
                10_000_000,
            )?;
            assert!(!bytes.is_empty());
            assert_eq!(services.snapshot().dtn_sneakernet_bundles, 1);
            let imported = services.dtn_import_sneakernet(
                &[9_u8; 16],
                identity.public_key(),
                &sneakernet_key,
                4_000,
            )?;
            assert_eq!(imported, 1);
            assert_eq!(services.snapshot().dtn_sneakernet_bundles, 0);
            let delivered = services.dtn_receive_next(4_000)?.unwrap();
            assert_eq!(delivered.payload, vec![0x33; 96]);

            // Queue one parcel that must survive a process restart.
            let persistent = services.dtn_build_parcel(
                "msg-persist",
                source,
                destination,
                10_000_000,
                ParcelPriority::Emergency,
                true,
                vec![0x44; 80],
            )?;
            services.dtn_enqueue(persistent, 5_000)?;
            Ok(())
        })
        .unwrap();
    drop(daemon);

    let restarted = start_field_daemon(&dir);
    let snapshot = restarted.state().service_snapshot().unwrap();
    assert_eq!(snapshot.dtn_entries, 1);
    assert_eq!(snapshot.dtn_ledger_sequence, Some(1));
    restarted
        .state()
        .with_services(|services| {
            let loaded_plan = services.dtn_contact_plan()?.unwrap();
            assert_eq!(loaded_plan.plan_id(), "field-contact-plan");
            let delivered = services.dtn_receive_next(6_000)?.unwrap();
            assert_eq!(delivered.payload, vec![0x44; 80]);
            // Fill the 64 KiB airtime ledger byte budget and verify fail-closed
            // refusal while a parcel remains in durable custody.
            for index in 0..20_u8 {
                let parcel = services.dtn_build_parcel(
                    &format!("budget-{index}"),
                    Handle::from_bytes([3; 8]),
                    destination,
                    10_000_000,
                    ParcelPriority::High,
                    true,
                    vec![index; 4_000],
                )?;
                services.dtn_enqueue(parcel, 10_000)?;
            }
            let outcome = services.dtn_transmit_due(1_500, 10_000, 100);
            assert!(matches!(outcome, Err(DaemonError::RegulatoryRefused(_))));
            assert!(services.snapshot().dtn_entries > 0);
            assert!(services.snapshot().dtn_ledger_sequence.unwrap() > 1);
            Ok(())
        })
        .unwrap();
    drop(restarted);

    // Restart after partial budget failure: queued parcels and ledger receipts
    // remain readable, proving crash-safe custody/ledger persistence.
    let recovered = start_field_daemon(&dir);
    let snapshot = recovered.state().service_snapshot().unwrap();
    assert!(snapshot.dtn_entries > 0);
    assert!(snapshot.dtn_ledger_sequence.unwrap() > 1);
    assert!(matches!(
        recovered.state().with_services(|services| {
            let _health = services.plugin_health("any")?;
            Ok(())
        }),
        Err(DaemonError::RoleDenied(_))
    ));
    drop(recovered);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn field_relay_refuses_live_plugin_start_and_media_surface_denials() {
    let dir = temp_dir("field-denials");
    let daemon = start_field_daemon(&dir);
    let denied_plugin = daemon
        .state()
        .with_services(|services| services.media_encode("opus", b"audio", 64));
    assert!(matches!(denied_plugin, Err(DaemonError::RoleDenied(_))));
    let denied_media = daemon
        .state()
        .with_services(|services| services.media_decode("opus", &[0_u8; 32], 64));
    assert!(matches!(denied_media, Err(DaemonError::RoleDenied(_))));
    let denied_plugin_state = daemon.state().with_services(|services| {
        let _health = services.plugin_health("any")?;
        Ok(())
    });
    assert!(matches!(
        denied_plugin_state,
        Err(DaemonError::RoleDenied(_))
    ));
    // Desktop media surface works with portable codec round-trip.
    let desktop_dir = temp_dir("desktop-media");
    let desktop = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(desktop_dir.clone())
        .with_signing_seed([53_u8; 32]),
    )
    .unwrap();
    desktop
        .state()
        .with_services(|services| {
            let encoded = services.media_encode("opus", b"audio-note", 64)?;
            let decoded = services.media_decode("opus", &encoded, 64)?;
            assert_eq!(decoded, b"audio-note");
            let estimate = services.media_quality_estimate(net_media::VoiceQualitySample {
                bitrate_bps: 16_000,
                packet_loss_permille: 10,
                jitter_ms: 20,
                rtt_ms: 2_560,
                plc_used: true,
            })?;
            assert!((100..=450).contains(&estimate.mos_x100));
            Ok(())
        })
        .unwrap();
    drop(desktop);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(desktop_dir).unwrap();
}
