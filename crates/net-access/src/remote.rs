// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Mutually authenticated remote QUIC control, data, and pairing carriers.
//!
//! TLS is pinned to a specific certificate; the owner/service keys and
//! transport exporter are bound into the application handshake. Zero-RTT is
//! never accepted for authority establishment.

use core::net::SocketAddr;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use noq::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use noq::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use noq::rustls::{RootCertStore, version};
use noq::{Connection, Endpoint, RecvStream, SendStream};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

use crate::error::AccessError;
use crate::grant::Grant;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::owner::{PairingClientRequest, PairingClientResponse};
use crate::pairing::{PairingInvitation, PairingRequest, PendingPairing};
use crate::protocol::{
    AccessService, ClientHello, ClientProof, Handshake, MAX_CONTROL_FRAME, PROTOCOL_VERSION,
    Request, Response, ServerChallenge, Welcome,
};
use crate::stream::{
    RelayJoin, ServiceStreamMode, ServiceTicket, StreamChallenge, StreamFrame,
    StreamHandshakeResult, StreamProof,
};
use crate::transfer::TransferTicket;

/// ALPN for remote control sessions.
pub const ALPN_CONTROL: &[u8] = b"quantlinks/access-control/1";
/// ALPN for remote ranged object data sessions.
pub const ALPN_DATA: &[u8] = b"quantlinks/access-data/1";
/// ALPN for admission-controlled remote pairing.
pub const ALPN_PAIRING: &[u8] = b"quantlinks/access-pairing/1";
/// TLS exporter label used for connection binding.
pub const EXPORTER_LABEL: &[u8] = b"EXPORTER-quantlinks-access-v1";
/// TLS exporter context.
pub const EXPORTER_CONTEXT: &[u8] = b"quantlinks.integration.v1";
/// Maximum concurrent remote connections.
pub const MAX_REMOTE_CONNECTIONS: usize = 128;
/// Maximum concurrent remote connections from one address.
pub const MAX_REMOTE_CONNECTIONS_PER_ADDRESS: usize = 16;
const DATA_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.remote-data-proof.v1\0";
const TLS_SERVER_NAME: &str = "quantlinks-access";

/// Pins a remote certificate and exposes only the invitation's certificate.
fn tls_fingerprint(certificate_der: &[u8]) -> Result<[u8; 32], AccessError> {
    let digest = net_crypto::hash::sha384(certificate_der)?;
    let mut fingerprint = [0_u8; 32];
    fingerprint.copy_from_slice(&digest[..32]);
    Ok(fingerprint)
}

fn provider() -> Result<Arc<noq::rustls::crypto::CryptoProvider>, AccessError> {
    Ok(Arc::new(net_crypto::tls::crypto_provider()?))
}

fn client_config(certificate_der: &[u8], alpn: &[u8]) -> Result<noq::ClientConfig, AccessError> {
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(certificate_der.to_vec()))
        .map_err(|error| AccessError::Invalid(format!("certificate rejected: {error}")))?;
    let mut tls = noq::rustls::ClientConfig::builder_with_provider(provider()?)
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|error| AccessError::Invalid(error.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![alpn.to_vec()];
    let quic =
        QuicClientConfig::try_from(tls).map_err(|error| AccessError::Invalid(error.to_string()))?;
    let mut config = noq::ClientConfig::new(Arc::new(quic));
    config.transport_config(Arc::new(secure_transport()?));
    Ok(config)
}

fn server_config(
    certificate_der: &[u8],
    private_key_der: &[u8],
    alpn: &[&[u8]],
) -> Result<noq::ServerConfig, AccessError> {
    let mut tls = noq::rustls::ServerConfig::builder_with_provider(provider()?)
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|error| AccessError::Invalid(error.to_string()))?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(certificate_der.to_vec())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(private_key_der.to_vec())),
        )
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    tls.alpn_protocols = alpn.iter().map(|value| (*value).to_vec()).collect();
    tls.max_early_data_size = 0;
    let quic =
        QuicServerConfig::try_from(tls).map_err(|error| AccessError::Invalid(error.to_string()))?;
    let mut config = noq::ServerConfig::with_crypto(Arc::new(quic));
    config.transport_config(Arc::new(secure_transport()?));
    Ok(config)
}

fn secure_transport() -> Result<noq::TransportConfig, AccessError> {
    let mut config = noq::TransportConfig::default();
    config.max_concurrent_bidi_streams(64_u32.into());
    config.max_concurrent_uni_streams(0_u32.into());
    config.max_idle_timeout(Some(
        core::time::Duration::from_secs(30)
            .try_into()
            .map_err(|_| AccessError::Invalid("idle timeout is invalid".into()))?,
    ));
    Ok(config)
}

async fn write_async_frame<T: Serialize + Sync>(
    send: &mut SendStream,
    value: &T,
) -> Result<(), AccessError> {
    let encoded = serde_json::to_vec(value)?;
    if encoded.is_empty() || encoded.len() > MAX_CONTROL_FRAME {
        return Err(AccessError::Invalid("remote frame exceeds limit".into()));
    }
    let length = u32::try_from(encoded.len())
        .map_err(|_| AccessError::Invalid("remote frame exceeds limit".into()))?;
    send.write_all(&length.to_be_bytes())
        .await
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    send.write_all(&encoded)
        .await
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    Ok(())
}

async fn read_async_frame<T: DeserializeOwned>(recv: &mut RecvStream) -> Result<T, AccessError> {
    let mut length_bytes = [0_u8; 4];
    recv.read_exact(&mut length_bytes)
        .await
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let length = usize::try_from(u32::from_be_bytes(length_bytes))
        .map_err(|_| AccessError::Invalid("remote frame length invalid".into()))?;
    if length == 0 || length > MAX_CONTROL_FRAME {
        return Err(AccessError::Invalid("remote frame exceeds limit".into()));
    }
    let mut encoded = vec![0_u8; length];
    recv.read_exact(&mut encoded)
        .await
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    Ok(serde_json::from_slice(&encoded)?)
}

fn negotiated_alpn(connection: &Connection) -> Option<Vec<u8>> {
    let data = connection.handshake_data()?;
    let handshake = data.downcast::<noq::crypto::rustls::HandshakeData>().ok()?;
    handshake.protocol
}

fn exporter(connection: &Connection) -> Result<[u8; 48], AccessError> {
    let mut output = [0_u8; 48];
    connection
        .export_keying_material(&mut output, EXPORTER_LABEL, EXPORTER_CONTEXT)
        .map_err(|_| AccessError::Crypto("remote exporter unavailable".into()))?;
    Ok(output)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum DataMode {
    #[default]
    Object,
    Service,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataHello {
    version: u16,
    #[serde(default)]
    mode: DataMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataChallenge {
    nonce: [u8; 24],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DataProof {
    ticket: TransferTicket,
    signature: SignatureBytes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[allow(
    variant_size_differences,
    clippy::large_enum_variant,
    reason = "data response has one ready length field and one compact error category"
)]
enum DataResponse {
    Ready { length: u64 },
    Error { code: crate::ErrorCode },
}

fn data_error(code: crate::ErrorCode) -> AccessError {
    match code {
        crate::ErrorCode::Authentication => AccessError::Authentication,
        crate::ErrorCode::Expired => AccessError::Expired,
        crate::ErrorCode::Revoked => AccessError::Revoked,
        crate::ErrorCode::Denied => AccessError::Denied,
        crate::ErrorCode::BindingMismatch => AccessError::BindingMismatch,
        crate::ErrorCode::Invalid => AccessError::Invalid("data request rejected".into()),
        crate::ErrorCode::Conflict => AccessError::Conflict,
        crate::ErrorCode::ApprovalRequired => AccessError::ApprovalRequired,
        crate::ErrorCode::Internal => AccessError::Crypto("remote data failure".into()),
    }
}

fn data_proof_message(challenge: &DataChallenge, ticket: &TransferTicket) -> Vec<u8> {
    let mut message = Vec::from(DATA_PROOF_DOMAIN);
    message.extend_from_slice(&challenge.nonce);
    message.extend_from_slice(&ticket.ticket_id);
    message.extend_from_slice(ticket.object_id.as_bytes());
    message.extend_from_slice(&ticket.offset.to_be_bytes());
    message.extend_from_slice(&ticket.length.to_be_bytes());
    message
}

async fn serve_data_stream(
    mut send: SendStream,
    mut recv: RecvStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let hello: DataHello = read_async_frame(&mut recv).await?;
    if hello.version != 1 {
        return Err(AccessError::Invalid("unsupported data version".into()));
    }
    match hello.mode {
        DataMode::Object => {
            let result = serve_object_data(&mut send, &mut recv, service).await;
            drop(send.finish());
            result
        }
        DataMode::Service => serve_service_data(send, recv, service).await,
    }
}

async fn serve_service_data(
    mut send: SendStream,
    mut recv: RecvStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let challenge = StreamChallenge::generate()?;
    write_async_frame(&mut send, &challenge).await?;
    let proof: StreamProof = read_async_frame(&mut recv).await?;
    let verified = proof.verify(&challenge).and_then(|()| {
        service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .consume_stream_ticket(&proof.ticket, unix_now())
    });
    let verified = match verified {
        Ok(verified) => {
            write_async_frame(&mut send, &StreamHandshakeResult::Accepted).await?;
            verified
        }
        Err(error) => {
            write_async_frame(
                &mut send,
                &StreamHandshakeResult::Rejected {
                    code: crate::ErrorCode::from(&error),
                },
            )
            .await?;
            return Err(error);
        }
    };
    let mode = service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .service_mode(&verified.service_id)
        .unwrap_or(ServiceStreamMode::Echo);
    if mode == ServiceStreamMode::Relay {
        return serve_relay_remote(send, recv, service, verified).await;
    }
    loop {
        let frame: StreamFrame = read_async_frame(&mut recv).await?;
        let close = matches!(frame, StreamFrame::Close);
        let echoed = {
            let locked = service
                .lock()
                .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
            locked.echo_stream_frame(&verified, frame, unix_now())?
        };
        write_async_frame(&mut send, &echoed).await?;
        if close {
            break;
        }
    }
    drop(send.finish());
    Ok(())
}

async fn serve_relay_remote(
    mut send: SendStream,
    mut recv: RecvStream,
    service: Arc<Mutex<AccessService>>,
    verified: crate::stream::VerifiedServiceTicket,
) -> Result<(), AccessError> {
    let (own_tx, own_rx) = tokio::sync::mpsc::channel(32);
    let waiter = own_tx.clone();
    let join = service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .join_relay(&verified.service_id, own_tx, own_rx)?;
    let (mut incoming, outgoing) = match join {
        RelayJoin::Waiting(mut waiting) => {
            let paired =
                tokio::time::timeout(core::time::Duration::from_secs(15), waiting.pair.recv())
                    .await
                    .ok()
                    .flatten();
            let Some(outgoing) = paired else {
                if let Ok(mut locked) = service.lock() {
                    locked.cancel_relay(&verified.service_id, &waiter);
                }
                return Err(AccessError::Expired);
            };
            (waiting.incoming, outgoing)
        }
        RelayJoin::Paired(paired) => (paired.incoming, paired.outgoing),
    };
    drop(waiter);
    let writer_service = Arc::clone(&service);
    let writer_ticket = verified.clone();
    let mut writer = tokio::spawn(async move {
        while let Some(frame) = incoming.recv().await {
            if relay_authorized(&writer_service, &writer_ticket).is_err()
                || write_async_frame(&mut send, &frame).await.is_err()
                || matches!(frame, StreamFrame::Close)
            {
                break;
            }
        }
        drop(send.finish());
    });
    let (outcome, writer_done) = {
        let reader = async {
            loop {
                let frame: StreamFrame = read_async_frame(&mut recv).await?;
                let close = matches!(frame, StreamFrame::Close);
                frame.validate()?;
                relay_authorized(&service, &verified)?;
                outgoing
                    .send(frame)
                    .await
                    .map_err(|_| AccessError::Denied)?;
                if close {
                    return Ok(());
                }
            }
        };
        let mut watchdog = tokio::time::interval(core::time::Duration::from_millis(250));
        let mut reader = core::pin::pin!(reader);
        loop {
            tokio::select! {
                outcome = &mut reader => break (outcome, false),
                _joined = &mut writer => break (Ok(()), true),
                _tick = watchdog.tick() => {
                    if let Err(error) = relay_authorized(&service, &verified) {
                        break (Err(error), false);
                    }
                }
            }
        }
    };
    drop(outgoing);
    drop(recv.stop(noq::VarInt::from_u32(0)));
    if !writer_done {
        let drained = outcome.is_ok()
            && tokio::time::timeout(core::time::Duration::from_secs(2), &mut writer)
                .await
                .is_ok();
        if !drained {
            writer.abort();
        }
    }
    outcome
}

fn relay_authorized(
    service: &Mutex<AccessService>,
    verified: &crate::stream::VerifiedServiceTicket,
) -> Result<(), AccessError> {
    service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
        .authorize_stream(verified, unix_now())
}

async fn serve_object_data(
    send: &mut SendStream,
    recv: &mut RecvStream,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let challenge = DataChallenge {
        nonce: net_crypto::random_array::<24>()?,
    };
    write_async_frame(send, &challenge).await?;
    let proof: DataProof = read_async_frame(recv).await?;
    verify_signature(
        &proof.ticket.subject,
        &data_proof_message(&challenge, &proof.ticket),
        &proof.signature,
    )?;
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
    write_async_frame(
        send,
        &DataResponse::Ready {
            length: verified.length,
        },
    )
    .await?;
    send.write_all(range)
        .await
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    Ok(())
}

async fn serve_control_stream(
    mut send: SendStream,
    mut recv: RecvStream,
    connection: &Connection,
    service: Arc<Mutex<AccessService>>,
) -> Result<(), AccessError> {
    let exporter = exporter(connection)?;
    let hello: ClientHello = read_async_frame(&mut recv).await?;
    if hello.version != PROTOCOL_VERSION {
        return Err(AccessError::Invalid("unsupported protocol version".into()));
    }
    let mut server = crate::ServerConnection::new(service);
    let challenge = server.challenge(&hello)?;
    write_async_frame(&mut send, &challenge).await?;
    let proof: ClientProof = read_async_frame(&mut recv).await?;
    let welcome =
        server.complete_with_exporter(&hello, &challenge, &proof, unix_now(), 300, &exporter)?;
    write_async_frame(&mut send, &welcome).await?;
    loop {
        let Ok(request) = read_async_frame::<Request>(&mut recv).await else {
            break;
        };
        let response =
            server
                .request(request, unix_now())
                .unwrap_or_else(|error| Response::Error {
                    code: crate::ErrorCode::from(&error),
                });
        write_async_frame(&mut send, &response).await?;
        if matches!(response, Response::Closed) {
            break;
        }
    }
    drop(send.finish());
    Ok(())
}

/// Server-side handler for remote pairing admission and polling.
pub trait RemotePairingHandler: Send + Sync {
    /// Verifies and consumes a registered invitation, then submits the client
    /// request for owner review.
    ///
    /// # Errors
    ///
    /// Returns invitation, replay, capacity, or randomness failure.
    fn submit_remote_pairing(
        &self,
        invitation: &PairingInvitation,
        secret: &[u8; 32],
        request: &PairingRequest,
    ) -> Result<PendingPairing, AccessError>;

    /// Returns an approved grant, or `None` while the request is still pending.
    ///
    /// # Errors
    ///
    /// Returns unknown request or state failure.
    fn poll_remote_pairing(&self, id: &[u8; 24]) -> Result<Option<Grant>, AccessError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemotePairingHello {
    invitation: PairingInvitation,
    secret: [u8; 32],
    request: PairingRequest,
}

async fn serve_pairing_stream(
    mut send: SendStream,
    mut recv: RecvStream,
    handler: Arc<dyn RemotePairingHandler>,
) -> Result<(), AccessError> {
    let hello: RemotePairingHello = read_async_frame(&mut recv).await?;
    let pending =
        match handler.submit_remote_pairing(&hello.invitation, &hello.secret, &hello.request) {
            Ok(pending) => pending,
            Err(error) => {
                write_async_frame(&mut send, &PairingClientResponse::from(&error)).await?;
                return Ok(());
            }
        };
    write_async_frame(
        &mut send,
        &PairingClientResponse::Pending {
            pending: pending.clone(),
        },
    )
    .await?;
    loop {
        let Ok(request) = read_async_frame::<PairingClientRequest>(&mut recv).await else {
            break;
        };
        let response = match request {
            PairingClientRequest::Poll { id } if id == pending.id => {
                match handler.poll_remote_pairing(&id) {
                    Ok(Some(grant)) => PairingClientResponse::Approved { grant },
                    Ok(None) => PairingClientResponse::Pending {
                        pending: pending.clone(),
                    },
                    Err(error) => PairingClientResponse::from(&error),
                }
            }
            PairingClientRequest::Poll { .. } => PairingClientResponse::Notice {
                code: crate::ErrorCode::Invalid,
            },
            PairingClientRequest::Begin { .. } | PairingClientRequest::Cancel { .. } => {
                PairingClientResponse::Notice {
                    code: crate::ErrorCode::Invalid,
                }
            }
        };
        write_async_frame(&mut send, &response).await?;
        if let PairingClientResponse::Notice { .. } = response {
            break;
        }
    }
    drop(send.finish());
    Ok(())
}

/// Running remote QUIC listener. Dropping it stops accepting new connections.
pub struct RemoteAccessServer {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
    local_addr: SocketAddr,
}

impl core::fmt::Debug for RemoteAccessServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemoteAccessServer")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

struct Admission {
    total: AtomicUsize,
    per_address: Mutex<HashMap<SocketAddr, usize>>,
}

impl Admission {
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the total connection counter must be decremented while the per-address guard is still held"
    )]
    fn admit(self: &Arc<Self>, address: SocketAddr) -> bool {
        if self.total.fetch_add(1, Ordering::Relaxed) >= MAX_REMOTE_CONNECTIONS {
            self.total.fetch_sub(1, Ordering::Relaxed);
            return false;
        }
        let Ok(mut map) = self.per_address.lock() else {
            self.total.fetch_sub(1, Ordering::Relaxed);
            return false;
        };
        let counter = map.entry(address).or_insert(0);
        if *counter >= MAX_REMOTE_CONNECTIONS_PER_ADDRESS {
            self.total.fetch_sub(1, Ordering::Relaxed);
            return false;
        }
        *counter = counter.saturating_add(1);
        true
    }

    fn release(&self, address: SocketAddr) {
        self.total.fetch_sub(1, Ordering::Relaxed);
        if let Ok(mut map) = self.per_address.lock()
            && let Some(counter) = map.get_mut(&address)
        {
            *counter = counter.saturating_sub(1);
            if *counter == 0 {
                map.remove(&address);
            }
        }
    }
}

impl RemoteAccessServer {
    /// Binds a remote listener on an explicit address. The caller must have
    /// enabled this through owner action; this function itself does not alter
    /// persisted listener policy.
    ///
    /// # Errors
    ///
    /// Returns address, TLS, runtime, or bind failure.
    pub fn bind(
        listen: SocketAddr,
        certificate_der: Vec<u8>,
        private_key_der: Vec<u8>,
        service: Arc<Mutex<AccessService>>,
        pairing: Arc<dyn RemotePairingHandler>,
    ) -> Result<Self, AccessError> {
        let server_config = server_config(
            &certificate_der,
            &private_key_der,
            &[ALPN_CONTROL, ALPN_DATA, ALPN_PAIRING],
        )?;
        let (address_sender, address_receiver) = std::sync::mpsc::sync_channel(1);
        let (shutdown_sender, shutdown_receiver) = tokio::sync::oneshot::channel();
        let thread = thread::Builder::new()
            .name(String::from("ql-access-remote"))
            .spawn(move || {
                let Ok(runtime) = Runtime::new() else {
                    return;
                };
                runtime.block_on(async move {
                    let Ok(endpoint) = Endpoint::server(server_config, listen) else {
                        let _address_result = address_sender.send(Err(()));
                        return;
                    };
                    let local = endpoint
                        .local_addr()
                        .unwrap_or(listen);
                    let _address_result = address_sender.send(Ok(local));
                    let admission = Arc::new(Admission {
                        total: AtomicUsize::new(0),
                        per_address: Mutex::new(HashMap::new()),
                    });
                    tokio::pin!(shutdown_receiver);
                    loop {
                        tokio::select! {
                            _ = &mut shutdown_receiver => break,
                            incoming = endpoint.accept() => {
                                let Some(incoming) = incoming else { break; };
                                let remote = incoming.remote_address();
                                if !admission.admit(remote) {
                                    incoming.refuse();
                                    continue;
                                }
                                let endpoint = endpoint.clone();
                                let service = Arc::clone(&service);
                                let pairing = Arc::clone(&pairing);
                                let admission = Arc::clone(&admission);
                                tokio::spawn(async move {
                                    let Ok(connection) = tokio::time::timeout(
                                        core::time::Duration::from_secs(5),
                                        incoming,
                                    ).await else {
                                        admission.release(remote);
                                        return;
                                    };
                                    let Ok(connection) = connection else {
                                        admission.release(remote);
                                        return;
                                    };
                                    if let Some(alpn) = negotiated_alpn(&connection) {
                                        if alpn == ALPN_CONTROL {
                                            if let Ok((send, recv)) = connection.accept_bi().await {
                                                drop(serve_control_stream(send, recv, &connection, service).await);
                                            }
                                            connection.close(1_u32.into(), b"closed");
                                        } else if alpn == ALPN_DATA {
                                            if let Ok((send, recv)) = connection.accept_bi().await
                                                && serve_data_stream(send, recv, service).await.is_ok()
                                            {
                                                drop(tokio::time::timeout(
                                                    core::time::Duration::from_secs(1),
                                                    connection.closed(),
                                                ).await);
                                            }
                                            connection.close(1_u32.into(), b"closed");
                                        } else if alpn == ALPN_PAIRING {
                                            if let Ok((send, recv)) = connection.accept_bi().await {
                                                drop(serve_pairing_stream(send, recv, pairing).await);
                                            }
                                            connection.close(1_u32.into(), b"closed");
                                        }
                                    }
                                    drop(endpoint);
                                    admission.release(remote);
                                });
                            }
                        }
                    }
                    endpoint.close(0_u32.into(), b"shutdown");
                });
            })
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        let local_addr = address_receiver
            .recv()
            .map_err(|_| AccessError::Invalid("remote listener failed to start".into()))?
            .map_err(|()| AccessError::Invalid("remote listener could not bind".into()))?;
        Ok(Self {
            shutdown: Some(shutdown_sender),
            thread: Some(thread),
            local_addr,
        })
    }

    /// Returns the bound listen address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops the listener and waits for its accept loop to exit.
    pub fn stop(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _shutdown_result = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

impl Drop for RemoteAccessServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _shutdown_result = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

/// Client-side remote control connection. It owns a private Tokio runtime so
/// callers such as the native binding can use a blocking typed interface.
pub struct RemoteControlClient {
    endpoint: Endpoint,
    _connection: Connection,
    send: SendStream,
    recv: RecvStream,
    address: SocketAddr,
    server_name: String,
    certificate_der: Vec<u8>,
    runtime: Option<Arc<Runtime>>,
}

impl core::fmt::Debug for RemoteControlClient {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemoteControlClient")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl RemoteControlClient {
    /// Connects using a pinned certificate, verifies the owner-signed grant's
    /// service key, binds the proof to the QUIC exporter, and completes the
    /// application handshake. No zero-RTT or trust-on-first-use is used.
    ///
    /// # Errors
    ///
    /// Returns TLS, handshake, exporter, grant, or authentication failure.
    pub fn connect(
        address: SocketAddr,
        server_name: &str,
        certificate_der: &[u8],
        grant: &Grant,
        application: &KeyPair,
    ) -> Result<Self, AccessError> {
        let runtime = Runtime::new().map_err(|error| AccessError::Invalid(error.to_string()))?;
        let config = client_config(certificate_der, ALPN_CONTROL)?;
        let owner = grant.body.issuer.clone();
        let server = match &grant.body.server {
            Some(server) => server.clone(),
            None => owner.clone(),
        };
        let grant_id = grant.id()?;
        let (endpoint, connection, send, recv) = runtime.block_on(async {
            tokio::time::timeout(core::time::Duration::from_secs(5), async {
                let endpoint = Endpoint::client(
                    "0.0.0.0:0"
                        .parse()
                        .map_err(|_| AccessError::Invalid("client bind address invalid".into()))?,
                )
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
                endpoint.set_default_client_config(config);
                let connection = endpoint
                    .connect(address, server_name)
                    .map_err(|error| AccessError::Invalid(error.to_string()))?
                    .await
                    .map_err(|_| AccessError::Authentication)?;
                let exporter = exporter(&connection)?;
                let (mut send, mut recv) = connection
                    .open_bi()
                    .await
                    .map_err(|error| AccessError::Invalid(error.to_string()))?;
                let handshake = Handshake::new(grant_id, &application.public_key())?;
                write_async_frame(&mut send, handshake.hello()).await?;
                let challenge: ServerChallenge = read_async_frame(&mut recv).await?;
                let proof = handshake.answer_for_service_with_exporter(
                    &owner,
                    &server,
                    &challenge,
                    application,
                    Some(&exporter),
                )?;
                write_async_frame(&mut send, &proof).await?;
                let _welcome: Welcome = read_async_frame(&mut recv).await?;
                Ok::<_, AccessError>((endpoint, connection, send, recv))
            })
            .await
            .map_err(|_| AccessError::Authentication)?
        })?;
        Ok(Self {
            runtime: Some(Arc::new(runtime)),
            endpoint,
            _connection: connection,
            send,
            recv,
            address,
            server_name: server_name.to_owned(),
            certificate_der: certificate_der.to_vec(),
        })
    }

    /// Sends one authenticated control request and waits for its response.
    ///
    /// # Errors
    ///
    /// Returns transport, authorization, conflict, or protocol failure.
    pub fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        let Some(runtime) = self.runtime.as_ref() else {
            return Err(AccessError::Authentication);
        };
        runtime.block_on(async {
            write_async_frame(&mut self.send, &request).await?;
            read_async_frame::<Response>(&mut self.recv).await
        })
    }

    /// Opens a separate QUIC data connection and authenticates one ranged
    /// ticket with the application key.
    ///
    /// # Errors
    ///
    /// Returns transport, proof, ticket, replay, revocation, or range failure.
    pub fn download_range(
        &mut self,
        ticket: &TransferTicket,
        application: &KeyPair,
    ) -> Result<Vec<u8>, AccessError> {
        let config = client_config(&self.certificate_der, ALPN_DATA)?;
        let address = self.address;
        let server_name = self.server_name.clone();
        let Some(runtime) = self.runtime.as_ref() else {
            return Err(AccessError::Authentication);
        };
        runtime.block_on(async {
            let endpoint = Endpoint::client(
                "0.0.0.0:0"
                    .parse()
                    .map_err(|_| AccessError::Invalid("client bind address invalid".into()))?,
            )
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
            endpoint.set_default_client_config(config);
            let connection = endpoint
                .connect(address, server_name.as_str())
                .map_err(|error| AccessError::Invalid(error.to_string()))?
                .await
                .map_err(|_| AccessError::Authentication)?;
            let (mut send, mut recv) = connection
                .open_bi()
                .await
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            write_async_frame(
                &mut send,
                &DataHello {
                    version: 1,
                    mode: DataMode::Object,
                },
            )
            .await?;
            let challenge: DataChallenge = read_async_frame(&mut recv).await?;
            let signature = application.sign(&data_proof_message(&challenge, ticket))?;
            write_async_frame(
                &mut send,
                &DataProof {
                    ticket: ticket.clone(),
                    signature,
                },
            )
            .await?;
            let response: DataResponse = tokio::time::timeout(
                core::time::Duration::from_secs(3),
                read_async_frame(&mut recv),
            )
            .await
            .map_err(|_| AccessError::Expired)??;
            let length = match response {
                DataResponse::Ready { length } => {
                    if length != ticket.length {
                        return Err(AccessError::Invalid("server range length mismatch".into()));
                    }
                    length
                }
                DataResponse::Error { code } => return Err(data_error(code)),
            };
            let length = usize::try_from(length)
                .map_err(|_| AccessError::Invalid("length is not representable".into()))?;
            let mut bytes = vec![0_u8; length];
            recv.read_exact(&mut bytes)
                .await
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            drop(endpoint);
            drop(connection);
            Ok(bytes)
        })
    }

    /// Returns the connected remote address.
    #[must_use]
    pub const fn peer_address(&self) -> SocketAddr {
        self.address
    }

    /// Returns whether the connection exists (it is never moved into 0-RTT).
    #[must_use]
    pub fn endpoint_address(&self) -> Option<SocketAddr> {
        self.endpoint.local_addr().ok()
    }
}

impl RemoteControlClient {
    /// Opens a separate QUIC data connection for an interactive service stream
    /// and authenticates its one-use ticket with the application key.
    ///
    /// # Errors
    ///
    /// Returns TLS, proof, ticket, revocation, or handshake failure.
    pub fn open_service_stream(
        &mut self,
        ticket: &ServiceTicket,
        application: &KeyPair,
    ) -> Result<RemoteServiceStream, AccessError> {
        let config = client_config(&self.certificate_der, ALPN_DATA)?;
        let address = self.address;
        let server_name = self.server_name.clone();
        let Some(runtime) = self.runtime.as_ref().map(Arc::clone) else {
            return Err(AccessError::Authentication);
        };
        let (endpoint, connection, send, recv) = runtime.block_on(async {
            let endpoint = Endpoint::client(
                "0.0.0.0:0"
                    .parse()
                    .map_err(|_| AccessError::Invalid("client bind address invalid".into()))?,
            )
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
            endpoint.set_default_client_config(config);
            let connection = endpoint
                .connect(address, server_name.as_str())
                .map_err(|error| AccessError::Invalid(error.to_string()))?
                .await
                .map_err(|_| AccessError::Authentication)?;
            let (mut send, mut recv) = connection
                .open_bi()
                .await
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            write_async_frame(
                &mut send,
                &DataHello {
                    version: 1,
                    mode: DataMode::Service,
                },
            )
            .await?;
            let challenge: StreamChallenge = read_async_frame(&mut recv).await?;
            let proof = StreamProof::create(application, &challenge, ticket)?;
            write_async_frame(&mut send, &proof).await?;
            match read_async_frame::<StreamHandshakeResult>(&mut recv).await? {
                StreamHandshakeResult::Accepted => {
                    Ok::<_, AccessError>((endpoint, connection, send, recv))
                }
                StreamHandshakeResult::Rejected { .. } => Err(AccessError::Denied),
            }
        })?;
        Ok(RemoteServiceStream {
            runtime,
            _endpoint: endpoint,
            _connection: connection,
            send,
            recv,
        })
    }
}

/// Authenticated remote interactive service stream over one QUIC connection.
pub struct RemoteServiceStream {
    runtime: Arc<Runtime>,
    _endpoint: Endpoint,
    _connection: Connection,
    send: SendStream,
    recv: RecvStream,
}

impl core::fmt::Debug for RemoteServiceStream {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("RemoteServiceStream")
    }
}

impl RemoteServiceStream {
    /// Sends one opaque bounded frame.
    ///
    /// # Errors
    ///
    /// Returns validation or transport failure.
    pub fn send(&mut self, data: Vec<u8>) -> Result<(), AccessError> {
        let frame = StreamFrame::Data { data };
        frame.validate()?;
        self.runtime
            .block_on(write_async_frame(&mut self.send, &frame))
    }

    /// Receives one frame, returning `None` after orderly close.
    ///
    /// # Errors
    ///
    /// Returns transport or frame validation failure.
    pub fn recv(&mut self) -> Result<Option<Vec<u8>>, AccessError> {
        match self
            .runtime
            .block_on(read_async_frame::<StreamFrame>(&mut self.recv))?
        {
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
        self.runtime
            .block_on(write_async_frame(&mut self.send, &StreamFrame::Close))
    }
}

impl Drop for RemoteControlClient {
    fn drop(&mut self) {
        self._connection.close(0_u32.into(), b"done");
        if let Some(runtime) = self.runtime.take()
            && let Ok(runtime) = Arc::try_unwrap(runtime)
        {
            runtime.shutdown_timeout(core::time::Duration::from_millis(100));
        }
    }
}

/// Client-side remote pairing session. The client pins the invitation's owner
/// and service key and the exact TLS certificate before submitting anything.
pub struct RemotePairingClient {
    _endpoint: Endpoint,
    _connection: Connection,
    send: SendStream,
    recv: RecvStream,
    id: [u8; 24],
    pending: PendingPairing,
    expected_service: PublicKey,
    runtime: Option<Arc<Runtime>>,
}

impl core::fmt::Debug for RemotePairingClient {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemotePairingClient")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl RemotePairingClient {
    /// Connects to a remote node using an owner-issued invitation, verifies
    /// its signature, pinned service key, certificate fingerprint, and
    /// expiry, then submits the pairing request.
    ///
    /// # Errors
    ///
    /// Returns invitation, pinning, TLS, transport, or pairing failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "remote pairing explicitly names address, server name, certificate, invitation, and request"
    )]
    pub fn begin(
        address: SocketAddr,
        server_name: &str,
        certificate_der: &[u8],
        invitation: &PairingInvitation,
        request: PairingRequest,
        now: u64,
    ) -> Result<Self, AccessError> {
        let owner = &invitation.server;
        invitation.verify(owner, now)?;
        let service = invitation
            .service
            .clone()
            .ok_or_else(|| AccessError::Invalid("invitation has no service key".into()))?;
        let expected_fingerprint = invitation
            .tls_fingerprint
            .ok_or_else(|| AccessError::Invalid("invitation has no TLS pin".into()))?;
        if tls_fingerprint(certificate_der)? != expected_fingerprint {
            return Err(AccessError::Authentication);
        }
        if let Some(certificate) = &invitation.certificate_der
            && certificate.as_slice() != certificate_der
        {
            return Err(AccessError::Authentication);
        }
        let runtime = Runtime::new().map_err(|error| AccessError::Invalid(error.to_string()))?;
        let config = client_config(certificate_der, ALPN_PAIRING)?;
        let hello = RemotePairingHello {
            invitation: invitation.clone(),
            secret: invitation.secret,
            request,
        };
        let (endpoint, connection, send, recv, pending) = runtime.block_on(async {
            let endpoint = Endpoint::client(
                "0.0.0.0:0"
                    .parse()
                    .map_err(|_| AccessError::Invalid("client bind address invalid".into()))?,
            )
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
            endpoint.set_default_client_config(config);
            let connection = endpoint
                .connect(address, server_name)
                .map_err(|error| AccessError::Invalid(error.to_string()))?
                .await
                .map_err(|_| AccessError::Authentication)?;
            let (mut send, mut recv) = connection
                .open_bi()
                .await
                .map_err(|error| AccessError::Invalid(error.to_string()))?;
            write_async_frame(&mut send, &hello).await?;
            let response: PairingClientResponse = read_async_frame(&mut recv).await?;
            let PairingClientResponse::Pending { pending } = response else {
                return Err(AccessError::Authentication);
            };
            Ok::<_, AccessError>((endpoint, connection, send, recv, pending))
        })?;
        if pending.ceremony.transcript.server != invitation.server
            || pending.ceremony.transcript.client != hello.request.client
        {
            return Err(AccessError::Authentication);
        }
        Ok(Self {
            runtime: Some(Arc::new(runtime)),
            _endpoint: endpoint,
            _connection: connection,
            send,
            recv,
            id: pending.id,
            pending,
            expected_service: service,
        })
    }

    /// Returns the pending identifier and SAS for owner comparison.
    #[must_use]
    pub const fn pending(&self) -> &PendingPairing {
        &self.pending
    }

    /// Polls once for owner approval and verifies the returned grant against
    /// the pinned owner and service keys.
    ///
    /// # Errors
    ///
    /// Returns transport, rejection, or grant verification failure.
    pub fn poll(&mut self, now: u64) -> Result<Option<Grant>, AccessError> {
        let Some(runtime) = self.runtime.as_ref() else {
            return Err(AccessError::Authentication);
        };
        let response = runtime.block_on(async {
            write_async_frame(&mut self.send, &PairingClientRequest::Poll { id: self.id }).await?;
            read_async_frame::<PairingClientResponse>(&mut self.recv).await
        })?;
        match response {
            PairingClientResponse::Pending { pending } => {
                self.pending = pending;
                Ok(None)
            }
            PairingClientResponse::Approved { grant } => {
                let owner = &self.pending.ceremony.transcript.server;
                grant.verify(owner, now)?;
                if grant.body.subject != self.pending.ceremony.transcript.client {
                    return Err(AccessError::Authentication);
                }
                if grant.body.server.as_ref() != Some(&self.expected_service) {
                    return Err(AccessError::Authentication);
                }
                Ok(Some(grant))
            }
            PairingClientResponse::Notice { code } => {
                Err(AccessError::Invalid(format!("pairing rejected: {code:?}")))
            }
        }
    }
}

impl Drop for RemotePairingClient {
    fn drop(&mut self) {
        self._connection.close(0_u32.into(), b"done");
        if let Some(runtime) = self.runtime.take()
            && let Ok(runtime) = Arc::try_unwrap(runtime)
        {
            runtime.shutdown_timeout(core::time::Duration::from_millis(100));
        }
    }
}

/// Returns the certificate fingerprint used in invitations.
///
/// # Errors
///
/// Returns a cryptographic failure.
pub fn certificate_fingerprint(certificate_der: &[u8]) -> Result<[u8; 32], AccessError> {
    tls_fingerprint(certificate_der)
}

/// Returns the default TLS server name used with invitation certificates.
#[must_use]
pub const fn tls_server_name() -> &'static str {
    TLS_SERVER_NAME
}

#[allow(
    clippy::disallowed_methods,
    reason = "remote transport supplies wall time to time-injected protocol methods"
)]
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
