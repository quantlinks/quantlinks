// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Endpoints, the background epoch watch, and reconnection.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use net_access::channel::{ChannelWatch, ControlSession};
use net_access::local::LocalControlClient;
use net_access::remote::RemoteControlClient;
use net_access::{AccessError, Grant, Handshake, KeyPair, Request, Response};

use crate::{
    AccessClient, AccessClientState, LocalAccessClient, RemoteAccessClient, RevocationTracker,
};

/// Longest single watch wait; durable state is re-read between waits.
const WATCH_WAIT_MILLIS: u64 = 5_000;

/// Where an access service listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// User-scoped local control path.
    Local(PathBuf),
    /// Remote QUIC listener with a pinned certificate.
    Remote {
        /// Listener address.
        address: SocketAddr,
        /// TLS server name.
        server_name: String,
        /// Pinned certificate.
        certificate_der: Vec<u8>,
    },
}

pub(crate) enum Carrier {
    Local(Box<LocalControlClient>),
    Remote(Box<RemoteControlClient>),
}

impl Carrier {
    fn session(&self) -> &ControlSession {
        match self {
            Self::Local(client) => client.session(),
            Self::Remote(client) => client.session(),
        }
    }

    fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        match self {
            Self::Local(client) => client.call(&request).map(|(response, _)| response),
            Self::Remote(client) => client.request(request),
        }
    }
}

impl Endpoint {
    /// Opens an enforced client session.
    pub fn connect(
        &self,
        grant: &Grant,
        application: KeyPair,
        state: &AccessClientState,
    ) -> Result<AccessClient, AccessError> {
        match self {
            Self::Local(path) => {
                LocalAccessClient::connect(path, grant, application, state).map(AccessClient::Local)
            }
            Self::Remote {
                address,
                server_name,
                certificate_der,
            } => RemoteAccessClient::connect(
                *address,
                server_name,
                certificate_der,
                grant,
                application,
                state,
            )
            .map(AccessClient::Remote),
        }
    }

    fn dial(
        &self,
        grant: &Grant,
        application: &KeyPair,
        tracker: &RevocationTracker,
    ) -> Result<Carrier, AccessError> {
        let handshake = handshake(grant, application, tracker)?;
        Ok(match self {
            Self::Local(path) => Carrier::Local(Box::new(LocalControlClient::connect(
                path,
                grant,
                application,
                &handshake,
            )?)),
            Self::Remote {
                address,
                server_name,
                certificate_der,
            } => Carrier::Remote(Box::new(RemoteControlClient::connect_with(
                *address,
                server_name,
                certificate_der,
                grant,
                application,
                &handshake,
            )?)),
        })
    }
}

pub(crate) fn handshake(
    grant: &Grant,
    application: &KeyPair,
    tracker: &RevocationTracker,
) -> Result<Handshake, AccessError> {
    Ok(Handshake::new(grant.id()?, &application.public_key())?.guarded(tracker.guard()))
}

#[derive(Default)]
struct Stop {
    stopped: bool,
    current: Option<ChannelWatch>,
}

/// Background thread following revocation state on its own session.
pub(crate) struct Watcher(Arc<(Mutex<Stop>, Condvar)>);

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Ok(mut stop) = self.0.0.lock() {
            stop.stopped = true;
            if let Some(current) = stop.current.take() {
                current.close();
            }
        }
        self.0.1.notify_all();
    }
}

fn stopped_within(shared: &(Mutex<Stop>, Condvar), limit: Duration) -> bool {
    let Ok(stop) = shared.0.lock() else {
        return true;
    };
    shared
        .1
        .wait_timeout_while(stop, limit, |stop| !stop.stopped)
        .map_or(true, |(stop, _)| stop.stopped)
}

fn retryable(error: &AccessError) -> bool {
    matches!(error, AccessError::Transport(_) | AccessError::Expired)
}

impl Watcher {
    pub(crate) fn start(
        endpoint: Endpoint,
        grant: &Grant,
        application: &KeyPair,
        tracker: &RevocationTracker,
    ) -> Result<Self, AccessError> {
        let shared = Arc::new((Mutex::new(Stop::default()), Condvar::new()));
        let control = Arc::clone(&shared);
        let grant = grant.clone();
        let application = application.duplicate()?;
        let tracker = tracker.clone();
        thread::Builder::new()
            .name("access-epoch-watch".into())
            .spawn(move || {
                let mut backoff = Duration::from_millis(250);
                while !stopped_within(&control, Duration::ZERO) && tracker.refresh().is_ok() {
                    let outcome: Result<(), AccessError> = endpoint
                        .dial(&grant, &application, &tracker)
                        .and_then(|mut carrier| {
                            {
                                let mut stop = control.0.lock().map_err(|_| AccessError::Denied)?;
                                if stop.stopped {
                                    return Err(AccessError::Denied);
                                }
                                stop.current = Some(carrier.session().watch());
                            }
                            while tracker.refresh().is_ok() {
                                let response = carrier.request(Request::WatchEpoch {
                                    after: tracker.greatest_epoch(),
                                    wait_millis: WATCH_WAIT_MILLIS,
                                })?;
                                if let Response::Error { code } = response {
                                    return Err(code.into());
                                }
                                backoff = Duration::from_millis(250);
                            }
                            tracker.refresh()
                        });
                    let Err(error) = outcome else {
                        return;
                    };
                    if !retryable(&error) && !matches!(error, AccessError::Crypto(_)) {
                        return;
                    }
                    if stopped_within(&control, backoff) {
                        return;
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(10));
                }
            })?;
        Ok(Self(shared))
    }
}

/// Client that re-establishes its session after carrier loss or session
/// expiry. Revocation, rollback, and authentication failures are final.
#[derive(Debug)]
pub struct ReconnectingClient {
    endpoint: Endpoint,
    grant: Grant,
    application: KeyPair,
    state: AccessClientState,
    client: Option<AccessClient>,
    attempts: u32,
    scope: Option<Vec<net_access::CapabilityRule>>,
}

impl ReconnectingClient {
    /// Connects once; later failures reconnect through the same endpoint.
    pub fn connect(
        endpoint: Endpoint,
        grant: Grant,
        application: KeyPair,
        state: &AccessClientState,
    ) -> Result<Self, AccessError> {
        let client = endpoint.connect(&grant, application.duplicate()?, state)?;
        Ok(Self {
            endpoint,
            grant,
            application,
            state: state.clone(),
            client: Some(client),
            attempts: 4,
            scope: None,
        })
    }

    /// Sets how many times [`Self::retry`] reconnects before giving up.
    pub fn set_attempts(&mut self, attempts: u32) {
        self.attempts = attempts;
    }

    /// Narrows this and every later session of this client.
    pub fn attenuate(&mut self, rules: Vec<net_access::CapabilityRule>) -> Result<(), AccessError> {
        self.once(|client| client.attenuate(&rules))?;
        self.scope = Some(rules);
        Ok(())
    }

    /// Returns the live session, reconnecting with backoff when needed.
    pub fn client(&mut self) -> Result<&mut AccessClient, AccessError> {
        let mut attempt = 0;
        while self.client.is_none() {
            match self
                .endpoint
                .connect(&self.grant, self.application.duplicate()?, &self.state)
            {
                Ok(mut client) => match self.scope.as_ref().map(|rules| client.attenuate(rules)) {
                    Some(Err(error)) if retryable(&error) && attempt < self.attempts => {
                        attempt += 1;
                        pause(attempt);
                    }
                    Some(Err(error)) => return Err(error),
                    _ => self.client = Some(client),
                },
                Err(AccessError::Transport(_)) if attempt < self.attempts => {
                    attempt += 1;
                    pause(attempt);
                }
                Err(error) => return Err(error),
            }
        }
        let client = self
            .client
            .as_mut()
            .ok_or_else(|| AccessError::Transport("not connected".into()))?;
        client.revocations().refresh()?;
        Ok(client)
    }

    /// Runs an operation once and discards the session if it was lost.
    pub fn once<T>(
        &mut self,
        operation: impl FnOnce(&mut AccessClient) -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let result = operation(self.client()?);
        if result.as_ref().is_err_and(retryable) {
            self.client = None;
        }
        result
    }

    /// Runs a repeatable operation, reconnecting and trying again after
    /// carrier loss or session expiry.
    pub fn retry<T>(
        &mut self,
        mut operation: impl FnMut(&mut AccessClient) -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let mut attempt = 0;
        loop {
            match self.once(&mut operation) {
                Err(error) if retryable(&error) && attempt < self.attempts => {
                    attempt += 1;
                    pause(attempt);
                }
                other => return other,
            }
        }
    }
}

fn pause(attempt: u32) {
    thread::sleep(Duration::from_millis(100 << attempt.min(5)));
}
