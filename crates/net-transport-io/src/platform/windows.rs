// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Windows UDP driver using overlapped `WSASendMsg`/`WSARecvMsg` with IOCP.
//!
//! URO/USO are explicitly disabled through `UDP_RECV_MAX_COALESCED_SIZE=0`
//! and `UDP_SEND_MSG_SIZE=0` so datagram boundaries are preserved.

use core::fmt;
use core::mem::size_of;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io;
use std::net::UdpSocket;
use std::os::windows::io::AsRawSocket;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, IN_ADDR, IN_ADDR_0, IN6_ADDR, IN6_ADDR_0, IPPROTO_UDP, LPFN_WSARECVMSG,
    LPFN_WSASENDMSG, SIO_GET_EXTENSION_FUNCTION_POINTER, SO_RCVBUF, SO_SNDBUF, SOCKADDR,
    SOCKADDR_IN, SOCKADDR_IN6, SOCKADDR_IN6_0, SOCKADDR_STORAGE, SOCKET, SOCKET_ERROR, SOL_SOCKET,
    UDP_RECV_MAX_COALESCED_SIZE, UDP_SEND_MSG_SIZE, WSA_IO_PENDING, WSABUF, WSAEWOULDBLOCK,
    WSAGetLastError, WSAID_WSARECVMSG, WSAID_WSASENDMSG, WSAIoctl, WSAMSG, setsockopt,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
};
use windows_sys::Win32::System::Threading::INFINITE;

use crate::config::SocketConfig;
use crate::driver::{OutboundDatagram, ReceivedDatagram, UdpDriver};
use crate::error::IoError;
use crate::offload::{OffloadCapabilities, OffloadPlan, OffloadRequest};

/// Non-zero status returned when no completion was dequeued before timeout.
const WAIT_TIMEOUT_CODE: i32 = 258;
/// Native-endian DWORD value used to disable Windows UDP offloads.
const DISABLED_DWORD: u32 = 0;

/// Wraps an IOCP handle and closes it on drop.
#[derive(Debug)]
struct IocpHandle(HANDLE);

impl Drop for IocpHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an owned IOCP handle that has not been closed.
        let _closed = unsafe { CloseHandle(self.0) };
    }
}

/// Owned Windows sockaddr storage.
#[derive(Clone, Copy)]
struct WinSockAddr {
    /// Aligned storage containing IPv4 or IPv6 sockaddr bytes.
    storage: SOCKADDR_STORAGE,
    /// Active address length in bytes.
    len: i32,
}

impl WinSockAddr {
    /// Converts a Rust socket address into Windows sockaddr storage.
    fn from_socket_addr(addr: SocketAddr) -> Self {
        let mut storage = SOCKADDR_STORAGE::default();
        let len = match addr {
            SocketAddr::V4(v4) => {
                let value = SOCKADDR_IN {
                    sin_family: AF_INET,
                    sin_port: v4.port().to_be(),
                    sin_addr: IN_ADDR {
                        S_un: IN_ADDR_0 {
                            S_addr: u32::from_ne_bytes(v4.ip().octets()),
                        },
                    },
                    sin_zero: [0; 8],
                };
                // SAFETY: `storage` is writable and large/aligned enough for SOCKADDR_IN.
                unsafe { ptr::write(ptr::from_mut(&mut storage).cast::<SOCKADDR_IN>(), value) };
                i32::try_from(size_of::<SOCKADDR_IN>()).unwrap_or(0)
            }
            SocketAddr::V6(v6) => {
                let value = SOCKADDR_IN6 {
                    sin6_family: AF_INET6,
                    sin6_port: v6.port().to_be(),
                    sin6_flowinfo: v6.flowinfo(),
                    sin6_addr: IN6_ADDR {
                        u: IN6_ADDR_0 {
                            Byte: v6.ip().octets(),
                        },
                    },
                    Anonymous: SOCKADDR_IN6_0 {
                        sin6_scope_id: v6.scope_id(),
                    },
                };
                // SAFETY: `storage` is writable and large/aligned enough for SOCKADDR_IN6.
                unsafe { ptr::write(ptr::from_mut(&mut storage).cast::<SOCKADDR_IN6>(), value) };
                i32::try_from(size_of::<SOCKADDR_IN6>()).unwrap_or(0)
            }
        };
        Self { storage, len }
    }

    /// Converts Windows sockaddr storage back into a Rust socket address.
    fn to_socket_addr(self) -> Option<SocketAddr> {
        if self.storage.ss_family == AF_INET {
            // SAFETY: family says IPv4 and the storage is aligned for SOCKADDR_IN.
            let sin = unsafe { ptr::read(ptr::from_ref(&self.storage).cast::<SOCKADDR_IN>()) };
            // SAFETY: `S_addr` is the initialized union member when AF_INET.
            let raw = unsafe { sin.sin_addr.S_un.S_addr };
            let ip = Ipv4Addr::from(raw.to_ne_bytes());
            Some(SocketAddr::V4(SocketAddrV4::new(
                ip,
                u16::from_be(sin.sin_port),
            )))
        } else if self.storage.ss_family == AF_INET6 {
            // SAFETY: family says IPv6 and the storage is aligned for SOCKADDR_IN6.
            let sin6 = unsafe { ptr::read(ptr::from_ref(&self.storage).cast::<SOCKADDR_IN6>()) };
            // SAFETY: `Byte` is the initialized union member when AF_INET6.
            let octets = unsafe { sin6.sin6_addr.u.Byte };
            // SAFETY: the scope-id union arm is initialized for IPv6 addresses.
            let scope_id = unsafe { sin6.Anonymous.sin6_scope_id };
            let ip = Ipv6Addr::from(octets);
            Some(SocketAddr::V6(SocketAddrV6::new(
                ip,
                u16::from_be(sin6.sin6_port),
                sin6.sin6_flowinfo,
                scope_id,
            )))
        } else {
            None
        }
    }
}

/// Small aligned control buffer for receive operations (URO disabled).
#[repr(C, align(8))]
struct ControlBuffer {
    /// Raw bytes reserved for ancillary data.
    bytes: [u8; 64],
}

impl Default for ControlBuffer {
    fn default() -> Self {
        Self { bytes: [0; 64] }
    }
}

/// Heap-pinned overlapped receive state.
#[repr(C)]
struct RecvOp {
    /// Must stay first so a completion `OVERLAPPED*` casts back to `RecvOp`.
    overlapped: OVERLAPPED,
    /// Receive payload buffer.
    buffer: Vec<u8>,
    /// Single WSABUF referencing `buffer`.
    wsabuf: WSABUF,
    /// Source address storage.
    source: SOCKADDR_STORAGE,
    /// Ancillary control buffer.
    control: ControlBuffer,
    /// WSAMSG referencing all of the above.
    msg: WSAMSG,
}

/// Heap-pinned overlapped send state.
#[repr(C)]
struct SendOp {
    /// Must stay first so a completion `OVERLAPPED*` casts back to `SendOp`.
    overlapped: OVERLAPPED,
    /// Owned copy of the payload.
    payload: Vec<u8>,
    /// Single WSABUF referencing `payload`.
    wsabuf: WSABUF,
    /// Destination address storage.
    target: SOCKADDR_STORAGE,
    /// WSAMSG referencing the above.
    msg: WSAMSG,
}

/// Outcome of waiting for a single IOCP completion.
enum CompletionOutcome {
    /// Operation completed with the transferred byte count.
    Completed(u32),
    /// Operation timed out and was cancelled.
    TimedOut,
    /// Operation completed with an OS error code.
    Failed(i32),
}

/// Windows platform UDP driver.
pub struct PlatformDriver {
    /// Underlying standard UDP socket opened with overlapped support.
    socket: UdpSocket,
    /// Bound local address.
    local_addr: SocketAddr,
    /// Detected capability set.
    capabilities: OffloadCapabilities,
    /// Effective offload plan.
    plan: OffloadPlan,
    /// IOCP handle associated with the socket.
    completion_port: IocpHandle,
    /// Resolved `WSASendMsg` function pointer.
    send_msg: LPFN_WSASENDMSG,
    /// Resolved `WSARecvMsg` function pointer.
    recv_msg: LPFN_WSARECVMSG,
    /// Read timeout in milliseconds, using `INFINITE` for blocking waits.
    read_timeout_ms: Mutex<u32>,
    /// Non-blocking mode flag (zero-timeout IOCP wait).
    nonblocking: AtomicBool,
}

impl fmt::Debug for PlatformDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformDriver")
            .field("local_addr", &self.local_addr)
            .field("capabilities", &self.capabilities)
            .field("plan", &self.plan)
            .finish_non_exhaustive()
    }
}

impl PlatformDriver {
    /// Binds a Windows UDP driver, resolves message extension functions, and
    /// associates the socket with an IOCP completion port.
    ///
    /// # Errors
    ///
    /// Returns configuration, socket, extension lookup, or IOCP errors.
    pub fn bind(bind_addr: SocketAddr, config: &SocketConfig) -> Result<Self, IoError> {
        config.validate()?;
        let socket = UdpSocket::bind(bind_addr)?;
        apply_socket_buffers(&socket, &config.buffers)?;
        disable_udp_offloads(&socket)?;
        let completion_port = create_and_associate_iocp(&socket)?;
        let send_msg = resolve_extension::<LPFN_WSASENDMSG>(&socket, &WSAID_WSASENDMSG)?;
        if send_msg.is_none() {
            return Err(IoError::Unsupported("WSASendMsg extension unavailable"));
        }
        let recv_msg = resolve_extension::<LPFN_WSARECVMSG>(&socket, &WSAID_WSARECVMSG)?;
        if recv_msg.is_none() {
            return Err(IoError::Unsupported("WSARecvMsg extension unavailable"));
        }
        let local_addr = socket.local_addr()?;
        let capabilities = OffloadCapabilities {
            iocp: true,
            ..OffloadCapabilities::none()
        };
        let request = if config.enable_offload {
            OffloadRequest::all()
        } else {
            OffloadRequest::conservative()
        };
        let plan = OffloadPlan::resolve(request, capabilities);
        let timeout = config
            .read_timeout_ms
            .and_then(|millis| u32::try_from(millis).ok())
            .unwrap_or(INFINITE);
        Ok(Self {
            socket,
            local_addr,
            capabilities,
            plan,
            completion_port,
            send_msg,
            recv_msg,
            read_timeout_ms: Mutex::new(timeout),
            nonblocking: AtomicBool::new(config.nonblocking),
        })
    }

    /// Returns the raw Winsock socket handle.
    fn raw_socket(&self) -> SOCKET {
        usize::try_from(self.socket.as_raw_socket()).unwrap_or(0)
    }

    /// Waits for the completion associated with `target`.
    fn wait_completion(
        &self,
        target: *mut OVERLAPPED,
        timeout_ms: u32,
    ) -> Result<CompletionOutcome, io::Error> {
        let mut bytes = 0_u32;
        let mut key = 0_usize;
        let mut overlapped: *mut OVERLAPPED = ptr::null_mut();
        // SAFETY: completion port and out-pointers are valid for this blocking
        // or timed wait call.
        let ok = unsafe {
            GetQueuedCompletionStatus(
                self.completion_port.0,
                ptr::from_mut(&mut bytes),
                ptr::from_mut(&mut key),
                ptr::from_mut(&mut overlapped),
                timeout_ms,
            )
        };
        if ok != 0 {
            if overlapped != target {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IOCP completion pointer mismatch",
                ));
            }
            return Ok(CompletionOutcome::Completed(bytes));
        }
        if !overlapped.is_null() {
            let code = get_last_error_code();
            if overlapped != target {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IOCP completion pointer mismatch",
                ));
            }
            return Ok(CompletionOutcome::Failed(code));
        }
        let code = get_last_error_code();
        if code != WAIT_TIMEOUT_CODE {
            return Err(wsa_error_to_io(code));
        }
        // Cancel the pending overlapped operation and wait for cancellation
        // completion before the owning box is reclaimed.
        let socket = self.raw_socket();
        // SAFETY: `target` points to the live OVERLAPPED inside a Box held by
        // the caller and the socket handle is live.
        let _cancel = unsafe { CancelIoEx(socket_as_handle(socket), target) };
        let mut cancel_bytes = 0_u32;
        let mut cancel_key = 0_usize;
        let mut cancel_overlapped: *mut OVERLAPPED = ptr::null_mut();
        // SAFETY: waiting indefinitely for the cancellation completion of the
        // single outstanding operation is safe because the box stays alive.
        let _wait = unsafe {
            GetQueuedCompletionStatus(
                self.completion_port.0,
                ptr::from_mut(&mut cancel_bytes),
                ptr::from_mut(&mut cancel_key),
                ptr::from_mut(&mut cancel_overlapped),
                INFINITE,
            )
        };
        Ok(CompletionOutcome::TimedOut)
    }

    /// Returns the effective IOCP wait timeout.
    fn wait_timeout(&self) -> u32 {
        if self.nonblocking.load(Ordering::Relaxed) {
            return 0;
        }
        let guard = match self.read_timeout_ms.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard
    }

    /// Sends one datagram with overlapped `WSASendMsg`.
    fn send_one(&self, datagram: &OutboundDatagram<'_>) -> Result<(), IoError> {
        let Some(send_msg) = self.send_msg else {
            return Err(IoError::Unsupported("WSASendMsg extension unavailable"));
        };
        let destination = WinSockAddr::from_socket_addr(datagram.destination);
        let mut boxed = Box::new(SendOp {
            overlapped: OVERLAPPED::default(),
            payload: datagram.payload.to_vec(),
            wsabuf: WSABUF::default(),
            target: destination.storage,
            msg: WSAMSG::default(),
        });
        let length = u32::try_from(boxed.payload.len())
            .map_err(|_| IoError::InvalidConfig("UDP payload exceeds u32 length"))?;
        boxed.wsabuf.buf = boxed.payload.as_mut_ptr();
        boxed.wsabuf.len = length;
        boxed.msg.name = ptr::from_mut(&mut boxed.target).cast::<SOCKADDR>();
        boxed.msg.namelen = destination.len;
        boxed.msg.lpBuffers = ptr::from_mut(&mut boxed.wsabuf);
        boxed.msg.dwBufferCount = 1;
        boxed.msg.dwFlags = 0;
        let socket = self.raw_socket();
        let mut bytes = 0_u32;
        let msg_ptr = ptr::from_ref(&boxed.msg);
        let bytes_ptr = ptr::from_mut(&mut bytes);
        let overlapped_ptr = ptr::from_mut(&mut boxed.overlapped);
        // SAFETY: all message pointers reference live heap-allocated storage in
        // `boxed` that remains pinned until completion is observed.
        let result = unsafe { (send_msg)(socket, msg_ptr, 0, bytes_ptr, overlapped_ptr, None) };
        if result == SOCKET_ERROR {
            // SAFETY: WSAGetLastError has no preconditions.
            let code = unsafe { WSAGetLastError() };
            if code != WSA_IO_PENDING {
                return Err(wsa_error_to_io(code).into());
            }
        }
        let timeout = self.wait_timeout();
        match self.wait_completion(overlapped_ptr, timeout)? {
            CompletionOutcome::Completed(transferred) => {
                if usize::try_from(transferred).unwrap_or(0) != datagram.payload.len() {
                    return Err(IoError::Io(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "partial UDP datagram send",
                    )));
                }
                drop(boxed);
                Ok(())
            }
            CompletionOutcome::TimedOut => {
                let raw = Box::into_raw(boxed);
                // SAFETY: `raw` is the live allocation with OVERLAPPED first and
                // no further kernel references after cancellation completed.
                let _reclaimed = unsafe { Box::from_raw(raw) };
                Err(IoError::Io(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "UDP send timed out",
                )))
            }
            CompletionOutcome::Failed(code) => {
                drop(boxed);
                Err(wsa_error_to_io(code).into())
            }
        }
    }

    /// Receives one datagram with overlapped `WSARecvMsg`.
    fn recv_one(&self) -> Result<ReceivedDatagram, IoError> {
        let Some(recv_msg) = self.recv_msg else {
            return Err(IoError::Unsupported("WSARecvMsg extension unavailable"));
        };
        let mut boxed = Box::new(RecvOp {
            overlapped: OVERLAPPED::default(),
            buffer: vec![0_u8; crate::driver::MAX_UDP_PAYLOAD_BYTES],
            wsabuf: WSABUF::default(),
            source: SOCKADDR_STORAGE::default(),
            control: ControlBuffer::default(),
            msg: WSAMSG::default(),
        });
        let length = u32::try_from(boxed.buffer.len())
            .map_err(|_| IoError::InvalidConfig("receive buffer exceeds u32 length"))?;
        boxed.wsabuf.buf = boxed.buffer.as_mut_ptr();
        boxed.wsabuf.len = length;
        boxed.msg.name = ptr::from_mut(&mut boxed.source).cast::<SOCKADDR>();
        boxed.msg.namelen = i32::try_from(size_of::<SOCKADDR_STORAGE>()).unwrap_or(0);
        boxed.msg.lpBuffers = ptr::from_mut(&mut boxed.wsabuf);
        boxed.msg.dwBufferCount = 1;
        boxed.msg.Control.buf = boxed.control.bytes.as_mut_ptr();
        boxed.msg.Control.len = u32::try_from(boxed.control.bytes.len()).unwrap_or(u32::MAX);
        boxed.msg.dwFlags = 0;
        let socket = self.raw_socket();
        let mut bytes = 0_u32;
        let msg_ptr = ptr::from_mut(&mut boxed.msg);
        let bytes_ptr = ptr::from_mut(&mut bytes);
        let overlapped_ptr = ptr::from_mut(&mut boxed.overlapped);
        // SAFETY: all message pointers reference live heap-allocated storage in
        // `boxed` that remains pinned until completion is observed.
        let result = unsafe { (recv_msg)(socket, msg_ptr, bytes_ptr, overlapped_ptr, None) };
        if result == SOCKET_ERROR {
            // SAFETY: WSAGetLastError has no preconditions.
            let code = unsafe { WSAGetLastError() };
            if code != WSA_IO_PENDING {
                return Err(wsa_error_to_io(code).into());
            }
        }
        let timeout = self.wait_timeout();
        let transferred = match self.wait_completion(overlapped_ptr, timeout)? {
            CompletionOutcome::Completed(transferred) => transferred,
            CompletionOutcome::TimedOut => {
                let raw = Box::into_raw(boxed);
                // SAFETY: `raw` is the live allocation with OVERLAPPED first and
                // no further kernel references after cancellation completed.
                let _reclaimed = unsafe { Box::from_raw(raw) };
                return Err(IoError::Io(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "UDP receive timed out",
                )));
            }
            CompletionOutcome::Failed(code) => {
                drop(boxed);
                return Err(wsa_error_to_io(code).into());
            }
        };
        let source = WinSockAddr {
            storage: boxed.source,
            len: 0,
        };
        let Some(address) = source.to_socket_addr() else {
            drop(boxed);
            return Err(IoError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "WSARecvMsg returned an unsupported address family",
            )));
        };
        let payload_len = usize::try_from(transferred)
            .unwrap_or(0)
            .min(boxed.buffer.len());
        let mut payload = core::mem::take(&mut boxed.buffer);
        payload.truncate(payload_len);
        drop(boxed);
        Ok(ReceivedDatagram {
            source: address,
            payload,
            ecn: None,
        })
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
            self.send_one(datagram)?;
        }
        Ok(datagrams.len())
    }

    fn recv_batch(&mut self, max_packets: usize) -> Result<Vec<ReceivedDatagram>, IoError> {
        if max_packets == 0 {
            return Ok(Vec::new());
        }
        Ok(vec![self.recv_one()?])
    }

    fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), IoError> {
        let millis = timeout.map_or(INFINITE, |duration| {
            let raw = duration.as_millis();
            u32::try_from(raw).unwrap_or(INFINITE.saturating_sub(1))
        });
        let mut guard = match self.read_timeout_ms.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = millis;
        drop(guard);
        Ok(())
    }

    fn set_nonblocking(&self, nonblocking: bool) -> Result<(), IoError> {
        self.nonblocking.store(nonblocking, Ordering::Relaxed);
        Ok(())
    }
}

/// Creates an IOCP and associates the driver socket with it.
fn create_and_associate_iocp(socket: &UdpSocket) -> Result<IocpHandle, IoError> {
    // SAFETY: INVALID_HANDLE_VALUE creates a new unnamed IOCP; null args are
    // documented as unused in that mode.
    let port = unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, ptr::null_mut(), 0, 0) };
    if port.is_null() {
        // SAFETY: GetLastError has no preconditions.
        let code = get_last_error_code();
        return Err(wsa_error_to_io(code).into());
    }
    let handle = IocpHandle(port);
    let raw = usize::try_from(socket.as_raw_socket()).unwrap_or(0);
    // SAFETY: both handles are valid and the socket was opened with
    // WSA_FLAG_OVERLAPPED by the standard library.
    let associated = unsafe { CreateIoCompletionPort(socket_as_handle(raw), handle.0, 1, 0) };
    if associated.is_null() {
        // SAFETY: GetLastError has no preconditions.
        let code = get_last_error_code();
        return Err(wsa_error_to_io(code).into());
    }
    Ok(handle)
}

/// Resolves a Winsock extension function pointer with `WSAIoctl`.
fn resolve_extension<T>(socket: &UdpSocket, guid: &windows_sys::core::GUID) -> Result<T, IoError>
where
    T: Copy + Default,
{
    let mut value = T::default();
    let mut returned = 0_u32;
    let input_len = u32::try_from(size_of::<windows_sys::core::GUID>()).unwrap_or(0);
    let output_len = u32::try_from(size_of::<T>()).unwrap_or(0);
    let raw = usize::try_from(socket.as_raw_socket()).unwrap_or(0);
    // SAFETY: input points to a valid GUID and output points to writable
    // storage sized for the requested extension pointer on the live socket.
    let result = unsafe {
        WSAIoctl(
            raw,
            SIO_GET_EXTENSION_FUNCTION_POINTER,
            ptr::from_ref(guid).cast(),
            input_len,
            ptr::from_mut(&mut value).cast(),
            output_len,
            ptr::from_mut(&mut returned),
            ptr::null_mut(),
            None,
        )
    };
    if result != 0 {
        // SAFETY: WSAGetLastError has no preconditions.
        let code = unsafe { WSAGetLastError() };
        return Err(wsa_error_to_io(code).into());
    }
    Ok(value)
}

/// Applies best-effort socket buffer sizing on Windows.
fn apply_socket_buffers(
    socket: &UdpSocket,
    buffers: &crate::config::SocketBuffers,
) -> Result<(), IoError> {
    let raw = usize::try_from(socket.as_raw_socket()).unwrap_or(0);
    let recv = i32::try_from(buffers.recv_bytes).unwrap_or(i32::MAX);
    let send = i32::try_from(buffers.send_bytes).unwrap_or(i32::MAX);
    let length = i32::try_from(size_of::<i32>()).unwrap_or(0);
    // SAFETY: `recv` points to a valid i32 option value for the live socket.
    let recv_result = unsafe {
        setsockopt(
            raw,
            SOL_SOCKET,
            SO_RCVBUF,
            ptr::from_ref(&recv).cast(),
            length,
        )
    };
    if recv_result != 0 {
        // SAFETY: WSAGetLastError has no preconditions.
        let code = unsafe { WSAGetLastError() };
        if code != windows_sys::Win32::Networking::WinSock::WSAENOBUFS {
            return Err(wsa_error_to_io(code).into());
        }
    }
    // SAFETY: `send` points to a valid i32 option value for the live socket.
    let send_result = unsafe {
        setsockopt(
            raw,
            SOL_SOCKET,
            SO_SNDBUF,
            ptr::from_ref(&send).cast(),
            length,
        )
    };
    if send_result != 0 {
        // SAFETY: WSAGetLastError has no preconditions.
        let code = unsafe { WSAGetLastError() };
        if code != windows_sys::Win32::Networking::WinSock::WSAENOBUFS {
            return Err(wsa_error_to_io(code).into());
        }
    }
    Ok(())
}

/// Explicitly disables Windows URO and USO on this socket.
fn disable_udp_offloads(socket: &UdpSocket) -> Result<(), IoError> {
    let raw = usize::try_from(socket.as_raw_socket()).unwrap_or(0);
    let length = i32::try_from(size_of::<u32>()).unwrap_or(0);
    for option in [UDP_RECV_MAX_COALESCED_SIZE, UDP_SEND_MSG_SIZE] {
        // SAFETY: `DISABLED_DWORD` points to a valid DWORD option value for the
        // live UDP socket. Older Windows versions may reject unknown options;
        // the documented default is already zero (disabled), so that is safe.
        let result = unsafe {
            setsockopt(
                raw,
                IPPROTO_UDP,
                option,
                ptr::from_ref(&DISABLED_DWORD).cast(),
                length,
            )
        };
        if result != 0 {
            // SAFETY: WSAGetLastError has no preconditions.
            let code = unsafe { WSAGetLastError() };
            if !matches!(
                code,
                windows_sys::Win32::Networking::WinSock::WSAENOPROTOOPT
                    | windows_sys::Win32::Networking::WinSock::WSAEINVAL
            ) {
                return Err(wsa_error_to_io(code).into());
            }
        }
    }
    Ok(())
}

/// Converts a raw Winsock socket value into an OS handle without provenance.
const fn socket_as_handle(socket: SOCKET) -> HANDLE {
    ptr::without_provenance_mut(socket)
}

/// Reads the calling thread's last OS error as a signed error code.
fn get_last_error_code() -> i32 {
    // SAFETY: GetLastError has no arguments or preconditions.
    let code = unsafe { GetLastError() };
    i32::try_from(code).unwrap_or(0)
}

/// Converts a Winsock error code into a standard I/O error.
fn wsa_error_to_io(code: i32) -> io::Error {
    if code == WSAEWOULDBLOCK {
        return io::Error::new(io::ErrorKind::WouldBlock, format!("Winsock error {code}"));
    }
    if code == WSA_IO_PENDING {
        return io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("Winsock I/O pending {code}"),
        );
    }
    io::Error::from_raw_os_error(code)
}
