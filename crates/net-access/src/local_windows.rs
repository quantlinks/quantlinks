// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Windows local control and per-transfer named-pipe handoff. Each transfer
//! creates a unique user-scoped named pipe with a SYSTEM+owner DACL and a
//! one-time connection token delivered over the authenticated control pipe.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use net_access_platform::{
    WindowsPipeListener, WindowsPipeStream, connect_control, control_pipe_name,
};
use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::key::{KeyPair, SignatureBytes, verify_signature};
use crate::protocol::{
    AccessService, ClientHello, ClientProof, ErrorCode, Request, Response, ServerConnection,
    read_frame, write_frame,
};
use crate::stream::{
    ServiceTicket, StreamChallenge, StreamFrame, StreamHandshakeResult, StreamProof,
};

const DATA_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.data-proof.v1\0";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataChallenge {
    nonce: [u8; 24],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataProof {
    ticket: crate::transfer::TransferTicket,
    signature: SignatureBytes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataReady {
    length: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowsDataHandoff {
    pipe: String,
    token: [u8; 32],
}

/// Windows local control server with no fixed data pipe name.
pub struct LocalHandoffServer {
    control: PathBuf,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl core::fmt::Debug for LocalHandoffServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("LocalHandoffServer")
            .field("control", &self.control)
            .finish_non_exhaustive()
    }
}

impl LocalHandoffServer {
    /// Binds the user-scoped control named pipe and accepts paired clients.
    ///
    /// # Errors
    ///
    /// Returns bind or I/O failure.
    pub fn bind(control: PathBuf, service: Arc<Mutex<AccessService>>) -> Result<Self, AccessError> {
        let name = control_pipe_name(&control);
        let listener = WindowsPipeListener::bind(&name)
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let thread_shutdown = Arc::clone(&shutdown);
        let thread = thread::spawn(move || {
            while !thread_shutdown.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok(stream) => {
                        if thread_shutdown.load(Ordering::Relaxed) {
                            break;
                        }
                        let shared = Arc::clone(&service);
                        thread::spawn(move || {
                            drop(serve_control(stream, shared));
                        });
                    }
                    Err(_) => break,
                }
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

/// Connects to the user-scoped Windows control pipe.
///
/// # Errors
///
/// Returns an I/O error when the pipe is unavailable.
pub fn connect(control: &Path) -> Result<WindowsPipeStream, AccessError> {
    connect_control(control).map_err(|error| AccessError::Invalid(error.to_string()))
}

fn serve_control(
    mut stream: WindowsPipeStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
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
                code: crate::ErrorCode::from(&error),
            });
        write_frame(&mut stream, &response)?;
        if is_read && matches!(response, Response::Ticket { .. }) {
            let random = net_crypto::random_array::<16>()?;
            let pipe = format!(
                "quantlinks-access-data-{}",
                crate::key::hex_bytes_for_platform(&random)
            );
            let token = net_crypto::random_array::<32>()?;
            let listener = WindowsPipeListener::bind(&pipe)
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            let shared = Arc::clone(&connection.service);
            thread::spawn(move || {
                if let Ok(data) = listener.accept() {
                    drop(serve_data(data, token, shared));
                }
            });
            write_frame(&mut stream, &WindowsDataHandoff { pipe, token })?;
        }
        if matches!(response, Response::Closed) {
            break;
        }
    }
    Ok(())
}

fn serve_data(
    mut stream: WindowsPipeStream,
    expected_token: [u8; 32],
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let token: [u8; 32] = read_frame(&mut stream)?;
    let mut difference = 0_u8;
    for (left, right) in token.iter().zip(expected_token.iter()) {
        difference |= left ^ right;
    }
    if difference != 0 {
        return Err(AccessError::Authentication);
    }
    let challenge = DataChallenge {
        nonce: net_crypto::random_array::<24>()?,
    };
    write_frame(&mut stream, &challenge)?;
    let proof: DataProof = read_frame(&mut stream)?;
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
        &mut stream,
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

/// Opens the unique per-transfer named pipe named by the server's handoff and
/// presents the one-time token before the data challenge.
///
/// # Errors
///
/// Returns handoff, connect, or I/O failure.
pub fn receive_handoff(control: &mut WindowsPipeStream) -> Result<WindowsPipeStream, AccessError> {
    let handoff: WindowsDataHandoff = read_frame(control)?;
    let mut data = WindowsPipeStream::connect(&handoff.pipe)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    write_frame(&mut data, &handoff.token)?;
    Ok(data)
}

/// Downloads one authorized range over a handed-off Windows data pipe.
///
/// # Errors
///
/// Returns authentication, transport, or range failure.
pub fn download_range_stream(
    mut stream: WindowsPipeStream,
    ticket: &crate::transfer::TransferTicket,
    application: &KeyPair,
) -> Result<Vec<u8>, AccessError> {
    let challenge: DataChallenge = read_frame(&mut stream)?;
    let signature = application.sign(&proof_message(&challenge, ticket))?;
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
    let mut message = Vec::from(DATA_PROOF_DOMAIN);
    message.extend_from_slice(&challenge.nonce);
    message.extend_from_slice(&ticket.ticket_id);
    message.extend_from_slice(ticket.object_id.as_bytes());
    message.extend_from_slice(&ticket.offset.to_be_bytes());
    message.extend_from_slice(&ticket.length.to_be_bytes());
    message
}

/// Current wall-clock second for transport validity checks.
#[must_use]
#[allow(
    clippy::disallowed_methods,
    reason = "the Windows transport supplies wall time to the time-injected protocol"
)]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
