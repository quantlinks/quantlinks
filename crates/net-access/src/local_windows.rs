// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Windows local control and per-transfer named-pipe handoff. Each transfer
//! creates a unique user-scoped named pipe with a SYSTEM+owner DACL and a
//! one-time connection token delivered over the authenticated control pipe.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use net_access_platform::{WindowsPipeListener, WindowsPipeStream, connect_control};
use serde::{Deserialize, Serialize};

pub use crate::channel::unix_now;
use crate::channel::{self, Carrier, Channel, ChannelControl, ControlSession};
use crate::error::AccessError;
use crate::key::KeyPair;
use crate::protocol::{AccessService, Handshake, Request, Response, read_frame, write_frame};

const DATA_PIPE_PREFIX: &str = "quantlinks-access-data-";

#[derive(Debug, Clone, Serialize, Deserialize)]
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
        (&*self.0).flush()
    }
}
impl ChannelControl for Pipe {
    fn set_timeout(&self, _timeout: Option<Duration>) {}
    fn shutdown(&self) {}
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

/// Windows local control server with no fixed data pipe name.
#[derive(Debug)]
pub struct LocalHandoffServer {
    control: PathBuf,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl LocalHandoffServer {
    /// Binds the user-scoped control named pipe and accepts paired clients.
    ///
    /// # Errors
    ///
    /// Returns bind or I/O failure.
    pub fn bind(control: PathBuf, service: Arc<Mutex<AccessService>>) -> Result<Self, AccessError> {
        let listener =
            WindowsPipeListener::bind(&net_access_platform::control_pipe_name(&control))?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);
        let thread = thread::spawn(move || {
            while let Ok(stream) = listener.accept() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let shared = Arc::clone(&service);
                drop(thread::Builder::new().spawn(move || {
                    drop(serve(wrap(stream), &shared));
                }));
            }
        });
        Ok(Self {
            control,
            shutdown,
            thread: Some(thread),
        })
    }

    /// Returns the control path used to derive the named-pipe endpoint.
    #[must_use]
    pub fn control_path(&self) -> &Path {
        self.control.as_path()
    }
}

impl Drop for LocalHandoffServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        drop(connect_control(&self.control));
        if let Some(handle) = self.thread.take() {
            drop(handle.join());
        }
    }
}

fn serve(mut control: Channel, service: &Arc<Mutex<AccessService>>) -> Result<(), AccessError> {
    channel::serve_control(&mut control, service, |control| {
        let handoff = Handoff {
            pipe: format!(
                "{DATA_PIPE_PREFIX}{}",
                crate::key::hex(&net_crypto::random_array::<16>()?)
            ),
            token: net_crypto::random_array::<32>()?.to_vec(),
        };
        let listener = WindowsPipeListener::bind(&handoff.pipe)?;
        write_frame(control, &handoff)?;
        let shared = Arc::clone(service);
        drop(thread::Builder::new().spawn(move || {
            if let Ok(data) = listener.accept() {
                let mut data = wrap(data);
                if read_frame::<Handoff, _>(&mut data).is_ok_and(|seen| seen.token == handoff.token)
                {
                    drop(channel::serve_data(data, &shared));
                }
            }
        })?);
        Ok(())
    })
}

/// Client-side local control connection.
#[derive(Debug)]
pub struct LocalControlClient {
    session: ControlSession,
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
        let channel = wrap(connect_control(control)?);
        Ok(Self {
            session: ControlSession::open_with(channel, grant, application, handshake)?,
        })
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
        if !response.needs_channel() {
            return Ok((response, None));
        }
        let handoff: Handoff = read_frame(self.session.channel_mut())?;
        if !handoff.pipe.starts_with(DATA_PIPE_PREFIX) {
            return Err(AccessError::Authentication);
        }
        let mut data = wrap(WindowsPipeStream::connect(&handoff.pipe)?);
        write_frame(&mut data, &handoff)?;
        Ok((response, Some(data)))
    }
}
