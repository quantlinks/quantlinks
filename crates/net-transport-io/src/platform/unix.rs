// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared Unix socket option and address conversion helpers.

use core::mem::size_of;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::io;
use std::os::unix::io::AsRawFd;

use crate::config::SocketBuffers;

/// Owned `sockaddr_storage` plus its initialized length.
#[derive(Debug, Clone, Copy)]
pub(super) struct UnixSockAddr {
    /// Storage bytes filled with an IPv4 or IPv6 address.
    pub(super) storage: libc::sockaddr_storage,
    /// Length of the active address inside `storage`.
    pub(super) len: libc::socklen_t,
}

/// Returns the platform `sa_family_t` value for `AF_INET`.
fn family_v4() -> libc::sa_family_t {
    libc::sa_family_t::try_from(libc::AF_INET).unwrap_or(0)
}

/// Returns the platform `sa_family_t` value for `AF_INET6`.
fn family_v6() -> libc::sa_family_t {
    libc::sa_family_t::try_from(libc::AF_INET6).unwrap_or(0)
}

/// Converts a Rust socket address into a platform `sockaddr_storage`.
pub(super) fn to_sockaddr(addr: SocketAddr) -> UnixSockAddr {
    // SAFETY: `sockaddr_storage` is a plain C byte blob for which an all-zero
    // value is valid, and we immediately initialize the active family variant.
    let mut storage: libc::sockaddr_storage = unsafe { core::mem::zeroed() };
    let len = match addr {
        SocketAddr::V4(v4) => {
            // SAFETY: `sockaddr_in` is a plain C struct where all-zero is valid
            // and we then initialize every active field.
            let mut value: libc::sockaddr_in = unsafe { core::mem::zeroed() };
            value.sin_family = family_v4();
            value.sin_port = v4.port().to_be();
            value.sin_addr = libc::in_addr {
                s_addr: u32::from_ne_bytes(v4.ip().octets()),
            };
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd",
                target_os = "dragonfly"
            ))]
            {
                value.sin_len = u8::try_from(size_of::<libc::sockaddr_in>()).unwrap_or(0);
            }
            let storage_ptr = core::ptr::from_mut(&mut storage).cast::<libc::sockaddr_in>();
            // SAFETY: `storage_ptr` points to properly aligned writable storage
            // large enough for `sockaddr_in`, and `value` is fully initialized.
            unsafe { core::ptr::write(storage_ptr, value) };
            libc::socklen_t::try_from(size_of::<libc::sockaddr_in>()).unwrap_or(0)
        }
        SocketAddr::V6(v6) => {
            // SAFETY: `sockaddr_in6` is a plain C struct where all-zero is
            // valid and we then initialize every active field.
            let mut value: libc::sockaddr_in6 = unsafe { core::mem::zeroed() };
            value.sin6_family = family_v6();
            value.sin6_port = v6.port().to_be();
            value.sin6_flowinfo = v6.flowinfo();
            value.sin6_addr = libc::in6_addr {
                s6_addr: v6.ip().octets(),
            };
            value.sin6_scope_id = v6.scope_id();
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd",
                target_os = "dragonfly"
            ))]
            {
                value.sin6_len = u8::try_from(size_of::<libc::sockaddr_in6>()).unwrap_or(0);
            }
            let storage_ptr = core::ptr::from_mut(&mut storage).cast::<libc::sockaddr_in6>();
            // SAFETY: `storage_ptr` points to properly aligned writable storage
            // large enough for `sockaddr_in6`, and `value` is fully initialized.
            unsafe { core::ptr::write(storage_ptr, value) };
            libc::socklen_t::try_from(size_of::<libc::sockaddr_in6>()).unwrap_or(0)
        }
    };
    UnixSockAddr { storage, len }
}

/// Converts a kernel-filled `sockaddr_storage` into a Rust socket address.
pub(super) fn from_sockaddr(storage: &libc::sockaddr_storage) -> Option<SocketAddr> {
    let family = storage.ss_family;
    if family == family_v4() {
        // SAFETY: the family field says this storage contains an initialized
        // `sockaddr_in`, and the storage is aligned for that type.
        let sin =
            unsafe { core::ptr::read(core::ptr::from_ref(storage).cast::<libc::sockaddr_in>()) };
        let ip = Ipv4Addr::from(sin.sin_addr.s_addr.to_ne_bytes());
        Some(SocketAddr::V4(SocketAddrV4::new(
            ip,
            u16::from_be(sin.sin_port),
        )))
    } else if family == family_v6() {
        // SAFETY: the family field says this storage contains an initialized
        // `sockaddr_in6`, and the storage is aligned for that type.
        let sin6 =
            unsafe { core::ptr::read(core::ptr::from_ref(storage).cast::<libc::sockaddr_in6>()) };
        let ip = Ipv6Addr::from(sin6.sin6_addr.s6_addr);
        Some(SocketAddr::V6(SocketAddrV6::new(
            ip,
            u16::from_be(sin6.sin6_port),
            sin6.sin6_flowinfo,
            sin6.sin6_scope_id,
        )))
    } else {
        None
    }
}

/// Best-effort socket buffer tuning; kernels may clamp or reject large values.
pub(super) fn apply_socket_buffers(
    socket: &std::net::UdpSocket,
    buffers: &SocketBuffers,
) -> Result<(), io::Error> {
    let fd = socket.as_raw_fd();
    let recv = libc::c_int::try_from(buffers.recv_bytes).unwrap_or(libc::c_int::MAX);
    let send = libc::c_int::try_from(buffers.send_bytes).unwrap_or(libc::c_int::MAX);
    let recv_value: libc::c_int = recv;
    let recv_len = libc::socklen_t::try_from(size_of::<libc::c_int>()).unwrap_or(0);
    // SAFETY: `fd` is a live socket descriptor and `recv_value`/`recv_len`
    // point to readable memory of the expected size for SO_RCVBUF.
    let recv_ok = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVBUF,
            core::ptr::from_ref(&recv_value).cast(),
            recv_len,
        )
    } == 0;
    // High-BDP values may exceed macOS `kern.ipc.maxsockbuf`; retain the
    // kernel default rather than failing socket creation.
    if !recv_ok && io::Error::last_os_error().raw_os_error() != Some(libc::ENOBUFS) {
        return Err(io::Error::last_os_error());
    }
    let send_value: libc::c_int = send;
    let send_len = recv_len;
    // SAFETY: `fd` is a live socket descriptor and `send_value`/`send_len`
    // point to readable memory of the expected size for SO_SNDBUF.
    let send_ok = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            core::ptr::from_ref(&send_value).cast(),
            send_len,
        )
    } == 0;
    if !send_ok && io::Error::last_os_error().raw_os_error() != Some(libc::ENOBUFS) {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Allocates a zeroed `msghdr` suitable for `sendmsg`/`recvmsg`.
pub(super) const fn zeroed_msghdr() -> libc::msghdr {
    // SAFETY: `msghdr` is a plain C struct where all-zero is a valid empty
    // message header before fields are filled in by the caller.
    unsafe { core::mem::zeroed() }
}

/// Initializes an empty `sockaddr_storage` receive buffer.
pub(super) const fn zeroed_sockaddr_storage() -> libc::sockaddr_storage {
    // SAFETY: `sockaddr_storage` is a plain C struct where all-zero is valid.
    unsafe { core::mem::zeroed() }
}

/// Writes an `iovec` pointing at `payload` into `iovec` storage.
pub(super) const fn make_iovec(payload: &[u8]) -> libc::iovec {
    libc::iovec {
        iov_base: payload.as_ptr().cast_mut().cast(),
        iov_len: payload.len(),
    }
}
