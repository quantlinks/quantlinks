// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Carrier-independent control and data channel handling. Unix sockets,
//! Windows pipes, and QUIC streams all plug into one server and client core.

use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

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

const DATA_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.data-proof.v2\0";
/// Lifetime of one control session in seconds.
pub const SESSION_LIFETIME_SECS: u64 = 300;
/// Time allowed for each step of a handshake.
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
}

/// Blocking duplex byte channel over any carrier.
pub struct Channel {
    reader: ChannelReader,
    writer: ChannelWriter,
    control: SharedControl,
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
        }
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

    fn exporter(&self) -> Option<[u8; 48]> {
        self.control.exporter()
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
    channel.set_timeout(Some(HANDSHAKE_TIMEOUT));
    let hello: ClientHello = read_frame(channel)?;
    let mut connection = ServerConnection::new(Arc::clone(service));
    connection.set_carrier(channel.carrier());
    let challenge = connection.challenge(&hello)?;
    write_frame(channel, &challenge)?;
    let proof: ClientProof = read_frame(channel)?;
    let welcome = match channel.exporter() {
        Some(exporter) => connection.complete_with_exporter(
            &hello,
            &challenge,
            &proof,
            unix_now(),
            SESSION_LIFETIME_SECS,
            &exporter,
        )?,
        None => connection.complete(
            &hello,
            &challenge,
            &proof,
            unix_now(),
            SESSION_LIFETIME_SECS,
        )?,
    };
    write_frame(channel, &welcome)?;
    channel.set_timeout(None);
    while let Ok(request) = read_frame::<Request, _>(channel) {
        let response = connection
            .request(request, unix_now())
            .unwrap_or_else(|error| Response::Error {
                code: ErrorCode::from(&error),
            });
        write_frame(channel, &response)?;
        if response.needs_channel() {
            handoff(channel)?;
        }
        if matches!(response, Response::Closed) {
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
        let owner = &grant.body.issuer;
        let server = grant.body.server.as_ref().unwrap_or(owner);
        channel.set_timeout(Some(HANDSHAKE_TIMEOUT));
        write_frame(&mut channel, handshake.hello())?;
        let challenge: ServerChallenge = read_frame(&mut channel)?;
        let exporter = channel.exporter();
        let proof = handshake.answer_for_service_with_exporter(
            owner,
            server,
            &challenge,
            application,
            exporter.as_ref(),
        )?;
        write_frame(&mut channel, &proof)?;
        let welcome: Welcome = read_frame(&mut channel)?;
        channel.set_timeout(Some(TRANSFER_TIMEOUT));
        Ok(Self {
            channel,
            welcome,
            negotiated: challenge.capabilities,
        })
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
        write_frame(&mut self.channel, request)?;
        read_frame(&mut self.channel)
    }
}

/// Ticket presented on a data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "ticket", rename_all = "kebab-case")]
pub enum DataTicket {
    /// Object transfer.
    Transfer(TransferTicket),
    /// Interactive service stream.
    Stream(ServiceTicket),
}

/// Proof that the holder of a data channel owns the ticket subject key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProof {
    /// Presented ticket.
    pub ticket: DataTicket,
    /// Signature over the challenge, the ticket, and the carrier exporter.
    pub signature: SignatureBytes,
}

fn proof_message(
    challenge: &StreamChallenge,
    ticket: &DataTicket,
    exporter: Option<&[u8; 48]>,
) -> Result<Vec<u8>, AccessError> {
    let binding = exporter.map(|value| value.to_vec());
    crate::wire::domain_bytes(DATA_PROOF_DOMAIN, &(challenge.nonce, ticket, binding))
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
        let signature = application.sign(&proof_message(challenge, &ticket, exporter)?)?;
        Ok(Self { ticket, signature })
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
            &proof_message(challenge, &self.ticket, exporter)?,
            &self.signature,
        )
    }
}

/// Server reply on a data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Serves one authenticated data channel of either kind.
///
/// # Errors
///
/// Returns authentication, authorization, validation, or transport failure.
pub fn serve_data(channel: Channel, service: &Shared) -> Result<(), AccessError> {
    serve_held_data(channel, service, ())
}

/// Serves a data channel, releasing `hold` once the client has spoken on it.
pub(crate) fn serve_held_data<H>(
    mut channel: Channel,
    service: &Shared,
    hold: H,
) -> Result<(), AccessError> {
    channel.set_timeout(Some(HANDSHAKE_TIMEOUT));
    let challenge = StreamChallenge::generate()?;
    write_frame(&mut channel, &challenge)?;
    let proof: DataProof = read_frame(&mut channel)?;
    drop(hold);
    if let Err(error) = proof.verify(&challenge, channel.exporter().as_ref()) {
        return refuse(&mut channel, error);
    }
    channel.set_timeout(Some(TRANSFER_TIMEOUT));
    match proof.ticket {
        DataTicket::Transfer(ticket) => {
            let consumed = lock(service)?.consume_ticket(&ticket, unix_now());
            let ticket = match consumed {
                Ok(ticket) => ticket,
                Err(error) => return refuse(&mut channel, error),
            };
            match ticket.purpose {
                TransferPurpose::Read => serve_read(&mut channel, service, &ticket),
                TransferPurpose::Write => serve_write(&mut channel, service, &ticket),
            }
        }
        DataTicket::Stream(ticket) => {
            let consumed = lock(service)?.consume_stream_ticket(&ticket, unix_now());
            let ticket = match consumed {
                Ok(ticket) => ticket,
                Err(error) => return refuse(&mut channel, error),
            };
            write_frame(
                &mut channel,
                &DataReply::Ready {
                    offset: 0,
                    length: 0,
                },
            )?;
            serve_stream(channel, service, ticket)
        }
    }
}

fn narrow(value: u64) -> Result<usize, AccessError> {
    usize::try_from(value).map_err(|_| AccessError::Invalid("size is not representable".into()))
}

fn serve_read(
    channel: &mut Channel,
    service: &Shared,
    ticket: &VerifiedTicket,
) -> Result<(), AccessError> {
    let source = lock(service)?.transfer_source(ticket, unix_now());
    let source = match source {
        Ok(source) => source,
        Err(error) => return refuse(channel, error),
    };
    write_frame(
        channel,
        &DataReply::Ready {
            offset: ticket.offset,
            length: ticket.length,
        },
    )?;
    let mut offset = ticket.offset;
    let end = ticket.offset.saturating_add(ticket.length);
    while offset < end {
        lock(service)?.authorize_transfer(ticket, unix_now())?;
        let length = narrow(end.saturating_sub(offset))?.min(TRANSFER_SEGMENT);
        channel.write_all(&source.read(offset, length)?)?;
        offset = offset.saturating_add(u64::try_from(length).unwrap_or(u64::MAX));
    }
    channel.flush()?;
    Ok(())
}

fn serve_write(
    channel: &mut Channel,
    service: &Shared,
    ticket: &VerifiedTicket,
) -> Result<(), AccessError> {
    let upload = lock(service)?.begin_upload(ticket, unix_now());
    let mut upload = match upload {
        Ok(upload) => upload,
        Err(error) => return refuse(channel, error),
    };
    let outcome = (|| {
        let start = upload.received();
        write_frame(
            channel,
            &DataReply::Ready {
                offset: start,
                length: ticket.length.saturating_sub(start),
            },
        )?;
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
        return Err(error);
    }
    let decoded = crate::ObjectDocument::decode(&upload.bytes);
    let finished = lock(service)?.commit_upload(ticket, &upload, decoded, unix_now());
    match finished {
        Ok(summary) => write_frame(channel, &DataReply::Stored { summary }),
        Err(error) => refuse(channel, error),
    }
}

fn stream_authorized(service: &Shared, ticket: &VerifiedServiceTicket) -> Result<(), AccessError> {
    lock(service)?.authorize_stream(ticket, unix_now())
}

fn serve_stream(
    mut channel: Channel,
    service: &Shared,
    ticket: VerifiedServiceTicket,
) -> Result<(), AccessError> {
    let mode = lock(service)?
        .service_mode(&ticket.service_id)
        .unwrap_or(ServiceStreamMode::Echo);
    if mode == ServiceStreamMode::Relay {
        let closer = channel.closer();
        let outcome = serve_relay(channel, service, ticket);
        closer.close();
        return outcome;
    }
    channel.set_timeout(None);
    loop {
        let frame: StreamFrame = read_frame(&mut channel)?;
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
    let (mut reader, mut writer, closer) = channel.split();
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
        closer.close();
    });
    let outcome = (|| -> Result<(), AccessError> {
        loop {
            let frame: StreamFrame = read_frame(&mut reader)?;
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

fn reply_error(reply: DataReply) -> AccessError {
    match reply {
        DataReply::Error { code } => code.into(),
        _ => AccessError::Encoding("unexpected data reply".into()),
    }
}

fn authenticate(
    channel: &mut Channel,
    ticket: DataTicket,
    application: &KeyPair,
) -> Result<(u64, u64), AccessError> {
    channel.set_timeout(Some(TRANSFER_TIMEOUT));
    let challenge: StreamChallenge = read_frame(channel)?;
    let proof = DataProof::create(application, &challenge, ticket, channel.exporter().as_ref())?;
    write_frame(channel, &proof)?;
    match read_frame(channel)? {
        DataReply::Ready { offset, length } => Ok((offset, length)),
        other => Err(reply_error(other)),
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
    let agreed = authenticate(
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
        let start = bytes.len();
        bytes.resize(start.saturating_add(TRANSFER_SEGMENT).min(total), 0);
        let segment = bytes.get_mut(start..).unwrap_or_default();
        channel.read_exact(segment)?;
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
    let (mut sent, length) = authenticate(
        &mut channel,
        DataTicket::Transfer(ticket.clone()),
        application,
    )?;
    if sent.checked_add(length) != Some(ticket.length) {
        return Err(AccessError::Invalid("server range mismatch".into()));
    }
    let rest = bytes.get(narrow(sent)?..).unwrap_or_default();
    for segment in rest.chunks(TRANSFER_SEGMENT) {
        if let Err(error) = channel.write_all(segment) {
            // The server may have explained the refusal before closing.
            channel.set_timeout(Some(Duration::from_secs(1)));
            return Err(match read_frame::<DataReply, _>(&mut channel) {
                Ok(reply) => reply_error(reply),
                Err(_) => error.into(),
            });
        }
        sent = sent.saturating_add(u64::try_from(segment.len()).unwrap_or(u64::MAX));
        progress(sent)?;
    }
    channel.flush()?;
    match read_frame(&mut channel)? {
        DataReply::Stored { summary } if summary.id == ticket.object_id => Ok(summary),
        other => Err(reply_error(other)),
    }
}

/// Authenticated interactive service stream on any carrier.
#[derive(Debug)]
pub struct ServiceChannel {
    channel: Channel,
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
        authenticate(
            &mut channel,
            DataTicket::Stream(ticket.clone()),
            application,
        )?;
        channel.set_timeout(None);
        Ok(Self { channel })
    }

    /// Returns a handle that ends this stream from another thread.
    #[must_use]
    pub fn closer(&self) -> ChannelCloser {
        self.channel.closer()
    }

    /// Sends one opaque bounded frame.
    ///
    /// # Errors
    ///
    /// Returns frame validation or transport failure.
    pub fn send(&mut self, data: Vec<u8>) -> Result<(), AccessError> {
        let frame = StreamFrame::Data { data };
        frame.validate()?;
        write_frame(&mut self.channel, &frame)
    }

    /// Receives one frame, returning `None` after orderly close.
    ///
    /// # Errors
    ///
    /// Returns transport or frame validation failure.
    pub fn recv(&mut self) -> Result<Option<Vec<u8>>, AccessError> {
        let frame: StreamFrame = read_frame(&mut self.channel)?;
        frame.validate()?;
        Ok(match frame {
            StreamFrame::Data { data } => Some(data),
            StreamFrame::Close => None,
        })
    }

    /// Sends an orderly close frame.
    ///
    /// # Errors
    ///
    /// Returns transport failure.
    pub fn close(&mut self) -> Result<(), AccessError> {
        write_frame(&mut self.channel, &StreamFrame::Close)
    }
}

impl Drop for ServiceChannel {
    fn drop(&mut self) {
        self.channel.shutdown();
    }
}
