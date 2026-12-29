// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Carrier-independent control and data channel handling. Unix sockets,
//! Windows pipes, and QUIC streams all plug into one server and client core.

use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::epoch::{EpochNotice, Guard};
use crate::error::AccessError;
use crate::grant::Grant;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::protocol::{
    AccessService, ClientHello, ClientProof, ErrorCode, Handshake, Request, Response,
    ServerChallenge, ServerConnection, Welcome, read_frame, write_frame,
};
use crate::stream::{
    RelayJoin, ServiceStreamMode, ServiceTicket, StreamChallenge, StreamFrame,
    VerifiedServiceTicket,
};
use crate::transfer::{
    MAX_STORED_OBJECT_BYTES, ObjectSummary, TransferPurpose, TransferTicket, VerifiedTicket,
};

mod guard;
mod lanes;
mod local;
pub(crate) use lanes::{LaneWatch, join};
pub(crate) use local::LocalGate;

const DATA_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.data-proof.v2\0";
/// Lifetime of one control session in seconds.
pub const SESSION_LIFETIME_SECS: u64 = 300;
/// Time allowed for a whole server handshake.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Time allowed for each bulk read or write.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_secs(30);
/// Bytes moved between authorization checks on an object transfer.
pub const TRANSFER_SEGMENT: usize = 256 * 1024;
/// How long a relay participant waits for its peer.
const RELAY_WAIT: Duration = Duration::from_secs(15);
/// How often blocked stream loops re-check authorization.
const POLL: Duration = Duration::from_millis(200);

impl From<io::Error> for AccessError {
    fn from(error: io::Error) -> Self {
        Self::Transport(error.to_string())
    }
}

/// Current wall-clock time for transport-level validity checks.
#[must_use]
#[allow(
    clippy::disallowed_methods,
    reason = "transports supply wall time to the time-injected protocol"
)]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Monotonic clock for transport deadlines.
#[must_use]
#[allow(
    clippy::disallowed_methods,
    reason = "transports measure I/O deadlines on a monotonic clock"
)]
pub fn monotonic_now() -> Instant {
    Instant::now()
}

/// Carrier that delivered a channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "carrier", rename_all = "kebab-case")]
pub enum Carrier {
    /// User-scoped local socket or pipe.
    Local,
    /// Pinned QUIC connection.
    Quic {
        /// Peer socket address.
        peer: String,
    },
}

/// Carrier controls for one duplex byte channel.
pub trait ChannelControl: Send + Sync {
    /// Sets read and write timeouts. `None` blocks indefinitely.
    fn set_timeout(&self, timeout: Option<Duration>);
    /// Unblocks and ends both directions. Buffered output may still drain.
    fn shutdown(&self);
    /// Transport exporter secret when the carrier has one.
    fn exporter(&self) -> Option<[u8; 48]> {
        None
    }
    /// Carrier description.
    fn carrier(&self) -> Carrier;
    /// Round-trip time measured on this carrier.
    fn rtt(&self) -> Option<Duration> {
        None
    }
}

type SharedControl = Arc<dyn ChannelControl>;

/// Receiving half of a [`Channel`].
pub struct ChannelReader(Box<dyn Read + Send>);
/// Sending half of a [`Channel`].
pub struct ChannelWriter(Box<dyn Write + Send>);

/// Handle that can end a channel from another thread.
#[derive(Clone)]
pub struct ChannelCloser(SharedControl);

impl ChannelCloser {
    /// Ends the channel in both directions.
    pub fn close(&self) {
        self.0.shutdown();
    }

    pub(crate) fn rtt_ms(&self) -> Option<u64> {
        self.0
            .rtt()
            .and_then(|rtt| u64::try_from(rtt.as_millis()).ok())
    }

    pub(crate) fn limit(&self, timeout: Option<Duration>) {
        self.0.set_timeout(timeout);
    }
}

/// Weak handle that ends a channel only while its owner still holds it.
#[derive(Clone)]
pub struct ChannelWatch(std::sync::Weak<dyn ChannelControl>);

impl core::fmt::Debug for ChannelWatch {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ChannelWatch")
    }
}

impl ChannelWatch {
    /// Whether the channel still exists.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }

    /// Ends the channel if it still exists.
    pub fn close(&self) {
        if let Some(control) = self.0.upgrade() {
            control.shutdown();
        }
    }
}

/// Blocking duplex byte channel over any carrier.
pub struct Channel {
    reader: ChannelReader,
    writer: ChannelWriter,
    control: SharedControl,
    guard: Option<Guard>,
    limit: Option<guard::Limit>,
    closed: Option<Arc<core::sync::atomic::AtomicBool>>,
}

struct Gate {
    writer: Box<dyn Write + Send>,
    buffer: Vec<u8>,
    ended: bool,
}

impl Gate {
    /// Writes the final notice once and refuses later output.
    fn end(&mut self, pending: &Mutex<Option<Vec<u8>>>) -> bool {
        let Some(bytes) = pending.lock().ok().and_then(|mut pending| pending.take()) else {
            return false;
        };
        self.ended = true;
        drop(self.writer.write_all(&bytes));
        drop(self.writer.flush());
        true
    }
}

/// Buffers until flush so each message reaches the wire whole, and stops
/// once a cancellation notice was written.
struct GatedWriter(Arc<Mutex<Gate>>);

impl Write for GatedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let mut gate = self
            .0
            .lock()
            .map_err(|_| io::Error::other("channel lock poisoned"))?;
        if gate.ended {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        gate.buffer.extend_from_slice(buffer);
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        let mut gate = self
            .0
            .lock()
            .map_err(|_| io::Error::other("channel lock poisoned"))?;
        if gate.ended {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let message = core::mem::take(&mut gate.buffer);
        gate.writer.write_all(&message)?;
        gate.writer.flush()
    }
}

/// How a guarded data channel carries its final notice.
#[derive(Debug, Clone, Copy)]
enum NoticeFrame {
    Segment,
    Reply,
    Stream,
    Relay,
}

const SEGMENT_DATA: u8 = 0;
const SEGMENT_NOTICE: u8 = 1;

fn encode_notice(frame: NoticeFrame, notice: EpochNotice) -> Result<Vec<u8>, AccessError> {
    let notice = Box::new(notice);
    let mut bytes = Vec::new();
    match frame {
        NoticeFrame::Segment => {
            bytes.push(SEGMENT_NOTICE);
            write_frame(&mut bytes, &DataReply::Epoch { notice })?;
        }
        NoticeFrame::Reply => write_frame(&mut bytes, &DataReply::Epoch { notice })?,
        NoticeFrame::Stream => write_frame(&mut bytes, &StreamFrame::Epoch { notice })?,
        NoticeFrame::Relay => {
            bytes = crate::relay::RelayFrame::Notice(serde_json::to_vec(&notice)?).encode();
        }
    }
    Ok(bytes)
}

/// Server handle that ends one live data channel after revocation.
#[derive(Clone, Debug)]
pub(crate) struct Cancellation {
    gate: Arc<Mutex<Gate>>,
    pending: Arc<Mutex<Option<Vec<u8>>>>,
    closer: ChannelCloser,
    notice: Option<(NoticeFrame, [u8; 48])>,
}

impl core::fmt::Debug for Gate {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Gate")
    }
}

impl Cancellation {
    pub(crate) fn binding(&self) -> Option<&[u8]> {
        self.notice.as_ref().map(|(_, binding)| binding.as_slice())
    }

    /// Records the final notice without performing I/O.
    pub(crate) fn arm(&self, notice: Option<EpochNotice>) {
        if let (Some((frame, _)), Some(notice)) = (self.notice, notice)
            && let Ok(bytes) = encode_notice(frame, notice)
            && let Ok(mut pending) = self.pending.lock()
        {
            *pending = Some(bytes);
        }
    }

    /// Delivers any armed notice and ends the channel.
    fn run(&self) {
        let started = monotonic_now();
        loop {
            match self.gate.try_lock() {
                Ok(mut gate) => {
                    if self.pending.lock().is_ok_and(|pending| pending.is_some()) {
                        self.closer.0.set_timeout(Some(Duration::from_secs(1)));
                        gate.end(&self.pending);
                    }
                    break;
                }
                // A writer stalled by its peer does not delay cancellation.
                Err(std::sync::TryLockError::WouldBlock)
                    if started.elapsed() < Duration::from_secs(1) =>
                {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(_) => break,
            }
        }
        self.closer.close();
    }

    pub(crate) fn run_all(ended: Vec<Self>) {
        for cancellation in ended {
            let fallback = cancellation.closer.clone();
            if thread::Builder::new()
                .spawn(move || cancellation.run())
                .is_err()
            {
                fallback.close();
            }
        }
    }
}

/// Membership of one data channel in the revocation broadcast.
struct Watched<'a> {
    service: &'a Shared,
    id: u64,
    cancellation: Cancellation,
}

impl<'a> Watched<'a> {
    fn new(
        channel: &mut Channel,
        service: &'a Shared,
        grant: &crate::GrantId,
        notice: Option<(NoticeFrame, [u8; 48])>,
    ) -> Result<Self, AccessError> {
        let writer = core::mem::replace(&mut channel.writer.0, Box::new(io::sink()));
        let gate = Arc::new(Mutex::new(Gate {
            writer,
            buffer: Vec::new(),
            ended: false,
        }));
        channel.writer = ChannelWriter(Box::new(GatedWriter(Arc::clone(&gate))));
        let cancellation = Cancellation {
            gate,
            pending: Arc::default(),
            closer: channel.closer(),
            notice,
        };
        let id = lock(service)?.watch_channel(grant, cancellation.clone())?;
        Ok(Self {
            service,
            id,
            cancellation,
        })
    }

    /// Delivers a pending notice before the channel is released.
    fn finish(self, outcome: Result<(), AccessError>) -> Result<(), AccessError> {
        if lock(self.service)?.take_watch(self.id) {
            self.cancellation.run();
        }
        outcome
    }
}

impl DataTicket {
    fn grant(&self) -> &crate::GrantId {
        match self {
            Self::Transfer(ticket) => &ticket.grant_id,
            Self::Stream(ticket) => &ticket.grant_id,
        }
    }
}
impl core::fmt::Debug for Channel {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Channel")
            .field("carrier", &self.control.carrier())
            .finish_non_exhaustive()
    }
}
impl core::fmt::Debug for ChannelReader {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ChannelReader")
    }
}
impl core::fmt::Debug for ChannelWriter {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ChannelWriter")
    }
}
impl core::fmt::Debug for ChannelCloser {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ChannelCloser")
    }
}
impl Read for ChannelReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}
impl Write for ChannelWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl Read for Channel {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buffer)
    }
}
impl Write for Channel {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.writer.write(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

impl Channel {
    /// Assembles a channel from carrier parts.
    pub fn new(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        control: impl ChannelControl + 'static,
    ) -> Self {
        Self {
            reader: ChannelReader(Box::new(reader)),
            writer: ChannelWriter(Box::new(writer)),
            control: Arc::new(control),
            guard: None,
            limit: None,
            closed: None,
        }
    }

    /// Requires signed epoch notices on this data channel.
    #[must_use]
    pub fn guarded(mut self, guard: Guard) -> Self {
        self.guard = Some(guard);
        self
    }

    /// Weak handle for cancellation.
    #[must_use]
    pub fn watch(&self) -> ChannelWatch {
        ChannelWatch(Arc::downgrade(&self.control))
    }

    /// Wraps a connected Unix stream socket.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the descriptor cannot be duplicated.
    #[cfg(unix)]
    pub fn unix(stream: std::os::unix::net::UnixStream) -> Result<Self, AccessError> {
        stream.set_nonblocking(false)?;
        Ok(Self::new(stream.try_clone()?, stream.try_clone()?, stream))
    }

    /// Sets read and write timeouts.
    pub fn set_timeout(&self, timeout: Option<Duration>) {
        self.control.set_timeout(timeout);
    }

    /// Ends the channel.
    pub fn shutdown(&self) {
        self.control.shutdown();
    }

    /// Returns a handle able to end this channel.
    #[must_use]
    pub fn closer(&self) -> ChannelCloser {
        ChannelCloser(Arc::clone(&self.control))
    }

    /// Carrier description.
    #[must_use]
    pub fn carrier(&self) -> Carrier {
        self.control.carrier()
    }

    /// Splits into independent halves.
    #[must_use]
    pub fn split(self) -> (ChannelReader, ChannelWriter, ChannelCloser) {
        (self.reader, self.writer, ChannelCloser(self.control))
    }
}

#[cfg(unix)]
impl ChannelControl for std::os::unix::net::UnixStream {
    fn set_timeout(&self, timeout: Option<Duration>) {
        // macOS refuses socket options after the peer closed; the pending
        // bytes remain readable and the next read then reports end of stream.
        drop(self.set_read_timeout(timeout));
        drop(self.set_write_timeout(timeout.or(Some(TRANSFER_TIMEOUT))));
    }
    fn shutdown(&self) {
        drop(Self::shutdown(self, std::net::Shutdown::Both));
    }
    fn carrier(&self) -> Carrier {
        Carrier::Local
    }
}

type Shared = Arc<Mutex<AccessService>>;

pub(crate) fn lock(
    service: &Mutex<AccessService>,
) -> Result<MutexGuard<'_, AccessService>, AccessError> {
    service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))
}

/// Serves one control connection. `handoff` receives each response that
/// carries a ticket so local carriers can pass a private data channel.
///
/// # Errors
///
/// Returns handshake or transport failure.
pub fn serve_control(
    channel: &mut Channel,
    service: &Shared,
    mut handoff: impl FnMut(&mut Channel) -> Result<(), AccessError>,
) -> Result<(), AccessError> {
    let exporter = channel.required_exporter()?;
    channel.begin_handshake();
    let hello: ClientHello = channel.read_handshake()?;
    let mut connection = ServerConnection::new(Arc::clone(service));
    connection.set_carrier(channel.carrier(), channel.closer());
    let challenge = channel.work(1, || connection.challenge(&hello))?;
    write_frame(channel, &challenge)?;
    let proof: ClientProof = channel.read_handshake()?;
    let completed = channel.work(3, || match &exporter {
        Some(exporter) => connection.complete_with_exporter(
            &hello,
            &challenge,
            &proof,
            unix_now(),
            SESSION_LIFETIME_SECS,
            exporter,
        ),
        None => connection.complete(
            &hello,
            &challenge,
            &proof,
            unix_now(),
            SESSION_LIFETIME_SECS,
        ),
    });
    let welcome = match completed {
        Ok(welcome) => welcome,
        // Revocation is reported only after the proof was verified.
        Err(AccessError::Revoked) => {
            if let Some(refusal) = connection.refusal(&hello, &challenge, exporter.as_ref())? {
                write_frame(channel, &refusal)?;
            }
            return Err(AccessError::Revoked);
        }
        Err(error) => return Err(error),
    };
    channel.established()?;
    write_frame(channel, &welcome)?;
    let ends = unix_now().saturating_add(SESSION_LIFETIME_SECS);
    loop {
        // An idle connection gives its capacity back with its session.
        let left = ends.saturating_sub(unix_now());
        if left == 0 {
            connection.expire_sessions(unix_now());
            break;
        }
        channel.set_timeout(Some(Duration::from_secs(left)));
        let Ok(request) = read_frame::<Request, _>(channel) else {
            break;
        };
        channel.set_timeout(None);
        connection.await_epoch(&request, || channel.abandoned())?;
        let response = connection
            .request(request, unix_now())
            .unwrap_or_else(|error| Response::Error {
                code: ErrorCode::from(&error),
            });
        write_frame(channel, &response)?;
        if response.needs_channel() {
            handoff(channel)?;
        }
        if matches!(response, Response::Closed)
            || (matches!(response, Response::EpochNotice { .. }) && connection.is_closed())
        {
            break;
        }
    }
    Ok(())
}

impl Drop for ControlSession {
    fn drop(&mut self) {
        self.channel.shutdown();
    }
}

/// Established client control session over any carrier.
#[derive(Debug)]
pub struct ControlSession {
    channel: Channel,
    /// Server session notice.
    pub welcome: Welcome,
    negotiated: Vec<String>,
    binding: [u8; 48],
}

/// Prefers the reason a guard cancelled a channel over the resulting failure.
fn explain(guard: Option<&Guard>, error: AccessError) -> AccessError {
    match guard.map(|guard| guard.check()) {
        Some(Err(reason)) => reason,
        _ => error,
    }
}

impl ControlSession {
    /// Completes the mutual handshake for `grant`, offering every supported
    /// protocol capability.
    ///
    /// # Errors
    ///
    /// Returns transport or authentication failure.
    pub fn open(
        channel: Channel,
        grant: &Grant,
        application: &KeyPair,
    ) -> Result<Self, AccessError> {
        let handshake = Handshake::new(grant.id()?, &application.public_key())?;
        Self::open_with(channel, grant, application, &handshake)
    }

    /// Completes the mutual handshake with a prepared offer.
    ///
    /// # Errors
    ///
    /// Returns transport or authentication failure.
    pub fn open_with(
        mut channel: Channel,
        grant: &Grant,
        application: &KeyPair,
        handshake: &Handshake,
    ) -> Result<Self, AccessError> {
        let guard = handshake.guard();
        if let Some(guard) = &guard {
            guard.check()?;
        }
        let owner = &grant.body.issuer;
        let server = grant.body.server.as_ref().unwrap_or(owner);
        let exporter = channel.required_exporter()?;
        channel.begin_handshake();
        write_frame(&mut channel, handshake.hello())?;
        let challenge: ServerChallenge = channel.read_handshake()?;
        let proof = handshake.answer_for_service_with_exporter(
            owner,
            server,
            &challenge,
            application,
            exporter.as_ref(),
        )?;
        let agreed = challenge
            .capabilities
            .iter()
            .any(|name| name == crate::protocol::CAP_EPOCH);
        if guard.is_some() && !agreed {
            return Err(ErrorCode::Unsupported.into());
        }
        let floor = guard.as_ref().map_or(0, |guard| guard.floor());
        write_frame(&mut channel, &proof)?;
        let welcome: Welcome = read_frame(&mut channel)?;
        let binding = handshake.binding_for(&challenge, exporter.as_ref())?;
        if let Some(guard) = guard {
            let notice = welcome
                .epoch
                .as_deref()
                .ok_or(AccessError::Authentication)?;
            guard.observe(notice, &binding, floor)?;
            guard.attach(channel.watch())?;
            channel.guard = Some(guard);
        } else if agreed && welcome.session_id.as_str().is_empty() {
            return Err(AccessError::Revoked);
        }
        channel.established()?;
        channel.set_timeout(Some(TRANSFER_TIMEOUT));
        Ok(Self {
            channel,
            welcome,
            negotiated: challenge.capabilities,
            binding,
        })
    }

    /// Weak handle that ends this session from another thread.
    #[must_use]
    pub fn watch(&self) -> ChannelWatch {
        self.channel.watch()
    }

    #[cfg(windows)]
    pub(crate) const fn channel_mut(&mut self) -> &mut Channel {
        &mut self.channel
    }

    /// Capabilities agreed during the handshake.
    #[must_use]
    pub fn capabilities(&self) -> &[String] {
        &self.negotiated
    }

    /// Sends one request and waits for its response.
    ///
    /// # Errors
    ///
    /// Returns transport or encoding failure.
    pub fn request(&mut self, request: &Request) -> Result<Response, AccessError> {
        let guard = self.channel.guard.clone();
        if let Some(guard) = &guard {
            guard.check()?;
        }
        let floor = guard.as_ref().map_or(0, |guard| guard.floor());
        // Guarded sessions read epochs only inside a signed notice.
        let bare = guard.is_some() && matches!(request, Request::GetRevocationEpoch);
        let request = if bare {
            &Request::WatchEpoch {
                after: 0,
                wait_millis: 0,
            }
        } else {
            request
        };
        let response: Response = write_frame(&mut self.channel, request)
            .and_then(|()| read_frame(&mut self.channel))
            .map_err(|error| explain(guard.as_ref(), error))?;
        let Some(guard) = guard else {
            return Ok(response);
        };
        let watching = matches!(request, Request::WatchEpoch { .. });
        match &response {
            Response::EpochNotice { notice } => {
                guard.observe(notice, &self.binding, floor)?;
                if !watching {
                    return Err(AccessError::Authentication);
                }
                if bare {
                    return Ok(Response::RevocationEpoch {
                        record: notice.record(),
                    });
                }
            }
            Response::RevocationEpoch { .. } => return Err(AccessError::Authentication),
            Response::Error { .. } => {}
            _ if watching => return Err(AccessError::Authentication),
            _ => {}
        }
        Ok(response)
    }
}

/// Ticket presented on a data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", content = "ticket", rename_all = "kebab-case")]
pub enum DataTicket {
    /// Object transfer.
    Transfer(TransferTicket),
    /// Interactive service stream.
    Stream(ServiceTicket),
}

/// Proof that the holder of a data channel owns the ticket subject key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DataProof {
    /// Presented ticket.
    pub ticket: DataTicket,
    /// Asks for signed epoch notices on this channel.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub epochs: bool,
    /// Signature over the challenge, the ticket, and the carrier exporter.
    pub signature: SignatureBytes,
}

fn proof_message(
    challenge: &StreamChallenge,
    ticket: &DataTicket,
    exporter: Option<&[u8; 48]>,
    epochs: bool,
) -> Result<Vec<u8>, AccessError> {
    let binding = exporter.map(|value| value.to_vec());
    let mut message =
        crate::wire::domain_bytes(DATA_PROOF_DOMAIN, &(challenge.nonce, ticket, binding))?;
    if epochs {
        message.extend_from_slice(b"\0epochs");
    }
    Ok(message)
}

fn data_binding(message: &[u8]) -> Result<[u8; 48], AccessError> {
    Ok(net_crypto::hash::sha384(message)?)
}

impl DataProof {
    /// Answers a data challenge.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding failure.
    pub fn create(
        application: &KeyPair,
        challenge: &StreamChallenge,
        ticket: DataTicket,
        exporter: Option<&[u8; 48]>,
    ) -> Result<Self, AccessError> {
        Self::sign(application, challenge, ticket, exporter, false)
    }

    /// Answers a data challenge and asks for signed epoch notices.
    pub fn create_guarded(
        application: &KeyPair,
        challenge: &StreamChallenge,
        ticket: DataTicket,
        exporter: Option<&[u8; 48]>,
    ) -> Result<Self, AccessError> {
        Self::sign(application, challenge, ticket, exporter, true)
    }

    fn sign(
        application: &KeyPair,
        challenge: &StreamChallenge,
        ticket: DataTicket,
        exporter: Option<&[u8; 48]>,
        epochs: bool,
    ) -> Result<Self, AccessError> {
        let message = proof_message(challenge, &ticket, exporter, epochs)?;
        Ok(Self {
            ticket,
            epochs,
            signature: application.sign(&message)?,
        })
    }

    /// Value that epoch notices on this channel are bound to.
    pub fn binding(
        &self,
        challenge: &StreamChallenge,
        exporter: Option<&[u8; 48]>,
    ) -> Result<[u8; 48], AccessError> {
        data_binding(&proof_message(
            challenge,
            &self.ticket,
            exporter,
            self.epochs,
        )?)
    }

    /// Verifies the subject signature.
    ///
    /// # Errors
    ///
    /// Returns authentication failure.
    pub fn verify(
        &self,
        challenge: &StreamChallenge,
        exporter: Option<&[u8; 48]>,
    ) -> Result<(), AccessError> {
        let subject: &PublicKey = match &self.ticket {
            DataTicket::Transfer(ticket) => &ticket.subject,
            DataTicket::Stream(ticket) => &ticket.subject,
        };
        verify_signature(
            subject,
            &proof_message(challenge, &self.ticket, exporter, self.epochs)?,
            &self.signature,
        )
    }
}

/// Server reply on a data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DataReply {
    /// The channel is open. `offset` is where bytes start and `length` is how
    /// many will move.
    Ready {
        /// Start offset.
        offset: u64,
        /// Byte count.
        length: u64,
    },
    /// An upload was verified and durably stored.
    Stored {
        /// Relay-visible summary.
        summary: ObjectSummary,
    },
    /// Closes a guarded channel whose grant was revoked.
    Epoch {
        /// Signed revocation notice.
        notice: Box<EpochNotice>,
    },
    /// The channel was refused.
    Error {
        /// Stable public category.
        code: ErrorCode,
    },
}

fn refuse<T>(channel: &mut Channel, error: AccessError) -> Result<T, AccessError> {
    write_frame(
        channel,
        &DataReply::Error {
            code: ErrorCode::from(&error),
        },
    )?;
    Err(error)
}

/// Guards for one accepted data channel on the server.
struct Admitted {
    grant: crate::GrantId,
    binding: Option<[u8; 48]>,
}

impl Admitted {
    /// Sends the opening notice and then the ready reply. Returns what a
    /// later cancellation needs.
    fn ready<'a>(
        self,
        channel: &mut Channel,
        service: &'a Shared,
        reply: (u64, u64),
        frame: NoticeFrame,
    ) -> Result<Watched<'a>, AccessError> {
        if let Some(binding) = &self.binding {
            let notice = lock(service)?.epoch_notice(&self.grant, binding)?;
            write_frame(
                channel,
                &DataReply::Epoch {
                    notice: Box::new(notice),
                },
            )?;
        }
        write_frame(
            channel,
            &DataReply::Ready {
                offset: reply.0,
                length: reply.1,
            },
        )?;
        let notice = self.binding.map(|binding| (frame, binding));
        match Watched::new(channel, service, &self.grant, notice) {
            Ok(watched) => Ok(watched),
            Err(error) => {
                if let Some((frame, binding)) = notice {
                    let notice = lock(service)?.epoch_notice(&self.grant, &binding)?;
                    channel.write_all(&encode_notice(frame, notice)?)?;
                    channel.flush()?;
                }
                Err(error)
            }
        }
    }
}

/// Serves one authenticated data channel of either kind.
///
/// # Errors
///
/// Returns authentication, authorization, validation, or transport failure.
pub fn serve_data(channel: Channel, service: &Shared) -> Result<(), AccessError> {
    serve_held_data(channel, service, ())
}

enum Consumed {
    Transfer(VerifiedTicket),
    Stream(VerifiedServiceTicket),
    Relay(
        Box<crate::protocol::RelayLane>,
        Result<crate::relay::hub::Lane, crate::relay::EndReason>,
    ),
}

/// Serves a data channel, releasing `hold` once the client has spoken on it.
pub(crate) fn serve_held_data<H>(
    mut channel: Channel,
    service: &Shared,
    hold: H,
) -> Result<(), AccessError> {
    let exporter = channel.required_exporter()?;
    channel.begin_handshake();
    let challenge = StreamChallenge::generate()?;
    write_frame(&mut channel, &challenge)?;
    let proof: DataProof = channel.read_handshake()?;
    drop(hold);
    let verified = channel.work(3, || Ok(proof.verify(&challenge, exporter.as_ref())))?;
    if let Err(error) = verified {
        return refuse(&mut channel, error);
    }
    let admitted = Admitted {
        grant: proof.ticket.grant().clone(),
        binding: if proof.epochs {
            Some(proof.binding(&challenge, exporter.as_ref())?)
        } else {
            None
        },
    };
    channel.set_timeout(Some(TRANSFER_TIMEOUT));
    let (carrier, probe) = (channel.carrier(), channel.closer());
    let consumed = {
        let mut guard = lock(service)?;
        let consumed = match &proof.ticket {
            DataTicket::Transfer(ticket) => guard
                .consume_ticket(ticket, unix_now())
                .map(Consumed::Transfer),
            DataTicket::Stream(ticket) if guard.is_relay_ticket(&ticket.ticket_id) => guard
                .join_relay_lane(ticket, &carrier, probe, unix_now())
                .map(|(lane, joined)| Consumed::Relay(Box::new(lane), joined)),
            DataTicket::Stream(ticket) => guard
                .consume_stream_ticket(ticket, unix_now())
                .map(Consumed::Stream),
        };
        match (consumed, &admitted.binding) {
            // Consumption verified the ticket and its subject first.
            (Err(AccessError::Revoked), Some(binding)) => {
                Err(guard.epoch_notice(&admitted.grant, binding)?)
            }
            (other, _) => Ok(other),
        }
    };
    let consumed = match consumed {
        Ok(Ok(consumed)) => consumed,
        Ok(Err(error)) => return refuse(&mut channel, error),
        Err(notice) => {
            write_frame(
                &mut channel,
                &DataReply::Epoch {
                    notice: Box::new(notice),
                },
            )?;
            return Err(AccessError::Revoked);
        }
    };
    if let Err(error) = channel.established() {
        if let Consumed::Relay(authority, Ok(lane)) = &consumed {
            authority
                .hub
                .detach(lane, crate::relay::EndReason::TimedOut);
        }
        return Err(error);
    }
    match consumed {
        Consumed::Transfer(ticket) => match ticket.purpose {
            TransferPurpose::Read => serve_read(channel, service, &ticket, admitted),
            TransferPurpose::Write => serve_write(channel, service, &ticket, admitted),
        },
        Consumed::Stream(ticket) => {
            let watched = admitted.ready(&mut channel, service, (0, 0), NoticeFrame::Stream)?;
            let outcome = serve_stream(channel, service, ticket, &watched.cancellation);
            watched.finish(outcome)
        }
        Consumed::Relay(lane, joined) => lanes::serve(channel, service, &lane, joined, admitted),
    }
}

fn narrow(value: u64) -> Result<usize, AccessError> {
    usize::try_from(value).map_err(|_| AccessError::Invalid("size is not representable".into()))
}

fn serve_read(
    mut owned: Channel,
    service: &Shared,
    ticket: &VerifiedTicket,
    admitted: Admitted,
) -> Result<(), AccessError> {
    let channel = &mut owned;
    let source = lock(service)?.transfer_source(ticket, unix_now());
    let source = match source {
        Ok(source) => source,
        Err(error) => return refuse(channel, error),
    };
    let framed = admitted.binding.is_some();
    let watched = admitted.ready(
        channel,
        service,
        (ticket.offset, ticket.length),
        NoticeFrame::Segment,
    )?;
    let outcome = (|| {
        let mut offset = ticket.offset;
        let end = ticket.offset.saturating_add(ticket.length);
        while offset < end {
            lock(service)?.authorize_transfer(ticket, unix_now())?;
            let length = narrow(end.saturating_sub(offset))?.min(TRANSFER_SEGMENT);
            if framed {
                channel.write_all(&[SEGMENT_DATA])?;
            }
            channel.write_all(&source.read(offset, length)?)?;
            channel.flush()?;
            offset = offset.saturating_add(u64::try_from(length).unwrap_or(u64::MAX));
        }
        channel.flush()?;
        Ok::<_, AccessError>(())
    })();
    watched.finish(outcome)
}

fn serve_write(
    mut owned: Channel,
    service: &Shared,
    ticket: &VerifiedTicket,
    admitted: Admitted,
) -> Result<(), AccessError> {
    let channel = &mut owned;
    let upload = lock(service)?.begin_upload(ticket, unix_now());
    let mut upload = match upload {
        Ok(upload) => upload,
        Err(error) => return refuse(channel, error),
    };
    let start = upload.received();
    let reply = (start, ticket.length.saturating_sub(start));
    let watched = match admitted.ready(channel, service, reply, NoticeFrame::Reply) {
        Ok(watched) => watched,
        Err(error) => {
            lock(service)?.park_upload(upload);
            return Err(error);
        }
    };
    let outcome = (|| {
        let mut buffer = vec![0_u8; TRANSFER_SEGMENT];
        while upload.received() < ticket.length {
            let wanted = narrow(ticket.length.saturating_sub(upload.received()))?.min(buffer.len());
            let slice = buffer.get_mut(..wanted).unwrap_or_default();
            channel.read_exact(slice)?;
            lock(service)?.authorize_transfer(ticket, unix_now())?;
            upload.append(slice);
        }
        Ok::<_, AccessError>(())
    })();
    if let Err(error) = outcome {
        lock(service)?.park_upload(upload);
        return watched.finish(Err(error));
    }
    let decoded = crate::ObjectDocument::decode(&upload.bytes);
    let finished = lock(service)?.commit_upload(ticket, &upload, decoded, unix_now());
    let outcome = match finished {
        Ok(summary) => write_frame(channel, &DataReply::Stored { summary }),
        Err(error) => refuse(channel, error),
    };
    watched.finish(outcome)
}

fn stream_authorized(service: &Shared, ticket: &VerifiedServiceTicket) -> Result<(), AccessError> {
    lock(service)?.authorize_stream(ticket, unix_now())
}

fn serve_stream(
    mut channel: Channel,
    service: &Shared,
    ticket: VerifiedServiceTicket,
    cancellation: &Cancellation,
) -> Result<(), AccessError> {
    let mode = lock(service)?
        .service_mode(&ticket.service_id)
        .unwrap_or(ServiceStreamMode::Echo);
    if mode == ServiceStreamMode::Relay {
        let outcome = serve_relay(channel, service, ticket, cancellation);
        cancellation.run();
        return outcome;
    }
    channel.set_timeout(None);
    loop {
        let frame: StreamFrame = read_frame(&mut channel)?;
        if matches!(frame, StreamFrame::Epoch { .. }) {
            return Err(AccessError::Denied);
        }
        let close = matches!(frame, StreamFrame::Close);
        let echoed = lock(service)?.echo_stream_frame(&ticket, frame, unix_now())?;
        write_frame(&mut channel, &echoed)?;
        if close {
            return Ok(());
        }
    }
}

fn relay_recv<T>(
    receiver: &mut tokio::sync::mpsc::Receiver<T>,
    service: &Shared,
    ticket: &VerifiedServiceTicket,
    limit: Option<Duration>,
) -> Result<T, AccessError> {
    use tokio::sync::mpsc::error::TryRecvError;
    let started = monotonic_now();
    let mut checked = started;
    stream_authorized(service, ticket)?;
    loop {
        if checked.elapsed() >= POLL {
            stream_authorized(service, ticket)?;
            checked = monotonic_now();
        }
        match receiver.try_recv() {
            Ok(value) => return Ok(value),
            Err(TryRecvError::Disconnected) => return Err(AccessError::Denied),
            Err(TryRecvError::Empty) => {}
        }
        if limit.is_some_and(|limit| started.elapsed() >= limit) {
            return Err(AccessError::Expired);
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn serve_relay(
    channel: Channel,
    service: &Shared,
    ticket: VerifiedServiceTicket,
    cancellation: &Cancellation,
) -> Result<(), AccessError> {
    let (own_tx, own_rx) = tokio::sync::mpsc::channel(32);
    let waiter = own_tx.clone();
    let join = lock(service)?.join_relay(&ticket.service_id, own_tx, own_rx)?;
    let (mut inbox, outgoing) = match join {
        RelayJoin::Waiting(mut waiting) => {
            match relay_recv(&mut waiting.pair, service, &ticket, Some(RELAY_WAIT)) {
                Ok(outgoing) => (waiting.incoming, outgoing),
                Err(error) => {
                    lock(service)?.cancel_relay(&ticket.service_id, &waiter);
                    return Err(error);
                }
            }
        }
        RelayJoin::Paired(paired) => (paired.incoming, paired.outgoing),
    };
    drop(waiter);
    channel.set_timeout(None);
    let (mut reader, mut writer, _closer) = channel.split();
    let closer = cancellation.clone();
    let writer_service = Arc::clone(service);
    let writer_ticket = ticket.clone();
    let handle = thread::spawn(move || {
        while let Ok(frame) = relay_recv(&mut inbox, &writer_service, &writer_ticket, None) {
            if stream_authorized(&writer_service, &writer_ticket).is_err()
                || write_frame(&mut writer, &frame).is_err()
                || matches!(frame, StreamFrame::Close)
            {
                break;
            }
        }
        closer.run();
    });
    let outcome = (|| -> Result<(), AccessError> {
        loop {
            let frame: StreamFrame = read_frame(&mut reader)?;
            if matches!(frame, StreamFrame::Epoch { .. }) {
                return Err(AccessError::Denied);
            }
            let close = matches!(frame, StreamFrame::Close);
            frame.validate()?;
            stream_authorized(service, &ticket)?;
            outgoing
                .blocking_send(frame)
                .map_err(|_| AccessError::Denied)?;
            if close {
                return Ok(());
            }
        }
    })();
    drop(outgoing);
    drop(handle.join());
    outcome
}

/// Client view of one data channel's revocation state.
#[derive(Debug)]
struct Watch {
    guard: Option<Guard>,
    binding: [u8; 48],
    floor: u64,
}

impl Watch {
    fn observe(&self, notice: &EpochNotice) -> Result<(), AccessError> {
        self.guard
            .as_ref()
            .ok_or(AccessError::Authentication)?
            .observe(notice, &self.binding, self.floor)
    }

    fn check(&self) -> Result<(), AccessError> {
        self.guard.as_ref().map_or(Ok(()), |guard| guard.check())
    }

    fn explain(&self, error: impl Into<AccessError>) -> AccessError {
        explain(self.guard.as_ref(), error.into())
    }

    /// A notice after the opening one is only valid when it ends the channel.
    fn last(&self, notice: &EpochNotice) -> AccessError {
        self.observe(notice)
            .err()
            .unwrap_or(AccessError::Authentication)
    }

    fn error(&self, reply: DataReply) -> AccessError {
        match reply {
            DataReply::Error { code } => code.into(),
            DataReply::Epoch { notice } => self.last(&notice),
            _ => AccessError::Encoding("unexpected data reply".into()),
        }
    }
}

fn authenticate(
    channel: &mut Channel,
    ticket: DataTicket,
    application: &KeyPair,
) -> Result<((u64, u64), Watch), AccessError> {
    let mut watch = Watch {
        guard: channel.guard.clone(),
        binding: [0; 48],
        floor: 0,
    };
    if let Some(guard) = &watch.guard {
        guard.attach(channel.watch())?;
    }
    let exporter = channel.required_exporter()?;
    channel.set_timeout(Some(TRANSFER_TIMEOUT));
    let challenge: StreamChallenge =
        crate::protocol::read_frame_within(channel, 1024).map_err(|error| watch.explain(error))?;
    let proof = DataProof::sign(
        application,
        &challenge,
        ticket,
        exporter.as_ref(),
        watch.guard.is_some(),
    )?;
    if let Some(guard) = &watch.guard {
        watch.binding = proof.binding(&challenge, exporter.as_ref())?;
        watch.floor = guard.floor();
    }
    let mut reply: DataReply = write_frame(channel, &proof)
        .and_then(|()| read_frame(channel))
        .map_err(|error| watch.explain(error))?;
    if let (Some(_), DataReply::Epoch { notice }) = (&watch.guard, &reply) {
        watch.observe(notice)?;
        reply = read_frame(channel).map_err(|error| watch.explain(error))?;
    } else if watch.guard.is_some() && matches!(reply, DataReply::Ready { .. }) {
        return Err(AccessError::Authentication);
    }
    match reply {
        DataReply::Ready { offset, length } => Ok(((offset, length), watch)),
        other => Err(watch.error(other)),
    }
}

/// Downloads the bytes of one read ticket. `progress` observes each segment
/// and may stop the transfer by returning an error.
///
/// # Errors
///
/// Returns authentication, refusal, or transport failure.
pub fn read_transfer(
    mut channel: Channel,
    ticket: &TransferTicket,
    application: &KeyPair,
    mut progress: impl FnMut(&[u8]) -> Result<(), AccessError>,
) -> Result<Vec<u8>, AccessError> {
    if ticket.purpose != TransferPurpose::Read || narrow(ticket.length)? > MAX_STORED_OBJECT_BYTES {
        return Err(AccessError::Invalid("invalid read ticket".into()));
    }
    let (agreed, watch) = authenticate(
        &mut channel,
        DataTicket::Transfer(ticket.clone()),
        application,
    )?;
    if agreed != (ticket.offset, ticket.length) {
        return Err(AccessError::Invalid("server range mismatch".into()));
    }
    let total = narrow(ticket.length)?;
    let mut bytes = Vec::with_capacity(total.min(TRANSFER_SEGMENT));
    while bytes.len() < total {
        if watch.guard.is_some() {
            let mut marker = [0_u8; 1];
            channel
                .read_exact(&mut marker)
                .map_err(|error| watch.explain(error))?;
            if marker[0] == SEGMENT_NOTICE {
                let reply = read_frame(&mut channel)?;
                return Err(watch.error(reply));
            }
            if marker[0] != SEGMENT_DATA {
                return Err(AccessError::Encoding("invalid segment marker".into()));
            }
        }
        let start = bytes.len();
        bytes.resize(start.saturating_add(TRANSFER_SEGMENT).min(total), 0);
        let segment = bytes.get_mut(start..).unwrap_or_default();
        channel
            .read_exact(segment)
            .map_err(|error| watch.explain(error))?;
        watch.check()?;
        progress(segment)?;
    }
    Ok(bytes)
}

/// Uploads a complete encoded object over one write ticket, resuming where
/// an earlier attempt stopped. `progress` observes the bytes sent so far.
///
/// # Errors
///
/// Returns authentication, refusal, or transport failure.
pub fn write_transfer(
    mut channel: Channel,
    ticket: &TransferTicket,
    application: &KeyPair,
    bytes: &[u8],
    mut progress: impl FnMut(u64) -> Result<(), AccessError>,
) -> Result<ObjectSummary, AccessError> {
    if ticket.purpose != TransferPurpose::Write || narrow(ticket.length)? != bytes.len() {
        return Err(AccessError::Invalid("invalid write ticket".into()));
    }
    let ((mut sent, length), watch) = authenticate(
        &mut channel,
        DataTicket::Transfer(ticket.clone()),
        application,
    )?;
    if sent.checked_add(length) != Some(ticket.length) {
        return Err(AccessError::Invalid("server range mismatch".into()));
    }
    let rest = bytes.get(narrow(sent)?..).unwrap_or_default();
    for segment in rest.chunks(TRANSFER_SEGMENT) {
        watch.check()?;
        if let Err(error) = channel.write_all(segment) {
            watch.check()?;
            // The server may have explained the refusal before closing.
            channel.set_timeout(Some(Duration::from_secs(2)));
            return Err(match read_frame::<DataReply, _>(&mut channel) {
                Ok(reply) => watch.error(reply),
                Err(_) => watch.explain(error),
            });
        }
        sent = sent.saturating_add(u64::try_from(segment.len()).unwrap_or(u64::MAX));
        progress(sent)?;
    }
    let flushed = channel.flush();
    if flushed.is_err() {
        channel.set_timeout(Some(Duration::from_secs(2)));
    }
    let reply = read_frame(&mut channel)
        .map_err(|error| watch.explain(flushed.err().map_or(error, AccessError::from)))?;
    match reply {
        DataReply::Stored { summary } if summary.id == ticket.object_id => Ok(summary),
        other => Err(watch.error(other)),
    }
}

/// Authenticated interactive service stream on any carrier.
#[derive(Debug)]
pub struct ServiceChannel {
    channel: Channel,
    watch: Watch,
}

impl ServiceChannel {
    /// Authenticates a stream ticket on `channel`.
    ///
    /// # Errors
    ///
    /// Returns authentication, refusal, or transport failure.
    pub fn open(
        mut channel: Channel,
        ticket: &ServiceTicket,
        application: &KeyPair,
    ) -> Result<Self, AccessError> {
        let (_, watch) = authenticate(
            &mut channel,
            DataTicket::Stream(ticket.clone()),
            application,
        )?;
        channel.set_timeout(None);
        Ok(Self { channel, watch })
    }

    /// Returns a handle that ends this stream from another thread.
    #[must_use]
    pub fn closer(&self) -> ChannelCloser {
        self.channel.closer()
    }

    fn write(&mut self, frame: &StreamFrame) -> Result<(), AccessError> {
        self.watch.check()?;
        let Err(error) = write_frame(&mut self.channel, frame) else {
            return Ok(());
        };
        self.watch.check()?;
        if self.watch.guard.is_some() {
            // The server may have explained the end before closing.
            self.channel.set_timeout(Some(Duration::from_millis(500)));
            while let Ok(frame) = read_frame::<StreamFrame, _>(&mut self.channel) {
                if let StreamFrame::Epoch { notice } = frame {
                    return Err(self.watch.last(&notice));
                }
            }
        }
        Err(self.watch.explain(error))
    }

    /// Sends one opaque bounded frame.
    ///
    /// # Errors
    ///
    /// Returns frame validation or transport failure.
    pub fn send(&mut self, data: Vec<u8>) -> Result<(), AccessError> {
        let frame = StreamFrame::Data { data };
        frame.validate()?;
        self.write(&frame)
    }

    /// Receives one frame, returning `None` after orderly close.
    ///
    /// # Errors
    ///
    /// Returns transport or frame validation failure.
    pub fn recv(&mut self) -> Result<Option<Vec<u8>>, AccessError> {
        let frame: StreamFrame =
            read_frame(&mut self.channel).map_err(|error| self.watch.explain(error))?;
        frame.validate()?;
        match frame {
            StreamFrame::Data { data } => {
                self.watch.check()?;
                Ok(Some(data))
            }
            StreamFrame::Close => Ok(None),
            StreamFrame::Epoch { notice } => Err(self.watch.last(&notice)),
        }
    }

    /// Sends an orderly close frame.
    ///
    /// # Errors
    ///
    /// Returns transport failure.
    pub fn close(&mut self) -> Result<(), AccessError> {
        self.write(&StreamFrame::Close)
    }
}

impl Drop for ServiceChannel {
    fn drop(&mut self) {
        self.channel.shutdown();
    }
}
