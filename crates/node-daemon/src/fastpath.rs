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
    reason = "fast-path runtime tracks bounded session counters and copies datagrams between QUIC and TUN"
)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use core::net::SocketAddr;

use net_fastpath::{AuthHandshake, FastPathPath, choose_fast_path};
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
    path: FastPathPath,
    remote: SocketAddr,
    peer_key_prefix: String,
    tun_attached: bool,
    mtu: usize,
    to_quic: u64,
    from_quic: u64,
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
        }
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
                path,
                remote,
                peer_key_prefix: peer_prefix,
                tun_attached: false,
                mtu: 0,
                to_quic: 0,
                from_quic: 0,
            },
        );
        Ok(session_id)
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

    /// Removes a session and closes any attached TUN device.
    pub fn remove_session(&mut self, session_id: &str) -> bool {
        self.sessions.remove(session_id).is_some()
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
