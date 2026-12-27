// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Common datagram types and the platform UDP driver trait.

use core::net::SocketAddr;
use core::time::Duration;

use crate::error::IoError;
use crate::offload::{OffloadCapabilities, OffloadPlan};

/// Default maximum datagrams returned by one receive batch.
pub const DEFAULT_MAX_DATAGRAMS_PER_BATCH: usize = 32;
/// Maximum datagrams accepted in one batch call.
pub const MAX_DATAGRAMS_PER_BATCH: usize = 64;
/// Maximum UDP payload size accepted by the driver layer.
pub const MAX_UDP_PAYLOAD_BYTES: usize = 65_535;

/// ECN codepoint carried in the IP header TOS/traffic-class field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EcnCodepoint {
    /// Not ECN-capable transport (`0b00`).
    NotEct,
    /// ECT(1) (`0b01`).
    Ect1,
    /// ECT(0) (`0b10`).
    Ect0,
    /// Congestion experienced (`0b11`).
    Ce,
}

impl EcnCodepoint {
    /// Decodes the low two bits of a TOS/traffic-class byte.
    #[must_use]
    pub const fn from_tos_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0 => Self::NotEct,
            1 => Self::Ect1,
            2 => Self::Ect0,
            _ => Self::Ce,
        }
    }

    /// Encodes the two ECN bits for TOS/traffic-class use.
    #[must_use]
    pub const fn to_tos_bits(self) -> u8 {
        match self {
            Self::NotEct => 0,
            Self::Ect1 => 1,
            Self::Ect0 => 2,
            Self::Ce => 3,
        }
    }
}

/// One outbound UDP datagram and destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboundDatagram<'a> {
    /// Destination socket address.
    pub destination: SocketAddr,
    /// Datagram payload.
    pub payload: &'a [u8],
}

impl<'a> OutboundDatagram<'a> {
    /// Creates an outbound datagram.
    #[must_use]
    pub const fn new(destination: SocketAddr, payload: &'a [u8]) -> Self {
        Self {
            destination,
            payload,
        }
    }
}

/// One received UDP datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedDatagram {
    /// Source socket address.
    pub source: SocketAddr,
    /// Datagram payload.
    pub payload: Vec<u8>,
    /// ECN codepoint when the platform exposes it.
    pub ecn: Option<EcnCodepoint>,
}

/// Platform UDP datagram driver.
pub trait UdpDriver {
    /// Returns the bound local socket address.
    ///
    /// # Errors
    ///
    /// Returns an OS error if the socket was closed or invalid.
    fn local_addr(&self) -> Result<SocketAddr, IoError>;

    /// Returns detected offload capabilities for this socket.
    fn offload_capabilities(&self) -> OffloadCapabilities;

    /// Returns the effective offload plan after graceful fallback.
    fn offload_plan(&self) -> OffloadPlan;

    /// Sends one batch of datagrams, returning the number sent.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::Io`] when the OS send fails, including
    /// [`std::io::ErrorKind::WouldBlock`] for non-blocking sockets.
    fn send_batch(&self, datagrams: &[OutboundDatagram<'_>]) -> Result<usize, IoError>;

    /// Receives up to `max_packets` datagrams.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::Io`] when the OS receive fails, including
    /// [`std::io::ErrorKind::WouldBlock`] for non-blocking sockets.
    fn recv_batch(&mut self, max_packets: usize) -> Result<Vec<ReceivedDatagram>, IoError>;

    /// Applies or clears a read timeout on the underlying socket.
    ///
    /// # Errors
    ///
    /// Returns an OS error if the socket rejects the timeout.
    fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), IoError>;

    /// Enables or disables non-blocking mode.
    ///
    /// # Errors
    ///
    /// Returns an OS error if the socket flags cannot be updated.
    fn set_nonblocking(&self, nonblocking: bool) -> Result<(), IoError>;
}
