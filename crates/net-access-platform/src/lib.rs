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
mod windows;
#[cfg(windows)]
pub use windows::{
    PIPE_DACL, WindowsPipeListener, WindowsPipeStream, connect_control, control_pipe_name,
};
