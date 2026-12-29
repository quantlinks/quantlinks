// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-platform user-scoped local IPC endpoint, listener, connection, and
//! peer-credential primitives. This crate is intentionally free of crypto or
//! API dependencies so its Linux and Windows cfg paths can be clippy-checked
//! directly from any development host.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    reason = "items are grouped by IPC role; public constructors return typed LocalIpcError values"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::time::Duration;
use std::io::{Read, Write};

#[cfg(not(all(
    unix,
    not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
)))]
use interprocess::local_socket::ListenerOptions;
use interprocess::local_socket::{Name, Stream, prelude::*};
use serde::{Deserialize, Serialize};

/// Maximum accepted local IPC request/response line bytes. Sized to carry a
/// base64-encoded 64 MiB binary payload plus JSON framing.
pub const MAX_LOCAL_LINE_BYTES: usize = 96 * 1024 * 1024;

/// Read/write timeout applied to accepted local IPC connections.
pub const LOCAL_IPC_TIMEOUT: Duration = Duration::from_secs(5);

/// Error returned by local IPC transport and peer validation primitives.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalIpcError {
    /// Socket/pipe transport, bind, connect, or serialization failure.
    Io(String),
    /// Peer credentials were absent or unverifiable.
    UnauthenticatedPeer,
    /// Peer credentials did not match the local authority binding.
    UnauthorizedPeer(String),
}

impl fmt::Display for LocalIpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(reason) => write!(f, "local IPC error: {reason}"),
            Self::UnauthenticatedPeer => f.write_str("peer credentials are missing"),
            Self::UnauthorizedPeer(reason) => write!(f, "unauthorized local peer: {reason}"),
        }
    }
}

impl core::error::Error for LocalIpcError {}

/// Local socket endpoint name (filesystem path on Unix, pipe name on Windows).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LocalEndpoint {
    /// Socket path or namespace name.
    name: String,
}

impl LocalEndpoint {
    /// Creates an endpoint from a path or namespace name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// Returns the endpoint name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Builds the default endpoint under a state directory.
    #[must_use]
    pub fn for_state_dir(state_dir: &std::path::Path, role: &str) -> Self {
        #[cfg(unix)]
        {
            Self::new(
                state_dir
                    .join(alloc::format!("netd-{role}.sock"))
                    .display()
                    .to_string(),
            )
        }
        #[cfg(not(unix))]
        {
            let state_hint = state_dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("default");
            let hash = windows_user_namespace_hash();
            Self::new(alloc::format!(
                "quantlinks-netd-{role}-{state_hint}-{hash:016x}"
            ))
        }
    }

    /// Returns the interprocess socket name on this platform.
    fn socket_name(&self) -> Result<Name<'_>, LocalIpcError> {
        #[cfg(unix)]
        {
            use interprocess::local_socket::{GenericFilePath, ToFsName};
            self.name
                .as_str()
                .to_fs_name::<GenericFilePath>()
                .map_err(|error| LocalIpcError::Io(error.to_string()))
        }
        #[cfg(windows)]
        {
            use interprocess::local_socket::{GenericNamespaced, ToNsName};
            self.name
                .as_str()
                .to_ns_name::<GenericNamespaced>()
                .map_err(|error| LocalIpcError::Io(error.to_string()))
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(LocalIpcError::Io(String::from(
                "local sockets unsupported on this platform",
            )))
        }
    }
}

/// Peer credentials returned by the OS local socket or named pipe layer.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCredentials {
    /// Effective Unix UID when available.
    pub uid: Option<u32>,
    /// Peer process ID when available (`SO_PEERCRED`,
    /// `LOCAL_PEERCRED`, or `GetNamedPipeClientProcessId`).
    pub pid: Option<u32>,
}

impl PeerCredentials {
    /// Creates peer credentials from OS-provided values.
    #[must_use]
    pub const fn new(uid: Option<u32>, pid: Option<u32>) -> Self {
        Self { uid, pid }
    }
}

/// Validates connecting peer credentials against the local authority binding.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerValidator {
    /// Expected Unix effective UID, when matching by UID.
    expected_uid: Option<u32>,
    /// Expected peer process ID, when pinned to one process.
    expected_pid: Option<u32>,
    /// Require an OS-provided UID.
    require_uid: bool,
    /// Require an OS-provided peer PID.
    require_pid: bool,
}

impl PeerValidator {
    /// Creates a validator with explicit expected values.
    #[must_use]
    #[allow(
        clippy::similar_names,
        reason = "uid/pid fields mirror OS credential terminology"
    )]
    pub const fn new(
        expected_uid: Option<u32>,
        expected_pid: Option<u32>,
        require_uid: bool,
        require_pid: bool,
    ) -> Self {
        Self {
            expected_uid,
            expected_pid,
            require_uid,
            require_pid,
        }
    }

    /// Creates a validator bound to the current user.
    ///
    /// On Unix this pins the effective UID. On Windows this requires the
    /// named-pipe client PID obtained via `GetNamedPipeClientProcessId`.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] if the current user cannot be read.
    #[cfg_attr(
        windows,
        allow(
            clippy::missing_const_for_fn,
            reason = "only the Unix branch reads process credentials"
        )
    )]
    pub fn current_user() -> Result<Self, LocalIpcError> {
        #[cfg(unix)]
        {
            let uid = nix::unistd::geteuid().as_raw();
            Ok(Self {
                expected_uid: Some(uid),
                expected_pid: None,
                require_uid: true,
                require_pid: false,
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                expected_uid: None,
                expected_pid: None,
                require_uid: false,
                require_pid: true,
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(LocalIpcError::Io(String::from(
                "local peer credentials unsupported on this platform",
            )))
        }
    }

    /// Returns the expected UID.
    #[must_use]
    pub const fn expected_uid(&self) -> Option<u32> {
        self.expected_uid
    }

    /// Returns the expected PID.
    #[must_use]
    pub const fn expected_pid(&self) -> Option<u32> {
        self.expected_pid
    }

    /// Validates peer credentials, rejecting missing or mismatched peers.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::UnauthenticatedPeer`] when required credentials
    /// are absent and [`LocalIpcError::UnauthorizedPeer`] when they mismatch.
    pub fn validate(&self, credentials: &PeerCredentials) -> Result<(), LocalIpcError> {
        if credentials.uid.is_none() && credentials.pid.is_none() {
            return Err(LocalIpcError::UnauthenticatedPeer);
        }
        if self.require_uid && credentials.uid.is_none() {
            return Err(LocalIpcError::UnauthenticatedPeer);
        }
        if self.require_pid && credentials.pid.is_none() {
            return Err(LocalIpcError::UnauthenticatedPeer);
        }
        if let Some(expected_uid) = self.expected_uid
            && credentials.uid != Some(expected_uid)
        {
            return Err(LocalIpcError::UnauthorizedPeer(alloc::format!(
                "expected uid {expected_uid}, got {:?}",
                credentials.uid
            )));
        }
        if let Some(expected_pid) = self.expected_pid
            && credentials.pid != Some(expected_pid)
        {
            return Err(LocalIpcError::UnauthorizedPeer(alloc::format!(
                "expected pid {expected_pid}, got {:?}",
                credentials.pid
            )));
        }
        if self.expected_uid.is_none()
            && self.expected_pid.is_none()
            && !self.require_uid
            && !self.require_pid
        {
            return Err(LocalIpcError::UnauthenticatedPeer);
        }
        Ok(())
    }
}

/// Hashes the current Windows user identity for a user-scoped pipe name.
#[cfg(not(unix))]
#[allow(
    clippy::disallowed_methods,
    reason = "Windows named-pipe isolation needs the current user identity; this crate has no net-config dependency"
)]
fn windows_user_namespace_hash() -> u64 {
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let name = std::env::var("USERNAME").unwrap_or_default();
    let identity = alloc::format!("{domain}\\{name}");
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in identity.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Removes a stale Unix socket file left behind by a crashed or signaled
/// process, while preserving a path that is still served by a live listener.
#[cfg(unix)]
fn remove_stale_unix_socket(path: &str) -> Result<(), LocalIpcError> {
    use std::os::unix::fs::FileTypeExt;
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(LocalIpcError::Io(error.to_string())),
    };
    if !metadata.file_type().is_socket() {
        return Ok(());
    }
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(_live) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
            ) =>
        {
            match std::fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(remove_error) if remove_error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(remove_error) => Err(LocalIpcError::Io(remove_error.to_string())),
            }
        }
        Err(_other) => Ok(()),
    }
}

/// Binds an owner-only Unix listener where `fchmod` cannot set the mode.
///
/// A bound socket refuses connections until it listens, so restricting it in
/// between leaves no window. Changing the process umask instead would strip
/// permissions from files other threads create at the same moment. `rustix`
/// accepts every path length that interprocess does.
#[cfg(all(
    unix,
    not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
))]
fn bind_owner_only(path: &str) -> rustix::io::Result<std::os::unix::net::UnixListener> {
    use rustix::fs::{AtFlags, CWD, Mode, chmodat};
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, listen, socket};

    // The kernel caps the backlog at its own maximum.
    const BACKLOG: i32 = 128;

    let address = SocketAddrUnix::new(path)?;
    let fd = socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
    rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::CLOEXEC)?;
    bind(&fd, &address)?;
    let owner = Mode::RUSR | Mode::WUSR;
    let listening =
        chmodat(CWD, path, owner, AtFlags::SYMLINK_NOFOLLOW).and_then(|()| listen(&fd, BACKLOG));
    if let Err(error) = listening {
        // The bind error is the one that matters; a leftover socket is stale.
        drop(std::fs::remove_file(path));
        return Err(error);
    }
    Ok(fd.into())
}

/// User-scoped local listener using Unix domain sockets or Named Pipes.
pub struct LocalListener {
    /// Underlying interprocess listener.
    inner: interprocess::local_socket::Listener,
    /// Endpoint bound by this listener.
    endpoint: LocalEndpoint,
    /// Removes the socket path that interprocess does not track.
    #[cfg(all(
        unix,
        not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
    ))]
    _path: SocketPath,
}

/// Removes a socket path on drop.
#[cfg(all(
    unix,
    not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
))]
struct SocketPath(String);

#[cfg(all(
    unix,
    not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
))]
impl Drop for SocketPath {
    fn drop(&mut self) {
        // A path already gone needs no cleanup, as with interprocess.
        drop(std::fs::remove_file(&self.0));
    }
}

impl fmt::Debug for LocalListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalListener")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl LocalListener {
    /// Binds a user-scoped local listener.
    ///
    /// Unix listeners use mode 0600 (the socket path is cleaned up on drop);
    /// Windows Named Pipe listeners use an SDDL descriptor granting access
    /// only to SYSTEM and the pipe owner.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] for bind/permission failures.
    pub fn bind(endpoint: LocalEndpoint) -> Result<Self, LocalIpcError> {
        #[cfg(all(
            unix,
            not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
        ))]
        {
            let _name = endpoint.socket_name()?;
            remove_stale_unix_socket(endpoint.name())?;
            let listener = bind_owner_only(endpoint.name())
                .map_err(|error| LocalIpcError::Io(std::io::Error::from(error).to_string()))?;
            let inner = interprocess::os::unix::uds_local_socket::Listener::from(listener).into();
            let path = SocketPath(endpoint.name().to_owned());
            Ok(Self {
                inner,
                endpoint,
                _path: path,
            })
        }
        #[cfg(not(all(
            unix,
            not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
        )))]
        {
            let name = endpoint.socket_name()?;
            #[cfg(unix)]
            remove_stale_unix_socket(endpoint.name())?;
            let base_options = ListenerOptions::new().name(name);
            #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))]
            let options = {
                use interprocess::os::unix::local_socket::ListenerOptionsExt;
                base_options.mode(0o600)
            };
            #[cfg(windows)]
            let options = {
                use interprocess::os::windows::local_socket::ListenerOptionsExt;
                use interprocess::os::windows::security_descriptor::SecurityDescriptor;
                use widestring::U16CString;
                let wide = U16CString::from_str(WINDOWS_USER_SDDL)
                    .map_err(|error| LocalIpcError::Io(error.to_string()))?;
                let descriptor = SecurityDescriptor::deserialize(wide.as_ucstr())
                    .map_err(|error| LocalIpcError::Io(error.to_string()))?;
                base_options.security_descriptor(descriptor)
            };
            let inner = options
                .create_sync()
                .map_err(|error| LocalIpcError::Io(error.to_string()))?;
            Ok(Self { inner, endpoint })
        }
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        &self.endpoint
    }

    /// Accepts one local connection.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] on accept failure.
    pub fn accept(&self) -> Result<LocalConnection, LocalIpcError> {
        let stream = self
            .inner
            .accept()
            .map_err(|error| LocalIpcError::Io(error.to_string()))?;
        let connection = LocalConnection { stream };
        connection.set_io_timeouts(LOCAL_IPC_TIMEOUT)?;
        Ok(connection)
    }
}

/// SDDL descriptor scoping a named pipe to SYSTEM and the object owner.
#[cfg(windows)]
pub const WINDOWS_USER_SDDL: &str = "D:P(A;;GA;;;SY)(A;;GA;;;OW)";

/// Accepted or client-side local IPC connection.
pub struct LocalConnection {
    /// Underlying interprocess stream.
    stream: Stream,
}

impl fmt::Debug for LocalConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalConnection")
    }
}

impl LocalConnection {
    /// Connects to a local daemon endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] on connect failure.
    pub fn connect(endpoint: &LocalEndpoint) -> Result<Self, LocalIpcError> {
        let name = endpoint.socket_name()?;
        let stream = Stream::connect(name).map_err(|error| LocalIpcError::Io(error.to_string()))?;
        Ok(Self { stream })
    }

    /// Reads OS peer credentials for this connection.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] if the OS credential query fails.
    pub fn peer_credentials(&self) -> Result<PeerCredentials, LocalIpcError> {
        let credentials = self
            .stream
            .peer_creds()
            .map_err(|error| LocalIpcError::Io(error.to_string()))?;
        #[cfg(unix)]
        let uid = credentials.euid();
        #[cfg(not(unix))]
        let uid = None;
        #[cfg(unix)]
        let pid = credentials
            .pid()
            .and_then(|value| u32::try_from(value).ok());
        #[cfg(windows)]
        let pid = credentials.pid();
        #[cfg(not(any(unix, windows)))]
        let pid = None;
        Ok(PeerCredentials::new(uid, pid))
    }

    /// Applies read and write timeouts to this connection.
    ///
    /// Named pipes that do not support timeouts leave the connection unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] when a supported timeout cannot be applied.
    pub fn set_io_timeouts(&self, timeout: Duration) -> Result<(), LocalIpcError> {
        for outcome in [
            self.stream.set_recv_timeout(Some(timeout)),
            self.stream.set_send_timeout(Some(timeout)),
        ] {
            match outcome {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {}
                // macOS refuses socket options once the peer has hung up. Such
                // a socket cannot block, and it must not stop the listener.
                Err(error)
                    if cfg!(target_vendor = "apple")
                        && error.kind() == std::io::ErrorKind::InvalidInput => {}
                Err(error) => return Err(LocalIpcError::Io(error.to_string())),
            }
        }
        Ok(())
    }

    /// Reads a bounded newline-terminated JSON line.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] for read, size-bound, or parse failures.
    pub fn read_json_line<T: serde::de::DeserializeOwned>(&mut self) -> Result<T, LocalIpcError> {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let read = self
                .stream
                .read(&mut buffer)
                .map_err(|error| LocalIpcError::Io(error.to_string()))?;
            if read == 0 {
                break;
            }
            let chunk = buffer
                .get(..read)
                .ok_or_else(|| LocalIpcError::Io(String::from("invalid read count")))?;
            if let Some(position) = chunk.iter().position(|byte| *byte == b'\n') {
                let prefix = chunk
                    .get(..position)
                    .ok_or_else(|| LocalIpcError::Io(String::from("invalid newline position")))?;
                bytes.extend_from_slice(prefix);
                break;
            }
            if bytes.len().saturating_add(chunk.len()) > MAX_LOCAL_LINE_BYTES {
                return Err(LocalIpcError::Io(String::from(
                    "local IPC line exceeds bound",
                )));
            }
            bytes.extend_from_slice(chunk);
        }
        if bytes.is_empty() {
            return Err(LocalIpcError::Io(String::from("empty local IPC request")));
        }
        serde_json::from_slice(&bytes).map_err(|error| LocalIpcError::Io(error.to_string()))
    }

    /// Writes a newline-terminated JSON response line.
    ///
    /// # Errors
    ///
    /// Returns [`LocalIpcError::Io`] for serialization or write failures.
    pub fn write_json_line<T: Serialize>(&mut self, value: &T) -> Result<(), LocalIpcError> {
        let mut encoded =
            serde_json::to_string(value).map_err(|error| LocalIpcError::Io(error.to_string()))?;
        encoded.push('\n');
        self.stream
            .write_all(encoded.as_bytes())
            .map_err(|error| LocalIpcError::Io(error.to_string()))
    }
}
