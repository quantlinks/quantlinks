// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Windows local control and per-transfer named-pipe handoff. Each transfer
//! creates a unique single-use pipe that only SYSTEM and its owner may open.
//! The name and a one-time token travel over the authenticated control pipe,
//! and the pipe accepts only the process that holds that control pipe.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use net_access_platform::{WindowsPipeListener, WindowsPipeStream, connect_control};
use serde::{Deserialize, Serialize};

use crate::admission::{AdmissionLimits, AdmissionStats, Purpose};
pub use crate::channel::unix_now;
use crate::channel::{
    self, Carrier, Channel, ChannelControl, ControlSession, HANDSHAKE_TIMEOUT, LocalGate,
    ServiceChannel, TRANSFER_TIMEOUT,
};
use crate::error::AccessError;
use crate::key::KeyPair;
use crate::protocol::{
    AccessService, Handshake, Request, Response, read_frame_within, write_frame,
};

const DATA_PIPE_PREFIX: &str = "quantlinks-access-data-";
const MAX_HANDOFF: usize = 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Handoff {
    pipe: String,
    #[serde(with = "crate::wire::bytes")]
    token: Vec<u8>,
}

struct Pipe(Arc<WindowsPipeStream>);

impl io::Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buffer)
    }
}
impl io::Write for Pipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl ChannelControl for Pipe {
    fn set_timeout(&self, timeout: Option<Duration>) {
        self.0
            .set_timeouts(timeout, Some(timeout.unwrap_or(TRANSFER_TIMEOUT)));
    }
    fn shutdown(&self) {
        self.0.shutdown();
    }
    fn carrier(&self) -> Carrier {
        Carrier::Local
    }
}

fn wrap(stream: WindowsPipeStream) -> Channel {
    let stream = Arc::new(stream);
    Channel::new(
        Pipe(Arc::clone(&stream)),
        Pipe(Arc::clone(&stream)),
        Pipe(stream),
    )
}

/// Two connected ends of a private pipe inside this process.
pub fn pair() -> Result<(Channel, Channel), AccessError> {
    let name = format!(
        "quantlinks-access-pair-{}",
        crate::key::hex(&net_crypto::random_array::<16>()?)
    );
    let listener = WindowsPipeListener::bind_once(&name)?;
    let process = std::process::id();
    let client = connect_to(&name, process)?;
    Ok((client, accept_from(&listener, process, HANDSHAKE_TIMEOUT)?))
}

/// Completes the service stream proof over a handed-off local channel.
pub fn open_stream(
    channel: Channel,
    ticket: &crate::stream::ServiceTicket,
    application: &KeyPair,
) -> Result<ServiceChannel, AccessError> {
    ServiceChannel::open(channel, ticket, application)
}

/// Accepts the one client of a per-transfer pipe and refuses any process
/// other than `process`.
pub fn accept_from(
    listener: &WindowsPipeListener,
    process: u32,
    timeout: Duration,
) -> Result<Channel, AccessError> {
    let stream = listener.accept_within(Some(timeout))?;
    if stream.peer_process() != process {
        return Err(AccessError::Authentication);
    }
    Ok(wrap(stream))
}

/// Opens a per-transfer pipe served by `process`.
pub fn connect_to(name: &str, process: u32) -> Result<Channel, AccessError> {
    let stream = WindowsPipeStream::connect(name)?;
    if stream.peer_process() != process {
        return Err(AccessError::Authentication);
    }
    Ok(wrap(stream))
}

/// Windows local control server with no fixed data pipe name.
#[derive(Debug)]
pub struct LocalHandoffServer {
    control: PathBuf,
    shutdown: Arc<AtomicBool>,
    listener: Arc<WindowsPipeListener>,
    gate: Arc<LocalGate>,
    thread: Option<thread::JoinHandle<()>>,
}

impl LocalHandoffServer {
    /// Binds the user-scoped control named pipe and accepts paired clients.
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
        let listener = Arc::new(WindowsPipeListener::bind(
            &net_access_platform::control_pipe_name(&control),
        )?);
        let bound = Arc::clone(&listener);
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);
        let thread = thread::Builder::new().spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let Ok(stream) = bound.accept() else {
                    break;
                };
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let shared = Arc::clone(&service);
                let process = stream.peer_process();
                accepting.serve(wrap(stream), Purpose::Control, move |mut channel, gate| {
                    drop(serve(&mut channel, process, &shared, &gate));
                });
            }
        })?;
        Ok(Self {
            control,
            shutdown,
            listener,
            gate,
            thread: Some(thread),
        })
    }

    /// Admission counts of this listener.
    #[must_use]
    pub fn stats(&self) -> AdmissionStats {
        self.gate.stats()
    }

    /// Returns the control path used to derive the named-pipe endpoint.
    #[must_use]
    pub fn control_path(&self) -> &Path {
        self.control.as_path()
    }
}

impl Drop for LocalHandoffServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.listener.close();
        if let Some(handle) = self.thread.take() {
            drop(handle.join());
        }
        self.gate.stop();
    }
}

fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}

fn serve(
    control: &mut Channel,
    process: u32,
    service: &Arc<Mutex<AccessService>>,
    gate: &Arc<LocalGate>,
) -> Result<(), AccessError> {
    channel::serve_control(control, service, |control| {
        let handoff = Handoff {
            pipe: format!(
                "{DATA_PIPE_PREFIX}{}",
                crate::key::hex(&net_crypto::random_array::<16>()?)
            ),
            token: net_crypto::random_array::<32>()?.to_vec(),
        };
        let listener = WindowsPipeListener::bind_once(&handoff.pipe)?;
        let shared = Arc::clone(service);
        let offer = handoff.clone();
        gate.defer(
            || write_frame(control, &offer),
            move || accept_from(&listener, process, HANDSHAKE_TIMEOUT).ok(),
            move |mut data| {
                data.set_timeout(Some(HANDSHAKE_TIMEOUT));
                if read_frame_within::<Handoff, _>(&mut data, MAX_HANDOFF).is_ok_and(|seen| {
                    seen.pipe == handoff.pipe && same(&seen.token, &handoff.token)
                }) {
                    drop(channel::serve_data(data, &shared));
                }
            },
        )
    })
}

/// Client-side local control connection.
#[derive(Debug)]
pub struct LocalControlClient {
    session: ControlSession,
    server: u32,
}

impl LocalControlClient {
    /// Connects and completes the handshake.
    pub fn connect(
        control: &Path,
        grant: &crate::Grant,
        application: &KeyPair,
        handshake: &Handshake,
    ) -> Result<Self, AccessError> {
        let stream = connect_control(control)?;
        let server = stream.peer_process();
        Ok(Self {
            session: ControlSession::open_with(wrap(stream), grant, application, handshake)?,
            server,
        })
    }

    /// Established session.
    #[must_use]
    pub const fn session(&self) -> &ControlSession {
        &self.session
    }

    /// Receives the offer for the next data pipe without opening it.
    #[doc(hidden)]
    pub fn pending_offer(&mut self, request: &Request) -> Result<(Response, String), AccessError> {
        let response = self.session.request(request)?;
        if !response.needs_channel() {
            return Err(AccessError::Denied);
        }
        let handoff: Handoff = read_frame_within(self.session.channel_mut(), MAX_HANDOFF)?;
        Ok((response, handoff.pipe))
    }

    /// Sends one request. A response carrying a ticket also yields the
    /// private data channel for it.
    pub fn call(&mut self, request: &Request) -> Result<(Response, Option<Channel>), AccessError> {
        let response = self.session.request(request)?;
        if !response.needs_channel() {
            return Ok((response, None));
        }
        let handoff: Handoff = read_frame_within(self.session.channel_mut(), MAX_HANDOFF)?;
        if !handoff.pipe.starts_with(DATA_PIPE_PREFIX) {
            return Err(AccessError::Authentication);
        }
        let mut data = connect_to(&handoff.pipe, self.server)?;
        data.set_timeout(Some(HANDSHAKE_TIMEOUT));
        write_frame(&mut data, &handoff)?;
        Ok((response, Some(data)))
    }
}
