// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon fast-path session status and TUN datagram pump.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::too_many_arguments,
    clippy::missing_fields_in_debug,
    clippy::needless_pass_by_value,
    clippy::indexing_slicing,
    clippy::shadow_unrelated,
    clippy::assert_is_empty,
    clippy::disallowed_methods,
    reason = "fast-path runtime tracks bounded session counters, copies datagrams between QUIC and TUN, and uses a bounded wall-clock UDP probe deadline"
)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::net::UdpSocket;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use net_fastpath::{
    AuthHandshake, DEFAULT_RENDEZVOUS_TTL_MS, FastPathPath, FastPathTunBridge, FastPathTunStats,
    RendezvousExchange, SessionId, choose_fast_path, sanitize_candidates,
};
use net_transport_io::LiveConnection;
use net_vpn::{TunDevice, VpnError};

use crate::error::DaemonError;

/// Maximum simultaneous fast-path sessions tracked by the daemon.
pub const MAX_FASTPATH_SESSIONS: usize = 32;
/// Minimum accepted TUN MTU.
const MIN_TUN_MTU: usize = 576;

/// API/UI status for one fast-path session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathSessionStatus {
    /// Session identifier in lowercase hex.
    pub session_id: String,
    /// Selected path (`direct`, `relay`, or `unavailable`).
    pub path: String,
    /// Remote socket address label.
    pub remote: String,
    /// Authenticated peer ML-DSA-87 public key in lowercase hex (bounded).
    pub peer_key_prefix: String,
    /// Whether a TUN device is attached.
    pub tun_attached: bool,
    /// TUN MTU when attached.
    pub tun_mtu: usize,
    /// Datagrams read from TUN and handed to QUIC.
    pub datagrams_to_quic: u64,
    /// Datagrams received from QUIC and written to TUN.
    pub datagrams_from_quic: u64,
}

struct SessionState {
    session_bytes: [u8; 16],
    path: FastPathPath,
    remote: SocketAddr,
    peer_key_prefix: String,
    tun_attached: bool,
    mtu: usize,
    to_quic: u64,
    from_quic: u64,
    stop: Arc<AtomicBool>,
}

/// Owns one TUN device for a fast-path session outside the shared daemon
/// state lock. Callers move one packet at a time between this pump and QUIC.
pub struct FastPathTunPump {
    session_id: String,
    mtu: usize,
    tun: Box<dyn TunDevice>,
}

impl fmt::Debug for FastPathTunPump {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FastPathTunPump")
            .field("session_id", &self.session_id)
            .field("mtu", &self.mtu)
            .finish()
    }
}

impl FastPathTunPump {
    /// Creates a TUN pump after validating the minimum MTU.
    pub fn new(session_id: &str, tun: Box<dyn TunDevice>) -> Result<Self, DaemonError> {
        let mtu = tun.mtu();
        if mtu < MIN_TUN_MTU {
            return Err(DaemonError::Operation(String::from(
                "TUN MTU below fast-path minimum",
            )));
        }
        Ok(Self {
            session_id: session_id.to_string(),
            mtu,
            tun,
        })
    }

    /// Returns the session identifier.
    #[must_use]
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Returns the TUN MTU.
    #[must_use]
    pub const fn mtu(&self) -> usize {
        self.mtu
    }

    /// Reads one IP packet from TUN for transmission as a QUIC datagram.
    pub fn read_datagram(&mut self) -> Result<Vec<u8>, DaemonError> {
        let mut buffer = alloc::vec![0_u8; self.mtu];
        let len = self.tun.read_packet(&mut buffer).map_err(vpn_error)?;
        buffer.truncate(len);
        Ok(buffer)
    }

    /// Writes one QUIC datagram packet into TUN.
    pub fn write_datagram(&mut self, packet: &[u8]) -> Result<usize, DaemonError> {
        if packet.len() > self.mtu {
            return Err(DaemonError::Operation(String::from(
                "QUIC datagram exceeds TUN MTU",
            )));
        }
        self.tun.write_packet(packet).map_err(vpn_error)
    }

    /// Closes the TUN device.
    pub fn close(mut self) -> Result<(), DaemonError> {
        self.tun.close().map_err(vpn_error)
    }
}

/// Daemon fast-path runtime holding session path status and optional TUN pumps.
pub struct FastPathRuntime {
    sessions: BTreeMap<String, SessionState>,
    exchanges: BTreeMap<[u8; 16], RendezvousExchange>,
    suspended: bool,
}

impl fmt::Debug for FastPathRuntime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FastPathRuntime")
            .field("sessions", &self.sessions.len())
            .finish()
    }
}

impl Default for FastPathRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl FastPathRuntime {
    /// Creates an empty fast-path runtime.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sessions: BTreeMap::new(),
            exchanges: BTreeMap::new(),
            suspended: false,
        }
    }

    /// Refuses new sessions while the tunnel workload is stopped.
    pub(crate) fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
        if suspended {
            let _cleared = self.clear_all();
        }
    }

    fn require_running(&self) -> Result<(), DaemonError> {
        if self.suspended {
            return Err(crate::workloads::gating::stopped_error(
                crate::workloads::WORKLOAD_TUN_VPN,
            ));
        }
        Ok(())
    }

    /// Registers an authenticated session and selects its direct or relayed
    /// path.
    pub fn register_authenticated_session(
        &mut self,
        handshake: &AuthHandshake,
        remote: SocketAddr,
        direct_confirmed: bool,
        relay_available: bool,
    ) -> Result<String, DaemonError> {
        self.require_running()?;
        if self.sessions.len() >= MAX_FASTPATH_SESSIONS {
            return Err(DaemonError::Operation(String::from(
                "fast-path session limit reached",
            )));
        }
        let session_id = hex(handshake.session.as_slice());
        if self.sessions.contains_key(&session_id) {
            return Err(DaemonError::Operation(String::from(
                "duplicate fast-path session id",
            )));
        }
        let peer_prefix = hex(handshake
            .peer_public_key
            .get(..16)
            .unwrap_or(&handshake.peer_public_key));
        let path = choose_fast_path(direct_confirmed, relay_available);
        let _previous = self.sessions.insert(
            session_id.clone(),
            SessionState {
                session_bytes: handshake.session,
                path,
                remote,
                peer_key_prefix: peer_prefix,
                tun_attached: false,
                mtu: 0,
                to_quic: 0,
                from_quic: 0,
                stop: Arc::new(AtomicBool::new(false)),
            },
        );
        Ok(session_id)
    }

    /// Starts a bounded direct-versus-relay rendezvous exchange for `session`.
    pub fn begin_rendezvous(
        &mut self,
        session: [u8; 16],
        local_candidates: Vec<SocketAddr>,
        relay: Option<SocketAddr>,
    ) -> Result<net_fastpath::RendezvousMessage, DaemonError> {
        self.require_running()?;
        let now_ms = now_ms();
        self.prune_expired_exchanges(now_ms);
        if self.exchanges.len() >= MAX_FASTPATH_SESSIONS {
            return Err(DaemonError::Operation(String::from(
                "fast-path rendezvous limit reached",
            )));
        }
        let exchange = RendezvousExchange::new_with_expiry(
            session,
            local_candidates,
            relay,
            now_ms,
            DEFAULT_RENDEZVOUS_TTL_MS,
        )
        .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let offer = exchange
            .offer()
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let _previous = self.exchanges.insert(session, exchange);
        Ok(offer)
    }

    /// Applies one encoded rendezvous message to a pending exchange.
    pub fn handle_rendezvous(
        &mut self,
        session: [u8; 16],
        message_bytes: &[u8],
    ) -> Result<FastPathPath, DaemonError> {
        self.handle_rendezvous_with_policy(session, message_bytes, true)
    }

    /// Applies one encoded rendezvous message with a loopback policy for
    /// peer-supplied addresses.
    pub fn handle_rendezvous_with_policy(
        &mut self,
        session: [u8; 16],
        message_bytes: &[u8],
        allow_loopback: bool,
    ) -> Result<FastPathPath, DaemonError> {
        let now_ms = now_ms();
        self.prune_expired_exchanges(now_ms);
        let message = net_fastpath::RendezvousMessage::decode(message_bytes)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let exchange = self.exchanges.get_mut(&session).ok_or_else(|| {
            DaemonError::Operation(String::from("unknown fast-path rendezvous session"))
        })?;
        exchange
            .handle_at(&message, now_ms, allow_loopback)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Confirms a direct candidate for a pending rendezvous exchange.
    pub fn confirm_rendezvous_direct(
        &mut self,
        session: [u8; 16],
        candidate: SocketAddr,
    ) -> Result<bool, DaemonError> {
        let now_ms = now_ms();
        self.prune_expired_exchanges(now_ms);
        let exchange = self.exchanges.get_mut(&session).ok_or_else(|| {
            DaemonError::Operation(String::from("unknown fast-path rendezvous session"))
        })?;
        Ok(exchange.confirm_direct(candidate))
    }

    /// Drops expired rendezvous exchanges so stale candidate lists cannot be
    /// probed or confirmed later.
    fn prune_expired_exchanges(&mut self, now_ms: u64) {
        self.exchanges
            .retain(|_, exchange| !exchange.expire_if_due(now_ms));
    }

    /// Returns the selected path for a pending rendezvous exchange.
    pub fn rendezvous_path(&self, session: [u8; 16]) -> Option<FastPathPath> {
        self.exchanges
            .get(&session)
            .map(RendezvousExchange::selected_path)
    }

    /// Returns the peer candidates learned for a pending rendezvous exchange.
    #[must_use]
    pub fn rendezvous_peer_candidates(&self, session: [u8; 16]) -> Vec<SocketAddr> {
        self.exchanges
            .get(&session)
            .map_or_default(|exchange| exchange.peer_candidates.clone())
    }

    /// Returns a cloned pending rendezvous exchange for status inspection.
    #[must_use]
    pub fn rendezvous_exchange(&mut self, session: [u8; 16]) -> Option<RendezvousExchange> {
        self.prune_expired_exchanges(now_ms());
        self.exchanges.get(&session).cloned()
    }

    /// Drops a pending rendezvous exchange.
    pub fn remove_rendezvous(&mut self, session: [u8; 16]) -> bool {
        self.exchanges.remove(&session).is_some()
    }

    /// Registers an authenticated session using the selected path from a
    /// bounded rendezvous exchange (direct preferred, relay fallback).
    pub fn register_rendezvous_session(
        &mut self,
        handshake: &AuthHandshake,
        exchange: &RendezvousExchange,
        remote: SocketAddr,
    ) -> Result<String, DaemonError> {
        let selected = exchange.selected_path();
        self.register_authenticated_session(
            handshake,
            remote,
            selected == FastPathPath::Direct,
            selected == FastPathPath::Relay || exchange.relay_available,
        )
    }

    /// Updates the selected path for an existing session.
    pub fn update_path(
        &mut self,
        session_id: &str,
        direct_confirmed: bool,
        relay_available: bool,
    ) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        session.path = choose_fast_path(direct_confirmed, relay_available);
        Ok(())
    }

    /// Marks a TUN device as attached with its validated MTU and updates
    /// session status.
    pub fn attach_tun_status(&mut self, session_id: &str, mtu: usize) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        if session.tun_attached || mtu < MIN_TUN_MTU {
            return Err(DaemonError::Operation(String::from(
                "invalid fast-path TUN attachment",
            )));
        }
        session.tun_attached = true;
        session.mtu = mtu;
        Ok(())
    }

    /// Marks a TUN device as detached after a bridge loop exits.
    pub fn detach_tun_status(&mut self, session_id: &str) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        session.tun_attached = false;
        session.mtu = 0;
        Ok(())
    }

    /// Stores cumulative bridge counters for a session.
    pub fn set_bridge_stats(
        &mut self,
        session_id: &str,
        stats: FastPathTunStats,
    ) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        session.to_quic = stats.to_quic;
        session.from_quic = stats.from_quic;
        Ok(())
    }

    /// Requests cooperative shutdown of one mapped bridge loop.
    pub fn stop_session(&mut self, session_id: &str) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        session.stop.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Requests cooperative shutdown of every mapped bridge loop.
    pub fn stop_all(&mut self) -> usize {
        let mut stopped = 0_usize;
        for session in self.sessions.values() {
            session.stop.store(true, Ordering::Relaxed);
            stopped = stopped.saturating_add(1);
        }
        stopped
    }

    /// Records one datagram moved between TUN and QUIC for status accounting.
    pub fn record_datagram(&mut self, session_id: &str, to_quic: bool) -> Result<(), DaemonError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        if to_quic {
            session.to_quic = session.to_quic.saturating_add(1);
        } else {
            session.from_quic = session.from_quic.saturating_add(1);
        }
        Ok(())
    }

    /// Signals cooperative shutdown for every session and clears session and
    /// rendezvous state. Returns the number of sessions cleared.
    pub fn clear_all(&mut self) -> usize {
        let cleared = self.sessions.len();
        for session in self.sessions.values() {
            session.stop.store(true, Ordering::Relaxed);
        }
        self.sessions.clear();
        self.exchanges.clear();
        cleared
    }

    /// Removes a session and signals cooperative shutdown of any bridge loop.
    pub fn remove_session(&mut self, session_id: &str) -> bool {
        if let Some(session) = self.sessions.remove(session_id) {
            session.stop.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Returns bounded status rows for diagnostics/API/UI.
    #[must_use]
    pub fn statuses(&self) -> Vec<FastPathSessionStatus> {
        self.sessions
            .iter()
            .map(|(id, session)| FastPathSessionStatus {
                session_id: id.clone(),
                path: path_key(session.path).to_string(),
                remote: session.remote.to_string(),
                peer_key_prefix: session.peer_key_prefix.clone(),
                tun_attached: session.tun_attached,
                tun_mtu: session.mtu,
                datagrams_to_quic: session.to_quic,
                datagrams_from_quic: session.from_quic,
            })
            .collect()
    }
}

/// Runs one authenticated QUIC-to-TUN bridge against a registered session.
///
/// The bridge uses the session's cooperative stop flag (set by
/// [`FastPathRuntime::stop_session`], [`FastPathRuntime::stop_all`], or session
/// removal), updates session status counters on every round, detaches the TUN
/// marker on exit, and closes the TUN device even when the loop errors.
pub async fn run_fast_path_tun_bridge(
    runtime: Arc<Mutex<FastPathRuntime>>,
    session_id: &str,
    tun: Box<dyn TunDevice + Send>,
    connection: &LiveConnection,
    max_rounds: u64,
    poll_interval: Duration,
) -> Result<FastPathTunStats, DaemonError> {
    let (session_bytes, stop, base_to, base_from) = {
        let guard = runtime
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        let session = guard
            .sessions
            .get(session_id)
            .ok_or_else(|| DaemonError::Operation(String::from("unknown fast-path session")))?;
        (
            session.session_bytes,
            Arc::clone(&session.stop),
            session.to_quic,
            session.from_quic,
        )
    };
    let mut bridge = FastPathTunBridge::new(SessionId::from_bytes(session_bytes), tun)
        .map_err(|error| DaemonError::Operation(format!("fast-path TUN bridge: {error}")))?;
    let mtu = bridge.mtu();
    let attached = {
        let mut guard = runtime
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        guard.attach_tun_status(session_id, mtu)
    };
    if let Err(error) = attached {
        let _closed = bridge.close();
        return Err(error);
    }
    let callback_runtime = Arc::clone(&runtime);
    let result = bridge
        .run_until(connection, &stop, max_rounds, poll_interval, |stats| {
            record_bridge_stats(&callback_runtime, session_id, base_to, base_from, stats);
        })
        .await;
    let total = record_bridge_stats(&runtime, session_id, base_to, base_from, bridge.stats());
    if let Ok(mut guard) = runtime.lock() {
        let _unused = guard.detach_tun_status(session_id);
    }
    let close_result = bridge
        .close()
        .map_err(|error| DaemonError::Operation(format!("fast-path TUN bridge close: {error}")));
    match (result, close_result) {
        (Err(error), _) => Err(DaemonError::Operation(format!(
            "fast-path TUN bridge: {error}"
        ))),
        (Ok(_), Err(error)) => Err(error),
        (Ok(_), Ok(())) => Ok(total),
    }
}

fn record_bridge_stats(
    runtime: &Arc<Mutex<FastPathRuntime>>,
    session_id: &str,
    base_to: u64,
    base_from: u64,
    stats: FastPathTunStats,
) -> FastPathTunStats {
    let total = FastPathTunStats {
        to_quic: base_to.saturating_add(stats.to_quic),
        from_quic: base_from.saturating_add(stats.from_quic),
        oversized: stats.oversized,
    };
    if let Ok(mut guard) = runtime.lock() {
        let _unused = guard.set_bridge_stats(session_id, total);
    }
    total
}

/// Sends direct UDP probes to candidate peers and returns the first candidate
/// that echoes an authenticated-format probe before `timeout`.
///
/// The probe exchange only confirms bidirectional reachability; QUIC
/// authentication still runs on the resulting connection before any data is
/// accepted.
pub fn punch_udp_candidate(
    local_bind: SocketAddr,
    session: [u8; 16],
    candidates: &[SocketAddr],
    timeout: Duration,
) -> Result<Option<SocketAddr>, DaemonError> {
    let allow_loopback = local_bind.ip().is_loopback();
    let safe_candidates = sanitize_candidates(candidates, allow_loopback);
    if safe_candidates.is_empty() {
        return Ok(None);
    }
    let socket = UdpSocket::bind(local_bind).map_err(|error| {
        DaemonError::Operation(format!("fast-path UDP rendezvous bind failed: {error}"))
    })?;
    let _timeout = socket.set_read_timeout(Some(Duration::from_millis(50)));
    let mut probe = Vec::with_capacity(21);
    probe.extend_from_slice(b"QFPR");
    probe.push(1);
    probe.extend_from_slice(&session);
    for candidate in &safe_candidates {
        let _sent = socket.send_to(&probe, candidate);
    }
    let deadline = std::time::Instant::now() + timeout;
    let mut buffer = [0_u8; 64];
    while std::time::Instant::now() < deadline {
        match socket.recv_from(&mut buffer) {
            Ok((len, from)) => {
                let packet = buffer.get(..len).unwrap_or(&[]);
                if packet.len() == 21
                    && packet.get(..4) == Some(b"QFPR".as_slice())
                    && packet.get(5..21) == Some(session.as_slice())
                {
                    let flag = packet.get(4).copied().unwrap_or(0);
                    if flag == 1 {
                        return Ok(Some(from));
                    }
                    if flag == 0 {
                        let mut echo = packet.to_vec();
                        if let Some(slot) = echo.get_mut(4) {
                            *slot = 1;
                        }
                        let _sent = socket.send_to(&echo, from);
                        return Ok(Some(from));
                    }
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
    }
    Ok(None)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn vpn_error(error: VpnError) -> DaemonError {
    DaemonError::Operation(format!("fast-path TUN error: {error}"))
}

const fn path_key(path: FastPathPath) -> &'static str {
    match path {
        FastPathPath::Direct => "direct",
        FastPathPath::Relay => "relay",
        FastPathPath::Unavailable => "unavailable",
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        use core::fmt::Write as _;
        let _ignored = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "fast-path tests use fixed handshake fixtures and MockTun packets"
    )]

    use core::net::{IpAddr, Ipv4Addr};

    use net_fastpath::{AuthTranscript, SessionId};
    use net_vpn::MockTun;

    use super::*;

    fn handshake() -> AuthHandshake {
        let transcript = AuthTranscript {
            client_nonce: [1; 32],
            server_nonce: [2; 32],
            client_public_key: vec![3; 32],
            server_public_key: vec![4; 32],
        };
        AuthHandshake {
            session: [7; 16],
            peer_public_key: vec![9; 32],
            transcript,
        }
    }

    #[test]
    fn registers_path_status_and_pumps_packets_between_tun_and_quic() {
        let mut runtime = FastPathRuntime::new();
        let remote = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4444);
        let id = runtime
            .register_authenticated_session(&handshake(), remote, false, true)
            .unwrap();
        assert_eq!(id, hex(&[7; 16]));
        let rows = runtime.statuses();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, "relay");
        assert!(!rows[0].tun_attached);

        let mut tun = MockTun::new("utun-test", 1_400).unwrap();
        tun.inject_inbound(vec![0x45, 0, 1, 2]);
        let mut pump = FastPathTunPump::new(&id, Box::new(tun)).unwrap();
        runtime.attach_tun_status(&id, pump.mtu()).unwrap();
        runtime.update_path(&id, true, true).unwrap();
        let packet = pump.read_datagram().unwrap();
        assert_eq!(packet, vec![0x45, 0, 1, 2]);
        runtime.record_datagram(&id, true).unwrap();
        let written = pump.write_datagram(&[0x60, 0, 0, 1]).unwrap();
        assert_eq!(written, 4);
        runtime.record_datagram(&id, false).unwrap();
        let rows = runtime.statuses();
        assert_eq!(rows[0].path, "direct");
        assert!(rows[0].tun_attached);
        assert_eq!(rows[0].tun_mtu, 1_400);
        assert_eq!(rows[0].datagrams_to_quic, 1);
        assert_eq!(rows[0].datagrams_from_quic, 1);
        assert!(pump.write_datagram(&[0; 1_401]).is_err());
        pump.close().unwrap();
        assert!(runtime.remove_session(&id));
        assert!(runtime.statuses().is_empty());
    }

    #[test]
    fn session_stop_flags_stats_detach_and_removal() {
        let mut runtime = FastPathRuntime::new();
        let remote = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4444);
        let mut first = handshake();
        first.session = [1; 16];
        let second = handshake();
        let first_id = runtime
            .register_authenticated_session(&first, remote, true, false)
            .unwrap();
        let second_id = runtime
            .register_authenticated_session(&second, remote, false, true)
            .unwrap();
        runtime.attach_tun_status(&first_id, 1_400).unwrap();
        runtime
            .set_bridge_stats(
                &first_id,
                FastPathTunStats {
                    to_quic: 7,
                    from_quic: 9,
                    oversized: 2,
                },
            )
            .unwrap();
        let rows = runtime.statuses();
        let first_row = rows.iter().find(|row| row.session_id == first_id).unwrap();
        assert!(first_row.tun_attached);
        assert_eq!(first_row.datagrams_to_quic, 7);
        assert_eq!(first_row.datagrams_from_quic, 9);
        runtime.detach_tun_status(&first_id).unwrap();
        let rows = runtime.statuses();
        assert!(
            !rows
                .iter()
                .find(|row| row.session_id == first_id)
                .unwrap()
                .tun_attached
        );
        runtime.stop_session(&first_id).unwrap();
        assert!(runtime.stop_all() >= 2);
        assert!(runtime.remove_session(&first_id));
        assert!(!runtime.remove_session(&first_id));
        assert!(runtime.stop_session(&second_id).is_ok());
        assert!(runtime.stop_session("missing").is_err());
        assert!(runtime.update_path("missing", true, false).is_err());
    }

    #[allow(
        clippy::too_many_lines,
        reason = "end-to-end loopback QUIC bridge test sets up certs, server, client, and TUN fixture"
    )]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn bridge_loop_updates_session_status_and_closes_tun() {
        use net_crypto::identity_from_seed;
        use net_fastpath::{
            accept_authenticated, dial_authenticated, read_authenticated_datagram,
            send_authenticated_datagram,
        };
        use net_transport_io::{
            LiveEndpoint, build_client_config, build_server_config, root_store_from_certificates,
        };
        use net_transport_proto::{Plane, TransportTuning};
        use net_vpn::{TunPlatform, VpnError};
        use noq::rustls::pki_types::PrivatePkcs8KeyDer;

        struct TestTun {
            inbound: Arc<Mutex<Vec<Vec<u8>>>>,
            written: Arc<Mutex<Vec<Vec<u8>>>>,
            mtu: usize,
        }

        impl TunDevice for TestTun {
            fn name(&self) -> &'static str {
                "utun-daemon-test"
            }

            fn mtu(&self) -> usize {
                self.mtu
            }

            fn platform(&self) -> TunPlatform {
                TunPlatform::Mock
            }

            fn read_packet(&mut self, buf: &mut [u8]) -> Result<usize, VpnError> {
                let mut queue = self.inbound.lock().unwrap();
                if queue.is_empty() {
                    return Ok(0);
                }
                let packet = queue.remove(0);
                drop(queue);
                if packet.len() > buf.len() {
                    return Err(VpnError::FrameTooLarge);
                }
                buf[..packet.len()].copy_from_slice(&packet);
                Ok(packet.len())
            }

            fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError> {
                self.written.lock().unwrap().push(packet.to_vec());
                Ok(packet.len())
            }

            fn close(&mut self) -> Result<(), VpnError> {
                Ok(())
            }
        }

        let cert =
            rcgen::generate_simple_self_signed(vec![String::from("quantlinks.test")]).unwrap();
        let cert_der = cert.cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
        let server_config = build_server_config(
            vec![cert_der.clone()],
            key.into(),
            &[Plane::VpnDatagrams],
            &TransportTuning::default(),
        )
        .unwrap();
        let roots = root_store_from_certificates(&[cert_der]).unwrap();
        let client_config =
            build_client_config(roots, &[Plane::VpnDatagrams], &TransportTuning::default())
                .unwrap();
        let loopback = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let server = LiveEndpoint::server(loopback, server_config, &[Plane::VpnDatagrams]).unwrap();
        let client = LiveEndpoint::client(loopback, client_config, &[Plane::VpnDatagrams]).unwrap();
        let address = server.local_addr().unwrap();
        let server_identity = identity_from_seed(&[3_u8; 32]).unwrap();
        let client_identity = identity_from_seed(&[4_u8; 32]).unwrap();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
        let server_task = tokio::spawn(async move {
            let connection = server.accept().await.unwrap();
            let _auth = accept_authenticated(&connection, &server_identity)
                .await
                .unwrap();
            let datagram = read_authenticated_datagram(&connection).await.unwrap();
            send_authenticated_datagram(&connection, &datagram)
                .await
                .unwrap();
            let _signal = done_rx.await;
        });
        let (connection, handshake) =
            dial_authenticated(&client, address, "quantlinks.test", &client_identity)
                .await
                .unwrap();
        let runtime = Arc::new(Mutex::new(FastPathRuntime::new()));
        let session_id = runtime
            .lock()
            .unwrap()
            .register_authenticated_session(&handshake, address, true, false)
            .unwrap();
        let inbound = Arc::new(Mutex::new(vec![vec![0x45, 0, 0, 1, 2]]));
        let written = Arc::new(Mutex::new(Vec::new()));
        let tun = TestTun {
            inbound: Arc::clone(&inbound),
            written: Arc::clone(&written),
            mtu: 1_200,
        };
        let stats = run_fast_path_tun_bridge(
            Arc::clone(&runtime),
            &session_id,
            Box::new(tun),
            &connection,
            1,
            Duration::from_millis(50),
        )
        .await
        .unwrap();
        assert_eq!(stats.to_quic, 1);
        assert_eq!(stats.from_quic, 1);
        assert_eq!(
            written.lock().unwrap().as_slice(),
            &[vec![0x45, 0, 0, 1, 2]]
        );
        let rows = runtime.lock().unwrap().statuses();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].tun_attached);
        assert_eq!(rows[0].datagrams_to_quic, 1);
        assert_eq!(rows[0].datagrams_from_quic, 1);
        let _signal = done_tx.send(());
        server_task.await.unwrap();
    }

    #[test]
    fn expired_rendezvous_exchanges_are_pruned_before_use() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let mut runtime = FastPathRuntime::new();
        let offer = runtime
            .begin_rendezvous([5; 16], vec![local], None)
            .unwrap();
        let expired =
            RendezvousExchange::new_with_expiry([5; 16], vec![local], None, 0, 1).unwrap();
        let _replaced = runtime.exchanges.insert([5; 16], expired);
        assert!(
            runtime
                .handle_rendezvous([5; 16], &offer.encode().unwrap())
                .is_err()
        );
        assert!(runtime.rendezvous_exchange([5; 16]).is_none());
        let unsafe_candidate = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), 4444);
        assert_eq!(
            punch_udp_candidate(
                SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                [7; 16],
                &[unsafe_candidate],
                Duration::from_millis(50)
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn enforces_session_limit_and_unknown_ids() {
        let mut runtime = FastPathRuntime::new();
        assert!(runtime.update_path("missing", true, false).is_err());
        let remote = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4444);
        for index in 0..MAX_FASTPATH_SESSIONS {
            let mut hs = handshake();
            hs.session[0] = u8::try_from(index).unwrap();
            runtime
                .register_authenticated_session(&hs, remote, false, false)
                .unwrap();
        }
        let mut extra = handshake();
        extra.session[0] = 250;
        assert!(
            runtime
                .register_authenticated_session(&extra, remote, false, false)
                .is_err()
        );
        let _sid = SessionId::from_bytes([7; 16]);
    }
}
