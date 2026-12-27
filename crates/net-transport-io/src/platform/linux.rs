// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Linux UDP datapath: GSO/GRO with `sendmmsg`/`recvmmsg` fallback and
//! optional compio `io_uring` capability reporting.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    reason = "Linux datapath index and length math is bounded by slice lengths and OS batch caps"
)]

#[cfg(feature = "compio")]
use core::ffi::CStr;
use core::fmt;
#[cfg(feature = "compio")]
use core::mem::MaybeUninit;
use core::mem::size_of;
#[cfg(feature = "compio")]
use core::mem::size_of_val;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io;
use std::net::UdpSocket;
use std::os::unix::io::AsRawFd;
use std::sync::{Mutex, MutexGuard};

use crate::config::SocketConfig;
use crate::driver::{
    MAX_DATAGRAMS_PER_BATCH, MAX_UDP_PAYLOAD_BYTES, OutboundDatagram, ReceivedDatagram, UdpDriver,
};
use crate::error::IoError;
use crate::offload::{MAX_GSO_SEGMENTS, OffloadCapabilities, OffloadPlan, OffloadRequest};
#[cfg(feature = "compio")]
use crate::offload::{parse_kernel_major_minor, supports_io_uring};

use super::unix::{
    UnixSockAddr, apply_socket_buffers, from_sockaddr, make_iovec, to_sockaddr, zeroed_msghdr,
    zeroed_sockaddr_storage,
};

/// Linux `UDP_SEGMENT` cmsg/socket option number.
const UDP_SEGMENT_OPT: libc::c_int = 103;
/// Linux `UDP_GRO` socket option number.
const UDP_GRO_OPT: libc::c_int = 104;
/// Number of `u64` words in the aligned ancillary control buffer.
const CONTROL_WORDS: usize = 16;
/// IPv4 ECN receive option.
const IP_RECVTOS_OPT: libc::c_int = libc::IP_RECVTOS;
/// IPv6 traffic class receive option.
const IPV6_RECVTCLASS_OPT: libc::c_int = 66;
/// IPv6 traffic class cmsg type.
const IPV6_TCLASS_CMSG: libc::c_int = 67;
/// Realistic per-slot GRO receive buffer ceiling (two full UDP datagrams).
const MAX_GRO_RECV_SLOT_BYTES: usize = MAX_UDP_PAYLOAD_BYTES.saturating_mul(2);

/// Reusable receive buffers and ancillary metadata for `recvmmsg`/`recvmsg`.
#[derive(Default)]
struct RecvScratch {
    /// Flat receive storage split into `slot_bytes` slots.
    buffer: Vec<u8>,
    /// Per-datagram iovecs pointing into `buffer`.
    iovecs: Vec<libc::iovec>,
    /// Per-datagram source address storage.
    sources: Vec<libc::sockaddr_storage>,
    /// Per-datagram ancillary control buffers.
    controls: Vec<[u64; CONTROL_WORDS]>,
    /// Per-datagram `mmsghdr` values referencing the above.
    headers: Vec<libc::mmsghdr>,
}

impl fmt::Debug for RecvScratch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecvScratch")
            .field("buffer_len", &self.buffer.len())
            .field("slots", &self.iovecs.len())
            .finish_non_exhaustive()
    }
}

/// Reusable send buffers and ancillary metadata for `sendmsg`/`sendmmsg`.
#[derive(Default)]
struct SendScratch {
    /// Combined payload storage for GSO sends.
    combined: Vec<u8>,
    /// Destination sockaddr storage for `sendmmsg`.
    targets: Vec<UnixSockAddr>,
    /// Iovecs pointing at caller payload slices.
    iovecs: Vec<libc::iovec>,
    /// `mmsghdr` values referencing `targets` and `iovecs`.
    headers: Vec<libc::mmsghdr>,
}

impl fmt::Debug for SendScratch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SendScratch")
            .field("combined_len", &self.combined.len())
            .field("targets", &self.targets.len())
            .finish_non_exhaustive()
    }
}

/// Linux platform UDP driver.
#[derive(Debug)]
pub struct PlatformDriver {
    /// Underlying standard UDP socket.
    socket: UdpSocket,
    /// Bound local socket address.
    local_addr: SocketAddr,
    /// Detected capabilities.
    capabilities: OffloadCapabilities,
    /// Effective offload plan.
    plan: OffloadPlan,
    /// Whether GSO remains usable after runtime fallback.
    gso_active: AtomicBool,
    /// Whether `sendmmsg` remains usable after runtime fallback.
    sendmmsg_active: AtomicBool,
    /// Whether `recvmmsg` remains usable after runtime fallback.
    recvmmsg_active: AtomicBool,
    /// Whether GRO was enabled on this socket.
    gro_active: bool,
    /// Whether the socket is currently non-blocking.
    nonblocking: AtomicBool,
    /// Reusable send scratch protected for `&self` batch sends.
    send_scratch: Mutex<SendScratch>,
    /// Reusable receive scratch owned through `&mut self` receives.
    recv_scratch: RecvScratch,
}

impl PlatformDriver {
    /// Binds a Linux UDP driver and probes offload capabilities.
    ///
    /// # Errors
    ///
    /// Returns configuration or OS socket errors.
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
        let fd = socket.as_raw_fd();
        let mut capabilities = OffloadCapabilities {
            sendmmsg: true,
            recvmmsg: true,
            ..OffloadCapabilities::none()
        };
        if config.enable_offload {
            capabilities.gso = probe_udp_segment(fd);
            capabilities.gro = enable_udp_gro(fd);
            capabilities.io_uring = probe_io_uring_capability();
        }
        let mut gro_active = false;
        enable_ecn_receive(fd, bind_addr);
        if capabilities.gro {
            gro_active = true;
        }
        let local_addr = socket.local_addr()?;
        let request = if config.enable_offload {
            OffloadRequest::all()
        } else {
            OffloadRequest::conservative()
        };
        let plan = OffloadPlan::resolve(request, capabilities);
        let use_gso = capabilities.gso && plan.gso;
        Ok(Self {
            socket,
            local_addr,
            capabilities,
            plan,
            gso_active: AtomicBool::new(use_gso),
            sendmmsg_active: AtomicBool::new(plan.sendmmsg),
            recvmmsg_active: AtomicBool::new(plan.recvmmsg),
            gro_active,
            nonblocking: AtomicBool::new(config.nonblocking),
            send_scratch: Mutex::new(SendScratch::default()),
            recv_scratch: RecvScratch::default(),
        })
    }

    /// Locks reusable send scratch storage, recovering from mutex poisoning.
    fn lock_send_scratch(&self) -> MutexGuard<'_, SendScratch> {
        match self.send_scratch.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Returns the receive slot size appropriate for the active offload mode.
    const fn recv_slot_bytes(&self) -> usize {
        if self.gro_active {
            MAX_GRO_RECV_SLOT_BYTES
        } else {
            MAX_UDP_PAYLOAD_BYTES
        }
    }

    /// Sends one datagram with `sendto` as the conservative fallback.
    fn send_one(&self, datagram: &OutboundDatagram<'_>) -> Result<(), IoError> {
        let target = to_sockaddr(datagram.destination);
        let fd = self.socket.as_raw_fd();
        let length = libc::size_t::try_from(datagram.payload.len())
            .map_err(|_| IoError::InvalidConfig("UDP payload length exceeds platform size_t"))?;
        // SAFETY: `datagram.payload` and `target.storage` are valid for the
        // duration of this `sendto` call on the live socket descriptor.
        let result = unsafe {
            libc::sendto(
                fd,
                datagram.payload.as_ptr().cast(),
                length,
                0,
                core::ptr::from_ref(&target.storage).cast(),
                target.len,
            )
        };
        if result < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let sent = usize::try_from(result).map_err(|_| {
            IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "sendto returned negative byte count",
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

    /// Sends a run of equal-sized datagrams with a single GSO `sendmsg`.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the send scratch guard must stay held until sendmsg completes because the iovec points into scratch.combined"
    )]
    fn send_gso(&self, run: &[OutboundDatagram<'_>]) -> Result<(), io::Error> {
        let first = run[0];
        let segment_len = first.payload.len();
        let segment_size = u16::try_from(segment_len)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "GSO segment exceeds u16"))?;
        let mut scratch = self.lock_send_scratch();
        scratch.combined.clear();
        scratch
            .combined
            .reserve(segment_len.saturating_mul(run.len()));
        for datagram in run {
            scratch.combined.extend_from_slice(datagram.payload);
        }
        let combined_len = scratch.combined.len();
        let mut control = [0_u64; CONTROL_WORDS];
        let Some(control_len) = write_udp_segment_control(&mut control, segment_size) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "GSO control buffer too small",
            ));
        };
        let mut target = to_sockaddr(first.destination);
        let mut iovec = make_iovec(&scratch.combined);
        let mut header = zeroed_msghdr();
        header.msg_name = core::ptr::from_mut(&mut target.storage).cast();
        header.msg_namelen = target.len;
        header.msg_iov = core::ptr::from_mut(&mut iovec);
        header.msg_iovlen = 1;
        header.msg_control = control.as_mut_ptr().cast();
        header.msg_controllen = control_len;
        let fd = self.socket.as_raw_fd();
        // SAFETY: all message buffers and control storage remain alive and
        // properly initialized for the duration of this `sendmsg` call.
        let result = unsafe { libc::sendmsg(fd, core::ptr::from_ref(&header), 0) };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }
        let sent = usize::try_from(result).unwrap_or(0);
        if sent != combined_len {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "partial GSO send"));
        }
        Ok(())
    }

    /// Sends up to 64 datagrams with `sendmmsg`, returning the number sent.
    fn send_mmsg(&self, run: &[OutboundDatagram<'_>]) -> Result<usize, io::Error> {
        let count = run.len();
        let mut scratch = self.lock_send_scratch();
        scratch.targets.clear();
        scratch.targets.reserve(count);
        for datagram in run {
            scratch.targets.push(to_sockaddr(datagram.destination));
        }
        scratch.iovecs.clear();
        scratch.iovecs.reserve(count);
        for datagram in run {
            scratch.iovecs.push(make_iovec(datagram.payload));
        }
        scratch.headers.clear();
        scratch.headers.reserve(count);
        for index in 0..count {
            // SAFETY: `mmsghdr` is a plain C struct where zero is valid before
            // the caller fills in its `msg_hdr` fields.
            let mut header = unsafe { core::mem::zeroed::<libc::mmsghdr>() };
            header.msg_hdr.msg_name =
                core::ptr::from_mut(&mut scratch.targets[index]).cast::<libc::c_void>();
            header.msg_hdr.msg_namelen = scratch.targets[index].len;
            header.msg_hdr.msg_iov = core::ptr::from_mut(&mut scratch.iovecs[index]);
            header.msg_hdr.msg_iovlen = 1;
            scratch.headers.push(header);
        }
        let vlen = libc::c_uint::try_from(count)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "batch too large"))?;
        let fd = self.socket.as_raw_fd();
        // SAFETY: all headers point at live sockaddr and iovec storage that stays
        // in place until `sendmmsg` returns on the live socket descriptor.
        let result = unsafe { libc::sendmmsg(fd, scratch.headers.as_mut_ptr(), vlen, 0) };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }
        usize::try_from(result).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "sendmmsg returned negative count",
            )
        })
    }

    /// Sends a non-GSO slice with batching or fallback.
    fn send_regular(&self, run: &[OutboundDatagram<'_>]) -> Result<usize, IoError> {
        let mut sent = 0;
        for chunk in run.chunks(MAX_DATAGRAMS_PER_BATCH) {
            if self.sendmmsg_active.load(Ordering::Relaxed) {
                match self.send_mmsg(chunk) {
                    Ok(count) => {
                        sent += count;
                        if count < chunk.len() {
                            return Ok(sent);
                        }
                    }
                    Err(error)
                        if matches!(
                            error.raw_os_error(),
                            Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP)
                        ) =>
                    {
                        self.sendmmsg_active.store(false, Ordering::Relaxed);
                        for datagram in chunk {
                            self.send_one(datagram)?;
                            sent += 1;
                        }
                    }
                    Err(error) => return Err(error.into()),
                }
            } else {
                for datagram in chunk {
                    self.send_one(datagram)?;
                    sent += 1;
                }
            }
        }
        Ok(sent)
    }

    /// Receives one datagram through `recvmsg` and decodes control messages.
    fn recv_one_msg(&mut self, flags: libc::c_int) -> Result<Vec<ReceivedDatagram>, IoError> {
        let slot_bytes = self.recv_slot_bytes();
        let scratch = &mut self.recv_scratch;
        if scratch.buffer.len() < slot_bytes {
            scratch.buffer.resize(slot_bytes, 0);
        }
        let buffer_ptr = scratch.buffer.as_mut_ptr();
        scratch.iovecs.clear();
        scratch.iovecs.push(libc::iovec {
            iov_base: buffer_ptr.cast(),
            iov_len: slot_bytes,
        });
        scratch.sources.clear();
        scratch.sources.push(zeroed_sockaddr_storage());
        scratch.controls.clear();
        scratch.controls.push([0_u64; CONTROL_WORDS]);
        let mut header = zeroed_msghdr();
        header.msg_name = core::ptr::from_mut(&mut scratch.sources[0]).cast();
        header.msg_namelen =
            libc::socklen_t::try_from(size_of::<libc::sockaddr_storage>()).unwrap_or(0);
        header.msg_iov = scratch.iovecs.as_mut_ptr();
        header.msg_iovlen = 1;
        header.msg_control = scratch.controls[0].as_mut_ptr().cast();
        header.msg_controllen = CONTROL_WORDS.saturating_mul(size_of::<u64>());
        let fd = self.socket.as_raw_fd();
        // SAFETY: header points to initialized iovec, sockaddr, and control
        // storage that remain alive for the duration of this `recvmsg` call.
        let result = unsafe { libc::recvmsg(fd, core::ptr::from_mut(&mut header), flags) };
        if result < 0 {
            let error = io::Error::last_os_error();
            if (flags & libc::MSG_DONTWAIT) != 0 && error.kind() == io::ErrorKind::WouldBlock {
                return Ok(Vec::new());
            }
            return Err(error.into());
        }
        let length = usize::try_from(result).map_err(|_| {
            IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmsg returned negative byte count",
            ))
        })?;
        let (ecn, stride) = parse_control(&header);
        let Some(address) = from_sockaddr(&scratch.sources[0]) else {
            return Err(IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmsg returned an unsupported address family",
            )));
        };
        let mut datagrams = Vec::new();
        let bounded_length = length.min(slot_bytes);
        split_gro_payload(
            scratch.buffer.get(..bounded_length).unwrap_or(&[]),
            stride,
            address,
            ecn,
            &mut datagrams,
        );
        Ok(datagrams)
    }

    /// Receives a batch with `recvmmsg`.
    fn recv_mmsg(
        &mut self,
        count: usize,
        flags: libc::c_int,
    ) -> Result<Vec<ReceivedDatagram>, io::Error> {
        let slot_bytes = self.recv_slot_bytes();
        let scratch = &mut self.recv_scratch;
        let total_bytes = count.saturating_mul(slot_bytes);
        if scratch.buffer.len() < total_bytes {
            scratch.buffer.resize(total_bytes, 0);
        }
        scratch.iovecs.clear();
        scratch.iovecs.reserve(count);
        scratch.sources.clear();
        scratch.sources.reserve(count);
        scratch.controls.clear();
        scratch.controls.reserve(count);
        scratch.headers.clear();
        scratch.headers.reserve(count);
        let base = scratch.buffer.as_mut_ptr();
        for index in 0..count {
            // SAFETY: `index * slot_bytes + slot_bytes <= total_bytes <=
            // scratch.buffer.len()`, so the pointer stays inside the allocation.
            let slot_ptr = unsafe { base.add(index.saturating_mul(slot_bytes)) };
            scratch.iovecs.push(libc::iovec {
                iov_base: slot_ptr.cast(),
                iov_len: slot_bytes,
            });
            scratch.sources.push(zeroed_sockaddr_storage());
            scratch.controls.push([0_u64; CONTROL_WORDS]);
        }
        let source_len =
            libc::socklen_t::try_from(size_of::<libc::sockaddr_storage>()).unwrap_or(0);
        let control_len = CONTROL_WORDS.saturating_mul(size_of::<u64>());
        for index in 0..count {
            // SAFETY: `mmsghdr` is a plain C struct where all-zero is a valid
            // uninitialized base before filling in its `msg_hdr` fields.
            let mut header = unsafe { core::mem::zeroed::<libc::mmsghdr>() };
            header.msg_hdr.msg_name = core::ptr::from_mut(&mut scratch.sources[index]).cast();
            header.msg_hdr.msg_namelen = source_len;
            header.msg_hdr.msg_iov = core::ptr::from_mut(&mut scratch.iovecs[index]);
            header.msg_hdr.msg_iovlen = 1;
            header.msg_hdr.msg_control = scratch.controls[index].as_mut_ptr().cast();
            header.msg_hdr.msg_controllen = control_len;
            scratch.headers.push(header);
        }
        let vlen = libc::c_uint::try_from(count)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "batch too large"))?;
        let fd = self.socket.as_raw_fd();
        // SAFETY: all headers reference stable, initialized buffers and control
        // storage that remain alive for the entire `recvmmsg` call.
        let result = unsafe {
            libc::recvmmsg(
                fd,
                scratch.headers.as_mut_ptr(),
                vlen,
                flags,
                core::ptr::null_mut(),
            )
        };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }
        let received = usize::try_from(result).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmmsg returned negative count",
            )
        })?;
        let mut datagrams = Vec::with_capacity(received);
        let Some(active_headers) = scratch.headers.get(..received) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "recvmmsg count out of bounds",
            ));
        };
        for (index, mmsg) in active_headers.iter().enumerate() {
            let length = usize::try_from(mmsg.msg_len).unwrap_or(0).min(slot_bytes);
            let start = index.saturating_mul(slot_bytes);
            let Some(buffer) = scratch.buffer.get(start..start.saturating_add(length)) else {
                continue;
            };
            let Some(source) = scratch.sources.get(index) else {
                continue;
            };
            let Some(address) = from_sockaddr(source) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "recvmmsg returned an unsupported address family",
                ));
            };
            let (ecn, stride) = parse_control(&mmsg.msg_hdr);
            split_gro_payload(buffer, stride, address, ecn, &mut datagrams);
        }
        Ok(datagrams)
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
        }
        let mut sent = 0;
        let mut index = 0;
        while index < datagrams.len() {
            if self.gso_active.load(Ordering::Relaxed) {
                let run_len = coalesced_run_len(datagrams, index);
                if run_len >= 2 {
                    let run = &datagrams[index..index + run_len];
                    match self.send_gso(run) {
                        Ok(()) => {
                            sent += run_len;
                            index += run_len;
                            continue;
                        }
                        Err(error)
                            if matches!(
                                error.raw_os_error(),
                                Some(
                                    libc::EINVAL
                                        | libc::EIO
                                        | libc::EMSGSIZE
                                        | libc::ENOPROTOOPT
                                        | libc::EOPNOTSUPP
                                )
                            ) =>
                        {
                            self.gso_active.store(false, Ordering::Relaxed);
                            let regular = self.send_regular(run)?;
                            sent += regular;
                            return Ok(sent);
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            let remaining = datagrams.get(index..).unwrap_or(&[]);
            let chunk_len = remaining.len().min(MAX_DATAGRAMS_PER_BATCH);
            let Some(chunk) = remaining.get(..chunk_len) else {
                break;
            };
            let regular = self.send_regular(chunk)?;
            sent += regular;
            if regular < chunk.len() {
                return Ok(sent);
            }
            index += chunk_len;
        }
        Ok(sent)
    }

    fn recv_batch(&mut self, max_packets: usize) -> Result<Vec<ReceivedDatagram>, IoError> {
        let mut limit = max_packets.min(MAX_DATAGRAMS_PER_BATCH);
        if self.gro_active {
            limit = limit.min(4);
        }
        if limit == 0 {
            return Ok(Vec::new());
        }
        let nonblocking = self.nonblocking.load(Ordering::Relaxed);
        let flags = if nonblocking {
            libc::MSG_DONTWAIT
        } else {
            libc::MSG_WAITFORONE
        };
        if self.recvmmsg_active.load(Ordering::Relaxed) {
            match self.recv_mmsg(limit, flags) {
                Ok(datagrams) => return Ok(datagrams),
                Err(error)
                    if matches!(
                        error.raw_os_error(),
                        Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP)
                    ) =>
                {
                    self.recvmmsg_active.store(false, Ordering::Relaxed);
                }
                Err(error) => return Err(error.into()),
            }
        }
        let mut received = self.recv_one_msg(0)?;
        while received.len() < limit {
            let mut drain = self.recv_one_msg(libc::MSG_DONTWAIT)?;
            if drain.is_empty() {
                break;
            }
            received.append(&mut drain);
        }
        received.truncate(limit);
        Ok(received)
    }

    fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), IoError> {
        self.socket.set_read_timeout(timeout).map_err(IoError::from)
    }

    fn set_nonblocking(&self, nonblocking: bool) -> Result<(), IoError> {
        self.socket.set_nonblocking(nonblocking)?;
        self.nonblocking.store(nonblocking, Ordering::Relaxed);
        Ok(())
    }
}

/// Finds the length of a contiguous equal-size same-destination run.
fn coalesced_run_len(datagrams: &[OutboundDatagram<'_>], start: usize) -> usize {
    let Some(first) = datagrams.get(start) else {
        return 0;
    };
    if first.payload.is_empty() || first.payload.len() > usize::from(u16::MAX) {
        return 0;
    }
    let mut count = 1;
    let mut total_bytes = first.payload.len();
    while count < MAX_GSO_SEGMENTS {
        let Some(candidate) = datagrams.get(start.saturating_add(count)) else {
            break;
        };
        if candidate.destination != first.destination
            || candidate.payload.len() != first.payload.len()
            || total_bytes.saturating_add(candidate.payload.len()) > MAX_UDP_PAYLOAD_BYTES
        {
            break;
        }
        total_bytes = total_bytes.saturating_add(candidate.payload.len());
        count += 1;
    }
    count
}

/// Probes `UDP_SEGMENT` support through `getsockopt`.
fn probe_udp_segment(fd: libc::c_int) -> bool {
    let mut value: libc::c_int = 0;
    let mut length = libc::socklen_t::try_from(size_of::<libc::c_int>()).unwrap_or(0);
    // SAFETY: `value` and `length` are valid writable pointers of the expected
    // size for a `SOL_UDP`/`UDP_SEGMENT` getsockopt probe on the live socket.
    let result = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_UDP,
            UDP_SEGMENT_OPT,
            core::ptr::from_mut(&mut value).cast(),
            core::ptr::from_mut(&mut length),
        )
    };
    result == 0
}

/// Enables `UDP_GRO` on the socket, returning false when unsupported.
fn enable_udp_gro(fd: libc::c_int) -> bool {
    let value: libc::c_int = 1;
    let length = libc::socklen_t::try_from(size_of::<libc::c_int>()).unwrap_or(0);
    // SAFETY: `value` points to an initialized c_int and the socket is live.
    let result = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_UDP,
            UDP_GRO_OPT,
            core::ptr::from_ref(&value).cast(),
            length,
        )
    };
    result == 0
}

/// Enables IP ECN receive metadata; failure is non-fatal.
fn enable_ecn_receive(fd: libc::c_int, addr: SocketAddr) {
    let value: libc::c_int = 1;
    let length = libc::socklen_t::try_from(size_of::<libc::c_int>()).unwrap_or(0);
    let (level, option) = match addr {
        SocketAddr::V4(_) => (libc::IPPROTO_IP, IP_RECVTOS_OPT),
        SocketAddr::V6(_) => (libc::IPPROTO_IPV6, IPV6_RECVTCLASS_OPT),
    };
    // SAFETY: `value` points to an initialized c_int and the socket is live.
    let _result = unsafe {
        libc::setsockopt(
            fd,
            level,
            option,
            core::ptr::from_ref(&value).cast(),
            length,
        )
    };
}

/// Reports optional compio `io_uring` capability after feature/kernel/probe checks.
#[cfg(feature = "compio")]
fn probe_io_uring_capability() -> bool {
    let Some((major, minor)) = kernel_major_minor() else {
        return false;
    };
    if !supports_io_uring(major, minor) {
        return false;
    }
    probe_io_uring_syscall()
}

/// Reports optional compio `io_uring` capability when the feature is disabled.
#[cfg(not(feature = "compio"))]
const fn probe_io_uring_capability() -> bool {
    false
}

/// Parses the running Linux kernel release with `uname`.
#[cfg(feature = "compio")]
fn kernel_major_minor() -> Option<(u32, u32)> {
    let mut uts = MaybeUninit::<libc::utsname>::zeroed();
    // SAFETY: `uts` points to writable, properly sized storage for `uname`.
    let result = unsafe { libc::uname(uts.as_mut_ptr()) };
    if result != 0 {
        return None;
    }
    // SAFETY: `uname` returned success and fully initialized the release field.
    let uts_name = unsafe { uts.assume_init() };
    let release = &uts_name.release;
    // SAFETY: `release` is an array of initialized C chars with the same size.
    let bytes =
        unsafe { core::slice::from_raw_parts(release.as_ptr().cast::<u8>(), size_of_val(release)) };
    let text = CStr::from_bytes_until_nul(bytes).ok()?.to_str().ok()?;
    parse_kernel_major_minor(text)
}

/// Probes `io_uring_setup` so seccomp-blocked kernels fall back cleanly.
#[cfg(feature = "compio")]
fn probe_io_uring_syscall() -> bool {
    // Minimal 120-byte io_uring_params layout; the kernel only writes into it.
    #[repr(C)]
    struct IoUringParams {
        /// Raw storage words (15 * 8 == 120 bytes).
        words: [u64; 15],
    }
    let mut params = IoUringParams { words: [0; 15] };
    // SAFETY: `SYS_io_uring_setup` takes (entries, params pointer) and returns
    // a new file descriptor or -1; `params` is writable and correctly aligned.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_io_uring_setup,
            1_u32,
            core::ptr::from_mut(&mut params).cast::<core::ffi::c_void>(),
        )
    };
    match libc::c_int::try_from(fd) {
        Ok(descriptor) if descriptor >= 0 => {
            // SAFETY: descriptor was just returned by the kernel as an owned fd.
            let close_result = unsafe { libc::close(descriptor) };
            close_result == 0
        }
        _ => false,
    }
}

/// Writes a `UDP_SEGMENT` cmsg and returns its byte length.
fn write_udp_segment_control(
    control: &mut [u64; CONTROL_WORDS],
    segment_size: u16,
) -> Option<usize> {
    // SAFETY: CMSG_LEN/CMSG_SPACE are pure layout calculations without memory access.
    let cmsg_len_raw = unsafe { libc::CMSG_LEN(2) };
    // SAFETY: CMSG_SPACE is a pure layout calculation without memory access.
    let space_raw = unsafe { libc::CMSG_SPACE(2) };
    let cmsg_len = usize::try_from(cmsg_len_raw).ok()?;
    let space = usize::try_from(space_raw).ok()?;
    if space > size_of::<[u64; CONTROL_WORDS]>() {
        return None;
    }
    *control = [0_u64; CONTROL_WORDS];
    let header_ptr = control.as_mut_ptr().cast::<libc::cmsghdr>();
    let header = libc::cmsghdr {
        cmsg_len,
        cmsg_level: libc::SOL_UDP,
        cmsg_type: UDP_SEGMENT_OPT,
    };
    // SAFETY: `header_ptr` is 8-byte aligned and `control` has at least
    // CMSG_SPACE(2) writable bytes, matching cmsghdr's layout requirements.
    unsafe { core::ptr::write(header_ptr, header) };
    // SAFETY: `header_ptr` points to the initialized cmsghdr we just wrote.
    let data_ptr = unsafe { libc::CMSG_DATA(header_ptr) };
    // SAFETY: CMSG_SPACE(2) reserved exactly two aligned data bytes.
    unsafe { data_ptr.cast::<u16>().write_unaligned(segment_size) };
    Some(space)
}

/// Parses ECN and GRO control messages from a received `msghdr`.
fn parse_control(header: &libc::msghdr) -> (Option<crate::driver::EcnCodepoint>, Option<usize>) {
    let mut ecn = None;
    let mut stride = None;
    if header.msg_control.is_null() || header.msg_controllen == 0 {
        return (ecn, stride);
    }
    // SAFETY: `header` carries kernel-written control buffer pointer/length.
    let mut cmsg = unsafe { libc::CMSG_FIRSTHDR(header) };
    while !cmsg.is_null() {
        // SAFETY: `cmsg` is non-null and points inside the kernel-filled control buffer.
        let level = unsafe { (*cmsg).cmsg_level };
        // SAFETY: same initialized cmsghdr pointer as above.
        let kind = unsafe { (*cmsg).cmsg_type };
        if level == libc::IPPROTO_IP && kind == libc::IP_TOS {
            // SAFETY: `cmsg` is a valid cmsghdr for IP_TOS with one data byte.
            let data = unsafe { libc::CMSG_DATA(cmsg) };
            // SAFETY: the IP_TOS cmsg payload is a single u8.
            let value = unsafe { core::ptr::read_unaligned(data) };
            ecn = Some(crate::driver::EcnCodepoint::from_tos_bits(value));
        } else if level == libc::IPPROTO_IPV6 && kind == IPV6_TCLASS_CMSG {
            // SAFETY: `cmsg` is a valid cmsghdr for IPV6_TCLASS with an int payload.
            let data = unsafe { libc::CMSG_DATA(cmsg) };
            // SAFETY: the IPV6_TCLASS cmsg payload is a native-endian c_int.
            let value = unsafe { core::ptr::read_unaligned(data.cast::<libc::c_int>()) };
            let bits = u8::try_from(value & 0b11).unwrap_or(0);
            ecn = Some(crate::driver::EcnCodepoint::from_tos_bits(bits));
        } else if level == libc::SOL_UDP && kind == UDP_GRO_OPT {
            // SAFETY: `cmsg` is a valid cmsghdr for UDP_GRO with an int payload.
            let data = unsafe { libc::CMSG_DATA(cmsg) };
            // SAFETY: the UDP_GRO cmsg payload is a native-endian c_int stride.
            let value = unsafe { core::ptr::read_unaligned(data.cast::<libc::c_int>()) };
            if value > 0 {
                stride = usize::try_from(value).ok();
            }
        }
        // SAFETY: `header` and `cmsg` describe the same live control buffer.
        cmsg = unsafe { libc::CMSG_NXTHDR(header, cmsg) };
    }
    (ecn, stride)
}

/// Splits a GRO-coalesced payload into datagrams of `stride` bytes.
fn split_gro_payload(
    payload: &[u8],
    stride: Option<usize>,
    source: SocketAddr,
    ecn: Option<crate::driver::EcnCodepoint>,
    out: &mut Vec<ReceivedDatagram>,
) {
    let Some(segment_size) = stride else {
        out.push(ReceivedDatagram {
            source,
            payload: payload.to_vec(),
            ecn,
        });
        return;
    };
    if segment_size == 0 || segment_size >= payload.len() {
        out.push(ReceivedDatagram {
            source,
            payload: payload.to_vec(),
            ecn,
        });
        return;
    }
    for segment in payload.chunks(segment_size) {
        out.push(ReceivedDatagram {
            source,
            payload: segment.to_vec(),
            ecn,
        });
    }
}
