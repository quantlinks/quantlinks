// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Portable standard-library UDP fallback for platforms without a native driver.

use core::net::SocketAddr;
use core::time::Duration;
use std::net::UdpSocket;

use crate::config::SocketConfig;
use crate::driver::{
    MAX_DATAGRAMS_PER_BATCH, MAX_UDP_PAYLOAD_BYTES, OutboundDatagram, ReceivedDatagram, UdpDriver,
};
use crate::error::IoError;
use crate::offload::{OffloadCapabilities, OffloadPlan, OffloadRequest};

/// Portable non-offload UDP driver using standard-library socket calls.
#[derive(Debug)]
pub struct PlatformDriver {
    /// Underlying standard UDP socket.
    socket: UdpSocket,
    /// Bound local address.
    local_addr: SocketAddr,
    /// Effective offload plan (always conservative).
    plan: OffloadPlan,
    /// Reusable receive buffer sized lazily to the maximum UDP payload.
    recv_buffer: Vec<u8>,
}

impl PlatformDriver {
    /// Binds a portable UDP driver.
    ///
    /// # Errors
    ///
    /// Returns configuration or OS socket errors.
    pub fn bind(bind_addr: SocketAddr, config: &SocketConfig) -> Result<Self, IoError> {
        config.validate()?;
        let socket = UdpSocket::bind(bind_addr)?;
        if config.nonblocking {
            socket.set_nonblocking(true)?;
        }
        if let Some(millis) = config.read_timeout_ms {
            socket.set_read_timeout(Some(Duration::from_millis(millis)))?;
        }
        let local_addr = socket.local_addr()?;
        let capabilities = OffloadCapabilities::none();
        let request = if config.enable_offload {
            OffloadRequest::all()
        } else {
            OffloadRequest::conservative()
        };
        let plan = OffloadPlan::resolve(request, capabilities);
        Ok(Self {
            socket,
            local_addr,
            plan,
            recv_buffer: Vec::new(),
        })
    }
}

impl UdpDriver for PlatformDriver {
    fn local_addr(&self) -> Result<SocketAddr, IoError> {
        Ok(self.local_addr)
    }

    fn offload_capabilities(&self) -> OffloadCapabilities {
        OffloadCapabilities::none()
    }

    fn offload_plan(&self) -> OffloadPlan {
        self.plan
    }

    fn send_batch(&self, datagrams: &[OutboundDatagram<'_>]) -> Result<usize, IoError> {
        for datagram in datagrams {
            if datagram.payload.len() > MAX_UDP_PAYLOAD_BYTES {
                return Err(IoError::InvalidConfig(
                    "UDP payload exceeds 65535-byte ceiling",
                ));
            }
            let sent = self
                .socket
                .send_to(datagram.payload, datagram.destination)?;
            if sent != datagram.payload.len() {
                return Err(IoError::InvalidConfig("partial UDP datagram send"));
            }
        }
        Ok(datagrams.len())
    }

    fn recv_batch(&mut self, max_packets: usize) -> Result<Vec<ReceivedDatagram>, IoError> {
        let limit = max_packets.min(MAX_DATAGRAMS_PER_BATCH);
        let mut received = Vec::with_capacity(limit);
        if self.recv_buffer.len() < MAX_UDP_PAYLOAD_BYTES {
            self.recv_buffer.resize(MAX_UDP_PAYLOAD_BYTES, 0);
        }
        for _ in 0..limit {
            let (length, source) = self.socket.recv_from(&mut self.recv_buffer)?;
            let payload = self
                .recv_buffer
                .get(..length)
                .map(<[u8]>::to_vec)
                .unwrap_or_default();
            received.push(ReceivedDatagram {
                source,
                payload,
                ecn: None,
            });
        }
        Ok(received)
    }

    fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), IoError> {
        self.socket.set_read_timeout(timeout).map_err(IoError::from)
    }

    fn set_nonblocking(&self, nonblocking: bool) -> Result<(), IoError> {
        self.socket
            .set_nonblocking(nonblocking)
            .map_err(IoError::from)
    }
}
