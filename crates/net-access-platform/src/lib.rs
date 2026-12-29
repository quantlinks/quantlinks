// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Narrow platform boundary for handing one transfer channel to an already
//! authenticated local peer. Unsafe descriptor conversion is confined to the
//! small functions in this crate; all policy and framing live elsewhere.

#![deny(missing_docs)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    clippy::arbitrary_source_item_ordering,
    reason = "platform functions mirror OS primitives and return I/O errors"
)]

/// Transfers one connected data stream to a peer over a Unix control socket.
///
/// # Errors
///
/// Returns an I/O error if the descriptor cannot be sent.
#[cfg(unix)]
pub fn send_stream(
    control: &std::os::unix::net::UnixStream,
    data: &std::os::unix::net::UnixStream,
) -> std::io::Result<()> {
    use std::io::IoSlice;
    use std::os::fd::AsRawFd as _;
    use std::os::unix::net::UnixStream;

    let payload = [0_u8; 1];
    let iov = [IoSlice::new(&payload)];
    let fd = data.as_raw_fd();
    let cmsg = [nix::sys::socket::ControlMessage::ScmRights(&[fd])];
    let sent = nix::sys::socket::sendmsg::<()>(
        control.as_raw_fd(),
        &iov,
        &cmsg,
        nix::sys::socket::MsgFlags::empty(),
        None,
    )
    .map_err(std::io::Error::from)?;
    if sent != 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WriteZero,
            "descriptor handoff sent a short marker",
        ));
    }
    // Keep the type visible so callers cannot accidentally pass a non-stream.
    let _: &UnixStream = data;
    Ok(())
}

/// Receives one connected data stream over a Unix control socket.
///
/// # Errors
///
/// Returns an I/O error or invalid-data error when exactly one descriptor is
/// not present.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "nix returns a received raw descriptor; this function converts it exactly once after validating cardinality"
)]
pub fn receive_stream(
    control: &std::os::unix::net::UnixStream,
) -> std::io::Result<std::os::unix::net::UnixStream> {
    use std::io::IoSliceMut;
    use std::os::fd::{AsRawFd as _, FromRawFd as _};
    use std::os::unix::net::UnixStream;

    let mut marker = [0_u8; 1];
    let mut iov = [IoSliceMut::new(&mut marker)];
    let mut cmsg_space = nix::cmsg_space!([std::os::fd::RawFd; 1]);
    let message = nix::sys::socket::recvmsg::<()>(
        control.as_raw_fd(),
        &mut iov,
        Some(&mut cmsg_space),
        nix::sys::socket::MsgFlags::empty(),
    )
    .map_err(std::io::Error::from)?;
    if message.bytes != 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "descriptor handoff marker was missing",
        ));
    }
    let cmsgs = message.cmsgs().map_err(std::io::Error::from)?;
    let mut descriptors = cmsgs
        .filter_map(|cmsg| match cmsg {
            nix::sys::socket::ControlMessageOwned::ScmRights(fds) => Some(fds),
            _ => None,
        })
        .flatten();
    let raw = descriptors.next().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "descriptor handoff carried no descriptor",
        )
    })?;
    if descriptors.next().is_some() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "descriptor handoff carried more than one descriptor",
        ));
    }
    // SAFETY: `raw` is a fresh descriptor received from the kernel for this
    // process, validated as the only descriptor in the message, and is a
    // connected stream socket created by the peer's `UnixStream::pair`.
    Ok(unsafe { UnixStream::from_raw_fd(raw) })
}

/// Platform marker used by callers to fail closed when handoff is unavailable.
#[cfg(not(any(unix, windows)))]
pub const HANDOFF_SUPPORTED: bool = false;

/// Platform marker used by callers to fail closed when handoff is unavailable.
#[cfg(any(unix, windows))]
pub const HANDOFF_SUPPORTED: bool = true;

#[cfg(windows)]
use interprocess::local_socket::traits::{Listener as _, Stream as _};

/// Window named-pipe stream used as a per-transfer data channel.
#[cfg(windows)]
pub struct WindowsPipeStream {
    inner: interprocess::local_socket::Stream,
}

#[cfg(windows)]
impl core::fmt::Debug for WindowsPipeStream {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("WindowsPipeStream")
    }
}

#[cfg(windows)]
impl std::io::Read for WindowsPipeStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

#[cfg(windows)]
impl std::io::Write for WindowsPipeStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(windows)]
impl WindowsPipeStream {
    /// Connects to a user-scoped named pipe by its per-installation name.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the pipe does not exist or access is denied.
    pub fn connect(name: &str) -> std::io::Result<Self> {
        use interprocess::local_socket::{GenericNamespaced, Stream, ToNsName};
        let endpoint = name
            .to_ns_name::<GenericNamespaced>()
            .map_err(std::io::Error::other)?;
        let stream = Stream::connect(endpoint).map_err(std::io::Error::other)?;
        Ok(Self { inner: stream })
    }
}

/// User-scoped Windows named-pipe listener with SYSTEM+owner-only DACL.
#[cfg(windows)]
pub struct WindowsPipeListener {
    inner: interprocess::local_socket::Listener,
    name: String,
}

#[cfg(windows)]
impl core::fmt::Debug for WindowsPipeListener {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("WindowsPipeListener")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[cfg(windows)]
impl WindowsPipeListener {
    /// Binds a unique named-pipe endpoint with access restricted to SYSTEM and
    /// the current pipe owner.
    ///
    /// # Errors
    ///
    /// Returns an I/O error for invalid names or bind/ACL failure.
    pub fn bind(name: &str) -> std::io::Result<Self> {
        use interprocess::local_socket::{GenericNamespaced, ListenerOptions, ToNsName};
        use interprocess::os::windows::local_socket::ListenerOptionsExt as _;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        use widestring::U16CString;

        let endpoint = name
            .to_ns_name::<GenericNamespaced>()
            .map_err(std::io::Error::other)?;
        let descriptor_text =
            U16CString::from_str("D:P(A;;GA;;;SY)(A;;GA;;;OW)").map_err(std::io::Error::other)?;
        let descriptor = SecurityDescriptor::deserialize(descriptor_text.as_ucstr())
            .map_err(std::io::Error::other)?;
        let options = ListenerOptions::new()
            .name(endpoint)
            .security_descriptor(descriptor);
        let inner = options.create_sync().map_err(std::io::Error::other)?;
        Ok(Self {
            inner,
            name: name.to_owned(),
        })
    }

    /// Returns the bound pipe name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// Accepts one local connection.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if accept fails.
    pub fn accept(&self) -> std::io::Result<WindowsPipeStream> {
        let stream = self.inner.accept().map_err(std::io::Error::other)?;
        Ok(WindowsPipeStream { inner: stream })
    }
}

/// Derives a stable, user-local namespaced pipe name from a control path.
#[cfg(windows)]
#[must_use]
pub fn control_pipe_name(path: &std::path::Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("quantlinks-access-{hash:016x}")
}

/// Connects to the user-scoped control pipe derived from a state path.
///
/// # Errors
///
/// Returns an I/O error if the pipe is unavailable.
#[cfg(windows)]
pub fn connect_control(path: &std::path::Path) -> std::io::Result<WindowsPipeStream> {
    WindowsPipeStream::connect(&control_pipe_name(path))
}

#[cfg(windows)]
impl std::io::Read for &WindowsPipeStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        (&self.inner).read(buf)
    }
}

#[cfg(windows)]
impl std::io::Write for &WindowsPipeStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        (&self.inner).write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        (&self.inner).flush()
    }
}
