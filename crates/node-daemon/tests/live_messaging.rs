// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end live cross-envelope messaging tests over real local IPC:
//! Moon/E0 (5 kbps) ↔ desktop/E3 (10 Gbps), E0-to-E0, E0→E3 relay, E3→E0
//! relay, receive/reassembly, durable store-and-forward, and message history.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::manual_assert,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic live daemon cross-envelope messaging fixtures"
)]

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use net_api::{
    IngestMessageFramesResponse, ListMessagesResponse, LocalCall, LocalRequest, LocalResponse,
    MessageFrame, SendMessageResponse, TransmitMessagesResponse, from_json,
};
use net_config::ConfigDocument;
use net_keystore::{MemoryOsStore, UnlockPolicy};
use node_daemon::{
    Daemon, DaemonConfig, IdentityBackend, IdentityCustody, LocalClient, LocalEndpoint,
    LocalServer, MemoryJournal, MockHostNetwork, NodeRole,
};

static UDP_PORT_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("quantlinks-live-msg-{}-{tag}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_daemon(dir: &PathBuf, local_id: &str, link_rate_bps: Option<u64>, seed: u8) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.node.role = NodeRole::Desktop.to_config_role();
    document.node.display_name = Some(local_id.to_string());
    document.node.link_rate_bps = link_rate_bps;
    document.routing.allow_relay = local_id == "relay";
    document.store_forward.location = Some(dir.join("store-forward").display().to_string());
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
            "quantlinks-live-msg-{}-{dir_hint}-{tag}",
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

fn parse<T: serde::de::DeserializeOwned>(_daemon: &Daemon, response: LocalResponse) -> T {
    assert!(response.ok, "local IPC call failed: {:?}", response.error);
    from_json(&response.result_json).unwrap()
}

fn free_udp_port() -> u16 {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

fn identity_for_seed(seed: u8) -> (MemoryOsStore, String) {
    use alloc::collections::BTreeMap;
    static IDENTITIES: OnceLock<Mutex<BTreeMap<u8, (MemoryOsStore, String)>>> = OnceLock::new();
    let identities = IDENTITIES.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut guard = identities.lock().unwrap();
    if let Some(existing) = guard.get(&seed) {
        return existing.clone();
    }
    let store = MemoryOsStore::new();
    let custody = IdentityCustody::bootstrap_with_backend(
        NodeRole::Desktop,
        UnlockPolicy::default(),
        1_000_000,
        None,
        IdentityBackend::MemoryStore(store.clone()),
    )
    .unwrap();
    let public_key = custody.node_public_key_bytes().unwrap();
    let endpoint = net_mesh::EndpointId::from_public_key(&public_key)
        .unwrap()
        .to_string();
    let value = (store, endpoint);
    let _previous = guard.insert(seed, value.clone());
    value
}

fn start_udp_daemon(
    dir: &Path,
    local_id: &str,
    link_rate_bps: Option<u64>,
    seed: u8,
    bind_port: u16,
    peers: &[(u16, u8)],
    allow_relay: bool,
) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.node.display_name = Some(local_id.to_string());
    document.node.link_rate_bps = link_rate_bps;
    document.routing.allow_relay = allow_relay;
    document.store_forward.location = Some(dir.join("store-forward").display().to_string());
    document.messaging.udp_bind = Some(format!("127.0.0.1:{bind_port}"));
    document.messaging.udp_peers = peers
        .iter()
        .map(|(port, _)| format!("127.0.0.1:{port}"))
        .collect();
    document.messaging.udp_peer_ids = peers
        .iter()
        .map(|(_, peer_seed)| identity_for_seed(*peer_seed).1)
        .collect();
    document.messaging.poll_interval_ms = 10;
    let (identity_store, _endpoint) = identity_for_seed(seed);
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_identity_backend(IdentityBackend::MemoryStore(identity_store))
        .with_state_dir(dir)
        .with_signing_seed([seed; 32]),
    )
    .unwrap()
}

fn wait_for_inbox(
    server: &Arc<LocalServer<node_daemon::DaemonState>>,
    daemon: &Daemon,
    endpoint: &LocalEndpoint,
    body: &str,
) -> net_api::MessageRecord {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let state: ListMessagesResponse = parse(
            daemon,
            call(
                server,
                daemon,
                endpoint,
                LocalCall::ListMessages {
                    session_chain: daemon.credentials().read_only_chain.clone(),
                },
            ),
        );
        if let Some(record) = state
            .messages
            .iter()
            .find(|message| message.direction == "inbound" && message.body == body)
        {
            return record.clone();
        }
        if std::time::Instant::now() >= deadline {
            panic!(
                "timed out waiting for inbound message {body:?}; records={:?}",
                state.messages
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn send_via_ipc(
    server: &Arc<LocalServer<node_daemon::DaemonState>>,
    daemon: &Daemon,
    endpoint: &LocalEndpoint,
    destination: &str,
    body: &str,
) -> SendMessageResponse {
    parse(
        daemon,
        call(
            server,
            daemon,
            endpoint,
            LocalCall::SendMessage {
                session_chain: daemon.credentials().admin_chain.clone(),
                destination: destination.to_string(),
                body: body.to_string(),
                expires_in_secs: 0,
            },
        ),
    )
}

#[test]
fn automatic_udp_transport_delivers_moon_e0_desktop_reply_and_e3_peer() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let moon_dir = temp_dir("um");
    let desktop_dir = temp_dir("ud");
    let peer_dir = temp_dir("up");
    let moon_port = free_udp_port();
    let desktop_port = free_udp_port();
    let peer_port = free_udp_port();
    let moon = start_udp_daemon(
        &moon_dir,
        "moon",
        Some(5_000),
        51,
        moon_port,
        &[(desktop_port, 52)],
        false,
    );
    let desktop = start_udp_daemon(
        &desktop_dir,
        "desktop",
        None,
        52,
        desktop_port,
        &[(moon_port, 51), (peer_port, 53)],
        false,
    );
    let peer = start_udp_daemon(
        &peer_dir,
        "desktop-peer",
        None,
        53,
        peer_port,
        &[(desktop_port, 52)],
        false,
    );
    let (moon_server, moon_ep) = bind_local(&moon, &moon_dir, "moon");
    let (desktop_server, desktop_ep) = bind_local(&desktop, &desktop_dir, "desktop");
    let (peer_server, peer_ep) = bind_local(&peer, &peer_dir, "peer");

    let body = "automatic moon message over UDP transport ".repeat(8);
    let sent = send_via_ipc(&moon_server, &moon, &moon_ep, "desktop", &body);
    assert_eq!(sent.envelope, "e0");
    assert!(sent.fragments > 1);
    let received = wait_for_inbox(&desktop_server, &desktop, &desktop_ep, &body);
    assert_eq!(received.envelope, "e0");
    assert_eq!(received.source, "moon");

    // Desktop learned moon is E0 and replies automatically over UDP/E0.
    let reply = "automatic desktop reply over UDP transport";
    let reply_sent = send_via_ipc(&desktop_server, &desktop, &desktop_ep, "moon", reply);
    assert_eq!(reply_sent.envelope, "e0");
    let reply_received = wait_for_inbox(&moon_server, &moon, &moon_ep, reply);
    assert_eq!(reply_received.envelope, "e0");

    // Desktop -> peer uses automatic E3 direct-stream framing over UDP.
    let direct = "automatic E3 direct frame over UDP";
    let direct_sent = send_via_ipc(
        &desktop_server,
        &desktop,
        &desktop_ep,
        "desktop-peer",
        direct,
    );
    assert_eq!(direct_sent.envelope, "e3");
    let direct_received = wait_for_inbox(&peer_server, &peer, &peer_ep, direct);
    assert_eq!(direct_received.envelope, "e3");

    let status = desktop
        .state()
        .frame_transport_status()
        .expect("frame transport status");
    assert!(status.tx_frames > 0);
    assert!(status.rx_frames > 0);
    assert!(status.udp_bound.is_some());

    drop(moon_server);
    drop(desktop_server);
    drop(peer_server);
    drop(moon);
    drop(desktop);
    drop(peer);
    drop(std::fs::remove_dir_all(&moon_dir));
    drop(std::fs::remove_dir_all(&desktop_dir));
    drop(std::fs::remove_dir_all(&peer_dir));
}

fn local_multicast_available() -> bool {
    use socket2::{Domain, Protocol, Socket, Type};
    let Ok(socket) = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) else {
        return false;
    };
    if socket.set_reuse_address(true).is_err()
        || socket
            .bind(&"0.0.0.0:0".parse::<std::net::SocketAddr>().unwrap().into())
            .is_err()
    {
        return false;
    }
    let listener: std::net::UdpSocket = socket.into();
    let Ok(port) = listener.local_addr().map(|addr| addr.port()) else {
        return false;
    };
    let group = std::net::Ipv4Addr::new(239, 255, 77, 88);
    if listener
        .join_multicast_v4(&group, &std::net::Ipv4Addr::UNSPECIFIED)
        .is_err()
    {
        return false;
    }
    let Ok(sender) = std::net::UdpSocket::bind("0.0.0.0:0") else {
        return false;
    };
    let _loopback = sender.set_multicast_loop_v4(true);
    if sender.send_to(b"probe", (group, port)).is_err() {
        return false;
    }
    let _timeout = listener.set_read_timeout(Some(std::time::Duration::from_millis(400)));
    let mut buffer = [0_u8; 16];
    listener.recv_from(&mut buffer).is_ok()
}

#[test]
fn lan_discovery_connects_contacts_without_static_udp_peers() {
    if !local_multicast_available() {
        // Runners without multicast loopback cannot exercise LAN discovery.
        return;
    }
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let alpha_dir = temp_dir("discovery-a");
    let beta_dir = temp_dir("discovery-b");
    let alpha = start_daemon(&alpha_dir, "alpha", None, 81);
    let beta = start_daemon(&beta_dir, "beta", None, 82);
    let (alpha_server, alpha_ep) = bind_local(&alpha, &alpha_dir, "alpha");
    let (beta_server, beta_ep) = bind_local(&beta, &beta_dir, "beta");
    let _alpha_contact = alpha
        .state()
        .upsert_contact("beta", "Beta", "", "", 0)
        .expect("alpha contact");
    let _beta_contact = beta
        .state()
        .upsert_contact("alpha", "Alpha", "", "", 0)
        .expect("beta contact");

    let body = "hello via automatic LAN discovery";
    let _sent = send_via_ipc(&alpha_server, &alpha, &alpha_ep, "beta", body);
    let received = wait_for_inbox(&beta_server, &beta, &beta_ep, body);
    assert_eq!(received.source, "alpha");
    let diagnostics = beta
        .state()
        .diagnostics_snapshot()
        .expect("diagnostics snapshot");
    assert!(
        !diagnostics.mesh_link_sessions.is_empty(),
        "discovered contact should establish an authenticated mesh-link session"
    );

    drop(alpha_server);
    drop(beta_server);
    drop(alpha);
    drop(beta);
    drop(std::fs::remove_dir_all(&alpha_dir));
    drop(std::fs::remove_dir_all(&beta_dir));
}

#[test]
fn endpoint_addressed_messages_deliver_between_duplicate_display_ids() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let first_dir = temp_dir("sameid-a");
    let second_dir = temp_dir("sameid-b");
    let first_port = free_udp_port();
    let second_port = free_udp_port();
    let first_peer = identity_for_seed(71).1;
    let second_peer = identity_for_seed(72).1;
    let first = start_udp_daemon(
        &first_dir,
        "desktop",
        None,
        71,
        first_port,
        &[(second_port, 72)],
        false,
    );
    let second = start_udp_daemon(
        &second_dir,
        "desktop",
        None,
        72,
        second_port,
        &[(first_port, 71)],
        false,
    );
    let (first_server, first_ep) = bind_local(&first, &first_dir, "first");
    let (second_server, second_ep) = bind_local(&second, &second_dir, "second");

    let body = "endpoint-addressed message with duplicate display ids";
    let sent = send_via_ipc(&first_server, &first, &first_ep, &second_peer, body);
    assert_eq!(sent.local_id, "desktop");
    let received = wait_for_inbox(&second_server, &second, &second_ep, body);
    assert_eq!(received.source, "desktop");
    assert_eq!(received.destination, second_peer);
    let diagnostics = second
        .state()
        .diagnostics_snapshot()
        .expect("diagnostics snapshot");
    assert!(
        diagnostics
            .mesh_link_sessions
            .iter()
            .any(|endpoint| endpoint == &first_peer),
        "active mesh-link sessions should expose peer endpoints: {:?}",
        diagnostics.mesh_link_sessions
    );

    drop(first_server);
    drop(second_server);
    drop(first);
    drop(second);
    drop(std::fs::remove_dir_all(&first_dir));
    drop(std::fs::remove_dir_all(&second_dir));
}

#[test]
fn automatic_udp_relay_converts_e0_to_e3_and_e3_to_e0() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let moon_dir = temp_dir("urm");
    let relay_dir = temp_dir("urc");
    let desktop_dir = temp_dir("urd");
    let field_dir = temp_dir("urf");
    let moon_port = free_udp_port();
    let relay_port = free_udp_port();
    let desktop_port = free_udp_port();
    let field_port = free_udp_port();
    let moon = start_udp_daemon(
        &moon_dir,
        "moon",
        Some(5_000),
        61,
        moon_port,
        &[(relay_port, 62)],
        false,
    );
    let relay = start_udp_daemon(
        &relay_dir,
        "relay",
        None,
        62,
        relay_port,
        &[(moon_port, 61), (desktop_port, 63), (field_port, 64)],
        true,
    );
    let desktop = start_udp_daemon(
        &desktop_dir,
        "desktop",
        None,
        63,
        desktop_port,
        &[(relay_port, 62)],
        false,
    );
    let field = start_udp_daemon(
        &field_dir,
        "field",
        Some(5_000),
        64,
        field_port,
        &[(relay_port, 62)],
        false,
    );
    let (moon_server, moon_ep) = bind_local(&moon, &moon_dir, "moon");
    let (relay_server, relay_ep) = bind_local(&relay, &relay_dir, "relay");
    let (desktop_server, desktop_ep) = bind_local(&desktop, &desktop_dir, "desktop");
    let (field_server, field_ep) = bind_local(&field, &field_dir, "field");

    // Field announces itself to the relay over E0 so the relay learns field is
    // an E0 peer.
    let online = "field peer online over E0";
    let online_sent = send_via_ipc(&field_server, &field, &field_ep, "relay", online);
    assert_eq!(online_sent.envelope, "e0");
    drop(wait_for_inbox(&relay_server, &relay, &relay_ep, online));

    // E0→E3: moon sends to desktop through relay; relay converts E0 parcels
    // into an E3 direct frame automatically.
    let to_desktop = "moon to desktop via automatic E0 to E3 relay";
    let to_desktop_sent = send_via_ipc(&moon_server, &moon, &moon_ep, "desktop", to_desktop);
    assert_eq!(to_desktop_sent.envelope, "e0");
    let desktop_received = wait_for_inbox(&desktop_server, &desktop, &desktop_ep, to_desktop);
    assert_eq!(desktop_received.envelope, "e3");
    assert_eq!(desktop_received.source, "moon");

    // E3→E0: desktop sends to field through relay; relay learned field is E0
    // and re-fragments the E3 frame into E0 parcels automatically.
    let to_field = "desktop to field via automatic E3 to E0 relay";
    let to_field_sent = send_via_ipc(&desktop_server, &desktop, &desktop_ep, "field", to_field);
    assert_eq!(to_field_sent.envelope, "e3");
    let field_received = wait_for_inbox(&field_server, &field, &field_ep, to_field);
    assert_eq!(field_received.envelope, "e0");
    assert_eq!(field_received.source, "desktop");

    let relay_status = relay
        .state()
        .frame_transport_status()
        .expect("relay transport status");
    assert!(relay_status.relayed_messages > 0);
    assert!(relay_status.tx_frames > 0);
    assert!(relay_status.rx_frames > 0);

    drop(moon_server);
    drop(relay_server);
    drop(desktop_server);
    drop(field_server);
    drop(moon);
    drop(relay);
    drop(desktop);
    drop(field);
    drop(std::fs::remove_dir_all(&moon_dir));
    drop(std::fs::remove_dir_all(&relay_dir));
    drop(std::fs::remove_dir_all(&desktop_dir));
    drop(std::fs::remove_dir_all(&field_dir));
}

#[test]
fn moon_e0_and_desktop_e3_and_field_peers_communicate_live_over_local_ipc() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let moon_dir = temp_dir("moon");
    let desktop_dir = temp_dir("desktop");
    let moon = start_daemon(&moon_dir, "moon", Some(5_000), 31);
    let desktop = start_daemon(&desktop_dir, "desktop", None, 32);
    let (moon_server, moon_endpoint) = bind_local(&moon, &moon_dir, "moon");
    let (desktop_server, desktop_endpoint) = bind_local(&desktop, &desktop_dir, "desktop");

    // Moon (5 kbps E0) sends a multi-fragment message to desktop (10 Gbps E3).
    let body = "moon says hello across envelope boundaries ".repeat(12);
    let sent: SendMessageResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_endpoint,
            LocalCall::SendMessage {
                session_chain: moon.credentials().admin_chain.clone(),
                destination: String::from("desktop"),
                body: body.clone(),
                expires_in_secs: 0,
            },
        ),
    );
    assert_eq!(sent.local_id, "moon");
    assert_eq!(sent.envelope, "e0");
    assert_eq!(sent.status, "queued");
    assert!(sent.fragments > 1);

    let moon_state: ListMessagesResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_endpoint,
            LocalCall::ListMessages {
                session_chain: moon.credentials().read_only_chain.clone(),
            },
        ),
    );
    assert!(moon_state.custody_entries >= sent.fragments);
    assert!(moon_state.store_forward_location.ends_with("store-forward"));
    assert_eq!(
        moon_state.store_forward_message_expiry_secs,
        30 * 24 * 60 * 60
    );

    let transmitted: TransmitMessagesResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_endpoint,
            LocalCall::TransmitMessages {
                session_chain: moon.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 1024,
            },
        ),
    );
    assert_eq!(
        transmitted.frames.len(),
        usize::try_from(sent.fragments).unwrap()
    );
    assert!(
        transmitted
            .frames
            .iter()
            .all(|frame| frame.envelope == "e0")
    );

    // Desktop ingests the real serialized E0 parcel frames, reassembles them,
    // and delivers the message to its live inbox.
    let ingested: IngestMessageFramesResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::IngestMessageFrames {
                session_chain: desktop.credentials().admin_chain.clone(),
                frames: transmitted.frames.clone(),
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(
        ingested.accepted,
        u32::try_from(transmitted.frames.len()).unwrap()
    );
    assert_eq!(ingested.received, 1);
    assert_eq!(ingested.rejected, 0);

    let desktop_state: ListMessagesResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::ListMessages {
                session_chain: desktop.credentials().read_only_chain.clone(),
            },
        ),
    );
    let inbound = desktop_state
        .messages
        .iter()
        .find(|message| message.direction == "inbound")
        .unwrap();
    assert_eq!(inbound.source, "moon");
    assert_eq!(inbound.destination, "desktop");
    assert_eq!(inbound.body, body);
    assert_eq!(inbound.envelope, "e0");
    assert_eq!(inbound.status, "received");

    // Desktop learned that moon is an E0 peer and replies automatically over
    // E0 store-and-forward parcels rather than requiring manual envelope choice.
    let reply = String::from("desktop reply back to the moon");
    let reply_sent: SendMessageResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::SendMessage {
                session_chain: desktop.credentials().admin_chain.clone(),
                destination: String::from("moon"),
                body: reply.clone(),
                expires_in_secs: 0,
            },
        ),
    );
    assert_eq!(reply_sent.envelope, "e0");
    let reply_frames: TransmitMessagesResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::TransmitMessages {
                session_chain: desktop.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 1024,
            },
        ),
    );
    assert!(!reply_frames.frames.is_empty());
    let moon_received: IngestMessageFramesResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_endpoint,
            LocalCall::IngestMessageFrames {
                session_chain: moon.credentials().admin_chain.clone(),
                frames: reply_frames.frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(moon_received.received, 1);
    let moon_inbox: ListMessagesResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_endpoint,
            LocalCall::ListMessages {
                session_chain: moon.credentials().read_only_chain.clone(),
            },
        ),
    );
    assert!(
        moon_inbox
            .messages
            .iter()
            .any(|message| message.direction == "inbound" && message.body == reply)
    );

    // Also exercise the live API for a desktop-originated direct E3 frame to a
    // second desktop node (E3→E3 broadband path).
    let peer_dir = temp_dir("desktop-peer");
    let peer = start_daemon(&peer_dir, "desktop-peer", None, 33);
    let (peer_server, peer_endpoint) = bind_local(&peer, &peer_dir, "peer");
    let direct: SendMessageResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::SendMessage {
                session_chain: desktop.credentials().admin_chain.clone(),
                destination: String::from("desktop-peer"),
                body: String::from("direct E3 message"),
                expires_in_secs: 0,
            },
        ),
    );
    assert_eq!(direct.envelope, "e3");
    let direct_frames: TransmitMessagesResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_endpoint,
            LocalCall::TransmitMessages {
                session_chain: desktop.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 16,
            },
        ),
    );
    assert_eq!(direct_frames.frames.len(), 1);
    assert_eq!(direct_frames.frames[0].envelope, "e3");
    let peer_ingest: IngestMessageFramesResponse = parse(
        &peer,
        call(
            &peer_server,
            &peer,
            &peer_endpoint,
            LocalCall::IngestMessageFrames {
                session_chain: peer.credentials().admin_chain.clone(),
                frames: direct_frames.frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(peer_ingest.received, 1);
    let peer_state: ListMessagesResponse = parse(
        &peer,
        call(
            &peer_server,
            &peer,
            &peer_endpoint,
            LocalCall::ListMessages {
                session_chain: peer.credentials().read_only_chain.clone(),
            },
        ),
    );
    assert!(
        peer_state
            .messages
            .iter()
            .any(|message| message.direction == "inbound" && message.body == "direct E3 message")
    );
    drop(moon);
    drop(desktop);
    drop(peer);
    drop(std::fs::remove_dir_all(&moon_dir));
    drop(std::fs::remove_dir_all(&desktop_dir));
    drop(std::fs::remove_dir_all(&peer_dir));
}

#[test]
fn relay_converts_e0_to_e3_and_e3_to_e0_live_over_local_ipc() {
    let _guard = UDP_PORT_LOCK.lock().unwrap();
    let moon_dir = temp_dir("relay-moon");
    let relay_dir = temp_dir("relay-core");
    let field_dir = temp_dir("relay-field");
    let desktop_dir = temp_dir("relay-desktop");
    let moon = start_daemon(&moon_dir, "moon", Some(5_000), 41);
    let relay = start_daemon(&relay_dir, "relay", None, 42);
    let field = start_daemon(&field_dir, "field", Some(5_000), 43);
    let desktop = start_daemon(&desktop_dir, "desktop", None, 44);
    let (moon_server, moon_ep) = bind_local(&moon, &moon_dir, "moon");
    let (relay_server, relay_ep) = bind_local(&relay, &relay_dir, "relay");
    let (field_server, field_ep) = bind_local(&field, &field_dir, "field");
    let (desktop_server, desktop_ep) = bind_local(&desktop, &desktop_dir, "desktop");

    // 1) Learn that "field" is an E0 peer at the relay: field sends a message to
    //    relay over E0 and relay ingests/delivers it.
    let _field_to_relay: SendMessageResponse = parse(
        &field,
        call(
            &field_server,
            &field,
            &field_ep,
            LocalCall::SendMessage {
                session_chain: field.credentials().admin_chain.clone(),
                destination: String::from("relay"),
                body: String::from("field online"),
                expires_in_secs: 0,
            },
        ),
    );
    let field_frames: TransmitMessagesResponse = parse(
        &field,
        call(
            &field_server,
            &field,
            &field_ep,
            LocalCall::TransmitMessages {
                session_chain: field.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 64,
            },
        ),
    );
    let relay_ingest: IngestMessageFramesResponse = parse(
        &relay,
        call(
            &relay_server,
            &relay,
            &relay_ep,
            LocalCall::IngestMessageFrames {
                session_chain: relay.credentials().admin_chain.clone(),
                frames: field_frames.frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(relay_ingest.received, 1);

    // 2) E0→E3 relay: moon (E0) sends to "field2" through relay; relay does not
    //    know field2 as E0, so it converts the E0 parcels into an E3 stream frame.
    let _moon_to_peer: SendMessageResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_ep,
            LocalCall::SendMessage {
                session_chain: moon.credentials().admin_chain.clone(),
                destination: String::from("field2"),
                body: String::from("from moon via E0 to E3 relay"),
                expires_in_secs: 0,
            },
        ),
    );
    let moon_frames: TransmitMessagesResponse = parse(
        &moon,
        call(
            &moon_server,
            &moon,
            &moon_ep,
            LocalCall::TransmitMessages {
                session_chain: moon.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 64,
            },
        ),
    );
    let relayed_e0_e3: IngestMessageFramesResponse = parse(
        &relay,
        call(
            &relay_server,
            &relay,
            &relay_ep,
            LocalCall::IngestMessageFrames {
                session_chain: relay.credentials().admin_chain.clone(),
                frames: moon_frames.frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(relayed_e0_e3.relayed, 1);
    let relay_out: TransmitMessagesResponse = parse(
        &relay,
        call(
            &relay_server,
            &relay,
            &relay_ep,
            LocalCall::TransmitMessages {
                session_chain: relay.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 64,
            },
        ),
    );
    let e3_frame = relay_out
        .frames
        .iter()
        .find(|frame| frame.destination == "field2")
        .unwrap();
    assert_eq!(e3_frame.envelope, "e3");
    assert_eq!(e3_frame.source, "moon");

    // 3) E3→E0 relay: desktop sends to "field" over its default E3 stream;
    //    relay learned field is E0, so it re-fragments into E0 parcels.
    let desktop_sent: SendMessageResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_ep,
            LocalCall::SendMessage {
                session_chain: desktop.credentials().admin_chain.clone(),
                destination: String::from("field"),
                body: String::from("desktop reply to constrained field node"),
                expires_in_secs: 0,
            },
        ),
    );
    assert_eq!(desktop_sent.envelope, "e3");
    let desktop_frames: TransmitMessagesResponse = parse(
        &desktop,
        call(
            &desktop_server,
            &desktop,
            &desktop_ep,
            LocalCall::TransmitMessages {
                session_chain: desktop.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 16,
            },
        ),
    );
    let relay_ingest_e3: IngestMessageFramesResponse = parse(
        &relay,
        call(
            &relay_server,
            &relay,
            &relay_ep,
            LocalCall::IngestMessageFrames {
                session_chain: relay.credentials().admin_chain.clone(),
                frames: desktop_frames.frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(relay_ingest_e3.relayed, 1);
    let relay_e0_out: TransmitMessagesResponse = parse(
        &relay,
        call(
            &relay_server,
            &relay,
            &relay_ep,
            LocalCall::TransmitMessages {
                session_chain: relay.credentials().admin_chain.clone(),
                now_ms: 1_000_000,
                max_frames: 64,
            },
        ),
    );
    let e0_frames: Vec<MessageFrame> = relay_e0_out
        .frames
        .into_iter()
        .filter(|frame| frame.destination == "field")
        .collect();
    assert!(!e0_frames.is_empty());
    assert!(e0_frames.iter().all(|frame| frame.envelope == "e0"));
    let field_received: IngestMessageFramesResponse = parse(
        &field,
        call(
            &field_server,
            &field,
            &field_ep,
            LocalCall::IngestMessageFrames {
                session_chain: field.credentials().admin_chain.clone(),
                frames: e0_frames,
                now_ms: 1_000_000,
            },
        ),
    );
    assert_eq!(field_received.received, 1);
    let field_state: ListMessagesResponse = parse(
        &field,
        call(
            &field_server,
            &field,
            &field_ep,
            LocalCall::ListMessages {
                session_chain: field.credentials().read_only_chain.clone(),
            },
        ),
    );
    assert!(field_state.messages.iter().any(|message| {
        message.direction == "inbound" && message.body == "desktop reply to constrained field node"
    }));
    drop(moon);
    drop(relay);
    drop(field);
    drop(desktop);
    drop(std::fs::remove_dir_all(&moon_dir));
    drop(std::fs::remove_dir_all(&relay_dir));
    drop(std::fs::remove_dir_all(&field_dir));
    drop(std::fs::remove_dir_all(&desktop_dir));
}
