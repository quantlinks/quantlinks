// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Unix-domain local carrier. Each authorized ticket gets a private socket
//! pair whose client end is passed over the authenticated control connection.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::admission::{AdmissionLimits, AdmissionStats, Purpose};
pub use crate::channel::unix_now;
use crate::channel::{self, Channel, ControlSession, LocalGate, ServiceChannel};
use crate::error::AccessError;
use crate::key::KeyPair;
use crate::protocol::{AccessService, Handshake, Request, Response};

fn bind_listener(path: &Path) -> Result<UnixListener, AccessError> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Completes the service stream proof over a handed-off local stream.
///
/// # Errors
///
/// Returns authentication, rejection, or transport failure.
pub fn open_service_stream(
    stream: UnixStream,
    ticket: &crate::stream::ServiceTicket,
    application: &KeyPair,
) -> Result<ServiceChannel, AccessError> {
    ServiceChannel::open(Channel::unix(stream)?, ticket, application)
}

/// Downloads one authorized range over an already handed-off connected stream.
///
/// # Errors
///
/// Returns authentication, transport, range, or protocol errors.
pub fn download_range_stream(
    stream: UnixStream,
    ticket: &crate::transfer::TransferTicket,
    application: &KeyPair,
) -> Result<Vec<u8>, AccessError> {
    channel::read_transfer(Channel::unix(stream)?, ticket, application, |_| Ok(()))
}

/// Production local control listener with no discoverable data socket.
#[derive(Debug)]
pub struct LocalHandoffServer {
    control: PathBuf,
    shutdown: Arc<AtomicBool>,
    gate: Arc<LocalGate>,
    thread: Option<thread::JoinHandle<()>>,
}

impl LocalHandoffServer {
    /// Binds a user-only control socket and starts accepting paired clients.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the control socket cannot be bound.
    pub fn bind(control: PathBuf, service: Arc<Mutex<AccessService>>) -> Result<Self, AccessError> {
        Self::bind_with(control, service, AdmissionLimits::local())
    }

    /// Binds with explicit admission limits.
    pub fn bind_with(
        control: PathBuf,
        service: Arc<Mutex<AccessService>>,
        limits: AdmissionLimits,
    ) -> Result<Self, AccessError> {
        let gate = LocalGate::new(limits)?;
        let accepting = Arc::clone(&gate);
        let shutdown = Arc::new(AtomicBool::new(false));
        let listener = bind_listener(&control)?;
        let stop = Arc::clone(&shutdown);
        let thread = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (Ok(copy), Ok(channel)) = (stream.try_clone(), Channel::unix(stream))
                        else {
                            continue;
                        };
                        let shared = Arc::clone(&service);
                        accepting.serve(channel, Purpose::Control, move |channel, gate| {
                            drop(serve(&copy, channel, &shared, &gate));
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            gate,
            control,
            shutdown,
            thread: Some(thread),
        })
    }

    /// Admission counts of this listener.
    #[must_use]
    pub fn stats(&self) -> AdmissionStats {
        self.gate.stats()
    }

    /// Returns the control socket path.
    #[must_use]
    pub fn control_path(&self) -> &Path {
        self.control.as_path()
    }
}

impl Drop for LocalHandoffServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            drop(handle.join());
        }
        self.gate.stop();
        drop(fs::remove_file(&self.control));
    }
}

fn serve(
    stream: &UnixStream,
    mut channel: Channel,
    service: &Arc<Mutex<AccessService>>,
    gate: &Arc<LocalGate>,
) -> Result<(), AccessError> {
    channel::serve_control(&mut channel, service, |_| {
        let (for_peer, for_server) = UnixStream::pair()?;
        let data = Channel::unix(for_server)?;
        let shared = Arc::clone(service);
        net_access_platform::send_stream(stream, &for_peer)?;
        // Some kernels can flush a socket whose only reference is in flight,
        // so this copy stays open until the client has used it.
        gate.serve(data, Purpose::Data, move |data, _| {
            drop(channel::serve_held_data(data, &shared, for_peer));
        });
        Ok(())
    })
}

/// Two connected ends of a private socket pair.
pub fn pair() -> Result<(Channel, Channel), AccessError> {
    let (a, b) = UnixStream::pair()?;
    Ok((Channel::unix(a)?, Channel::unix(b)?))
}

/// Completes the service stream proof over any handed-off local channel.
pub fn open_stream(
    channel: Channel,
    ticket: &crate::stream::ServiceTicket,
    application: &KeyPair,
) -> Result<ServiceChannel, AccessError> {
    ServiceChannel::open(channel, ticket, application)
}

/// Receives the private data stream handed off after a successful ticket
/// response.
///
/// # Errors
///
/// Returns an I/O error when no descriptor is received.
pub fn receive_handoff(control: &UnixStream) -> Result<UnixStream, AccessError> {
    Ok(net_access_platform::receive_stream(control)?)
}

/// Client-side local control connection.
#[derive(Debug)]
pub struct LocalControlClient {
    session: ControlSession,
    control: UnixStream,
}

impl LocalControlClient {
    /// Connects and completes the handshake.
    ///
    /// # Errors
    ///
    /// Returns transport or authentication failure.
    pub fn connect(
        control: &Path,
        grant: &crate::Grant,
        application: &KeyPair,
        handshake: &Handshake,
    ) -> Result<Self, AccessError> {
        let control = UnixStream::connect(control)?;
        let session = ControlSession::open_with(
            Channel::unix(control.try_clone()?)?,
            grant,
            application,
            handshake,
        )?;
        Ok(Self { session, control })
    }

    /// Established session.
    #[must_use]
    pub const fn session(&self) -> &ControlSession {
        &self.session
    }

    /// Sends one request. A response carrying a ticket also yields the
    /// private data channel for it.
    ///
    /// # Errors
    ///
    /// Returns transport failure.
    pub fn call(&mut self, request: &Request) -> Result<(Response, Option<Channel>), AccessError> {
        let response = self.session.request(request)?;
        if response.needs_channel() {
            let data = Channel::unix(receive_handoff(&self.control)?)?;
            return Ok((response, Some(data)));
        }
        Ok((response, None))
    }
}
