// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Unix-domain local control and data listeners. These are the local carrier;
//! remote QUIC and platform handle passing have separate implementations.

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::key::{KeyPair, SignatureBytes, verify_signature};
use crate::protocol::{
    AccessService, ClientHello, ClientProof, ErrorCode, Request, Response, ServerConnection,
    read_frame, write_frame,
};
use crate::stream::{
    RelayJoin, RelayWaiting, ServiceStreamMode, ServiceTicket, StreamChallenge, StreamFrame,
    StreamHandshakeResult, StreamProof,
};

const DATA_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.data-proof.v1\0";

/// Local socket locations. Control and data are separate listeners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalEndpoint {
    /// Control socket path.
    pub control: PathBuf,
    /// Object data socket path.
    pub data: PathBuf,
}

/// Data listener challenge.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataChallenge {
    nonce: [u8; 24],
}

/// Client proof for a one-use transfer ticket.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataProof {
    ticket: crate::transfer::TransferTicket,
    signature: SignatureBytes,
}

/// Server acknowledgement of an authorized range.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataReady {
    length: u64,
}

/// Running local service. Dropping the shutdown flag stops accepting new
/// connections; existing connections own their streams.
#[derive(Debug)]
pub struct LocalServer {
    endpoint: LocalEndpoint,
    shutdown: Arc<AtomicBool>,
    control_thread: Option<thread::JoinHandle<()>>,
    data_thread: Option<thread::JoinHandle<()>>,
}

impl LocalServer {
    /// Binds control and data sockets with user-only permissions and starts
    /// accept loops. Existing sockets at these paths are replaced.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if a socket cannot be bound or permissioned.
    pub fn bind(
        endpoint: LocalEndpoint,
        service: Arc<Mutex<AccessService>>,
    ) -> Result<Self, AccessError> {
        let shutdown = Arc::new(AtomicBool::new(false));
        let control = bind_listener(&endpoint.control)?;
        let data = bind_listener(&endpoint.data)?;
        let control_shutdown = Arc::clone(&shutdown);
        let data_shutdown = Arc::clone(&shutdown);
        let control_service = Arc::clone(&service);
        let control_thread = thread::spawn(move || {
            accept_control(&control, &control_shutdown, control_service);
        });
        let data_thread = thread::spawn(move || {
            accept_data(&data, &data_shutdown, service);
        });
        Ok(Self {
            endpoint,
            shutdown,
            control_thread: Some(control_thread),
            data_thread: Some(data_thread),
        })
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub fn endpoint(&self) -> &LocalEndpoint {
        &self.endpoint
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        drop(UnixStream::connect(&self.endpoint.control));
        drop(UnixStream::connect(&self.endpoint.data));
        if let Some(handle) = self.control_thread.take() {
            drop(handle.join());
        }
        if let Some(handle) = self.data_thread.take() {
            drop(handle.join());
        }
        drop(fs::remove_file(&self.endpoint.control));
        drop(fs::remove_file(&self.endpoint.data));
    }
}

fn bind_listener(path: &Path) -> Result<UnixListener, AccessError> {
    if path.exists() {
        fs::remove_file(path).map_err(|error| AccessError::Invalid(error.to_string()))?;
    }
    let listener =
        UnixListener::bind(path).map_err(|error| AccessError::Invalid(error.to_string()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    Ok(listener)
}

fn accept_control(
    listener: &UnixListener,
    shutdown: &AtomicBool,
    service: Arc<Mutex<AccessService>>,
) {
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&service);
                thread::spawn(move || {
                    let outcome = serve_control(stream, shared);
                    drop(outcome);
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
}

fn accept_data(listener: &UnixListener, shutdown: &AtomicBool, service: Arc<Mutex<AccessService>>) {
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&service);
                thread::spawn(move || {
                    let outcome = serve_data(stream, shared);
                    drop(outcome);
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
}

fn serve_control(
    mut stream: UnixStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    stream
        .set_nonblocking(false)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let hello: ClientHello = read_frame(&mut stream)?;
    let mut connection = ServerConnection::new(service);
    let challenge = connection.challenge(&hello)?;
    write_frame(&mut stream, &challenge)?;
    let proof: ClientProof = read_frame(&mut stream)?;
    let now = unix_now();
    let welcome = connection.complete(&hello, &challenge, &proof, now, 300)?;
    write_frame(&mut stream, &welcome)?;
    while let Ok(request) = read_frame::<Request, _>(&mut stream) {
        let response = connection
            .request(request, unix_now())
            .unwrap_or_else(|error| Response::Error {
                code: ErrorCode::from(&error),
            });
        write_frame(&mut stream, &response)?;
        if matches!(response, Response::Closed) {
            break;
        }
    }
    Ok(())
}

fn serve_data(
    mut stream: UnixStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    serve_data_stream(&mut stream, service)
}

fn serve_data_stream(
    stream: &mut UnixStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    stream
        .set_nonblocking(false)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let challenge = DataChallenge {
        nonce: net_crypto::random_array::<24>()?,
    };
    write_frame(&mut *stream, &challenge)?;
    let proof: DataProof = read_frame(&mut *stream)?;
    let message = proof_message(&challenge, &proof.ticket);
    verify_signature(&proof.ticket.subject, &message, &proof.signature)?;
    let verified = {
        let mut locked = service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
        locked.consume_ticket(&proof.ticket, unix_now())?
    };
    let bytes = {
        let locked = service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
        locked.object_transfer_bytes(&verified.object_id, unix_now())?
    };
    let start = usize::try_from(verified.offset)
        .map_err(|_| AccessError::Invalid("offset is not representable".into()))?;
    let length = usize::try_from(verified.length)
        .map_err(|_| AccessError::Invalid("length is not representable".into()))?;
    let end = start
        .checked_add(length)
        .ok_or_else(|| AccessError::Invalid("range overflows".into()))?;
    let range = bytes
        .get(start..end)
        .ok_or_else(|| AccessError::Invalid("range is outside the object".into()))?;
    write_frame(
        &mut *stream,
        &DataReady {
            length: verified.length,
        },
    )?;
    stream
        .write_all(range)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    stream
        .flush()
        .map_err(|error| AccessError::Invalid(error.to_string()))
}

fn serve_service_stream(mut stream: UnixStream, service: Arc<Mutex<AccessService>>) {
    let _outcome = serve_service_stream_inner(&mut stream, service);
}

fn serve_service_stream_inner(
    stream: &mut UnixStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let io = stream;
    let challenge = StreamChallenge::generate()?;
    write_frame(&mut *io, &challenge)?;
    let proof: StreamProof = read_frame(&mut *io)?;
    let verified = match proof.verify(&challenge).and_then(|()| {
        service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .consume_stream_ticket(&proof.ticket, unix_now())
    }) {
        Ok(verified) => {
            write_frame(&mut *io, &StreamHandshakeResult::Accepted)?;
            verified
        }
        Err(error) => {
            write_frame(
                &mut *io,
                &StreamHandshakeResult::Rejected {
                    code: ErrorCode::from(&error),
                },
            )?;
            return Err(error);
        }
    };
    let mode = service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .service_mode(&verified.service_id)
        .unwrap_or(ServiceStreamMode::Echo);
    if mode == ServiceStreamMode::Relay {
        return serve_relay_local(io, service, verified);
    }
    loop {
        let frame: StreamFrame = read_frame(&mut *io)?;
        let close = matches!(frame, StreamFrame::Close);
        let echoed = {
            let locked = service
                .lock()
                .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
            locked.echo_stream_frame(&verified, frame, unix_now())?
        };
        write_frame(&mut *io, &echoed)?;
        if close {
            break;
        }
    }
    Ok(())
}

/// How long a relay participant waits for its peer.
const RELAY_WAIT: Duration = Duration::from_secs(15);
/// How often a blocked relay writer re-checks authorization.
const RELAY_POLL: Duration = Duration::from_millis(100);

fn relay_authorized(
    service: &Mutex<AccessService>,
    verified: &crate::stream::VerifiedServiceTicket,
) -> Result<(), AccessError> {
    service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .authorize_stream(verified, unix_now())
}

/// Polls a non-blocking receive until it yields, the stream is revoked, or
/// `limit` passes.
fn relay_recv<T>(
    receiver: &mut tokio::sync::mpsc::Receiver<T>,
    service: &Mutex<AccessService>,
    verified: &crate::stream::VerifiedServiceTicket,
    limit: Option<Duration>,
) -> Result<T, AccessError> {
    use tokio::sync::mpsc::error::TryRecvError;
    let mut waited = Duration::ZERO;
    let mut since_check = RELAY_POLL;
    let step = Duration::from_millis(5);
    loop {
        if since_check >= RELAY_POLL {
            relay_authorized(service, verified)?;
            since_check = Duration::ZERO;
        }
        match receiver.try_recv() {
            Ok(value) => return Ok(value),
            Err(TryRecvError::Disconnected) => return Err(AccessError::Denied),
            Err(TryRecvError::Empty) => {}
        }
        if limit.is_some_and(|limit| waited >= limit) {
            return Err(AccessError::Expired);
        }
        thread::sleep(step);
        waited = waited.saturating_add(step);
        since_check = since_check.saturating_add(step);
    }
}

fn serve_relay_local(
    io: &mut UnixStream,
    service: Arc<Mutex<AccessService>>,
    verified: crate::stream::VerifiedServiceTicket,
) -> Result<(), AccessError> {
    let outcome = relay_local(io, service, verified);
    drop(io.shutdown(std::net::Shutdown::Both));
    outcome
}

fn relay_local(
    io: &mut UnixStream,
    service: Arc<Mutex<AccessService>>,
    verified: crate::stream::VerifiedServiceTicket,
) -> Result<(), AccessError> {
    let (own_tx, own_rx) = tokio::sync::mpsc::channel(32);
    let waiter = own_tx.clone();
    let join = service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .join_relay(&verified.service_id, own_tx, own_rx)?;
    let (mut inbox, outgoing) = match join {
        RelayJoin::Waiting(RelayWaiting {
            incoming,
            pair: mut paired,
        }) => {
            let outgoing = match relay_recv(&mut paired, &service, &verified, Some(RELAY_WAIT)) {
                Ok(outgoing) => outgoing,
                Err(error) => {
                    if let Ok(mut locked) = service.lock() {
                        locked.cancel_relay(&verified.service_id, &waiter);
                    }
                    return Err(error);
                }
            };
            (incoming, outgoing)
        }
        RelayJoin::Paired(paired) => (paired.incoming, paired.outgoing),
    };
    drop(waiter);
    io.set_write_timeout(Some(RELAY_WAIT))
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let mut writer = io
        .try_clone()
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let writer_service = Arc::clone(&service);
    let writer_ticket = verified.clone();
    let writer_handle = thread::spawn(move || {
        while let Ok(frame) = relay_recv(&mut inbox, &writer_service, &writer_ticket, None) {
            if relay_authorized(&writer_service, &writer_ticket).is_err()
                || write_frame(&mut writer, &frame).is_err()
                || matches!(frame, StreamFrame::Close)
            {
                break;
            }
        }
        drop(writer.shutdown(std::net::Shutdown::Both));
    });
    let outcome = (|| -> Result<(), AccessError> {
        loop {
            let frame: StreamFrame = read_frame(&mut *io)?;
            let close = matches!(frame, StreamFrame::Close);
            frame.validate()?;
            relay_authorized(&service, &verified)?;
            outgoing
                .blocking_send(frame)
                .map_err(|_| AccessError::Denied)?;
            if close {
                return Ok(());
            }
        }
    })();
    drop(outgoing);
    if outcome.is_err() {
        drop(io.shutdown(std::net::Shutdown::Both));
    } else {
        drop(io.shutdown(std::net::Shutdown::Read));
    }
    drop(writer_handle.join());
    outcome
}

/// Authenticated local interactive service stream.
#[cfg(unix)]
pub struct LocalServiceStream {
    stream: UnixStream,
}

#[cfg(unix)]
impl core::fmt::Debug for LocalServiceStream {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("LocalServiceStream")
    }
}

#[cfg(unix)]
impl LocalServiceStream {
    /// Sends one opaque bounded frame.
    ///
    /// # Errors
    ///
    /// Returns frame validation or transport failure.
    pub fn send(&mut self, data: Vec<u8>) -> Result<(), AccessError> {
        let frame = StreamFrame::Data { data };
        frame.validate()?;
        write_frame(&mut self.stream, &frame)
    }

    /// Receives one frame, returning `None` after orderly close.
    ///
    /// # Errors
    ///
    /// Returns transport or frame validation failure.
    pub fn recv(&mut self) -> Result<Option<Vec<u8>>, AccessError> {
        match read_frame::<StreamFrame, _>(&mut self.stream)? {
            StreamFrame::Data { data } => Ok(Some(data)),
            StreamFrame::Close => Ok(None),
        }
    }

    /// Sends an orderly close frame.
    ///
    /// # Errors
    ///
    /// Returns transport failure.
    pub fn close(&mut self) -> Result<(), AccessError> {
        write_frame(&mut self.stream, &StreamFrame::Close)
    }
}

/// Completes the service stream proof over a handed-off local stream.
///
/// # Errors
///
/// Returns authentication, rejection, or transport failure.
#[cfg(unix)]
pub fn open_service_stream(
    mut stream: UnixStream,
    ticket: &ServiceTicket,
    application: &KeyPair,
) -> Result<LocalServiceStream, AccessError> {
    let challenge: StreamChallenge = read_frame(&mut stream)?;
    let proof = StreamProof::create(application, &challenge, ticket)?;
    write_frame(&mut stream, &proof)?;
    match read_frame::<StreamHandshakeResult, _>(&mut stream)? {
        StreamHandshakeResult::Accepted => Ok(LocalServiceStream { stream }),
        StreamHandshakeResult::Rejected { .. } => Err(AccessError::Denied),
    }
}

/// Requests one authorized range over the data listener. The caller is
/// responsible for verifying and assembling the object before use.
///
/// # Errors
///
/// Returns authentication, transport, range, or protocol errors.
pub fn download_range(
    endpoint: &LocalEndpoint,
    ticket: &crate::transfer::TransferTicket,
    application: &KeyPair,
) -> Result<Vec<u8>, AccessError> {
    let stream = UnixStream::connect(&endpoint.data)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    download_range_stream(stream, ticket, application)
}

/// Downloads one authorized range over an already handed-off connected stream.
/// The caller receives this stream from an authenticated control connection.
///
/// # Errors
///
/// Returns authentication, transport, range, or protocol errors.
pub fn download_range_stream(
    mut stream: UnixStream,
    ticket: &crate::transfer::TransferTicket,
    application: &KeyPair,
) -> Result<Vec<u8>, AccessError> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let challenge: DataChallenge = read_frame(&mut stream)?;
    let signature = application.sign(&proof_message_for_ticket(&challenge, ticket))?;
    write_frame(
        &mut stream,
        &DataProof {
            ticket: ticket.clone(),
            signature,
        },
    )?;
    let ready: DataReady = read_frame(&mut stream)?;
    if ready.length != ticket.length {
        return Err(AccessError::Invalid("server range length mismatch".into()));
    }
    let length = usize::try_from(ready.length)
        .map_err(|_| AccessError::Invalid("length is not representable".into()))?;
    let mut bytes = vec![0_u8; length];
    stream
        .read_exact(&mut bytes)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    Ok(bytes)
}

fn proof_message(challenge: &DataChallenge, ticket: &crate::transfer::TransferTicket) -> Vec<u8> {
    proof_message_from_parts(challenge, ticket)
}

fn proof_message_for_ticket(
    challenge: &DataChallenge,
    ticket: &crate::transfer::TransferTicket,
) -> Vec<u8> {
    proof_message_from_parts(challenge, ticket)
}

fn proof_message_from_parts(
    challenge: &DataChallenge,
    ticket: &crate::transfer::TransferTicket,
) -> Vec<u8> {
    let mut message = Vec::from(DATA_PROOF_DOMAIN);
    message.extend_from_slice(&challenge.nonce);
    message.extend_from_slice(&ticket.ticket_id);
    message.extend_from_slice(ticket.object_id.as_bytes());
    message.extend_from_slice(&ticket.offset.to_be_bytes());
    message.extend_from_slice(&ticket.length.to_be_bytes());
    message
}

/// Current wall-clock time for transport-level validity checks. Tests supply
/// their own timestamps to protocol methods; the local listener uses this.
#[must_use]
#[allow(
    clippy::disallowed_methods,
    reason = "the Unix transport supplies wall time to the time-injected protocol"
)]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Production local control listener.
///
/// It has no data socket path: each authorized ticket creates a private
/// socket pair and passes the client end over the authenticated control
/// connection. The peer must already have the per-launch local bearer or OS
/// peer credentials; application identity is still proven by the control
/// handshake.
#[cfg(unix)]
pub struct LocalHandoffServer {
    control: PathBuf,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl LocalHandoffServer {
    /// Binds a user-only control socket and starts accepting paired clients.
    /// No discoverable transfer socket is created.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the control socket cannot be bound.
    pub fn bind(control: PathBuf, service: Arc<Mutex<AccessService>>) -> Result<Self, AccessError> {
        let shutdown = Arc::new(AtomicBool::new(false));
        let listener = bind_listener(&control)?;
        let thread_shutdown = Arc::clone(&shutdown);
        let thread = thread::spawn(move || {
            accept_handoff_control(&listener, &thread_shutdown, service);
        });
        Ok(Self {
            control,
            shutdown,
            thread: Some(thread),
        })
    }

    /// Returns the control socket path.
    #[must_use]
    pub fn control_path(&self) -> &Path {
        self.control.as_path()
    }
}

#[cfg(unix)]
impl core::fmt::Debug for LocalHandoffServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("LocalHandoffServer")
            .field("control", &self.control)
            .finish_non_exhaustive()
    }
}

impl Drop for LocalHandoffServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        drop(UnixStream::connect(&self.control));
        if let Some(handle) = self.thread.take() {
            drop(handle.join());
        }
        drop(fs::remove_file(&self.control));
    }
}

#[cfg(unix)]
fn accept_handoff_control(
    listener: &UnixListener,
    shutdown: &AtomicBool,
    service: Arc<Mutex<AccessService>>,
) {
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&service);
                thread::spawn(move || {
                    let outcome = serve_handoff_control(stream, shared);
                    drop(outcome);
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
}

#[cfg(unix)]
fn serve_handoff_control(
    mut stream: UnixStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    stream
        .set_nonblocking(false)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let hello: ClientHello = read_frame(&mut stream)?;
    let mut connection = ServerConnection::new(service);
    let challenge = connection.challenge(&hello)?;
    write_frame(&mut stream, &challenge)?;
    let proof: ClientProof = read_frame(&mut stream)?;
    let welcome = connection.complete(&hello, &challenge, &proof, unix_now(), 300)?;
    write_frame(&mut stream, &welcome)?;
    while let Ok(request) = read_frame::<Request, _>(&mut stream) {
        let is_read = matches!(request, Request::RequestRead { .. });
        let is_service = matches!(request, Request::OpenService { .. });
        let response = connection
            .request(request, unix_now())
            .unwrap_or_else(|error| Response::Error {
                code: ErrorCode::from(&error),
            });
        write_frame(&mut stream, &response)?;
        if is_read && matches!(response, Response::Ticket { .. }) {
            let (data_for_peer, data_for_server) =
                UnixStream::pair().map_err(|error| AccessError::Invalid(error.to_string()))?;
            let shared = Arc::clone(&connection.service);
            thread::spawn(move || {
                let outcome = serve_data(data_for_server, shared);
                drop(outcome);
            });
            net_access_platform::send_stream(&stream, &data_for_peer)
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            drop(data_for_peer);
        }
        if is_service && matches!(response, Response::ServiceTicket { .. }) {
            let (stream_for_peer, stream_for_server) =
                UnixStream::pair().map_err(|error| AccessError::Invalid(error.to_string()))?;
            let shared = Arc::clone(&connection.service);
            thread::spawn(move || serve_service_stream(stream_for_server, shared));
            net_access_platform::send_stream(&stream, &stream_for_peer)
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            drop(stream_for_peer);
        }
        if matches!(response, Response::Closed) {
            break;
        }
    }
    Ok(())
}

/// Receives the private data stream handed off after a successful ticket
/// response. This blocks until the server sends the descriptor or the control
/// connection closes.
///
/// # Errors
///
/// Returns an I/O error when no descriptor is received.
#[cfg(unix)]
pub fn receive_handoff(control: &UnixStream) -> Result<UnixStream, AccessError> {
    net_access_platform::receive_stream(control)
        .map_err(|error| AccessError::Invalid(error.to_string()))
}
