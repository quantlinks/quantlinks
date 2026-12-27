// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authenticated QUIC datagram bridge for fast-path TUN devices.
//!
//! The bridge moves one IP packet at a time between a `net-vpn` TUN device and
//! an authenticated `LiveConnection`: TUN packets are sent as QUIC datagrams
//! and received datagrams are written back to TUN. MTU and datagram size are
//! bounded so one side cannot exceed the other's packet budget.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "TUN bridge wraps bounded packet pumps and maps platform TUN errors into FastPathError"
)]

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;

use net_transport_io::{Bytes, LiveConnection};
use net_vpn::{TunDevice, VpnError};

use crate::auth::{FastPathError, SessionId};
use crate::live::{read_authenticated_datagram_bytes, send_authenticated_datagram_bytes};

/// Minimum accepted fast-path TUN MTU.
pub const MIN_FASTPATH_TUN_MTU: usize = 576;
/// Maximum plaintext IP packet accepted from QUIC datagrams.
pub const MAX_FASTPATH_DATAGRAM_BYTES: usize = 65_535;

/// Bounded counters for one TUN bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FastPathTunStats {
    /// Packets read from TUN and sent as QUIC datagrams.
    pub to_quic: u64,
    /// QUIC datagrams written into TUN.
    pub from_quic: u64,
    /// QUIC datagrams larger than the TUN MTU that were rejected.
    pub oversized: u64,
}

/// Owns one TUN device and moves packets to/from an authenticated QUIC connection.
pub struct FastPathTunBridge {
    session_id: SessionId,
    tun: Box<dyn TunDevice + Send>,
    mtu: usize,
    stats: FastPathTunStats,
    closed: bool,
    read_buffer: Vec<u8>,
}

impl fmt::Debug for FastPathTunBridge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FastPathTunBridge")
            .field("session_id", &self.session_id)
            .field("mtu", &self.mtu)
            .field("stats", &self.stats)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

impl FastPathTunBridge {
    /// Wraps a TUN device after validating the fast-path MTU floor.
    pub fn new(
        session_id: SessionId,
        tun: Box<dyn TunDevice + Send>,
    ) -> Result<Self, FastPathError> {
        let mtu = tun.mtu();
        if !(MIN_FASTPATH_TUN_MTU..=MAX_FASTPATH_DATAGRAM_BYTES).contains(&mtu) {
            return Err(FastPathError::InvalidEncoding(
                "fast-path TUN MTU out of range",
            ));
        }
        Ok(Self {
            session_id,
            tun,
            mtu,
            stats: FastPathTunStats::default(),
            closed: false,
            read_buffer: alloc::vec![0_u8; mtu],
        })
    }

    /// Returns the session identifier bound to this bridge.
    #[must_use]
    pub const fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Returns the TUN MTU.
    #[must_use]
    pub const fn mtu(&self) -> usize {
        self.mtu
    }

    /// Returns bridge counters.
    #[must_use]
    pub const fn stats(&self) -> FastPathTunStats {
        self.stats
    }

    /// Returns the TUN interface name.
    #[must_use]
    pub fn tun_name(&self) -> &str {
        self.tun.name()
    }

    /// Reads one packet into the reusable scratch buffer, returning its length.
    fn read_tun_len(&mut self) -> Result<Option<usize>, FastPathError> {
        if self.closed {
            return Err(FastPathError::Transport(String::from(
                "fast-path TUN bridge is closed",
            )));
        }
        let read = self
            .tun
            .read_packet(&mut self.read_buffer)
            .map_err(|error| tun_error(&error))?;
        if read == 0 {
            return Ok(None);
        }
        if read > self.mtu {
            return Err(FastPathError::InvalidEncoding("TUN read exceeds MTU"));
        }
        Ok(Some(read))
    }

    /// Reads one packet from TUN, returning `None` when no packet is ready.
    pub fn read_tun_datagram(&mut self) -> Result<Option<Vec<u8>>, FastPathError> {
        let Some(read) = self.read_tun_len()? else {
            return Ok(None);
        };
        let Some(packet) = self.read_buffer.get(..read) else {
            return Err(FastPathError::InvalidEncoding("TUN read exceeds MTU"));
        };
        Ok(Some(packet.to_vec()))
    }

    /// Writes one QUIC datagram into TUN after enforcing the MTU bound.
    pub fn write_tun_datagram(&mut self, packet: &[u8]) -> Result<usize, FastPathError> {
        if self.closed {
            return Err(FastPathError::Transport(String::from(
                "fast-path TUN bridge is closed",
            )));
        }
        if packet.is_empty() {
            return Err(FastPathError::InvalidEncoding("empty QUIC datagram"));
        }
        if packet.len() > self.mtu {
            self.stats.oversized = self.stats.oversized.saturating_add(1);
            return Err(FastPathError::InvalidEncoding(
                "QUIC datagram exceeds TUN MTU",
            ));
        }
        self.tun
            .write_packet(packet)
            .map_err(|error| tun_error(&error))
    }

    /// Reads one TUN packet and sends it as an authenticated QUIC datagram.
    ///
    /// Returns `Ok(false)` when no TUN packet is currently available.
    pub async fn pump_tun_to_quic_once(
        &mut self,
        connection: &LiveConnection,
    ) -> Result<bool, FastPathError> {
        let Some(read) = self.read_tun_len()? else {
            return Ok(false);
        };
        let Some(packet) = self.read_buffer.get(..read) else {
            return Err(FastPathError::InvalidEncoding("TUN read exceeds MTU"));
        };
        send_authenticated_datagram_bytes(connection, Bytes::copy_from_slice(packet)).await?;
        self.stats.to_quic = self.stats.to_quic.saturating_add(1);
        Ok(true)
    }

    /// Receives one authenticated QUIC datagram and writes it into TUN.
    pub async fn pump_quic_to_tun_once(
        &mut self,
        connection: &LiveConnection,
    ) -> Result<usize, FastPathError> {
        let packet = read_authenticated_datagram_bytes(connection).await?;
        if packet.len() > self.mtu {
            self.stats.oversized = self.stats.oversized.saturating_add(1);
            return Ok(0);
        }
        let written = self.write_tun_datagram(&packet)?;
        self.stats.from_quic = self.stats.from_quic.saturating_add(1);
        Ok(written)
    }

    /// Runs a bounded bridge loop until `stop` is set or `max_rounds`
    /// iterations complete (`0` means unlimited rounds). Each round drains up
    /// to 16 ready TUN packets, polls or waits up to `poll_interval` for one
    /// QUIC datagram without blocking a still-active TUN drain, and reports
    /// stats through the callback.
    pub async fn run_until<F>(
        &mut self,
        connection: &LiveConnection,
        stop: &AtomicBool,
        max_rounds: u64,
        poll_interval: Duration,
        mut on_stats: F,
    ) -> Result<FastPathTunStats, FastPathError>
    where
        F: FnMut(FastPathTunStats),
    {
        let mut rounds = 0_u64;
        let wait_timer = tokio::time::sleep(poll_interval);
        tokio::pin!(wait_timer);
        while !stop.load(Ordering::Relaxed) && (max_rounds == 0 || rounds < max_rounds) {
            rounds = rounds.saturating_add(1);
            let mut tun_still_ready = false;
            for _ in 0..16 {
                if self.pump_tun_to_quic_once(connection).await? {
                    tun_still_ready = true;
                } else {
                    tun_still_ready = false;
                    break;
                }
            }
            if tun_still_ready {
                // More TUN packets remain after this round's budget: poll the
                // QUIC side once without sleeping so outbound drain continues.
                wait_timer.as_mut().reset(tokio::time::Instant::now());
                tokio::select! {
                    biased;
                    result = self.pump_quic_to_tun_once(connection) => {
                        result?;
                    }
                    () = &mut wait_timer => {}
                }
            } else {
                wait_timer
                    .as_mut()
                    .reset(tokio::time::Instant::now() + poll_interval);
                tokio::select! {
                    result = self.pump_quic_to_tun_once(connection) => {
                        result?;
                    }
                    () = &mut wait_timer => {}
                }
            }
            on_stats(self.stats);
        }
        Ok(self.stats)
    }

    /// Closes the bridge and underlying TUN device.
    pub fn close(mut self) -> Result<(), FastPathError> {
        self.closed = true;
        self.tun.close().map_err(|error| tun_error(&error))
    }
}

fn tun_error(error: &VpnError) -> FastPathError {
    FastPathError::Transport(format!("fast-path TUN error: {error}"))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::std_instead_of_alloc,
        clippy::std_instead_of_core,
        reason = "TUN bridge tests use loopback QUIC fixtures and a shared mock TUN packet sink"
    )]

    use alloc::string::String;
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::net::{Ipv4Addr, SocketAddr};
    use std::sync::Mutex;

    use net_crypto::identity_from_seed;
    use net_transport_io::{
        LiveEndpoint, build_client_config, build_server_config, root_store_from_certificates,
    };
    use net_transport_proto::{Plane, TransportTuning};
    use net_vpn::{TunPlatform, VpnError};
    use noq::rustls::pki_types::PrivatePkcs8KeyDer;

    use super::*;
    use crate::live::{
        accept_authenticated, dial_authenticated, read_authenticated_datagram,
        send_authenticated_datagram,
    };

    #[derive(Clone)]
    struct TestTun {
        inbound: Arc<Mutex<Vec<Vec<u8>>>>,
        written: Arc<Mutex<Vec<Vec<u8>>>>,
        mtu: usize,
    }

    impl TunDevice for TestTun {
        fn name(&self) -> &'static str {
            "utun-test"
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

    fn loopback() -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
    }

    #[test]
    fn validates_mtu_and_bounds_before_quic_transport() {
        let too_small = TestTun {
            inbound: Arc::new(Mutex::new(Vec::new())),
            written: Arc::new(Mutex::new(Vec::new())),
            mtu: 100,
        };
        assert!(
            FastPathTunBridge::new(SessionId::from_bytes([1; 16]), Box::new(too_small)).is_err()
        );
        let tun = TestTun {
            inbound: Arc::new(Mutex::new(Vec::new())),
            written: Arc::new(Mutex::new(Vec::new())),
            mtu: 1_200,
        };
        let mut bridge =
            FastPathTunBridge::new(SessionId::from_bytes([2; 16]), Box::new(tun)).unwrap();
        assert_eq!(bridge.mtu(), 1_200);
        assert_eq!(bridge.tun_name(), "utun-test");
        assert_eq!(bridge.read_tun_datagram().unwrap(), None);
        assert!(bridge.write_tun_datagram(&[]).is_err());
        assert!(
            bridge
                .write_tun_datagram(&alloc::vec![0_u8; 1_201])
                .is_err()
        );
        assert_eq!(bridge.stats().oversized, 1);
        assert!(bridge.write_tun_datagram(&[0x45, 0, 0, 1]).is_ok());
        assert_eq!(bridge.stats().from_quic, 0);
        bridge.close().unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pumps_packets_between_tun_and_authenticated_quic() {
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
        let server =
            LiveEndpoint::server(loopback(), server_config, &[Plane::VpnDatagrams]).unwrap();
        let client =
            LiveEndpoint::client(loopback(), client_config, &[Plane::VpnDatagrams]).unwrap();
        let address = server.local_addr().unwrap();
        let server_identity = identity_from_seed(&[3_u8; 32]).unwrap();
        let client_identity = identity_from_seed(&[4_u8; 32]).unwrap();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
        let server_task = tokio::spawn(async move {
            let connection = server.accept().await.unwrap();
            let _auth = accept_authenticated(&connection, &server_identity)
                .await
                .unwrap();
            for _ in 0..2 {
                let datagram = read_authenticated_datagram(&connection).await.unwrap();
                send_authenticated_datagram(&connection, &datagram)
                    .await
                    .unwrap();
            }
            let _signal = done_rx.await;
        });
        let (connection, _auth) =
            dial_authenticated(&client, address, "quantlinks.test", &client_identity)
                .await
                .unwrap();

        let inbound = Arc::new(Mutex::new(vec![vec![0x45, 0, 0, 1, 2]]));
        let written = Arc::new(Mutex::new(Vec::new()));
        let tun = TestTun {
            inbound: Arc::clone(&inbound),
            written: Arc::clone(&written),
            mtu: 1_200,
        };
        let mut bridge =
            FastPathTunBridge::new(SessionId::from_bytes([9; 16]), Box::new(tun)).unwrap();
        assert!(bridge.pump_tun_to_quic_once(&connection).await.unwrap());
        assert!(!bridge.pump_tun_to_quic_once(&connection).await.unwrap());
        let bytes = bridge.pump_quic_to_tun_once(&connection).await.unwrap();
        assert_eq!(bytes, 5);
        assert_eq!(
            written.lock().unwrap().as_slice(),
            &[vec![0x45, 0, 0, 1, 2]]
        );
        assert_eq!(bridge.stats().to_quic, 1);
        assert_eq!(bridge.stats().from_quic, 1);
        inbound.lock().unwrap().push(vec![0x60, 0, 0, 1, 3]);
        let stop = AtomicBool::new(false);
        let mut callbacks = 0_u32;
        let stats = bridge
            .run_until(&connection, &stop, 3, Duration::from_millis(50), |_stats| {
                callbacks = callbacks.saturating_add(1);
            })
            .await
            .unwrap();
        assert_eq!(stats.to_quic, 2);
        assert_eq!(stats.from_quic, 2);
        assert!(callbacks >= 1);
        assert_eq!(written.lock().unwrap().len(), 2);
        stop.store(true, Ordering::Relaxed);
        let final_stats = bridge
            .run_until(
                &connection,
                &stop,
                0,
                Duration::from_millis(50),
                |_stats| {},
            )
            .await
            .unwrap();
        assert_eq!(final_stats, stats);
        let _signal = done_tx.send(());
        server_task.await.unwrap();
        bridge.close().unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn drops_oversized_quic_datagrams_and_keeps_bridge_running() {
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
        let server =
            LiveEndpoint::server(loopback(), server_config, &[Plane::VpnDatagrams]).unwrap();
        let client =
            LiveEndpoint::client(loopback(), client_config, &[Plane::VpnDatagrams]).unwrap();
        let address = server.local_addr().unwrap();
        let server_identity = identity_from_seed(&[3_u8; 32]).unwrap();
        let client_identity = identity_from_seed(&[4_u8; 32]).unwrap();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
        let server_task = tokio::spawn(async move {
            let connection = server.accept().await.unwrap();
            let _auth = accept_authenticated(&connection, &server_identity)
                .await
                .unwrap();
            send_authenticated_datagram(&connection, &alloc::vec![0x45_u8; 577])
                .await
                .unwrap();
            send_authenticated_datagram(&connection, &[0x45, 0, 0, 9])
                .await
                .unwrap();
            let _signal = done_rx.await;
        });
        let (connection, _auth) =
            dial_authenticated(&client, address, "quantlinks.test", &client_identity)
                .await
                .unwrap();
        let written = Arc::new(Mutex::new(Vec::new()));
        let tun = TestTun {
            inbound: Arc::new(Mutex::new(Vec::new())),
            written: Arc::clone(&written),
            mtu: 576,
        };
        let mut bridge =
            FastPathTunBridge::new(SessionId::from_bytes([8; 16]), Box::new(tun)).unwrap();
        assert_eq!(bridge.pump_quic_to_tun_once(&connection).await.unwrap(), 0);
        assert_eq!(bridge.stats().oversized, 1);
        assert_eq!(bridge.stats().from_quic, 0);
        assert_eq!(bridge.pump_quic_to_tun_once(&connection).await.unwrap(), 4);
        assert_eq!(written.lock().unwrap().as_slice(), &[vec![0x45, 0, 0, 9]]);
        let stop = AtomicBool::new(false);
        let stats = bridge
            .run_until(
                &connection,
                &stop,
                1,
                Duration::from_millis(20),
                |_stats| {},
            )
            .await
            .unwrap();
        assert_eq!(stats.oversized, 1);
        assert_eq!(stats.from_quic, 1);
        let _signal = done_tx.send(());
        server_task.await.unwrap();
        bridge.close().unwrap();
    }
}
