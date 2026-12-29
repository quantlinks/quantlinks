// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Client ends of application relay channels. One reader thread per channel
//! keeps credit and path updates flowing whatever the application does.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use super::secure::{self, Calling, Half, MAX_HANDSHAKE, RECORD_OVERHEAD, Record, Role, Session};
use super::{
    ApplicationEndpoint, EndReason, Established, IncomingCall, PathReport, PathRequirements,
    RelayFrame, Window, frame_cost, invalid, malformed,
};
use crate::channel::{Channel, ChannelCloser, ChannelReader, ChannelWriter, LaneWatch};
use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey};
use crate::stream::ServiceTicket;

const SETUP: Duration = Duration::from_secs(25);
const LINGER: Duration = Duration::from_secs(2);

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn spawn(work: impl FnOnce() + Send + 'static) -> Result<(), AccessError> {
    thread::Builder::new()
        .name("ql-relay-in".into())
        .spawn(work)
        .map(drop)
        .map_err(AccessError::from)
}

/// Something that happened on an established stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayEvent {
    /// Authenticated payload from the other application.
    Data(Vec<u8>),
    /// The carrying path changed.
    Path {
        /// New path.
        path: Box<PathReport>,
        /// Whether it still meets the declared requirements.
        suitable: bool,
    },
}

/// Outcome of a bounded wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Polled {
    /// Something happened.
    Event(RelayEvent),
    /// The stream closed in an orderly way.
    Closed,
    /// Nothing happened yet.
    Waiting,
}

/// Conditions checked by the calling application itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectOptions {
    /// Only accept the host with this key identifier. Without it the host
    /// named by the node is trusted.
    pub host: Option<String>,
    /// Path conditions, checked again on this side.
    pub requires: PathRequirements,
}

struct Inbound {
    events: VecDeque<(RelayEvent, u32)>,
    credit: Window,
    received: Window,
    path: PathReport,
    ended: Option<AccessError>,
    unreturned: u32,
}

struct Outbound {
    half: Half,
    closed: bool,
}

struct Shared {
    info: Established,
    requires: PathRequirements,
    inbound: Mutex<Inbound>,
    changed: Condvar,
    outbound: Mutex<Outbound>,
    writer: Mutex<ChannelWriter>,
    closing: std::sync::atomic::AtomicBool,
    closer: ChannelCloser,
    watch: LaneWatch,
}

impl Shared {
    fn finish(&self, error: AccessError, keep: bool) {
        let mut inbound = guard(&self.inbound);
        if inbound.ended.is_none() {
            inbound.ended = Some(error);
        }
        if !keep {
            inbound.events.clear();
        }
        drop(inbound);
        self.changed.notify_all();
    }

    fn failure(&self, error: AccessError) -> AccessError {
        let error = self.watch.explain(error);
        if error == AccessError::Revoked || !matches!(error, AccessError::Transport(_)) {
            return error;
        }
        // The reader may still be collecting the reason.
        let inbound = self
            .changed
            .wait_timeout_while(guard(&self.inbound), LINGER, |state| state.ended.is_none())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        inbound
            .ended
            .clone()
            .unwrap_or_else(|| self.watch.explain(error))
    }

    fn write(
        &self,
        cost: usize,
        build: impl FnOnce() -> Result<Record, AccessError>,
        wait: Option<Duration>,
    ) -> Result<bool, AccessError> {
        self.watch.check()?;
        let size = self.info.limits.max_frame_bytes as usize;
        if cost > size {
            return Err(invalid("message exceeds the stream's frame limit"));
        }
        // Senders take credit in the order they seal, so positions match.
        let mut out = guard(&self.outbound);
        if out.closed {
            return Err(EndReason::Closed.into());
        }
        let needed = frame_cost(cost);
        let blocked =
            |state: &mut Inbound| state.ended.is_none() && state.credit.available() < needed;
        let state = guard(&self.inbound);
        let state = match wait {
            None => self
                .changed
                .wait_while(state, blocked)
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            Some(limit) => {
                self.changed
                    .wait_timeout_while(state, limit, blocked)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            }
        };
        if let Some(error) = &state.ended {
            return Err(error.clone());
        }
        if state.credit.available() < needed {
            return Ok(false);
        }
        drop(state);
        let record = build()?;
        if !guard(&self.inbound).credit.take(cost) {
            return Err(EndReason::Violation.into());
        }
        let sealed = out.half.seal(&record)?;
        let close = record == Record::Close;
        if close {
            out.closed = true;
            self.closing
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let mut writer = guard(&self.writer);
        let mut sent = RelayFrame::Data(sealed).write(&mut *writer);
        if close && sent.is_ok() {
            sent = RelayFrame::End(EndReason::Closed).write(&mut *writer);
        }
        drop(writer);
        drop(out);
        sent.map(|()| true).map_err(|error| self.failure(error))
    }

    fn consumed(&self, cost: u32) {
        if cost == 0 {
            return;
        }
        let credit = {
            let mut state = guard(&self.inbound);
            state.unreturned += cost;
            if state.ended.is_some() || state.unreturned < self.info.limits.window_bytes / 4 {
                return;
            }
            let credit = core::mem::take(&mut state.unreturned);
            // Released first, since new data can arrive at once.
            state.received.give(credit);
            credit
        };
        drop(RelayFrame::Credit(credit).write(&mut *guard(&self.writer)));
    }

    fn pump(&self, mut reader: ChannelReader, mut half: Half, mut closed: bool) {
        let limit = self.info.limits.max_frame_bytes as usize;
        loop {
            let frame = match self.watch.read(&mut reader) {
                Ok(frame) => frame,
                Err(error) => {
                    let keep = error != AccessError::Revoked;
                    return self.finish(error, keep);
                }
            };
            let mut state = guard(&self.inbound);
            match frame {
                RelayFrame::Data(bytes) => {
                    if closed || bytes.len() > limit || !state.received.take(bytes.len()) {
                        break;
                    }
                    let cost = frame_cost(bytes.len());
                    match half.open(&bytes) {
                        Ok(Record::Data(plain)) => {
                            state.events.push_back((RelayEvent::Data(plain), cost));
                        }
                        Ok(Record::Close) => closed = true,
                        Ok(Record::Confirm) => break,
                        Err(error) => {
                            drop(state);
                            self.closer.close();
                            return self.finish(error, false);
                        }
                    }
                }
                RelayFrame::Credit(credit) => {
                    if !state.credit.give(credit) {
                        break;
                    }
                }
                RelayFrame::Path(path) => {
                    state.path = (*path).clone();
                    state
                        .events
                        .retain(|(event, _)| !matches!(event, RelayEvent::Path { .. }));
                    let suitable = self.requires.check(&path).is_ok();
                    state
                        .events
                        .push_back((RelayEvent::Path { path, suitable }, 0));
                }
                RelayFrame::End(reason) => {
                    drop(state);
                    let ours = self.closing.load(std::sync::atomic::Ordering::SeqCst);
                    // Only the peer can close in an orderly way.
                    let reason = if reason == EndReason::Closed && !closed && !ours {
                        EndReason::Disconnected
                    } else {
                        reason
                    };
                    return self.finish(reason.into(), true);
                }
                _ => break,
            }
            drop(state);
            self.changed.notify_all();
        }
        self.closer.close();
        self.finish(EndReason::Violation.into(), false);
    }
}

/// State while the handshake runs.
struct Setup {
    reader: ChannelReader,
    writer: ChannelWriter,
    closer: ChannelCloser,
    watch: LaneWatch,
    info: Established,
    inbound: Inbound,
}

impl Setup {
    fn start(channel: Channel, ticket: &ServiceTicket, key: &KeyPair) -> Result<Self, AccessError> {
        let (mut reader, writer, closer, watch) = crate::channel::join(channel, ticket, key)?;
        closer.limit(Some(SETUP));
        let info = match watch.read(&mut reader)? {
            RelayFrame::Ready(info) => *info,
            RelayFrame::End(reason) => return Err(reason.into()),
            _ => return Err(malformed()),
        };
        if info.service_id != ticket.service_id {
            return Err(AccessError::BindingMismatch);
        }
        let window = Window::new(info.limits.window_bytes);
        Ok(Self {
            reader,
            writer,
            closer,
            watch,
            inbound: Inbound {
                events: VecDeque::new(),
                credit: window,
                received: window,
                path: info.path.clone(),
                ended: None,
                unreturned: 0,
            },
            info,
        })
    }

    fn send(&mut self, bytes: Vec<u8>) -> Result<(), AccessError> {
        if !self.inbound.credit.take(bytes.len()) {
            return Err(EndReason::Busy.into());
        }
        if let Err(error) = RelayFrame::Data(bytes).write(&mut self.writer) {
            self.closer.limit(Some(LINGER));
            return Err(loop {
                match self.watch.read(&mut self.reader) {
                    Ok(RelayFrame::End(reason)) => break reason.into(),
                    Ok(_) => {}
                    Err(AccessError::Transport(_)) => break self.watch.explain(error),
                    Err(other) => break other,
                }
            });
        }
        Ok(())
    }

    fn receive(&mut self) -> Result<Vec<u8>, AccessError> {
        loop {
            match self.watch.read(&mut self.reader)? {
                RelayFrame::Data(bytes) => {
                    let cost = frame_cost(bytes.len());
                    if bytes.len() > self.info.limits.max_frame_bytes as usize
                        || !self.inbound.received.take(bytes.len())
                    {
                        return Err(EndReason::Violation.into());
                    }
                    self.inbound.received.give(cost);
                    drop(RelayFrame::Credit(cost).write(&mut self.writer));
                    return Ok(bytes);
                }
                RelayFrame::Credit(credit) if self.inbound.credit.give(credit) => {}
                RelayFrame::Path(path) => self.inbound.path = *path,
                RelayFrame::End(EndReason::Closed) => return Err(EndReason::Disconnected.into()),
                RelayFrame::End(reason) => return Err(reason.into()),
                _ => return Err(EndReason::Violation.into()),
            }
        }
    }

    fn send_message(&mut self, message: &[u8]) -> Result<(), AccessError> {
        let mut parts = message
            .chunks(self.info.limits.max_frame_bytes as usize - 1)
            .peekable();
        while let Some(part) = parts.next() {
            let more = u8::from(parts.peek().is_some());
            self.send([&[more][..], part].concat())?;
        }
        Ok(())
    }

    fn receive_message(&mut self) -> Result<Vec<u8>, AccessError> {
        let mut message = Vec::new();
        loop {
            let part = self.receive()?;
            if part.len() < 2 || message.len() + part.len() - 1 > MAX_HANDSHAKE {
                return Err(malformed());
            }
            message.extend_from_slice(&part[1..]);
            match part[0] {
                0 => return Ok(message),
                1 => {}
                _ => return Err(malformed()),
            }
        }
    }

    fn confirm(&mut self, session: &mut Session) -> Result<(), AccessError> {
        let sealed = session.send.seal(&Record::Confirm)?;
        self.send(sealed)
    }

    fn confirmed(&mut self, session: &mut Session) -> Result<(), AccessError> {
        let sealed = self.receive()?;
        match session.receive.open(&sealed)? {
            Record::Confirm => Ok(()),
            _ => Err(AccessError::Authentication),
        }
    }

    fn establish(
        mut self,
        session: Session,
        requires: PathRequirements,
    ) -> Result<RelayStream, AccessError> {
        self.closer.limit(None);
        if session.role == Role::Caller
            && self.inbound.path != self.info.path
            && self.info.path.changed(&self.inbound.path, &requires)
        {
            let path = Box::new(self.inbound.path.clone());
            let suitable = requires.check(&path).is_ok();
            self.inbound
                .events
                .push_back((RelayEvent::Path { path, suitable }, 0));
        }
        self.info.path = self.inbound.path.clone();
        let shared = Arc::new(Shared {
            info: self.info,
            requires,
            inbound: Mutex::new(self.inbound),
            changed: Condvar::new(),
            outbound: Mutex::new(Outbound {
                half: session.send,
                closed: false,
            }),
            writer: Mutex::new(self.writer),
            closing: std::sync::atomic::AtomicBool::new(false),
            closer: self.closer,
            watch: self.watch,
        });
        let held = Arc::new(Held(Arc::clone(&shared)));
        let (reader, half) = (self.reader, session.receive);
        spawn(move || shared.pump(reader, half, false))?;
        Ok(RelayStream {
            role: session.role,
            peer: session.peer,
            exported: session.exported,
            sender: RelaySender(Arc::clone(&held)),
            receiver: RelayReceiver(held),
        })
    }
}

/// Drops the channel once both halves are gone.
struct Held(Arc<Shared>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.closer.close();
        self.0.finish(EndReason::Closed.into(), false);
    }
}

/// An established, end-to-end encrypted stream.
pub struct RelayStream {
    role: Role,
    peer: PublicKey,
    exported: zeroize::Zeroizing<Vec<u8>>,
    sender: RelaySender,
    receiver: RelayReceiver,
}

/// Sending half. Clones share one ordered direction.
#[derive(Clone)]
pub struct RelaySender(Arc<Held>);

/// Receiving half.
pub struct RelayReceiver(Arc<Held>);

macro_rules! opaque {
    ($($name:ty),*) => {$(
        impl core::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(stringify!($name))
            }
        }
    )*};
}
opaque!(RelayStream, RelaySender, RelayReceiver, RelayListener);

impl RelayStream {
    /// Connects as the caller over a channel granted for `ticket`.
    pub fn connect(
        channel: Channel,
        ticket: &ServiceTicket,
        key: &KeyPair,
        options: &ConnectOptions,
    ) -> Result<Self, AccessError> {
        let mut setup = Setup::start(channel, ticket, key)?;
        if options
            .host
            .as_ref()
            .is_some_and(|host| *host != setup.info.host)
        {
            return Err(AccessError::Authentication);
        }
        if !setup.info.path.complete {
            return Err(malformed());
        }
        options.requires.check(&setup.info.path)?;
        let (calling, hello) = Calling::start(key, &setup.info)?;
        setup.send_message(&hello)?;
        let reply = setup.receive_message()?;
        let mut session = calling.finish(&reply)?;
        setup.confirm(&mut session)?;
        setup.confirmed(&mut session)?;
        setup.establish(session, options.requires)
    }

    /// Connects as the host for the accepted `call`. `admit` decides on the
    /// caller once its signature is verified.
    pub fn accept(
        channel: Channel,
        ticket: &ServiceTicket,
        key: &KeyPair,
        call: &str,
        admit: impl FnOnce(&PublicKey) -> bool,
    ) -> Result<Self, AccessError> {
        let mut setup = Setup::start(channel, ticket, key)?;
        if setup.info.call != call {
            return Err(AccessError::BindingMismatch);
        }
        let hello = setup.receive_message()?;
        let (mut session, reply) = secure::answer(key, &setup.info, &hello)?;
        if !admit(&session.peer) {
            drop(RelayFrame::End(EndReason::Declined).write(&mut setup.writer));
            setup.closer.limit(Some(LINGER));
            while let Ok(RelayFrame::Credit(_) | RelayFrame::Path(_)) =
                setup.watch.read(&mut setup.reader)
            {}
            return Err(EndReason::Declined.into());
        }
        setup.send_message(&reply)?;
        setup.confirmed(&mut session)?;
        setup.confirm(&mut session)?;
        setup.establish(session, PathRequirements::default())
    }

    /// Terms and the path at establishment.
    #[must_use]
    pub fn info(&self) -> &Established {
        &self.sender.0.0.info
    }

    /// This end's role.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }

    /// Authenticated key of the other application.
    #[must_use]
    pub const fn peer(&self) -> &PublicKey {
        &self.peer
    }

    /// 32 secret bytes both ends share, for protocols inside this stream.
    #[must_use]
    pub fn exported(&self) -> &[u8] {
        &self.exported
    }

    /// Sending half.
    pub const fn sender(&self) -> &RelaySender {
        &self.sender
    }

    /// Receiving half.
    pub const fn receiver(&mut self) -> &mut RelayReceiver {
        &mut self.receiver
    }

    /// Separates the halves for use on different threads.
    #[must_use]
    pub fn split(self) -> (RelaySender, RelayReceiver) {
        (self.sender, self.receiver)
    }
}

impl RelaySender {
    fn shared(&self) -> &Shared {
        &self.0.0
    }

    /// Largest payload one message may carry.
    #[must_use]
    pub fn max_payload(&self) -> usize {
        self.shared().info.limits.max_frame_bytes as usize - RECORD_OVERHEAD
    }

    /// Current path.
    #[must_use]
    pub fn path(&self) -> PathReport {
        guard(&self.shared().inbound).path.clone()
    }

    /// Sends one message, waiting for credit. [`EndReason::Closed`] means
    /// the stream ended in an orderly way.
    pub fn send(&self, payload: &[u8]) -> Result<(), AccessError> {
        self.produce(payload.len(), || Ok(payload.to_vec()), None)
            .map(drop)
    }

    /// Sends one message produced only once credit for `length` bytes is
    /// held. Returns `false` when no credit arrived within `wait`; `build`
    /// must then not have run and the stream stays usable.
    pub fn try_send(
        &self,
        length: usize,
        wait: Duration,
        build: impl FnOnce() -> Result<Vec<u8>, AccessError>,
    ) -> Result<bool, AccessError> {
        self.produce(length, build, Some(wait))
    }

    fn produce(
        &self,
        length: usize,
        build: impl FnOnce() -> Result<Vec<u8>, AccessError>,
        wait: Option<Duration>,
    ) -> Result<bool, AccessError> {
        if length == 0 {
            return Err(invalid("empty stream message"));
        }
        self.shared().write(
            length.saturating_add(RECORD_OVERHEAD),
            || {
                let payload = build()?;
                if payload.len() == length {
                    Ok(Record::Data(payload))
                } else {
                    Err(invalid("stream message length changed"))
                }
            },
            wait,
        )
    }

    /// Closes in an orderly way after everything already sent.
    pub fn close(&self) -> Result<(), AccessError> {
        if !self
            .shared()
            .write(RECORD_OVERHEAD, || Ok(Record::Close), Some(LINGER))?
        {
            self.abort();
        }
        Ok(())
    }

    /// Abandons the stream at once, waking blocked halves.
    pub fn abort(&self) {
        self.shared().finish(EndReason::Disconnected.into(), false);
        self.shared().closer.close();
    }
}

impl RelayReceiver {
    fn shared(&self) -> &Shared {
        &self.0.0
    }

    /// Current path.
    #[must_use]
    pub fn path(&self) -> PathReport {
        guard(&self.shared().inbound).path.clone()
    }

    fn next(&mut self, wait: Option<Duration>) -> Result<Polled, AccessError> {
        let shared = &self.0.0;
        shared.watch.check()?;
        let idle = |state: &mut Inbound| state.events.is_empty() && state.ended.is_none();
        let state = guard(&shared.inbound);
        let mut state = match wait {
            None => shared
                .changed
                .wait_while(state, idle)
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            Some(limit) => {
                shared
                    .changed
                    .wait_timeout_while(state, limit, idle)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            }
        };
        shared.watch.check()?;
        if let Some((event, cost)) = state.events.pop_front() {
            drop(state);
            shared.consumed(cost);
            return Ok(Polled::Event(event));
        }
        match &state.ended {
            None => Ok(Polled::Waiting),
            Some(AccessError::Relay(EndReason::Closed)) => Ok(Polled::Closed),
            Some(error) => Err(error.clone()),
        }
    }

    /// Waits for the next event, or `None` after an orderly close.
    pub fn event(&mut self) -> Result<Option<RelayEvent>, AccessError> {
        Ok(match self.next(None)? {
            Polled::Event(event) => Some(event),
            Polled::Closed | Polled::Waiting => None,
        })
    }

    /// Waits up to `wait` for the next event.
    pub fn poll(&mut self, wait: Duration) -> Result<Polled, AccessError> {
        self.next(Some(wait))
    }

    /// Waits for the next message and skips path events.
    pub fn recv(&mut self) -> Result<Option<Vec<u8>>, AccessError> {
        loop {
            match self.event()? {
                Some(RelayEvent::Data(bytes)) => return Ok(Some(bytes)),
                Some(RelayEvent::Path { .. }) => {}
                None => return Ok(None),
            }
        }
    }
}

#[derive(Default)]
struct Waiting {
    calls: VecDeque<IncomingCall>,
    ended: Option<AccessError>,
}

/// Announcements of calls to a hosted endpoint.
pub struct RelayListener {
    endpoint: ApplicationEndpoint,
    waiting: Arc<(Mutex<Waiting>, Condvar)>,
    watch: Arc<LaneWatch>,
    writer: ChannelWriter,
    closer: ChannelCloser,
}

impl RelayListener {
    /// Starts listening over a channel granted for `ticket`.
    pub fn open(
        channel: Channel,
        ticket: &ServiceTicket,
        key: &KeyPair,
    ) -> Result<Self, AccessError> {
        let (mut reader, writer, closer, watch) = crate::channel::join(channel, ticket, key)?;
        closer.limit(Some(SETUP));
        let endpoint = match watch.read(&mut reader)? {
            RelayFrame::Listening(endpoint) => *endpoint,
            RelayFrame::End(reason) => return Err(reason.into()),
            _ => return Err(malformed()),
        };
        if endpoint.service_id != ticket.service_id
            || endpoint.host != key.public_key().identifier()
        {
            return Err(AccessError::BindingMismatch);
        }
        closer.limit(None);
        let waiting: Arc<(Mutex<Waiting>, Condvar)> = Arc::default();
        let watch = Arc::new(watch);
        let (queue, checks) = (Arc::clone(&waiting), Arc::clone(&watch));
        spawn(move || {
            loop {
                let (state, changed) = &*queue;
                let outcome = match checks.read(&mut reader) {
                    Ok(RelayFrame::Incoming(call)) => {
                        let mut state = guard(state);
                        // Stale announcements expire on the node anyway.
                        if state.calls.len() >= 64 {
                            state.calls.pop_front();
                        }
                        state.calls.push_back(call);
                        None
                    }
                    Ok(RelayFrame::End(reason)) => Some(reason.into()),
                    Ok(_) => Some(malformed()),
                    Err(error) => Some(error),
                };
                let over = outcome.is_some();
                if over {
                    let mut state = guard(state);
                    state.ended = outcome;
                    state.calls.clear();
                }
                changed.notify_all();
                if over {
                    return;
                }
            }
        })?;
        Ok(Self {
            endpoint,
            waiting,
            watch,
            writer,
            closer,
        })
    }

    /// The approved configuration.
    #[must_use]
    pub const fn endpoint(&self) -> &ApplicationEndpoint {
        &self.endpoint
    }

    /// Waits for a call. `None` means `wait` passed without one.
    pub fn next(&mut self, wait: Option<Duration>) -> Result<Option<IncomingCall>, AccessError> {
        self.watch.check()?;
        let (state, changed) = &*self.waiting;
        let idle = |state: &mut Waiting| state.calls.is_empty() && state.ended.is_none();
        let state = guard(state);
        let mut state = match wait {
            None => changed
                .wait_while(state, idle)
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            Some(limit) => {
                changed
                    .wait_timeout_while(state, limit, idle)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            }
        };
        self.watch.check()?;
        match &state.ended {
            Some(error) => Err(error.clone()),
            None => Ok(state.calls.pop_front()),
        }
    }

    /// Handle that stops listening from another thread.
    #[must_use]
    pub fn closer(&self) -> ChannelCloser {
        self.closer.clone()
    }
}

impl Drop for RelayListener {
    fn drop(&mut self) {
        self.closer.limit(Some(LINGER));
        drop(RelayFrame::End(EndReason::Closed).write(&mut self.writer));
        self.closer.close();
    }
}
