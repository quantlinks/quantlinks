// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! macOS/BSD UDP driver using `sendmsg`/`recvmsg` (no undocumented `_x` APIs).

use core::mem::size_of;
use core::net::SocketAddr;
use core::time::Duration;
use std::io;
use std::net::UdpSocket;
use std::os::unix::io::AsRawFd;

use crate::config::SocketConfig;
use crate::driver::{
    MAX_DATAGRAMS_PER_BATCH, MAX_UDP_PAYLOAD_BYTES, OutboundDatagram, ReceivedDatagram, UdpDriver,
};
use crate::error::IoError;
use crate::offload::{OffloadCapabilities, OffloadPlan, OffloadRequest};

use super::unix::{
    apply_socket_buffers, from_sockaddr, make_iovec, to_sockaddr, zeroed_msghdr,
    zeroed_sockaddr_storage,
};

/// macOS/BSD platform UDP driver.
#[derive(Debug)]
pub struct PlatformDriver {
    /// Underlying standard UDP socket.
    socket: UdpSocket,
    /// Bound local socket address.
    local_addr: SocketAddr,
    /// Detected capability set (none on BSD-family sockets).
    capabilities: OffloadCapabilities,
    /// Effective offload plan after fallback.
    plan: OffloadPlan,
    /// Reusable receive buffer sized lazily to the maximum UDP payload.
    recv_buffer: Vec<u8>,
}

impl PlatformDriver {
    /// Binds a UDP driver to `bind_addr` with the supplied configuration.
    ///
    /// # Errors
    ///
    /// Returns configuration or OS address/socket errors.
    pub fn bind(bind_addr: SocketAddr, config: &SocketConfig) -> Result<Self, IoError> {
        config.validate()?;
        let socket = UdpSocket::bind(bind_addr)?;
        apply_socket_buffers(&socket, &config.buffers)?;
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
            capabilities,
            plan,
            recv_buffer: Vec::new(),
        })
    }

    /// Sends one datagram through `sendmsg`.
    fn send_one(&self, datagram: &OutboundDatagram<'_>) -> Result<(), IoError> {
        let mut target = to_sockaddr(datagram.destination);
        let mut iovec = make_iovec(datagram.payload);
        let mut header = zeroed_msghdr();
        header.msg_name = core::ptr::from_mut(&mut target.storage).cast();
        header.msg_namelen = target.len;
        header.msg_iov = core::ptr::from_mut(&mut iovec);
        header.msg_iovlen = 1;
        let fd = self.socket.as_raw_fd();
        // SAFETY: `header` points to initialized iovec and sockaddr storage that
        // remain alive for the duration of the `sendmsg` call on a live socket.
        let result = unsafe { libc::sendmsg(fd, core::ptr::from_ref(&header), 0) };
        if result < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let sent = usize::try_from(result).map_err(|_| {
            IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "sendmsg returned negative byte count",
            ))
        })?;
        if sent != datagram.payload.len() {
            return Err(IoError::Io(io::Error::new(
                io::ErrorKind::WriteZero,
                "partial UDP datagram send",
            )));
        }
        Ok(())
    }

    /// Receives one datagram through `recvmsg`.
    fn recv_one(&mut self, flags: libc::c_int) -> Result<Option<ReceivedDatagram>, IoError> {
        if self.recv_buffer.len() < MAX_UDP_PAYLOAD_BYTES {
            self.recv_buffer.resize(MAX_UDP_PAYLOAD_BYTES, 0);
        }
        let mut iovec = libc::iovec {
            iov_base: self.recv_buffer.as_mut_ptr().cast(),
            iov_len: MAX_UDP_PAYLOAD_BYTES,
        };
        let mut source = zeroed_sockaddr_storage();
        let mut header = zeroed_msghdr();
        header.msg_name = core::ptr::from_mut(&mut source).cast();
        header.msg_namelen =
            libc::socklen_t::try_from(size_of::<libc::sockaddr_storage>()).unwrap_or(0);
        header.msg_iov = core::ptr::from_mut(&mut iovec);
        header.msg_iovlen = 1;
        let fd = self.socket.as_raw_fd();
        // SAFETY: `header` points to initialized mutable iovec and sockaddr
        // storage that remain alive for the duration of the `recvmsg` call.
        let result = unsafe { libc::recvmsg(fd, core::ptr::from_mut(&mut header), flags) };
        if result < 0 {
            let error = io::Error::last_os_error();
            if (flags & libc::MSG_DONTWAIT) != 0 && error.kind() == io::ErrorKind::WouldBlock {
                return Ok(None);
            }
            return Err(error.into());
        }
        let length = usize::try_from(result).map_err(|_| {
            IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmsg returned negative byte count",
            ))
        })?;
        let bounded_length = length.min(MAX_UDP_PAYLOAD_BYTES);
        let Some(address) = from_sockaddr(&source) else {
            return Err(IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmsg returned an unsupported address family",
            )));
        };
        let payload = self
            .recv_buffer
            .get(..bounded_length)
            .map_or_else(Vec::new, <[u8]>::to_vec);
        Ok(Some(ReceivedDatagram {
            source: address,
            payload,
            ecn: None,
        }))
    }
}

impl UdpDriver for PlatformDriver {
    fn local_addr(&self) -> Result<SocketAddr, IoError> {
        Ok(self.local_addr)
    }

    fn offload_capabilities(&self) -> OffloadCapabilities {
        self.capabilities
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
            self.send_one(datagram)?;
        }
        Ok(datagrams.len())
    }

    fn recv_batch(&mut self, max_packets: usize) -> Result<Vec<ReceivedDatagram>, IoError> {
        let limit = max_packets.min(MAX_DATAGRAMS_PER_BATCH);
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut received = Vec::with_capacity(limit);
        if let Some(first) = self.recv_one(0)? {
            received.push(first);
        }
        while received.len() < limit {
            match self.recv_one(libc::MSG_DONTWAIT)? {
                Some(datagram) => received.push(datagram),
                None => break,
            }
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
