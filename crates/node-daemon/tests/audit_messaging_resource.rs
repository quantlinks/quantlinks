// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regression tests for audited messaging, frame-transport, and constrained
//! resource fixes: authenticated frame gates, UDP bind hostname resolution,
//! bounded resource persistence, and restart resilience.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "audit regression tests assert deterministic daemon, UDP, and resource-transfer security boundaries"
)]

extern crate alloc;

use alloc::sync::Arc;
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use net_api::{
    ListMessagesResponse, LocalCall, LocalRequest, LocalResponse, MessageFrame, from_json,
};
use net_config::ConfigDocument;
use net_dtn::{BundlePriority, EnvelopeMessage, TaiTime};
use net_mesh::EndpointId;
use node_daemon::frame_transport::encode_frame_wire;
use node_daemon::resource::{RESOURCE_STATE_FILE_NAME, ResourceRuntime};
use node_daemon::{
    ConnectivityMode, Daemon, DaemonConfig, LocalClient, LocalEndpoint, LocalServer, MemoryJournal,
    MockHostNetwork, NodeRole,
};

static UDP_PORT_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-audit-msg-res-{}-{tag}",
        std::process::id()
    ));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_udp_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

fn start_udp_daemon(
    dir: &Path,
    local_id: &str,
    bind: &str,
    peers: &[u16],
    allow_relay: bool,
    seed: u8,
) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.node.role = NodeRole::Desktop.to_config_role();
    document.node.display_name = Some(local_id.to_string());
    document.routing.allow_relay = allow_relay;
    document.store_forward.location = Some(dir.join("store-forward").display().to_string());
    document.messaging.udp_bind = Some(bind.to_string());
    document.messaging.udp_peers = peers
        .iter()
        .map(|port| format!("127.0.0.1:{port}"))
        .collect();
    document.messaging.poll_interval_ms = 10;
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_state_dir(dir)
        .with_signing_seed([seed; 32]),
    )
    .unwrap()
}

fn bind_local(
    daemon: &Daemon,
    dir: &Path,
    tag: &str,
) -> (Arc<LocalServer<node_daemon::DaemonState>>, LocalEndpoint) {
    #[cfg(unix)]
    {
        let endpoint = LocalEndpoint::new(dir.join(format!("{tag}.sock")).display().to_string());
        let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
        (server, endpoint)
    }
    #[cfg(not(unix))]
    {
        let dir_hint = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default");
        let endpoint = LocalEndpoint::new(format!(
            "quantlinks-audit-msg-res-{}-{dir_hint}-{tag}",
            std::process::id()
        ));
        let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
        (server, endpoint)
    }
}

fn call(
    server: &Arc<LocalServer<node_daemon::DaemonState>>,
    daemon: &Daemon,
    endpoint: &LocalEndpoint,
    call: LocalCall,
) -> LocalResponse {
    let worker = Arc::clone(server);
    let handle = std::thread::spawn(move || worker.accept_one());
    let request = LocalRequest::new(daemon.credentials().bearer_token.expose(), call);
    let response = LocalClient::call(endpoint, &request).unwrap();
    handle.join().unwrap().unwrap();
    response
}

fn parse<T: serde::de::DeserializeOwned>(response: LocalResponse) -> T {
    assert!(response.ok, "local IPC call failed: {:?}", response.error);
    from_json(&response.result_json).unwrap()
}

#[test]
fn unauthenticated_udp_messaging_frame_is_rejected_before_inbox_or_relay() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let dir = temp_dir("udp-reject");
    let port = free_udp_port();
    let daemon = start_udp_daemon(&dir, "desktop", &format!("127.0.0.1:{port}"), &[], true, 71);

    let message = EnvelopeMessage::with_ttl(
        "spoof",
        "desktop",
        TaiTime::new(1),
        100_000,
        BundlePriority::Normal,
        b"spoofed unauthenticated udp frame".to_vec(),
    )
    .unwrap();
    let frame = MessageFrame {
        message_id: String::from("spoof-frame"),
        source: String::from("spoof"),
        destination: String::from("desktop"),
        envelope: String::from("e3"),
        bytes: message.encode().unwrap(),
    };
    let encoded = encode_frame_wire(&frame).unwrap();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let sent = sender
        .send_to(&encoded, SocketAddr::from(([127, 0, 0, 1], port)))
        .unwrap();
    assert_eq!(sent, encoded.len());

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut rejected = false;
    while Instant::now() < deadline {
        let status = daemon
            .state()
            .frame_transport_status()
            .expect("frame transport status");
        if status.rejected_frames > 0 {
            rejected = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        rejected,
        "unauthenticated UDP frame was not counted as rejected"
    );
    std::thread::sleep(Duration::from_millis(10));
    let status = daemon
        .state()
        .frame_transport_status()
        .expect("frame transport status");
    assert_eq!(status.rejected_frames, 1);
    assert_eq!(status.ingested_frames, 0);
    assert_eq!(status.received_messages, 0);
    assert_eq!(status.relayed_messages, 0);

    let (server, endpoint) = bind_local(&daemon, &dir, "client");
    let listed: ListMessagesResponse = parse(call(
        &server,
        &daemon,
        &endpoint,
        LocalCall::ListMessages {
            session_chain: daemon.credentials().read_only_chain.clone(),
        },
    ));
    assert!(
        !listed
            .messages
            .iter()
            .any(|record| record.body.contains("spoofed unauthenticated udp frame"))
    );
    assert!(
        !listed
            .messages
            .iter()
            .any(|record| record.source == "spoof")
    );

    drop(server);
    drop(daemon);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn udp_bind_accepts_resolved_hostname() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let dir = temp_dir("udp-host");
    let daemon = start_udp_daemon(&dir, "desktop", "localhost:0", &[], false, 72);
    let status = daemon
        .state()
        .frame_transport_status()
        .expect("frame transport status");
    let bound = status.udp_bound.expect("bound UDP endpoint");
    let address: SocketAddr = bound.parse().expect("bound address is socket addr");
    assert_ne!(address.port(), 0);
    drop(daemon);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn resource_open_ignores_oversized_state_and_invalid_transfers() {
    let dir = temp_dir("resource-open");
    let path = dir.join(RESOURCE_STATE_FILE_NAME);

    let oversized = std::fs::File::create(&path).unwrap();
    oversized
        .set_len(32 * 1024 * 1024 + 1)
        .expect("create oversized sparse state file");
    drop(oversized);
    let runtime = ResourceRuntime::open(Some(&dir)).unwrap();
    assert!(runtime.statuses().is_empty());

    std::fs::write(
        &path,
        br#"{"version":1,"incoming":[{"offer_hex":"00","remote_hex":"00","chunks":null}]}"#,
    )
    .unwrap();
    let runtime = ResourceRuntime::open(Some(&dir)).unwrap();
    assert!(runtime.statuses().is_empty());

    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn resource_persistence_throttles_partial_chunk_rewrites() {
    let dir = temp_dir("resource-throttle");
    let state_path = dir.join(RESOURCE_STATE_FILE_NAME);
    let quarantine = dir.join(node_daemon::resource::RESOURCE_QUARANTINE_DIR);
    let quarantined = || {
        std::fs::read_dir(&quarantine)
            .unwrap()
            .map(|entry| entry.unwrap().metadata().unwrap().len())
            .sum::<u64>()
    };
    let a = EndpointId::from_bytes([1; 16]);
    let b = EndpointId::from_bytes([2; 16]);
    let content: Vec<u8> = (0..2_560_u32)
        .map(|value| u8::try_from(value % 251).unwrap())
        .collect();
    let mut sender = ResourceRuntime::open(None).unwrap();
    let id = sender.start_outgoing(b, content.clone()).unwrap();
    let mut receiver = ResourceRuntime::open(Some(&dir)).unwrap();

    let offer = sender.drain_outbound().remove(0);
    receiver.handle_frame(a, offer.frame).unwrap();
    receiver.accept_offer(&id).unwrap();
    for request in receiver.drain_outbound() {
        sender.handle_frame(b, request.frame).unwrap();
    }
    let chunks = sender.drain_outbound();
    assert_eq!(chunks.len(), 20);

    for chunk in chunks.iter().take(4) {
        receiver.handle_frame(a, chunk.frame.clone()).unwrap();
    }
    let size_after_early_chunks = std::fs::metadata(&state_path).unwrap().len();
    assert!(size_after_early_chunks > 0);
    let early = quarantined();
    assert!(early > 0);

    for chunk in chunks.iter().skip(4).take(15) {
        receiver.handle_frame(a, chunk.frame.clone()).unwrap();
    }
    assert_eq!(
        std::fs::metadata(&state_path).unwrap().len(),
        size_after_early_chunks,
        "partial chunks after the checkpoint interval must not rewrite state"
    );
    assert_eq!(quarantined(), early);

    receiver
        .handle_frame(a, chunks.last().unwrap().frame.clone())
        .unwrap();
    assert_eq!(receiver.completed_payload(&id).unwrap(), content.as_slice());

    let reopened = ResourceRuntime::open(Some(&dir)).unwrap();
    assert_eq!(reopened.statuses().len(), 1);
    assert_eq!(reopened.statuses()[0].state, "complete");
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn pause_stops_transport_and_boot_stays_paused_until_resumed() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let dir = temp_dir("pause-resume");
    let port = free_udp_port();
    let bind = format!("127.0.0.1:{port}");
    let daemon = start_udp_daemon(&dir, "desktop", &bind, &[], false, 73);
    assert!(
        daemon
            .state()
            .frame_transport_status()
            .is_some_and(|status| status.enabled)
    );

    daemon
        .state()
        .pause_connectivity("maintenance", 42)
        .expect("pause");
    assert!(matches!(
        daemon.state().connectivity_mode().expect("mode"),
        ConnectivityMode::Paused { since_ms: 42, .. }
    ));
    assert!(
        daemon
            .state()
            .frame_transport_status()
            .is_some_and(|status| !status.enabled)
    );

    daemon.state().resume_connectivity().expect("resume");
    assert_eq!(
        daemon.state().connectivity_mode().expect("mode"),
        ConnectivityMode::Online
    );
    assert!(
        daemon
            .state()
            .frame_transport_status()
            .is_some_and(|status| status.enabled)
    );

    daemon
        .state()
        .pause_connectivity("offline", 77)
        .expect("pause before restart");
    drop(daemon);

    let restarted = start_udp_daemon(&dir, "desktop", &bind, &[], false, 73);
    assert!(restarted.state().frame_transport_status().is_none());
    assert!(matches!(
        restarted.state().connectivity_mode().expect("mode"),
        ConnectivityMode::Paused { since_ms: 77, .. }
    ));
    restarted
        .state()
        .resume_connectivity()
        .expect("resume after restart");
    assert!(
        restarted
            .state()
            .frame_transport_status()
            .is_some_and(|status| status.enabled)
    );
    drop(restarted);
    let _removed = std::fs::remove_dir_all(&dir);
}
