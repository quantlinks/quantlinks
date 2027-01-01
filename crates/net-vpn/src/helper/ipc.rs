// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local transport between an unprivileged daemon and the helper.

use alloc::sync::Arc;
use core::time::Duration;
use std::io::{self, Read, Write};

/// Who may use the helper.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    /// Unix user ids, or Windows SIDs such as `S-1-5-21-...`.
    pub users: Vec<String>,
    /// On macOS, also allow whoever owns the console session.
    pub console_user: bool,
}

impl Allowed {
    /// Parses one user per line. Blank lines and `#` comments are skipped.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self {
            users: text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .take(64)
                .map(str::to_owned)
                .collect(),
            console_user: false,
        }
    }
}

/// One end of a local connection.
#[derive(Debug, Clone)]
pub(crate) struct Stream(Arc<imp::Stream>);

impl Stream {
    pub(crate) fn timeouts(&self, read: Duration, write: Duration) {
        imp::timeouts(&self.0, read, write);
    }

    pub(crate) fn shutdown(&self) {
        imp::shutdown(&self.0);
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        imp::read(&self.0, buffer)
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        imp::write(&self.0, buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) struct Listener(imp::Listener);

impl Listener {
    pub(crate) fn bind(endpoint: &str, allowed: &Allowed) -> io::Result<Self> {
        imp::bind(endpoint, allowed).map(Self)
    }

    /// Accepts a connection and names its user, or `None` when refused.
    pub(crate) fn accept(&self, allowed: &Allowed) -> io::Result<(Stream, Option<String>)> {
        let (stream, user) = imp::accept(&self.0, allowed)?;
        Ok((Stream(Arc::new(stream)), user))
    }
}

pub(crate) fn connect(endpoint: &str) -> io::Result<Stream> {
    imp::connect(endpoint).map(|stream| Stream(Arc::new(stream)))
}

pub(crate) use imp::DEFAULT_ENDPOINT;

#[cfg(unix)]
mod imp {
    use core::time::Duration;
    use std::fs;
    use std::io::{self, Read as _, Write as _};
    use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _, PermissionsExt as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    use super::Allowed;

    pub(crate) type Stream = UnixStream;

    #[cfg(target_os = "linux")]
    pub(crate) const DEFAULT_ENDPOINT: &str = "/run/quantlinks/tun-helper.sock";
    #[cfg(not(target_os = "linux"))]
    pub(crate) const DEFAULT_ENDPOINT: &str = "/var/run/quantlinks-tun-helper.sock";

    pub(crate) struct Listener {
        inner: UnixListener,
        path: String,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            drop(fs::remove_file(&self.path));
        }
    }

    fn me() -> u32 {
        // SAFETY: `geteuid` takes no arguments and cannot fail.
        unsafe { libc::geteuid() }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn peer(stream: &UnixStream) -> io::Result<u32> {
        use std::os::fd::AsRawFd as _;
        let mut cred = libc::ucred {
            pid: 0,
            uid: u32::MAX,
            gid: u32::MAX,
        };
        let mut len = libc::socklen_t::try_from(size_of::<libc::ucred>()).unwrap_or(0);
        // SAFETY: the descriptor is live and `cred` and `len` describe a
        // writable `ucred` for the duration of the call.
        let result = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&raw mut cred).cast(),
                &raw mut len,
            )
        };
        if result == 0 {
            Ok(cred.uid)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn peer(stream: &UnixStream) -> io::Result<u32> {
        use std::os::fd::AsRawFd as _;
        let (mut uid, mut gid) = (u32::MAX, u32::MAX);
        // SAFETY: the descriptor is live and both outputs are writable.
        let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &raw mut uid, &raw mut gid) };
        if result == 0 {
            Ok(uid)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(crate) fn bind(endpoint: &str, _allowed: &Allowed) -> io::Result<Listener> {
        if let Ok(meta) = fs::symlink_metadata(endpoint) {
            if !meta.file_type().is_socket() {
                return Err(io::Error::other("helper path is occupied"));
            }
            if UnixStream::connect(endpoint).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "another helper is running",
                ));
            }
            fs::remove_file(endpoint)?;
        }
        let inner = UnixListener::bind(endpoint)?;
        // Every connection is checked against kernel-reported credentials.
        fs::set_permissions(endpoint, fs::Permissions::from_mode(0o666))?;
        Ok(Listener {
            inner,
            path: endpoint.to_owned(),
        })
    }

    fn named_uid(name: &str) -> Option<u32> {
        if name.is_empty() || name.contains(':') {
            return None;
        }
        let text = fs::read_to_string("/etc/passwd").ok()?;
        text.lines().find_map(|line| {
            let mut fields = line.split(':');
            let user = fields.next()?;
            let _password = fields.next()?;
            let id = fields.next()?;
            (user == name).then(|| id.parse().ok()).flatten()
        })
    }

    fn permitted(uid: u32, allowed: &Allowed) -> bool {
        uid == 0
            || uid == me()
            || allowed
                .users
                .iter()
                .any(|user| user.parse() == Ok(uid) || named_uid(user) == Some(uid))
            || (allowed.console_user
                && cfg!(target_os = "macos")
                && uid >= 500
                && fs::metadata("/dev/console").is_ok_and(|meta| meta.uid() == uid))
    }

    pub(crate) fn accept(
        listener: &Listener,
        allowed: &Allowed,
    ) -> io::Result<(Stream, Option<String>)> {
        let (stream, _) = listener.inner.accept()?;
        let user = peer(&stream)
            .ok()
            .filter(|uid| permitted(*uid, allowed))
            .map(|uid| uid.to_string());
        Ok((stream, user))
    }

    pub(crate) fn connect(endpoint: &str) -> io::Result<Stream> {
        let meta = fs::symlink_metadata(Path::new(endpoint))?;
        if !meta.file_type().is_socket() {
            return Err(io::Error::other("helper path is not a socket"));
        }
        let stream = UnixStream::connect(endpoint)?;
        // The system locations are writable only by root or the service
        // account, so the server must be the socket's owner.
        let server = peer(&stream)?;
        if server != meta.uid() && server != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "helper socket has an unexpected owner",
            ));
        }
        Ok(stream)
    }

    pub(crate) fn timeouts(stream: &Stream, read: Duration, write: Duration) {
        drop(stream.set_read_timeout(Some(read)));
        drop(stream.set_write_timeout(Some(write)));
    }

    pub(crate) fn shutdown(stream: &Stream) {
        drop(stream.shutdown(std::net::Shutdown::Both));
    }

    pub(crate) fn read(mut stream: &Stream, buffer: &mut [u8]) -> io::Result<usize> {
        stream.read(buffer)
    }

    pub(crate) fn write(mut stream: &Stream, buffer: &[u8]) -> io::Result<usize> {
        stream.write(buffer)
    }
}

#[cfg(windows)]
mod imp {
    use core::time::Duration;
    use std::io::{self, Read as _, Write as _};

    use net_access_platform::{WindowsPipeListener, WindowsPipeStream};

    use super::Allowed;

    pub(crate) type Stream = WindowsPipeStream;
    pub(crate) type Listener = WindowsPipeListener;

    pub(crate) const DEFAULT_ENDPOINT: &str = "quantlinks-tun-helper";

    fn is_sid(text: &str) -> bool {
        text.len() <= 184
            && text.strip_prefix("S-1-").is_some_and(|rest| {
                rest.split('-')
                    .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
            })
    }

    pub(crate) fn bind(endpoint: &str, allowed: &Allowed) -> io::Result<Listener> {
        let mut dacl = String::from("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;OW)");
        for user in allowed.users.iter().filter(|user| is_sid(user)) {
            // Read and write access only.
            dacl.push_str(&format!("(A;;0x12019f;;;{user})"));
        }
        WindowsPipeListener::bind_with_dacl(endpoint, &dacl)
    }

    pub(crate) fn accept(
        listener: &Listener,
        _allowed: &Allowed,
    ) -> io::Result<(Stream, Option<String>)> {
        // The pipe's access list already admitted only allowed users.
        let stream = listener.accept()?;
        Ok((stream, Some(String::from("pipe"))))
    }

    pub(crate) fn connect(endpoint: &str) -> io::Result<Stream> {
        let stream = WindowsPipeStream::connect(endpoint)?;
        let owner = stream.owner()?;
        if endpoint == DEFAULT_ENDPOINT && !matches!(owner.as_str(), "O:SY" | "O:BA") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "helper pipe has an unexpected owner",
            ));
        }
        Ok(stream)
    }

    pub(crate) fn timeouts(stream: &Stream, read: Duration, write: Duration) {
        stream.set_timeouts(Some(read), Some(write));
    }

    pub(crate) fn shutdown(stream: &Stream) {
        stream.shutdown();
    }

    pub(crate) fn read(mut stream: &Stream, buffer: &mut [u8]) -> io::Result<usize> {
        stream.read(buffer)
    }

    pub(crate) fn write(mut stream: &Stream, buffer: &[u8]) -> io::Result<usize> {
        stream.write(buffer)
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use core::time::Duration;
    use std::io;

    use super::Allowed;

    #[derive(Debug)]
    pub(crate) enum Stream {}
    pub(crate) enum Listener {}
    pub(crate) const DEFAULT_ENDPOINT: &str = "";

    fn none<T>() -> io::Result<T> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn bind(_: &str, _: &Allowed) -> io::Result<Listener> {
        none()
    }
    pub(crate) fn accept(l: &Listener, _: &Allowed) -> io::Result<(Stream, Option<String>)> {
        match *l {}
    }
    pub(crate) fn connect(_: &str) -> io::Result<Stream> {
        none()
    }
    pub(crate) fn timeouts(s: &Stream, _: Duration, _: Duration) {
        match *s {}
    }
    pub(crate) fn shutdown(s: &Stream) {
        match *s {}
    }
    pub(crate) fn read(s: &Stream, _: &mut [u8]) -> io::Result<usize> {
        match *s {}
    }
    pub(crate) fn write(s: &Stream, _: &[u8]) -> io::Result<usize> {
        match *s {}
    }
}
