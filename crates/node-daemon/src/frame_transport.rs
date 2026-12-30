// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Automatic live daemon frame transport: UDP peer exchange and radio-modem
//! bridging of cross-envelope messaging frames.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    clippy::redundant_closure_for_method_calls,
    clippy::shadow_reuse,
    clippy::std_instead_of_core,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "transport worker loops perform bounded frame framing, socket/radio I/O, and deterministic status accounting"
)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use net_api::MessageFrame;
use net_config::MessagingConfig;
use net_mesh::{EndpointId, InterfaceId, LINK_PROTOCOL_VERSION, PacketKind};
use net_resource::ResourceFrame;

use crate::contribution::ContributionLimits;
use crate::error::DaemonError;
use crate::mesh::{MESH_RADIO_MAGIC, MeshRuntime};
use crate::mesh_link::{LinkEvent, MeshLinkRuntime};
use crate::resource::ResourceRuntime;
use crate::workloads::WorkloadServices;
use crate::workspace::ContactStore;

/// UDP frame wire magic.
const FRAME_WIRE_MAGIC: &[u8; 4] = b"QLMF";
/// UDP frame wire version.
const FRAME_WIRE_VERSION: u8 = 1;
/// Maximum UDP frame payload bytes accepted from the wire.
const MAX_FRAME_WIRE_BYTES: usize = 60 * 1024;
/// Maximum endpoint identifier bytes on the wire.
const MAX_WIRE_ID_BYTES: usize = 256;
/// Maximum inbound frames buffered per poll.
const MAX_INBOUND_BATCH: usize = 256;
const UDP_BUFFER_BYTES: usize = 2 * 1024 * 1024;
const ACTIVE_POLL: Duration = Duration::from_millis(2);
/// Automatic UDP bind when no explicit address is configured.
const DEFAULT_UDP_BIND: &str = "0.0.0.0:0";
/// UDP LAN discovery magic.
const DISCOVERY_MAGIC: &[u8; 4] = b"QLDN";
/// UDP LAN discovery wire version.
const DISCOVERY_VERSION: u8 = 1;
/// UDP LAN discovery multicast group (administratively scoped IPv4).
const DISCOVERY_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 88);
/// UDP LAN discovery port.
const DISCOVERY_PORT: u16 = 9_477;
/// Interval between UDP LAN discovery announcements.
const DISCOVERY_ANNOUNCE_INTERVAL: Duration = Duration::from_secs(2);
/// Delay before the higher endpoint initiates a discovered-peer handshake when
/// the lower endpoint has not already started one (supports one-sided contacts).
const DISCOVERY_INITIATE_FALLBACK: Duration = Duration::from_secs(5);
/// Maximum discovery datagrams processed per poll pass.
const MAX_DISCOVERY_BATCH: usize = 32;
/// Maximum discovery datagram bytes.
const MAX_DISCOVERY_BYTES: usize = 128;
/// Maximum discovered peers retained beyond configured peers.
const MAX_DISCOVERED_PEERS: usize = 128;
/// Maximum announced local messaging identity bytes.
const MAX_DISCOVERY_ID_BYTES: usize = 256;

/// Configured or discovered UDP peer address pinned to a mesh endpoint identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UdpPeer {
    /// Resolved UDP socket address.
    addr: SocketAddr,
    /// Expected mesh endpoint identity derived from the peer identity key.
    endpoint: EndpointId,
    /// Whether this node may initiate a handshake to the peer.
    can_initiate: bool,
    /// Whether the peer came from explicit messaging configuration.
    configured: bool,
}

/// Snapshot of live frame transport counters and bound endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameTransportStatus {
    /// Whether the worker is active.
    pub enabled: bool,
    /// Bound UDP address when UDP transport is configured.
    pub udp_bound: Option<String>,
    /// Number of configured UDP peers.
    pub udp_peers: usize,
    /// Whether UDP LAN discovery is active.
    pub lan_discovery: bool,
    /// Whether the radio bridge is active.
    pub radio_bridge: bool,
    /// Frames transmitted over UDP or radio.
    pub tx_frames: u64,
    /// Frames received over UDP or radio.
    pub rx_frames: u64,
    /// Transmit errors.
    pub tx_errors: u64,
    /// Receive/decode errors.
    pub rx_errors: u64,
    /// Inbound frames rejected because their source was not authenticated.
    pub rejected_frames: u64,
    /// Frames ingested into the messaging runtime.
    pub ingested_frames: u64,
    /// Messages delivered locally by the transport worker.
    pub received_messages: u64,
    /// Messages queued for relay forwarding by the transport worker.
    pub relayed_messages: u64,
    /// Inbound radio frames routed through the mesh binding.
    pub mesh_rx_frames: u64,
    /// Outbound mesh frames written to the radio modem.
    pub mesh_tx_frames: u64,
}

impl FrameTransportStatus {
    /// Renders a compact diagnostics detail line.
    #[must_use]
    pub fn detail(&self) -> String {
        format!(
            "udp_bound={} udp_peers={} lan_discovery={} radio_bridge={} tx={} rx={} tx_errors={} rx_errors={} rejected={} ingested={} received={} relayed={} mesh_rx={} mesh_tx={}",
            self.udp_bound.as_deref().unwrap_or("disabled"),
            self.udp_peers,
            self.lan_discovery,
            self.radio_bridge,
            self.tx_frames,
            self.rx_frames,
            self.tx_errors,
            self.rx_errors,
            self.rejected_frames,
            self.ingested_frames,
            self.received_messages,
            self.relayed_messages,
            self.mesh_rx_frames,
            self.mesh_tx_frames
        )
    }
}

/// Background transport worker runtime.
pub struct FrameTransportRuntime {
    /// Cooperative stop flag.
    stop: Arc<AtomicBool>,
    /// Shared counters/status.
    status: Arc<Mutex<FrameTransportStatus>>,
    /// Work/shutdown wake signal for the worker wait.
    wakeup: Arc<Wakeup>,
    /// Worker thread handle.
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// Condvar-backed bounded wait that can be interrupted by new outbound work
/// or shutdown without polling.
struct Wakeup {
    /// Whether a notification is pending.
    signaled: Mutex<bool>,
    /// Condition variable paired with `signaled`.
    condvar: Condvar,
}

impl Wakeup {
    /// Creates an unsignaled wait handle.
    const fn new() -> Self {
        Self {
            signaled: Mutex::new(false),
            condvar: Condvar::new(),
        }
    }

    /// Wakes a waiting worker immediately.
    fn notify(&self) {
        let mut guard = self
            .signaled
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *guard = true;
        self.condvar.notify_one();
    }

    /// Waits up to `timeout` unless notified, clearing any pending signal.
    fn wait_timeout(&self, timeout: Duration) {
        let mut guard = self
            .signaled
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if *guard {
            *guard = false;
            return;
        }
        if let Ok((mut guard, _timeout)) = self.condvar.wait_timeout(guard, timeout) {
            *guard = false;
        }
    }
}

impl core::fmt::Debug for FrameTransportRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let status = self
            .status
            .lock()
            .map_or_else(|poison| poison.into_inner().clone(), |guard| guard.clone());
        f.debug_struct("FrameTransportRuntime")
            .field("status", &status)
            .finish_non_exhaustive()
    }
}

impl FrameTransportRuntime {
    /// Starts the transport worker when UDP and/or radio bridging is enabled.
    ///
    /// # Errors
    ///
    /// Returns address resolution, socket bind, or worker spawn errors.
    pub fn start(
        config: &MessagingConfig,
        radio_enabled: bool,
        lan_discovery: bool,
        contacts: Arc<Mutex<ContactStore>>,
        services: Arc<Mutex<WorkloadServices>>,
        clock: Arc<AtomicU64>,
        mesh: Arc<Mutex<MeshRuntime>>,
        mesh_links: Arc<Mutex<MeshLinkRuntime>>,
        mesh_link_identity: Arc<Mutex<Option<Arc<net_crypto::SignatureKeyPair>>>>,
        resources: Arc<Mutex<ResourceRuntime>>,
        contribution: Arc<Mutex<ContributionLimits>>,
    ) -> Result<Option<Self>, DaemonError> {
        let bridge_radio = config.bridge_radio && radio_enabled;
        let bind = config.udp_bind.as_deref().unwrap_or(DEFAULT_UDP_BIND);
        let mut bind_addrs = bind.to_socket_addrs().map_err(|error| {
            DaemonError::InvalidConfig(format!(
                "messaging.udp_bind must be host:port or ip:port: {error}"
            ))
        })?;
        let bind_address = bind_addrs.next().ok_or_else(|| {
            DaemonError::InvalidConfig(format!(
                "messaging.udp_bind {bind} resolved to no addresses"
            ))
        })?;
        let socket = UdpSocket::bind(bind_address).map_err(|error| {
            DaemonError::Io(format!("messaging UDP bind {bind_address} failed: {error}"))
        })?;
        socket.set_nonblocking(true).map_err(|error| {
            DaemonError::Io(format!("messaging UDP nonblocking failed: {error}"))
        })?;
        let buffers = socket2::SockRef::from(&socket);
        let _receive = buffers.set_recv_buffer_size(UDP_BUFFER_BYTES);
        let _send = buffers.set_send_buffer_size(UDP_BUFFER_BYTES.min(1024 * 1024));
        let socket = Some(socket);
        let bound = socket
            .as_ref()
            .and_then(|sock| sock.local_addr().ok())
            .map(|addr| addr.to_string());
        if config.udp_peer_ids.len() != config.udp_peers.len() {
            return Err(DaemonError::InvalidConfig(String::from(
                "messaging.udp_peer_ids must contain one endpoint id per udp_peers entry",
            )));
        }
        let mut peers = Vec::new();
        for (index, peer) in config.udp_peers.iter().enumerate() {
            let Some(peer_id) = config.udp_peer_ids.get(index) else {
                return Err(DaemonError::InvalidConfig(String::from(
                    "messaging.udp_peer_ids missing peer endpoint id",
                )));
            };
            let endpoint = parse_endpoint_id(peer_id)?;
            let resolved = peer.to_socket_addrs().map_err(|error| {
                DaemonError::InvalidConfig(format!(
                    "messaging.udp_peers entry {peer} cannot resolve: {error}"
                ))
            })?;
            for address in resolved {
                peers.push(UdpPeer {
                    addr: address,
                    endpoint,
                    can_initiate: true,
                    configured: true,
                });
            }
        }
        let discovery_socket = if lan_discovery {
            bind_discovery_socket()
        } else {
            None
        };
        let status = Arc::new(Mutex::new(FrameTransportStatus {
            enabled: true,
            udp_bound: bound,
            udp_peers: peers.len(),
            lan_discovery: discovery_socket.is_some(),
            radio_bridge: bridge_radio,
            ..FrameTransportStatus::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker_status = Arc::clone(&status);
        let wakeup = Arc::new(Wakeup::new());
        let worker_wakeup = Arc::clone(&wakeup);
        let poll_interval = Duration::from_millis(config.poll_interval_ms.clamp(1, 5_000));
        let max_frames = config.max_frames_per_poll.clamp(1, 1_024);
        let worker = thread::Builder::new()
            .name(String::from("ql-msg-transport"))
            .spawn(move || {
                transport_worker(
                    socket,
                    discovery_socket,
                    peers,
                    contacts,
                    bridge_radio,
                    poll_interval,
                    max_frames,
                    services,
                    clock,
                    mesh,
                    mesh_links,
                    mesh_link_identity,
                    resources,
                    contribution,
                    radio_enabled,
                    worker_stop,
                    worker_status,
                    worker_wakeup,
                );
            })
            .map_err(|error| {
                DaemonError::Operation(format!("messaging transport worker spawn failed: {error}"))
            })?;
        Ok(Some(Self {
            stop,
            status,
            wakeup,
            worker: Mutex::new(Some(worker)),
        }))
    }

    /// Returns a status snapshot.
    #[must_use]
    pub fn status(&self) -> FrameTransportStatus {
        self.status
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Wakes the worker after outbound message state changes.
    pub(crate) fn wake(&self) {
        self.wakeup.notify();
    }

    /// Stops the transport worker and joins it. Idempotent.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.status
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .enabled = false;
        self.wakeup.notify();
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(worker) = worker {
            let _joined = worker.join();
        }
    }
}

impl Drop for FrameTransportRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Returns whether at least one outbound transport path can accept frames.
///
/// An unready sibling must not block a ready UDP peer or attached radio path,
/// while a completely unavailable transport must leave messages queued so the
/// durable messaging/DTN state is not advanced before any delivery.
const fn outbound_transport_ready(
    has_udp_socket: bool,
    has_ready_peer: bool,
    radio_ready: bool,
) -> bool {
    (has_udp_socket && has_ready_peer) || radio_ready
}

/// Main background worker loop: drain outbound frames, transmit over UDP or
/// radio, receive/decode inbound frames, and ingest them into the messaging
/// runtime for reassembly, local delivery, and relay forwarding.
fn transport_worker(
    socket: Option<UdpSocket>,
    discovery_socket: Option<UdpSocket>,
    mut peers: Vec<UdpPeer>,
    contacts: Arc<Mutex<ContactStore>>,
    bridge_radio: bool,
    poll_interval: Duration,
    max_frames: u32,
    services: Arc<Mutex<WorkloadServices>>,
    clock: Arc<AtomicU64>,
    mesh: Arc<Mutex<MeshRuntime>>,
    mesh_links: Arc<Mutex<MeshLinkRuntime>>,
    mesh_link_identity: Arc<Mutex<Option<Arc<net_crypto::SignatureKeyPair>>>>,
    resources: Arc<Mutex<ResourceRuntime>>,
    contribution: Arc<Mutex<ContributionLimits>>,
    radio_enabled: bool,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<FrameTransportStatus>>,
    wakeup: Arc<Wakeup>,
) {
    let mut last_announce = Instant::now();
    let announce_interval = Duration::from_secs(30);
    let mut last_discovery = Instant::now()
        .checked_sub(DISCOVERY_ANNOUNCE_INTERVAL)
        .unwrap_or_else(Instant::now);
    let mut pending_frames: BTreeMap<EndpointId, VecDeque<Vec<u8>>> = BTreeMap::new();
    let mut discovered_at: BTreeMap<EndpointId, Instant> = BTreeMap::new();
    let port = mesh_links
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .access_port();
    let workflow_port = mesh_links
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .workflow_port();
    let mut active_until: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let mut tx_bytes = 0_u64;
        let mut rx_bytes = 0_u64;
        let now_ms = clock.load(Ordering::Relaxed);
        if radio_enabled && last_announce.elapsed() >= announce_interval {
            let mut mesh_guard = mesh.lock().unwrap_or_else(|poison| poison.into_inner());
            if mesh_guard.local_endpoint().is_some() {
                let _ignored = mesh_guard.originate_announce(vec![1_u8, 0]);
            }
            last_announce = Instant::now();
        }
        let retransmits = mesh_links
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .poll_pending(Instant::now());
        if !retransmits.is_empty() {
            let mut mesh_guard = mesh.lock().unwrap_or_else(|poison| poison.into_inner());
            for (remote, chunks) in retransmits {
                for chunk in chunks {
                    if let Some(socket) = &socket {
                        for peer in peers.iter().filter(|peer| peer.endpoint == remote) {
                            let _sent = socket.send_to(&chunk, peer.addr);
                        }
                    }
                    if mesh_guard.originate_link(remote, chunk, now_ms).is_err() {
                        let _ignored = mesh_guard.originate_path_request(remote);
                    }
                }
            }
        }
        let local_identity = mesh_link_identity
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let local_endpoint = local_identity.as_ref().and_then(|identity| {
            EndpointId::from_public_key(identity.public_key().as_bytes()).ok()
        });
        if let Some(discovery) = &discovery_socket {
            if let Some(local) = local_endpoint
                && last_discovery.elapsed() >= DISCOVERY_ANNOUNCE_INTERVAL
            {
                if let Some(port) = socket
                    .as_ref()
                    .and_then(|bound| bound.local_addr().ok())
                    .map(|addr| addr.port())
                    && port != 0
                {
                    let local_id = services
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .messaging_local_id();
                    if let Ok(packet) = encode_discovery_announce(local, port, &local_id) {
                        let broadcast =
                            SocketAddr::from(([255_u8, 255_u8, 255_u8, 255_u8], DISCOVERY_PORT));
                        let multicast = SocketAddr::from((DISCOVERY_GROUP, DISCOVERY_PORT));
                        let _broadcast = discovery.send_to(&packet, broadcast);
                        let _multicast = discovery.send_to(&packet, multicast);
                    }
                }
                last_discovery = Instant::now();
            }
            let mut buffer = [0_u8; MAX_DISCOVERY_BYTES];
            let mut seen = 0_usize;
            while seen < MAX_DISCOVERY_BATCH {
                match discovery.recv_from(&mut buffer) {
                    Ok((length, from)) => {
                        seen = seen.saturating_add(1);
                        let Some(bytes) = buffer.get(..length) else {
                            continue;
                        };
                        let Some((endpoint, port, tag)) = decode_discovery_announce(bytes) else {
                            continue;
                        };
                        if Some(endpoint) == local_endpoint || port == 0 {
                            continue;
                        }
                        let can_initiate = contact_matches_peer(&contacts, &tag, &endpoint);
                        let candidate = UdpPeer {
                            addr: SocketAddr::new(from.ip(), port),
                            endpoint,
                            can_initiate,
                            configured: false,
                        };
                        upsert_discovered_peer(&mut peers, candidate);
                        let _first_seen =
                            discovered_at.entry(endpoint).or_insert_with(Instant::now);
                        // Limited broadcast and multicast can leave through the
                        // default interface only, so a peer on another subnet
                        // may hear us only if we answer the announcement we
                        // already received. The reply is unicast to the
                        // discovery source that just reached us.
                        if let Some(local) = local_endpoint
                            && let Some(messaging_port) = socket
                                .as_ref()
                                .and_then(|bound| bound.local_addr().ok())
                                .map(|addr| addr.port())
                            && messaging_port != 0
                        {
                            let local_id = services
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner())
                                .messaging_local_id();
                            if let Ok(packet) =
                                encode_discovery_announce(local, messaging_port, &local_id)
                            {
                                let _replied = discovery.send_to(&packet, from);
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_error) => break,
                }
            }
        }
        if let Some(identity) = &local_identity {
            for peer in &peers {
                if !peer.can_initiate {
                    continue;
                }
                // Only the lexicographically lower endpoint initiates so two
                // simultaneously starting peers cannot establish two
                // conflicting sessions in opposite directions. Discovered
                // peers allow the higher endpoint to initiate after a fallback
                // delay so a one-sided contact can still connect.
                let is_initiator = local_endpoint.is_some_and(|local| local < peer.endpoint);
                if !is_initiator {
                    let settled = discovered_at
                        .get(&peer.endpoint)
                        .is_some_and(|seen| seen.elapsed() >= DISCOVERY_INITIATE_FALLBACK);
                    if peer.configured || !settled {
                        continue;
                    }
                }
                let needs_handshake = {
                    let links = mesh_links
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    !links.has_session(peer.endpoint) && !links.has_pending_handshake(peer.endpoint)
                };
                if needs_handshake {
                    let chunks = {
                        let mut links = mesh_links
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        links.initiate(identity, peer.endpoint).ok()
                    };
                    if let (Some(socket), Some(chunks)) = (&socket, chunks) {
                        for chunk in chunks {
                            let _sent = socket.send_to(&chunk, peer.addr);
                        }
                    }
                }
            }
        }
        let mut tx_delta = 0_u64;
        let mut tx_error_delta = 0_u64;
        let mut access_delta = 0_u64;
        if let (Some(socket), Some(identity)) = (&socket, &local_identity)
            && (port.attached() || workflow_port.attached())
        {
            let addresses: Vec<(EndpointId, SocketAddr)> = peers
                .iter()
                .map(|peer| (peer.endpoint, peer.addr))
                .collect();
            let known: Vec<EndpointId> = peers
                .iter()
                .filter(|peer| peer.can_initiate)
                .map(|peer| peer.endpoint)
                .collect();
            let mut outbound = port.take_outbound();
            outbound.extend(workflow_port.take_outbound());
            let mut links = mesh_links
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let sessions = links.udp_sessions(&addresses);
            workflow_port.publish(sessions.clone(), known.clone());
            port.publish(sessions, known);
            let ids: Vec<EndpointId> = addresses.iter().map(|(id, _)| *id).collect();
            let mut frames = links.udp_maintain(&ids, identity);
            for (to, payload) in outbound {
                if let Ok(frame) = links.seal(to, &payload) {
                    frames.push((to, frame));
                }
            }
            drop(links);
            for (to, frame) in frames {
                if let Some(peer) = peers.iter().find(|peer| peer.endpoint == to)
                    && let Ok(written) = socket.send_to(&frame, peer.addr)
                {
                    tx_delta = tx_delta.saturating_add(1);
                    tx_bytes = tx_bytes.saturating_add(u64::try_from(written).unwrap_or(u64::MAX));
                    active_until = Instant::now().checked_add(Duration::from_millis(500));
                }
            }
        }
        if let Some(socket) = &socket {
            for peer in &peers {
                if contacts
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .is_blocked(&peer.endpoint.to_string())
                {
                    pending_frames.remove(&peer.endpoint);
                    continue;
                }
                let ready = mesh_links
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .has_session(peer.endpoint);
                if !ready {
                    continue;
                }
                let Some(queue) = pending_frames.get_mut(&peer.endpoint) else {
                    continue;
                };
                while let Some(encoded) = queue.pop_front() {
                    let sealed = mesh_links
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .seal(peer.endpoint, &encoded);
                    match sealed {
                        Ok(sealed) => match socket.send_to(&sealed, peer.addr) {
                            Ok(written) => {
                                tx_delta = tx_delta.saturating_add(1);
                                tx_bytes = tx_bytes
                                    .saturating_add(u64::try_from(written).unwrap_or(u64::MAX));
                            }
                            Err(_error) => {
                                tx_error_delta = tx_error_delta.saturating_add(1);
                                queue.push_front(encoded);
                                break;
                            }
                        },
                        Err(_error) => {
                            tx_error_delta = tx_error_delta.saturating_add(1);
                            queue.push_front(encoded);
                            break;
                        }
                    }
                }
                if queue.is_empty() {
                    pending_frames.remove(&peer.endpoint);
                }
            }
        }
        let has_ready_peer = socket.is_some()
            && peers.iter().any(|peer| {
                mesh_links
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .has_session(peer.endpoint)
            });
        let radio_ready = bridge_radio
            && services
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .transport_radio_attached();
        let outbound = if outbound_transport_ready(socket.is_some(), has_ready_peer, radio_ready) {
            let waiting = {
                let links = mesh_links
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                peers
                    .iter()
                    .filter(|peer| !radio_ready && !links.has_session(peer.endpoint))
                    .map(|peer| peer.endpoint.to_string())
                    .collect()
            };
            let mut guard = services.lock().unwrap_or_else(|poison| poison.into_inner());
            guard
                .transmit_live_frames(waiting, now_ms, max_frames)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        for frame in &outbound {
            let Ok(encoded) = encode_frame_wire(frame) else {
                tx_error_delta = tx_error_delta.saturating_add(1);
                continue;
            };
            // Frames addressed to a known endpoint go only to that peer.
            let direct = peers.iter().map(|peer| peer.endpoint).find(|endpoint| {
                endpoint
                    .to_string()
                    .eq_ignore_ascii_case(&frame.destination)
            });
            if let Some(socket) = &socket {
                for peer in &peers {
                    if direct.is_some_and(|endpoint| endpoint != peer.endpoint) {
                        continue;
                    }
                    if contacts
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .is_blocked(&peer.endpoint.to_string())
                    {
                        continue;
                    }
                    let session_ready = mesh_links
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .has_session(peer.endpoint);
                    if !session_ready {
                        if peer.can_initiate {
                            let queue = pending_frames.entry(peer.endpoint).or_default();
                            if queue.len() < 64 {
                                queue.push_back(encoded.clone());
                            } else {
                                tx_error_delta = tx_error_delta.saturating_add(1);
                            }
                        }
                        continue;
                    }
                    let sealed = mesh_links
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .seal(peer.endpoint, &encoded);
                    match sealed {
                        Ok(sealed) => match socket.send_to(&sealed, peer.addr) {
                            Ok(written) => {
                                tx_delta = tx_delta.saturating_add(1);
                                tx_bytes = tx_bytes
                                    .saturating_add(u64::try_from(written).unwrap_or(u64::MAX));
                            }
                            Err(_error) => {
                                tx_error_delta = tx_error_delta.saturating_add(1);
                                let queue = pending_frames.entry(peer.endpoint).or_default();
                                if queue.len() < 64 {
                                    queue.push_front(encoded.clone());
                                }
                            }
                        },
                        Err(_error) => {
                            tx_error_delta = tx_error_delta.saturating_add(1);
                            let queue = pending_frames.entry(peer.endpoint).or_default();
                            if queue.len() < 64 {
                                queue.push_front(encoded.clone());
                            }
                        }
                    }
                }
            }
            if bridge_radio && frame.envelope == "e0" {
                let attached = {
                    let guard = services.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard.transport_radio_attached()
                };
                if attached {
                    let sent = {
                        let mut guard =
                            services.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.transport_send_radio_frame(&encoded, now_ms).is_ok()
                    };
                    if sent {
                        tx_delta = tx_delta.saturating_add(1);
                    } else {
                        tx_error_delta = tx_error_delta.saturating_add(1);
                    }
                }
            }
        }
        let mut inbound_frames: Vec<(EndpointId, MessageFrame)> = Vec::new();
        let mut rx_delta = 0_u64;
        let mut rx_error_delta = 0_u64;
        let mut rejected_delta = 0_u64;
        let mut mesh_received_delta = 0_u64;
        let mut mesh_sent_delta = 0_u64;
        if socket.is_some() || radio_enabled {
            let resource_outbound = resources
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .drain_outbound();
            if !resource_outbound.is_empty() {
                for resource_frame in resource_outbound {
                    let Ok(payload) = resource_frame.frame.encode() else {
                        tx_error_delta = tx_error_delta.saturating_add(1);
                        continue;
                    };
                    let sealed = mesh_links
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .seal(resource_frame.destination, &payload);
                    let Ok(sealed) = sealed else {
                        resources
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .requeue_outbound(resource_frame);
                        tx_error_delta = tx_error_delta.saturating_add(1);
                        continue;
                    };
                    let mut delivered = false;
                    if let Some(socket) = &socket
                        && let Some(peer) = peers
                            .iter()
                            .find(|peer| peer.endpoint == resource_frame.destination)
                    {
                        let session_ready = mesh_links
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .has_session(peer.endpoint);
                        if session_ready && socket.send_to(&sealed, peer.addr).is_ok() {
                            delivered = true;
                            tx_delta = tx_delta.saturating_add(1);
                            tx_bytes = tx_bytes
                                .saturating_add(u64::try_from(sealed.len()).unwrap_or(u64::MAX));
                        }
                    }
                    if !delivered && radio_enabled {
                        let sent = mesh
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .originate_link(resource_frame.destination, sealed, now_ms);
                        if sent.is_ok() {
                            delivered = true;
                        } else {
                            let mut mesh_guard =
                                mesh.lock().unwrap_or_else(|poison| poison.into_inner());
                            let _ignored =
                                mesh_guard.originate_path_request(resource_frame.destination);
                        }
                    }
                    if !delivered {
                        resources
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .requeue_outbound(resource_frame);
                        tx_error_delta = tx_error_delta.saturating_add(1);
                    }
                }
            }
        }
        if radio_enabled {
            let outbound_frames = mesh
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .drain_outbound();
            for transmission in outbound_frames {
                if transmission.interface != InterfaceId(1) {
                    continue;
                }
                let sent = {
                    let mut guard = services.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard
                        .transport_send_radio_frame(&transmission.bytes, now_ms)
                        .is_ok()
                };
                if sent {
                    mesh_sent_delta = mesh_sent_delta.saturating_add(1);
                } else {
                    tx_error_delta = tx_error_delta.saturating_add(1);
                }
            }
        }
        if let Some(socket) = &socket {
            let mut buffer = vec![0_u8; 65_535];
            while inbound_frames.len() < MAX_INBOUND_BATCH && access_delta < 1024 {
                match socket.recv_from(&mut buffer) {
                    Ok((length, from)) => {
                        rx_bytes =
                            rx_bytes.saturating_add(u64::try_from(length).unwrap_or(u64::MAX));
                        let Some(peer) = peers.iter().find(|peer| peer.addr == from) else {
                            rejected_delta = rejected_delta.saturating_add(1);
                            continue;
                        };
                        let Some(bytes) = buffer.get(..length) else {
                            rx_error_delta = rx_error_delta.saturating_add(1);
                            continue;
                        };
                        if bytes.first().copied() != Some(LINK_PROTOCOL_VERSION) {
                            // Raw/plaintext frame wire payloads are not
                            // authenticated and are always rejected.
                            rejected_delta = rejected_delta.saturating_add(1);
                            continue;
                        }
                        let identity = mesh_link_identity
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .clone();
                        let Some(identity) = identity else {
                            rejected_delta = rejected_delta.saturating_add(1);
                            continue;
                        };
                        let outcome = mesh_links
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .handle_datagram(peer.endpoint, bytes, &identity);
                        for reply in &outcome.replies {
                            let _sent = socket.send_to(reply, peer.addr);
                        }
                        let event = outcome.event;
                        match event {
                            Ok(LinkEvent::HandshakeReply { remote, chunks }) => {
                                if remote == peer.endpoint {
                                    for chunk in chunks {
                                        let _sent = socket.send_to(&chunk, peer.addr);
                                    }
                                }
                            }
                            Ok(
                                LinkEvent::HandshakePending { .. } | LinkEvent::Established { .. },
                            ) => {}
                            Ok(LinkEvent::Data { remote, payload })
                                if remote == peer.endpoint
                                    && net_access::delivery::Envelope::matches(&payload) =>
                            {
                                rx_delta = rx_delta.saturating_add(1);
                                access_delta += 1;
                                active_until =
                                    Instant::now().checked_add(Duration::from_millis(500));
                                port.receive(remote, payload);
                            }
                            Ok(LinkEvent::Data { remote, payload })
                                if remote == peer.endpoint
                                    && payload.starts_with(crate::mesh_link::WORKFLOW_MAGIC) =>
                            {
                                rx_delta = rx_delta.saturating_add(1);
                                access_delta += 1;
                                active_until =
                                    Instant::now().checked_add(Duration::from_millis(500));
                                workflow_port.receive(remote, payload);
                            }
                            Ok(LinkEvent::Data { remote, .. })
                                if remote == peer.endpoint
                                    && contacts
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner())
                                        .is_blocked(&remote.to_string()) =>
                            {
                                rejected_delta = rejected_delta.saturating_add(1);
                            }
                            Ok(LinkEvent::Data { remote, payload }) if remote == peer.endpoint => {
                                match decode_frame_wire(&payload) {
                                    Ok(frame) => {
                                        rx_delta = rx_delta.saturating_add(1);
                                        let endpoint_hex = remote.to_string();
                                        if !frame.source.eq_ignore_ascii_case(&endpoint_hex)
                                            && !frame
                                                .message_id
                                                .starts_with(crate::messaging::chat::RELAYED_MARK)
                                        {
                                            let _ignored = contacts
                                                .lock()
                                                .unwrap_or_else(|poison| poison.into_inner())
                                                .observe_claimed_name(&endpoint_hex, &frame.source);
                                        }
                                        inbound_frames.push((remote, frame));
                                    }
                                    Err(_error) => {
                                        if let Ok(resource_frame) = ResourceFrame::decode(&payload)
                                        {
                                            if resources
                                                .lock()
                                                .unwrap_or_else(|poison| poison.into_inner())
                                                .handle_frame(peer.endpoint, resource_frame)
                                                .is_err()
                                            {
                                                rx_error_delta = rx_error_delta.saturating_add(1);
                                            } else {
                                                rx_delta = rx_delta.saturating_add(1);
                                                active_until = Instant::now()
                                                    .checked_add(Duration::from_millis(500));
                                            }
                                        } else {
                                            rx_error_delta = rx_error_delta.saturating_add(1);
                                        }
                                    }
                                }
                            }
                            Ok(LinkEvent::Data { .. }) => {
                                rejected_delta = rejected_delta.saturating_add(1);
                            }
                            Err(_error) => {
                                rx_error_delta = rx_error_delta.saturating_add(1);
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_error) => {
                        rx_error_delta = rx_error_delta.saturating_add(1);
                        break;
                    }
                }
            }
        }
        if radio_enabled {
            let raw_frames = {
                let guard = services.lock().unwrap_or_else(|poison| poison.into_inner());
                guard.transport_take_radio_frames(64)
            };
            for raw in raw_frames {
                if raw.starts_with(MESH_RADIO_MAGIC) {
                    let dispatch = mesh
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .ingest_radio_frame(&raw, now_ms);
                    match dispatch {
                        Ok(dispatch) => {
                            mesh_received_delta = mesh_received_delta.saturating_add(1);
                            for delivered in dispatch.delivered {
                                if delivered.kind == PacketKind::Announce {
                                    let identity = mesh_link_identity
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner())
                                        .clone();
                                    if let Some(identity) = identity {
                                        let chunks = {
                                            let mut links = mesh_links
                                                .lock()
                                                .unwrap_or_else(|poison| poison.into_inner());
                                            if links.has_session(delivered.source)
                                                || links.has_pending_handshake(delivered.source)
                                            {
                                                None
                                            } else {
                                                links.initiate(&identity, delivered.source).ok()
                                            }
                                        };
                                        if let Some(chunks) = chunks {
                                            let mut mesh_guard = mesh
                                                .lock()
                                                .unwrap_or_else(|poison| poison.into_inner());
                                            for chunk in chunks {
                                                if mesh_guard
                                                    .originate_link(delivered.source, chunk, now_ms)
                                                    .is_err()
                                                {
                                                    let _ignored = mesh_guard
                                                        .originate_path_request(delivered.source);
                                                    tx_error_delta =
                                                        tx_error_delta.saturating_add(1);
                                                }
                                            }
                                        }
                                    }
                                }
                                if delivered.kind == PacketKind::Link
                                    && delivered.payload.first().copied()
                                        == Some(LINK_PROTOCOL_VERSION)
                                {
                                    let identity = mesh_link_identity
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner())
                                        .clone();
                                    if let Some(identity) = identity {
                                        let event = mesh_links
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner())
                                            .handle_inbound(
                                                delivered.source,
                                                &delivered.payload,
                                                &identity,
                                            );
                                        match event {
                                            Ok(LinkEvent::HandshakeReply { remote, chunks }) => {
                                                let mut mesh_guard = mesh
                                                    .lock()
                                                    .unwrap_or_else(|poison| poison.into_inner());
                                                for chunk in chunks {
                                                    if mesh_guard
                                                        .originate_link(remote, chunk, now_ms)
                                                        .is_err()
                                                    {
                                                        let _ignored = mesh_guard
                                                            .originate_path_request(remote);
                                                        tx_error_delta =
                                                            tx_error_delta.saturating_add(1);
                                                    }
                                                }
                                            }
                                            Ok(
                                                LinkEvent::HandshakePending { .. }
                                                | LinkEvent::Established { .. },
                                            ) => {}
                                            Ok(LinkEvent::Data { remote, .. })
                                                if contacts
                                                    .lock()
                                                    .unwrap_or_else(|poison| poison.into_inner())
                                                    .is_blocked(&remote.to_string()) =>
                                            {
                                                rejected_delta = rejected_delta.saturating_add(1);
                                            }
                                            Ok(LinkEvent::Data { remote, payload }) => {
                                                // Decrypted link data is bound to an
                                                // authenticated session for `remote`.
                                                if inbound_frames.len() < MAX_INBOUND_BATCH
                                                    && let Ok(frame) = decode_frame_wire(&payload)
                                                {
                                                    rx_delta = rx_delta.saturating_add(1);
                                                    inbound_frames.push((remote, frame));
                                                } else if let Ok(resource_frame) =
                                                    ResourceFrame::decode(&payload)
                                                    && let Err(_error) = resources
                                                        .lock()
                                                        .unwrap_or_else(|poison| {
                                                            poison.into_inner()
                                                        })
                                                        .handle_frame(remote, resource_frame)
                                                {
                                                    rx_error_delta =
                                                        rx_error_delta.saturating_add(1);
                                                }
                                            }
                                            Err(_) => {
                                                rx_error_delta = rx_error_delta.saturating_add(1);
                                            }
                                        }
                                    }
                                    continue;
                                }
                                if delivered.kind == PacketKind::Link {
                                    // Unsealed/raw Link payloads carry no
                                    // authenticated session identity and must
                                    // never reach the resource runtime.
                                    rejected_delta = rejected_delta.saturating_add(1);
                                }
                            }
                            for transmission in dispatch.transmissions {
                                if transmission.interface != InterfaceId(1) {
                                    continue;
                                }
                                let sent = {
                                    let mut guard = services
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard
                                        .transport_send_radio_frame(&transmission.bytes, now_ms)
                                        .is_ok()
                                };
                                if sent {
                                    mesh_sent_delta = mesh_sent_delta.saturating_add(1);
                                } else {
                                    tx_error_delta = tx_error_delta.saturating_add(1);
                                }
                            }
                        }
                        Err(_error) => rx_error_delta = rx_error_delta.saturating_add(1),
                    }
                    continue;
                }
                if !bridge_radio {
                    continue;
                }
                match decode_frame_wire(&raw) {
                    Ok(_frame) => {
                        // Raw bridged radio frames do not carry an authenticated
                        // mesh link identity, so they must never reach messaging
                        // inbox delivery, relay, or learned peer state.
                        rejected_delta = rejected_delta.saturating_add(1);
                    }
                    Err(_error) => rx_error_delta = rx_error_delta.saturating_add(1),
                }
            }
        }
        let mut ingested = 0_u64;
        let mut received = 0_u64;
        let mut relayed = 0_u64;
        for batch in inbound_frames.chunk_by(|left, right| left.0 == right.0) {
            let Some((sender, _)) = batch.first() else {
                continue;
            };
            let frames: Vec<MessageFrame> = batch.iter().map(|(_, frame)| frame.clone()).collect();
            let response = {
                let mut guard = services.lock().unwrap_or_else(|poison| poison.into_inner());
                guard
                    .ingest_authenticated_frames(&sender.to_string(), &frames, now_ms)
                    .ok()
            };
            if let Some(response) = response {
                ingested = ingested.saturating_add(u64::from(response.accepted));
                received = received.saturating_add(u64::from(response.received));
                relayed = relayed.saturating_add(u64::from(response.relayed));
                rejected_delta = rejected_delta.saturating_add(u64::from(response.rejected));
            } else {
                rx_error_delta = rx_error_delta.saturating_add(1);
            }
        }
        {
            let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.tx_frames = guard.tx_frames.saturating_add(tx_delta);
            guard.rx_frames = guard.rx_frames.saturating_add(rx_delta);
            guard.tx_errors = guard.tx_errors.saturating_add(tx_error_delta);
            guard.rx_errors = guard.rx_errors.saturating_add(rx_error_delta);
            guard.rejected_frames = guard.rejected_frames.saturating_add(rejected_delta);
            guard.ingested_frames = guard.ingested_frames.saturating_add(ingested);
            guard.received_messages = guard.received_messages.saturating_add(received);
            guard.relayed_messages = guard.relayed_messages.saturating_add(relayed);
            guard.mesh_rx_frames = guard.mesh_rx_frames.saturating_add(mesh_received_delta);
            guard.mesh_tx_frames = guard.mesh_tx_frames.saturating_add(mesh_sent_delta);
        }
        let limits = *contribution
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let extra = limits.throttle_delay(tx_bytes, rx_bytes, poll_interval);
        let wait = if extra > poll_interval {
            poll_interval.saturating_add(extra)
        } else if active_until.is_some_and(|until| Instant::now() < until) {
            poll_interval.min(ACTIVE_POLL)
        } else {
            poll_interval
        };
        wakeup.wait_timeout(wait);
    }
    workflow_port.publish(BTreeMap::new(), Vec::new());
}

/// Parses a 32-hex-character mesh endpoint identifier.
fn parse_endpoint_id(value: &str) -> Result<EndpointId, DaemonError> {
    if value.len() != 32 {
        return Err(DaemonError::InvalidConfig(String::from(
            "messaging.udp_peer_ids entries must be 32 hex characters",
        )));
    }
    let mut bytes = [0_u8; 16];
    for (index, chunk) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let pair = core::str::from_utf8(chunk.as_slice()).map_err(|_| {
            DaemonError::InvalidConfig(String::from("messaging.udp_peer_ids entries must be hex"))
        })?;
        let byte = u8::from_str_radix(pair, 16).map_err(|_| {
            DaemonError::InvalidConfig(String::from("messaging.udp_peer_ids entries must be hex"))
        })?;
        if let Some(slot) = bytes.get_mut(index) {
            *slot = byte;
        } else {
            return Err(DaemonError::InvalidConfig(String::from(
                "messaging.udp_peer_ids entry length overflow",
            )));
        }
    }
    Ok(EndpointId::from_bytes(bytes))
}

/// Binds a reusable UDP socket for LAN discovery broadcasts.
fn bind_discovery_socket() -> Option<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    socket.set_reuse_address(true).ok()?;
    #[cfg(unix)]
    socket.set_reuse_port(true).ok()?;
    socket.set_nonblocking(true).ok()?;
    let address = SocketAddr::from(([0, 0, 0, 0], DISCOVERY_PORT));
    socket.bind(&address.into()).ok()?;
    let discovery: UdpSocket = socket.into();
    let _broadcast = discovery.set_broadcast(true);
    let _loopback = discovery.set_multicast_loop_v4(true);
    let _joined = discovery.join_multicast_v4(&DISCOVERY_GROUP, &Ipv4Addr::UNSPECIFIED);
    Some(discovery)
}

/// Derives the privacy-preserving discovery tag for a local peer identifier.
fn discovery_peer_tag(peer_id: &str) -> Result<[u8; 48], DaemonError> {
    if peer_id.is_empty() || peer_id.len() > MAX_DISCOVERY_ID_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "messaging discovery identity is invalid",
        )));
    }
    let mut material = Vec::with_capacity(35_usize.saturating_add(peer_id.len()));
    material.extend_from_slice(b"quantlinks.discovery.peer.v1\n");
    material.extend_from_slice(peer_id.as_bytes());
    net_crypto::hash::sha384(&material)
        .map_err(|_| DaemonError::Operation(String::from("discovery peer tag hash failed")))
}

/// Encodes one UDP LAN discovery announcement.
fn encode_discovery_announce(
    endpoint: EndpointId,
    udp_port: u16,
    peer_id: &str,
) -> Result<Vec<u8>, DaemonError> {
    let tag = discovery_peer_tag(peer_id)?;
    let mut out = Vec::with_capacity(4 + 1 + 16 + 2 + tag.len());
    out.extend_from_slice(DISCOVERY_MAGIC);
    out.push(DISCOVERY_VERSION);
    out.extend_from_slice(endpoint.as_bytes());
    out.extend_from_slice(&udp_port.to_be_bytes());
    out.extend_from_slice(&tag);
    Ok(out)
}

/// Decodes one UDP LAN discovery announcement.
fn decode_discovery_announce(bytes: &[u8]) -> Option<(EndpointId, u16, [u8; 48])> {
    if bytes.len() != 4 + 1 + 16 + 2 + 48 || bytes.get(..4)? != DISCOVERY_MAGIC {
        return None;
    }
    if bytes.get(4).copied()? != DISCOVERY_VERSION {
        return None;
    }
    let endpoint_bytes: [u8; 16] = bytes.get(5..21)?.try_into().ok()?;
    let endpoint = EndpointId::from_bytes(endpoint_bytes);
    let port = u16::from_be_bytes([*bytes.get(21)?, *bytes.get(22)?]);
    let tag: [u8; 48] = bytes.get(23..71)?.try_into().ok()?;
    Some((endpoint, port, tag))
}

/// Returns whether a joined discovery tag matches a local contact.
fn contact_matches_peer(
    contacts: &Arc<Mutex<ContactStore>>,
    tag: &[u8; 48],
    endpoint: &EndpointId,
) -> bool {
    let endpoint_hex = endpoint.to_string();
    let guard = contacts.lock().unwrap_or_else(|poison| poison.into_inner());
    if guard.is_blocked(&endpoint_hex) {
        return false;
    }
    guard.contacts().iter().any(|contact| {
        if contact.blocked {
            return false;
        }
        // A bound contact matches only its endpoint. Name matching remains
        // for legacy contacts that have no endpoint.
        if let Some(identity) = contact.identity() {
            return identity == endpoint_hex;
        }
        let peer_tag = discovery_peer_tag(&contact.peer).ok();
        let claimed_tag = if contact.claimed_name.is_empty() {
            None
        } else {
            discovery_peer_tag(&contact.claimed_name).ok()
        };
        peer_tag.as_ref() == Some(tag) || claimed_tag.as_ref() == Some(tag)
    })
}

/// Adds or updates one discovered peer while keeping the bounded peer set.
fn upsert_discovered_peer(peers: &mut Vec<UdpPeer>, candidate: UdpPeer) {
    if let Some(existing) = peers
        .iter_mut()
        .find(|peer| peer.endpoint == candidate.endpoint && peer.addr == candidate.addr)
    {
        existing.can_initiate |= candidate.can_initiate;
        return;
    }
    if let Some(existing) = peers
        .iter_mut()
        .find(|peer| peer.endpoint == candidate.endpoint && !peer.configured)
    {
        existing.addr = candidate.addr;
        existing.can_initiate |= candidate.can_initiate;
        return;
    }
    if peers.iter().any(|peer| peer.endpoint == candidate.endpoint) {
        return;
    }
    if peers.len() >= MAX_DISCOVERED_PEERS {
        return;
    }
    peers.push(candidate);
}

/// Encodes one messaging frame into the compact binary UDP/radio wire format.
///
/// # Errors
///
/// Returns an invalid-config error for unknown envelopes, oversized endpoint
/// identifiers, or oversized payloads.
pub fn encode_frame_wire(frame: &MessageFrame) -> Result<Vec<u8>, DaemonError> {
    let envelope = match frame.envelope.as_str() {
        "e0" => 0_u8,
        "e1" => 1_u8,
        "e2" => 2_u8,
        "e3" => 3_u8,
        other => {
            return Err(DaemonError::InvalidConfig(format!(
                "unsupported frame envelope {other}"
            )));
        }
    };
    if frame.bytes.len() > MAX_FRAME_WIRE_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "frame payload exceeds wire limit",
        )));
    }
    let mut out = Vec::with_capacity(frame.bytes.len().saturating_add(32));
    out.extend_from_slice(FRAME_WIRE_MAGIC);
    out.push(FRAME_WIRE_VERSION);
    out.push(envelope);
    put_wire_string(&mut out, &frame.message_id)?;
    put_wire_string(&mut out, &frame.source)?;
    put_wire_string(&mut out, &frame.destination)?;
    put_u32(
        &mut out,
        u32::try_from(frame.bytes.len()).map_err(|_| {
            DaemonError::InvalidConfig(String::from("frame payload length overflow"))
        })?,
    );
    out.extend_from_slice(&frame.bytes);
    Ok(out)
}

/// Decodes one compact binary messaging frame from UDP/radio wire bytes.
///
/// # Errors
///
/// Returns an invalid-config error for malformed, truncated, or oversized wire
/// frames.
pub fn decode_frame_wire(bytes: &[u8]) -> Result<MessageFrame, DaemonError> {
    if bytes.len() > MAX_FRAME_WIRE_BYTES.saturating_add(1_024) {
        return Err(DaemonError::InvalidConfig(String::from(
            "wire frame exceeds limit",
        )));
    }
    let mut cursor = 0_usize;
    let magic = take_slice(bytes, &mut cursor, 4)?;
    if magic != FRAME_WIRE_MAGIC {
        return Err(DaemonError::InvalidConfig(String::from(
            "invalid frame wire magic",
        )));
    }
    let version = take_u8(bytes, &mut cursor)?;
    if version != FRAME_WIRE_VERSION {
        return Err(DaemonError::InvalidConfig(String::from(
            "unsupported frame wire version",
        )));
    }
    let envelope = match take_u8(bytes, &mut cursor)? {
        0 => "e0",
        1 => "e1",
        2 => "e2",
        3 => "e3",
        _ => {
            return Err(DaemonError::InvalidConfig(String::from(
                "invalid frame wire envelope",
            )));
        }
    };
    let message_id = take_wire_string(bytes, &mut cursor)?;
    let source = take_wire_string(bytes, &mut cursor)?;
    let destination = take_wire_string(bytes, &mut cursor)?;
    let payload_len = usize::try_from(take_u32(bytes, &mut cursor)?)
        .map_err(|_| DaemonError::InvalidConfig(String::from("payload length overflow")))?;
    if payload_len > MAX_FRAME_WIRE_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "frame payload exceeds limit",
        )));
    }
    let payload = take_slice(bytes, &mut cursor, payload_len)?.to_vec();
    if cursor != bytes.len() {
        return Err(DaemonError::InvalidConfig(String::from(
            "trailing frame wire bytes",
        )));
    }
    Ok(MessageFrame {
        message_id,
        source,
        destination,
        envelope: envelope.to_string(),
        bytes: payload,
    })
}

/// Appends a bounded length-prefixed UTF-8 string.
fn put_wire_string(out: &mut Vec<u8>, value: &str) -> Result<(), DaemonError> {
    if value.len() > MAX_WIRE_ID_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "wire identifier exceeds limit",
        )));
    }
    let length = u16::try_from(value.len())
        .map_err(|_| DaemonError::InvalidConfig(String::from("identifier length overflow")))?;
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

/// Appends a big-endian u32.
fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Reads a bounds-checked slice and advances the cursor.
fn take_slice<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    length: usize,
) -> Result<&'a [u8], DaemonError> {
    let end = cursor
        .checked_add(length)
        .ok_or_else(|| DaemonError::InvalidConfig(String::from("wire cursor overflow")))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or_else(|| DaemonError::InvalidConfig(String::from("truncated wire frame")))?;
    *cursor = end;
    Ok(slice)
}

/// Reads a bounds-checked u8.
fn take_u8(bytes: &[u8], cursor: &mut usize) -> Result<u8, DaemonError> {
    take_slice(bytes, cursor, 1)?
        .first()
        .copied()
        .ok_or_else(|| DaemonError::InvalidConfig(String::from("truncated wire frame")))
}

/// Reads a bounds-checked big-endian u16.
fn take_u16(bytes: &[u8], cursor: &mut usize) -> Result<u16, DaemonError> {
    let slice: [u8; 2] = take_slice(bytes, cursor, 2)?
        .try_into()
        .map_err(|_| DaemonError::InvalidConfig(String::from("truncated wire frame")))?;
    Ok(u16::from_be_bytes(slice))
}

/// Reads a bounds-checked big-endian u32.
fn take_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32, DaemonError> {
    let slice: [u8; 4] = take_slice(bytes, cursor, 4)?
        .try_into()
        .map_err(|_| DaemonError::InvalidConfig(String::from("truncated wire frame")))?;
    Ok(u32::from_be_bytes(slice))
}

/// Reads a bounded length-prefixed UTF-8 string.
fn take_wire_string(bytes: &[u8], cursor: &mut usize) -> Result<String, DaemonError> {
    let length = usize::from(take_u16(bytes, cursor)?);
    if length > MAX_WIRE_ID_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "wire identifier exceeds limit",
        )));
    }
    let slice = take_slice(bytes, cursor, length)?;
    String::from_utf8(slice.to_vec())
        .map_err(|_| DaemonError::InvalidConfig(String::from("wire identifier is not UTF-8")))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::missing_docs_in_private_items,
        reason = "frame wire codec unit tests assert deterministic roundtrip and rejection fixtures"
    )]

    use alloc::vec;

    use net_crypto::identity_from_seed;
    use net_mesh::EndpointId;
    use net_resource::ResourceSender;

    use crate::mesh_link::MeshLinkRuntime;

    use super::*;

    #[test]
    fn outbound_transport_gating_keeps_other_paths_and_messages_safe() {
        assert!(!outbound_transport_ready(false, false, false));
        assert!(!outbound_transport_ready(true, false, false));
        assert!(!outbound_transport_ready(false, true, false));
        assert!(outbound_transport_ready(true, true, false));
        assert!(outbound_transport_ready(false, false, true));
    }

    #[test]
    fn frame_wire_roundtrips_and_rejects_malformed_frames() {
        let frame = MessageFrame {
            message_id: String::from("abcd"),
            source: String::from("moon"),
            destination: String::from("desktop"),
            envelope: String::from("e0"),
            bytes: vec![1, 2, 3, 4, 5],
        };
        let encoded = encode_frame_wire(&frame).unwrap();
        let decoded = decode_frame_wire(&encoded).unwrap();
        assert_eq!(decoded, frame);
        assert!(decode_frame_wire(b"bad").is_err());
        assert!(decode_frame_wire(&encoded[..encoded.len() - 1]).is_err());
        let mut trailing = encoded;
        trailing.push(0);
        assert!(decode_frame_wire(&trailing).is_err());
        let bad_envelope = MessageFrame {
            envelope: String::from("e9"),
            ..frame
        };
        assert!(encode_frame_wire(&bad_envelope).is_err());
    }

    #[test]
    fn discovery_announcements_roundtrip_and_gate_initiation_on_contacts() {
        let peer_key = identity_from_seed(&[71_u8; 32]).unwrap();
        let endpoint = EndpointId::from_public_key(peer_key.public_key().as_bytes()).unwrap();
        let encoded = encode_discovery_announce(endpoint, 9_443, "peer-b").unwrap();
        let (decoded_endpoint, port, tag) = decode_discovery_announce(&encoded).unwrap();
        assert_eq!(decoded_endpoint, endpoint);
        assert_eq!(port, 9_443);
        assert_eq!(tag, discovery_peer_tag("peer-b").unwrap());
        assert!(decode_discovery_announce(b"bad").is_none());
        assert!(decode_discovery_announce(&encoded[..encoded.len() - 1]).is_none());

        let contacts = Arc::new(Mutex::new(ContactStore::default()));
        assert!(!contact_matches_peer(&contacts, &tag, &endpoint));
        {
            let mut guard = contacts.lock().unwrap();
            let _added = guard.upsert("peer-b", "B", "", 1).unwrap();
        }
        assert!(contact_matches_peer(&contacts, &tag, &endpoint));
        assert!(!contact_matches_peer(
            &contacts,
            &discovery_peer_tag("other-peer").unwrap(),
            &endpoint
        ));
        {
            let mut guard = contacts.lock().unwrap();
            let _added = guard.upsert("wrong-name", "B", "", 2).unwrap();
            guard
                .set_endpoint("wrong-name", &endpoint.to_string())
                .unwrap();
        }
        assert!(contact_matches_peer(&contacts, &tag, &endpoint));
        {
            let mut guard = contacts.lock().unwrap();
            guard.set_blocked("peer-b", true).unwrap();
            guard.set_blocked("wrong-name", true).unwrap();
        }
        assert!(!contact_matches_peer(&contacts, &tag, &endpoint));

        let mut peers = vec![UdpPeer {
            addr: "127.0.0.1:9001".parse().unwrap(),
            endpoint,
            can_initiate: false,
            configured: false,
        }];
        upsert_discovered_peer(
            &mut peers,
            UdpPeer {
                addr: "127.0.0.1:9002".parse().unwrap(),
                endpoint,
                can_initiate: true,
                configured: false,
            },
        );
        assert!(peers[0].can_initiate);
        assert_eq!(peers[0].addr.port(), 9002);
        assert_eq!(peers.len(), 1);
    }

    #[test]
    fn resource_frames_use_authenticated_mesh_link_session_payload() {
        let sender = ResourceSender::new(vec![7_u8; 600], 128).unwrap();
        let offer = sender.offer_frame().unwrap();
        let encoded = offer.encode().unwrap();
        assert_ne!(encoded.first().copied(), Some(LINK_PROTOCOL_VERSION));
        assert!(ResourceFrame::decode(&encoded).is_ok());

        let alice_id = identity_from_seed(&[61_u8; 32]).unwrap();
        let bob_id = identity_from_seed(&[62_u8; 32]).unwrap();
        let alice_ep = EndpointId::from_public_key(alice_id.public_key().as_bytes()).unwrap();
        let bob_ep = EndpointId::from_public_key(bob_id.public_key().as_bytes()).unwrap();
        let mut alice = MeshLinkRuntime::new();
        let mut bob = MeshLinkRuntime::new();
        for chunk in alice.initiate(&alice_id, bob_ep).unwrap() {
            if let LinkEvent::HandshakeReply { chunks, .. } =
                bob.handle_inbound(alice_ep, &chunk, &bob_id).unwrap()
            {
                for reply in chunks {
                    let _event = alice.handle_inbound(bob_ep, &reply, &alice_id).unwrap();
                }
            }
        }
        assert!(bob.has_session(alice_ep));
        let sealed = alice.seal(bob_ep, &encoded).unwrap();
        assert_eq!(sealed.first().copied(), Some(LINK_PROTOCOL_VERSION));
        let event = bob.handle_inbound(alice_ep, &sealed, &bob_id).unwrap();
        let LinkEvent::Data { remote, payload } = event else {
            panic!("sealed resource frame did not decrypt as link data");
        };
        assert_eq!(remote, alice_ep);
        let decoded = ResourceFrame::decode(&payload).unwrap();
        let mut resources = ResourceRuntime::open(None).unwrap();
        resources.handle_frame(remote, decoded).unwrap();
        assert_eq!(resources.statuses().len(), 1);
    }
}
