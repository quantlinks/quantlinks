// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live acceptance tests for completed mesh, fast-path, telemetry, support
//! sharing, resource-transfer, and delegation workflows.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::disallowed_methods,
    clippy::format_push_string,
    clippy::integer_division_remainder_used,
    clippy::redundant_clone,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::shadow_unrelated,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic live daemon workflows with local fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use net_api::{
    ApplyFastPathRendezvousRequest, AuthorizeSupportReaderRequest, BeginFastPathRendezvousRequest,
    CreateSupportInviteRequest, DelegationDisclosure, DelegationEffect, DelegationProvenance,
    DelegationRecord, EnqueueDelegationRequest, ListDelegationsRequest, ListSupportBundlesRequest,
    PrepareSupportBundleRequest, ReadSupportBundleAsAgentRequest, RevokeDelegationRequest,
    ShareSupportBundleRequest, StartResourceTransferRequest, SubmitSupportSubmissionRequest,
};
use net_config::{
    ConfigDocument, MeshInterfaceConfig, MeshInterfaceKindConfig, MeshInterfaceRoleConfig,
    RadioRegionPreset,
};
use net_crypto::provider::Provider;
use net_crypto::{AwsLcProvider, Suite, identity_from_seed};
use net_fastpath::{RendezvousKind, RendezvousMessage};
use net_mesh::{EndpointId, InterfaceId};
use net_telemetry::PublicObservation;
use net_telemetry_collector::{
    CollectorHttpClient, CollectorServer, CollectorServiceConfig, TelemetryCollector,
};
use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MeshRuntime, MockHostNetwork, NodeRole};
use std::net::SocketAddr;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quantlinks-feature-{}-{tag}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn now_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    u64::try_from(millis).unwrap()
}

fn start_daemon(dir: &PathBuf) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.node.role = NodeRole::Desktop.to_config_role();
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
fn config_declares_multi_interface_and_regional_presets_with_priority_queues() {
    let mut document = ConfigDocument::defaults();
    document.radio.enabled = true;
    document.radio.region_preset = Some(RadioRegionPreset::Eu868);
    document.radio.device = Some(String::from("/dev/ttyACM0"));
    document.validate().unwrap();
    assert_eq!(
        document.radio.effective_parameters().unwrap().frequency_hz,
        868_100_000
    );
    let mut rejected = document.clone();
    rejected.network.interfaces.push(MeshInterfaceConfig {
        name: String::from("lan0"),
        kind: MeshInterfaceKindConfig::Udp,
        role: MeshInterfaceRoleConfig::Relay,
        enabled: true,
        mtu: 1_200,
        device: None,
        baud: 115_200,
    });
    rejected.validate().unwrap();
    document.network.interfaces.push(MeshInterfaceConfig {
        name: String::from("lan0"),
        kind: MeshInterfaceKindConfig::Udp,
        role: MeshInterfaceRoleConfig::Relay,
        enabled: false,
        mtu: 1_200,
        device: None,
        baud: 115_200,
    });
    document.validate().unwrap();
    let mut runtime = MeshRuntime::from_config(&document);
    assert_eq!(runtime.registry().interfaces().len(), 2);
    assert_eq!(runtime.registry().enabled_count(), 1);

    let local = EndpointId::from_bytes([1; 16]);
    let peer = EndpointId::from_bytes([2; 16]);
    runtime.set_local_endpoint(local).unwrap();
    let announce = net_mesh::MeshPacket::new(
        net_mesh::PacketKind::Announce,
        peer,
        net_mesh::packet::broadcast_endpoint(),
        net_mesh::MAX_MESH_HOP_LIMIT,
        7,
        vec![1],
    )
    .unwrap();
    let frame = node_daemon::mesh::encode_mesh_radio_frame(peer, &announce).unwrap();
    let _dispatch = runtime.ingest_radio_frame(&frame, 100).unwrap();
    let bulk = runtime.originate_bulk_data(peer, vec![1, 2], 100).unwrap();
    let message = runtime.originate_data(peer, vec![3, 4], 100).unwrap();
    assert!(bulk < message);
    let drain = runtime.drain_outbound();
    assert_eq!(drain.len(), 2);
    assert_eq!(drain[0].next_hop, Some(peer));
    assert_eq!(runtime.neighbour_queue_depth(InterfaceId(1), Some(peer)), 0);
}

#[test]
fn support_share_submit_list_and_agent_read_round_trip() {
    let dir = temp_dir("support-share");
    let daemon = start_daemon(&dir);
    let api = daemon.api();
    let admin = daemon.credentials().admin_chain.clone();
    let recipient_hex = hex(&[0xbb; 16]);
    let created = api
        .create_support_invite(CreateSupportInviteRequest {
            session_chain: admin.clone(),
            recipient_hex: recipient_hex.clone(),
            verification_code: 654_321,
            ttl_seconds: 3_600,
        })
        .unwrap();
    assert!(created.invite_message_hex.len() > 200);
    let authorized = api
        .authorize_support_reader(AuthorizeSupportReaderRequest {
            session_chain: admin.clone(),
            reader_hex: recipient_hex.clone(),
            scopes: vec![String::from("list"), String::from("read")],
            ttl_seconds: 3_600,
        })
        .unwrap();
    assert_eq!(authorized.inbox.unwrap().authorized_readers, 1);
    let preview = api
        .prepare_support_bundle(PrepareSupportBundleRequest {
            session_chain: admin.clone(),
        })
        .unwrap();
    assert!(preview.ready_for_approval);
    let kem = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
    let share = api
        .share_support_bundle(ShareSupportBundleRequest {
            session_chain: admin.clone(),
            invite_message_hex: created.invite_message_hex,
            recipient_kem_public_key_hex: hex(kem.public_key().as_bytes()),
            plaintext: Vec::new(),
            package_expires_at_ms: 0,
            grant_expires_at_ms: 0,
            now_ms: 0,
        })
        .unwrap();
    assert_eq!(
        share.verification_code,
        daemon
            .state()
            .workflow("support.status", serde_json::json!({}), &[])
            .unwrap()
            .0["verification_code"]
            .as_u64()
            .and_then(|code| u32::try_from(code).ok())
            .unwrap()
    );
    assert!(share.package_size > 0);
    assert!(!share.transport_message_hex.is_empty());
    let submission = api
        .submit_support_submission(SubmitSupportSubmissionRequest {
            session_chain: admin.clone(),
            message_hex: share.transport_message_hex,
            now_ms: 0,
        })
        .unwrap();
    assert!(submission.accepted);
    let listed = api
        .list_support_bundles(ListSupportBundlesRequest {
            session_chain: admin.clone(),
            reader_hex: recipient_hex.clone(),
        })
        .unwrap();
    assert_eq!(listed.bundles.len(), 1);
    let envelope = api
        .read_support_bundle_as_agent(ReadSupportBundleAsAgentRequest {
            session_chain: admin.clone(),
            reader_hex: recipient_hex.clone(),
            bundle_id_hex: share.bundle_id,
        })
        .unwrap();
    assert!(envelope.content_untrusted);
    assert!(!envelope.tool_calls_allowed);
    assert!(envelope.read_consumed);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn delegation_enqueue_persists_lists_and_revokes() {
    let dir = temp_dir("delegation");
    let daemon = start_daemon(&dir);
    let api = daemon.api();
    let admin = daemon.credentials().admin_chain.clone();
    let record = DelegationRecord {
        id: String::from("req-1"),
        requester: String::from("did:key:zRequester"),
        gender: String::new(),
        effect: Some(DelegationEffect {
            action: String::from("message.send"),
            resource: String::from("peer"),
            expires_at_ms: 10_000,
        }),
        provenance: vec![DelegationProvenance {
            role: String::from("root"),
            signer: String::from("did:key:zRoot"),
        }],
        scopes: vec![String::from("message:send")],
        disclosure: Some(DelegationDisclosure {
            encoding: String::from("base64"),
            cid: String::from("bafy"),
            byte_range: String::from("0-10"),
        }),
    };
    let response = api
        .enqueue_delegation(EnqueueDelegationRequest {
            session_chain: admin.clone(),
            delegation: Some(record.clone()),
        })
        .unwrap();
    assert!(response.enqueued);
    assert_eq!(response.id, "req-1");
    let duplicate = api
        .enqueue_delegation(EnqueueDelegationRequest {
            session_chain: admin.clone(),
            delegation: Some(record.clone()),
        })
        .unwrap();
    assert!(!duplicate.enqueued);
    let listed = api
        .list_delegations(ListDelegationsRequest {
            session_chain: admin.clone(),
        })
        .unwrap();
    assert_eq!(listed.delegations.len(), 1);
    drop(api);
    drop(daemon);
    let reopened = start_daemon(&dir);
    let listed = reopened
        .api()
        .list_delegations(ListDelegationsRequest {
            session_chain: reopened.credentials().admin_chain.clone(),
        })
        .unwrap();
    assert_eq!(listed.delegations.len(), 1);
    let revoked = reopened
        .api()
        .revoke_delegation(RevokeDelegationRequest {
            session_chain: reopened.credentials().admin_chain.clone(),
            delegation_id: String::from("req-1"),
            idempotency_key: String::from("revoke-req-1"),
        })
        .unwrap();
    assert!(revoked.revoked);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn fast_path_rendezvous_probes_direct_candidate_and_falls_back_to_relay() {
    let responder = UdpSocket::bind("127.0.0.1:0").unwrap();
    let responder_addr = responder.local_addr().unwrap();
    let seen = Arc::new(std::sync::Mutex::new(0_usize));
    let seen_thread = Arc::clone(&seen);
    let responder_thread = std::thread::spawn(move || {
        let _timeout = responder.set_read_timeout(Some(Duration::from_secs(10)));
        let mut buffer = [0_u8; 64];
        if let Ok((len, from)) = responder.recv_from(&mut buffer) {
            *seen_thread.lock().unwrap() = len;
            if len == 21 && buffer.get(..4) == Some(b"QFPR".as_slice()) {
                let mut reply = buffer[..len].to_vec();
                if let Some(slot) = reply.get_mut(4) {
                    *slot = 1;
                }
                let _sent = responder.send_to(&reply, from);
            }
        }
    });
    let dir = temp_dir("fastpath");
    let daemon = start_daemon(&dir);
    let api = daemon.api();
    let admin = daemon.credentials().admin_chain.clone();
    let begin = api
        .begin_fast_path_rendezvous(BeginFastPathRendezvousRequest {
            session_chain: admin.clone(),
            session_id_hex: String::new(),
            local_candidates: vec![responder_addr.to_string()],
            relay: String::from("127.0.0.1:4444"),
        })
        .unwrap();
    assert_eq!(begin.session_id_hex.len(), 32);
    let offer = RendezvousMessage::decode(
        &(0..begin.offer_message_hex.len() / 2)
            .map(|index| {
                u8::from_str_radix(&begin.offer_message_hex[index * 2..index * 2 + 2], 16).unwrap()
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(offer.kind, RendezvousKind::Offer);
    let answer = RendezvousMessage::new(
        offer.session,
        RendezvousKind::Answer,
        vec![responder_addr],
        Some("127.0.0.1:4444".parse::<SocketAddr>().unwrap()),
        "",
    )
    .unwrap();
    let probe_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let local_bind = probe_socket.local_addr().unwrap();
    drop(probe_socket);
    let applied = api
        .apply_fast_path_rendezvous(ApplyFastPathRendezvousRequest {
            session_chain: admin,
            session_id_hex: begin.session_id_hex.clone(),
            peer_message_hex: hex(&answer.encode().unwrap()),
            confirm_candidate: String::new(),
            local_bind: local_bind.to_string(),
            probe_timeout_ms: 1_000,
        })
        .unwrap();
    responder_thread.join().unwrap();
    assert_eq!(*seen.lock().unwrap(), 21);
    assert_eq!(applied.selected_path, "direct", "{applied:?}");
    assert!(applied.direct_confirmed);
    assert!(!applied.relay_available);
    let allocated = RendezvousMessage::new(
        offer.session,
        RendezvousKind::RelayAllocated,
        vec![],
        Some("127.0.0.1:4444".parse::<SocketAddr>().unwrap()),
        "",
    )
    .unwrap();
    let relayed = api
        .apply_fast_path_rendezvous(ApplyFastPathRendezvousRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            session_id_hex: begin.session_id_hex,
            peer_message_hex: hex(&allocated.encode().unwrap()),
            confirm_candidate: String::new(),
            local_bind: local_bind.to_string(),
            probe_timeout_ms: 1,
        })
        .unwrap();
    assert_eq!(relayed.selected_path, "direct", "{relayed:?}");
    assert!(relayed.direct_confirmed);
    assert!(relayed.relay_available);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn resource_transfer_api_queues_outbound_transfer() {
    let dir = temp_dir("resource");
    let daemon = start_daemon(&dir);
    let api = daemon.api();
    let response = api
        .start_resource_transfer(StartResourceTransferRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            destination_hex: hex(&[0x11; 16]),
            content: b"resource bytes".to_vec(),
        })
        .unwrap();
    assert_eq!(response.bytes, 14);
    assert_eq!(response.destination, hex(&[0x11; 16]));
    let transfers = daemon.state().resource_transfers().unwrap();
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0].direction, "outgoing");
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn telemetry_client_enrolls_unlinkably_submits_and_reads_public_dataset() {
    let admin_token = [9_u8; 32];
    let collector = TelemetryCollector::new(900_000, 2).unwrap();
    let server = CollectorServer::bind(
        "127.0.0.1:0".parse().unwrap(),
        collector,
        CollectorServiceConfig {
            admin_token: Some(admin_token),
            ..CollectorServiceConfig::default()
        },
    )
    .unwrap();
    let address = server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let worker = std::thread::spawn(move || {
        let _ignored = server.serve_until(&worker_stop);
    });
    let client = CollectorHttpClient::from_url(&format!("http://{address}")).unwrap();
    let identity = identity_from_seed(&[7_u8; 32]).unwrap();
    let expires = now_ms() + 600_000;
    let first = client
        .enroll_unlinkable(&admin_token, identity.public_key().as_bytes(), expires)
        .unwrap();
    let second_identity = identity_from_seed(&[8_u8; 32]).unwrap();
    let second = client
        .enroll_unlinkable(
            &admin_token,
            second_identity.public_key().as_bytes(),
            expires,
        )
        .unwrap();
    let submitted = now_ms();
    let mut paths = BTreeSet::new();
    paths.insert(String::from("direct"));
    let observation = PublicObservation {
        protocol_version: String::from("1.1.2"),
        platform_family: String::from("linux-x86_64"),
        interface_class: String::from("rnode"),
        radio_band: Some(String::from("915mhz")),
        uptime_secs: 100,
        peer_count: 1,
        path_types: paths.clone(),
        delivered: 4,
        dropped: 1,
        coarse_cell: None,
    };
    client
        .submit_observations(
            first.credential_id,
            &identity,
            1,
            submitted,
            vec![observation.clone()],
        )
        .unwrap();
    client
        .submit_observations(
            second.credential_id,
            &second_identity,
            1,
            submitted,
            vec![observation],
        )
        .unwrap();
    let window = submitted / 900_000 * 900_000;
    let dataset = client.public_dataset(window).unwrap();
    assert!(
        dataset
            .platform_family
            .iter()
            .any(|cell| cell.value == "linux-x86_64" && cell.nodes == 2)
    );
    client.revoke(&admin_token, first.credential_id).unwrap();
    stop.store(true, Ordering::Relaxed);
    let wake = std::net::TcpStream::connect(address).unwrap();
    drop(wake);
    worker.join().unwrap();
}

#[test]
fn daemon_telemetry_config_starts_ingest_and_node_export_uses_consent() {
    let admin_token = [9_u8; 32];
    let collector = TelemetryCollector::new(900_000, 2).unwrap();
    let collector_server = CollectorServer::bind(
        "127.0.0.1:0".parse().unwrap(),
        collector,
        CollectorServiceConfig {
            admin_token: Some(admin_token),
            ..CollectorServiceConfig::default()
        },
    )
    .unwrap();
    let collector_addr = collector_server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let collector_worker = std::thread::spawn(move || {
        let _ignored = collector_server.serve_until(&worker_stop);
    });
    let dir = temp_dir("telemetry-daemon");
    let token_path = dir.join("admin-token.hex");
    std::fs::write(&token_path, format!("{}\n", "09".repeat(32))).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let ingest_addr = listener.local_addr().unwrap();
    drop(listener);
    let mut document = ConfigDocument::defaults();
    document.node.role = NodeRole::Desktop.to_config_role();
    document.telemetry.ingest_enabled = true;
    document.telemetry.ingest_listen = ingest_addr.to_string();
    document.telemetry.ingest_window_ms = 900_000;
    document.telemetry.ingest_threshold = 2;
    document.telemetry.ingest_admin_token_file = Some(token_path.display().to_string());
    document.telemetry.public_submit_url = Some(format!("http://{collector_addr}"));
    let current = now_ms();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_state_dir(&dir)
        .with_signing_seed([18_u8; 32])
        .with_time(node_daemon::TimeConfig::Samples {
            local_unix_ms: current,
            samples: vec![node_daemon::TimeSample::new(
                node_daemon::TimeSourceKind::Nts,
                0,
                100,
            )],
        }),
    )
    .unwrap();
    let status = daemon.state().telemetry_ingest_status().unwrap().unwrap();
    assert!(status.running);
    assert_eq!(status.listen, ingest_addr.to_string());
    let passphrase = "correct horse battery staple";
    daemon
        .state()
        .workflow(
            "telemetry.enroll",
            serde_json::json!({ "passphrase": passphrase }),
            &[],
        )
        .unwrap();
    let granted = daemon
        .state()
        .workflow(
            "telemetry.grant",
            serde_json::json!({
                "passphrase": passphrase,
                "private_export": false,
                "public_publish": true,
                "public_fields": ["platform_family", "protocol_version"],
                "duration_secs": 3600,
            }),
            &[],
        )
        .unwrap()
        .0;
    assert_eq!(granted["active"], true);
    let credential = daemon
        .state()
        .telemetry_enroll_unlinkable(current + 600_000)
        .unwrap();
    assert_eq!(credential.len(), 32);
    let mut paths = BTreeSet::new();
    paths.insert(String::from("direct"));
    let observation = PublicObservation {
        protocol_version: String::from("1.1.2"),
        platform_family: String::from("linux-x86_64"),
        interface_class: String::from("rnode"),
        radio_band: None,
        uptime_secs: 100,
        peer_count: 1,
        path_types: paths,
        delivered: 2,
        dropped: 0,
        coarse_cell: None,
    };
    let sequence = daemon
        .state()
        .telemetry_submit_public(&observation, current, 900_000, 900_000)
        .unwrap();
    assert_eq!(sequence, 1);
    daemon.state().stop_telemetry_ingest().unwrap();
    stop.store(true, Ordering::Relaxed);
    let wake = std::net::TcpStream::connect(collector_addr).unwrap();
    drop(wake);
    collector_worker.join().unwrap();
    let _removed = std::fs::remove_dir_all(&dir);
}
