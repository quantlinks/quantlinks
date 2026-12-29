// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Mutually authenticated remote QUIC control, data, and pairing carriers.
//!
//! TLS is pinned to a specific certificate; the owner/service keys and
//! transport exporter are bound into the application handshake. Zero-RTT is
//! never accepted for authority establishment.

use core::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::thread;

use core::time::Duration;
use noq::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use noq::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use noq::rustls::{RootCertStore, version};
use noq::{Connection, Endpoint, RecvStream, SendStream};

use serde::{Deserialize, Serialize};
use tokio::runtime::{Handle, Runtime};

use crate::admission::{
    Admission, AdmissionLimits, AdmissionStats, MAX_POLL_FRAME, Permit, Purpose,
};
use crate::channel::{self, Carrier, Channel, ChannelControl, ControlSession, ServiceChannel};
use crate::error::AccessError;
use crate::grant::Grant;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::owner::{PairingClientRequest, PairingClientResponse};
use crate::pairing::{PairingInvitation, PairingRequest, PendingPairing};
use crate::protocol::{
    AccessService, Handshake, Request, Response, read_frame, read_frame_within, write_frame,
};
use crate::transfer::TransferTicket;

/// ALPN for remote control sessions.
pub const ALPN_CONTROL: &[u8] = b"quantlinks/access-control/2";
/// ALPN for remote ranged object data sessions.
pub const ALPN_DATA: &[u8] = b"quantlinks/access-data/2";
/// ALPN for admission-controlled remote pairing.
pub const ALPN_PAIRING: &[u8] = b"quantlinks/access-pairing/2";
/// TLS exporter label used for connection binding.
pub const EXPORTER_LABEL: &[u8] = b"EXPORTER-quantlinks-access-v1";
/// TLS exporter context.
pub const EXPORTER_CONTEXT: &[u8] = b"quantlinks.integration.v1";
/// Maximum concurrent remote connections.
pub const MAX_REMOTE_CONNECTIONS: usize = 192;
/// Maximum concurrent remote connections from one IPv4 address or IPv6 /64.
pub const MAX_REMOTE_CONNECTIONS_PER_ADDRESS: usize = 64;
const PAIRING_DOMAIN: &[u8] = b"quantlinks.access.pairing-proof.v2\0";
const WINDOW: u32 = 1024 * 1024;
const DATA_OPEN: u8 = 0;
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
    tls.enable_early_data = false;
    tls.resumption = noq::rustls::client::Resumption::disabled();
    let quic =
        QuicClientConfig::try_from(tls).map_err(|error| AccessError::Invalid(error.to_string()))?;
    let mut config = noq::ClientConfig::new(Arc::new(quic));
    config.transport_config(Arc::new(secure_transport()?));
    Ok(config)
}

fn server_tls(
    certificate_der: &[u8],
    private_key_der: &[u8],
    alpn: &[&[u8]],
) -> Result<noq::rustls::ServerConfig, AccessError> {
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
    tls.send_tls13_tickets = 0;
    tls.session_storage = Arc::new(noq::rustls::server::NoServerSessionStorage {});
    Ok(tls)
}

fn server_config(
    certificate_der: &[u8],
    private_key_der: &[u8],
    alpn: &[&[u8]],
) -> Result<noq::ServerConfig, AccessError> {
    let tls = server_tls(certificate_der, private_key_der, alpn)?;
    let quic =
        QuicServerConfig::try_from(tls).map_err(|error| AccessError::Invalid(error.to_string()))?;
    let mut config = noq::ServerConfig::with_crypto(Arc::new(quic));
    config.transport_config(Arc::new(secure_transport()?));
    config.migration(false);
    let mut tokens = noq::ValidationTokenConfig::default();
    // Every connection proves its address afresh with a retry token.
    tokens.sent(0);
    config.validation_token_config(tokens);
    config.retry_token_lifetime(Duration::from_secs(10));
    config.max_incoming(256);
    config.incoming_buffer_size(16 * 1024);
    config.incoming_buffer_size_total(2 * 1024 * 1024);
    Ok(config)
}

fn secure_transport() -> Result<noq::TransportConfig, AccessError> {
    let mut config = noq::TransportConfig::default();
    config.max_concurrent_bidi_streams(1_u32.into());
    config.max_concurrent_uni_streams(0_u32.into());
    config.stream_receive_window(WINDOW.into());
    config.receive_window(WINDOW.into());
    config.send_window(u64::from(WINDOW));
    config.crypto_buffer_size(32 * 1024);
    config.datagram_receive_buffer_size(None);
    config.max_concurrent_multipath_paths(0);
    config.max_remote_nat_traversal_addresses(0);
    config.server_handshake_migration(false);
    config.send_observed_address_reports(false);
    config.receive_observed_address_reports(false);
    config.max_idle_timeout(Some(
        Duration::from_secs(30)
            .try_into()
            .map_err(|_| AccessError::Invalid("idle timeout is invalid".into()))?,
    ));
    config.keep_alive_interval(Some(Duration::from_secs(10)));
    Ok(config)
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

fn transport(error: impl core::fmt::Display) -> AccessError {
    AccessError::Transport(error.to_string())
}

/// Tokio runtime driving blocking QUIC channels. It may be dropped from any
/// thread, including an async one.
struct Driver(Option<Runtime>);

impl Driver {
    fn new() -> Result<Arc<Self>, AccessError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("ql-access-quic")
            .build()?;
        Ok(Arc::new(Self(Some(runtime))))
    }

    fn handle(&self) -> Result<Handle, AccessError> {
        self.0
            .as_ref()
            .map(|runtime| runtime.handle().clone())
            .ok_or_else(|| transport("QUIC runtime stopped"))
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

struct QuicLink {
    handle: Handle,
    peer: SocketAddr,
    exporter: [u8; 48],
    timeout: Mutex<Option<Duration>>,
    closed: tokio::sync::watch::Sender<bool>,
    observer: noq::WeakConnectionHandle,
    _keepalive: Option<(Connection, Endpoint, Arc<Driver>)>,
}

impl QuicLink {
    fn run<T>(&self, operation: impl Future<Output = std::io::Result<T>>) -> std::io::Result<T> {
        if Handle::try_current().is_ok() {
            return Err(std::io::Error::other(
                "blocking QUIC channel used inside an async runtime",
            ));
        }
        let timeout = *self
            .timeout
            .lock()
            .map_err(|_| std::io::Error::other("poisoned"))?;
        if *self.closed.borrow() {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        let mut closed = self.closed.subscribe();
        self.handle.block_on(async {
            let bounded = async {
                match timeout {
                    Some(limit) => tokio::time::timeout(limit, operation)
                        .await
                        .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into())),
                    None => operation.await,
                }
            };
            tokio::select! {
                biased;
                result = bounded => result,
                _ = closed.wait_for(|closed| *closed) => {
                    Err(std::io::ErrorKind::ConnectionAborted.into())
                }
            }
        })
    }
}

impl Drop for QuicLink {
    fn drop(&mut self) {
        if let Some((connection, _, _)) = &self._keepalive {
            let _guard = self.handle.enter();
            connection.close(0_u32.into(), b"done");
        }
    }
}

struct QuicReader {
    stream: RecvStream,
    link: Arc<QuicLink>,
}

struct QuicWriter {
    stream: SendStream,
    link: Arc<QuicLink>,
}

struct QuicControl(Arc<QuicLink>);

impl std::io::Read for QuicReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let stream = &mut self.stream;
        self.link.run(async {
            stream
                .read(buffer)
                .await
                .map(Option::unwrap_or_default)
                .map_err(std::io::Error::other)
        })
    }
}

impl std::io::Write for QuicWriter {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let stream = &mut self.stream;
        self.link
            .run(async { stream.write(buffer).await.map_err(std::io::Error::other) })
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for QuicWriter {
    fn drop(&mut self) {
        drop(self.stream.finish());
    }
}

impl ChannelControl for QuicControl {
    fn rtt(&self) -> Option<Duration> {
        self.0.observer.upgrade()?.rtt(noq::PathId::ZERO)
    }
    fn set_timeout(&self, timeout: Option<Duration>) {
        if let Ok(mut current) = self.0.timeout.lock() {
            *current = timeout;
        }
    }
    fn shutdown(&self) {
        self.0.closed.send_replace(true);
    }
    fn exporter(&self) -> Option<[u8; 48]> {
        Some(self.0.exporter)
    }
    fn carrier(&self) -> Carrier {
        Carrier::Quic {
            peer: self.0.peer.to_string(),
        }
    }
}

fn bridge(
    handle: Handle,
    connection: &Connection,
    peer: SocketAddr,
    send: SendStream,
    recv: RecvStream,
    keepalive: Option<(Endpoint, Arc<Driver>)>,
) -> Result<Channel, AccessError> {
    let link = Arc::new(QuicLink {
        observer: connection.weak_handle(),
        _keepalive: keepalive.map(|(endpoint, driver)| (connection.clone(), endpoint, driver)),
        handle,
        exporter: exporter(connection)?,
        peer,
        timeout: Mutex::new(None),
        closed: tokio::sync::watch::Sender::new(false),
    });
    Ok(Channel::new(
        QuicReader {
            stream: recv,
            link: Arc::clone(&link),
        },
        QuicWriter {
            stream: send,
            link: Arc::clone(&link),
        },
        QuicControl(link),
    ))
}

/// Runs a blocking channel handler without occupying a runtime worker.
async fn run_blocking(work: impl FnOnce() + Send + 'static) {
    let (done, finished) = tokio::sync::oneshot::channel::<()>();
    let spawned = thread::Builder::new()
        .name(String::from("ql-access-conn"))
        .spawn(move || {
            work();
            done.send(()).unwrap_or(());
        });
    if spawned.is_ok() {
        finished.await.unwrap_or(());
    }
}

fn dial(
    driver: &Arc<Driver>,
    address: SocketAddr,
    server_name: &str,
    certificate_der: &[u8],
    alpn: &[u8],
) -> Result<Channel, AccessError> {
    if Handle::try_current().is_ok() {
        return Err(AccessError::Invalid(
            "the blocking QUIC client cannot run inside an async runtime".into(),
        ));
    }
    let config = client_config(certificate_der, alpn)?;
    let handle = driver.handle()?;
    let (endpoint, connection, send, recv) = handle.block_on(async {
        tokio::time::timeout(channel::HANDSHAKE_TIMEOUT, async {
            let bind: SocketAddr = if address.is_ipv4() {
                (core::net::Ipv4Addr::UNSPECIFIED, 0).into()
            } else {
                (core::net::Ipv6Addr::UNSPECIFIED, 0).into()
            };
            let endpoint = Endpoint::client(bind)?;
            endpoint.set_default_client_config(config);
            let connection = endpoint
                .connect(address, server_name)
                .map_err(transport)?
                .await
                .map_err(|error| match &error {
                    noq::ConnectionError::TimedOut => transport(&error),
                    noq::ConnectionError::ConnectionClosed(close)
                        if close.error_code == noq::TransportErrorCode::CONNECTION_REFUSED =>
                    {
                        transport("remote listener refused admission")
                    }
                    _ => AccessError::Authentication,
                })?;
            let (mut send, recv) = connection.open_bi().await.map_err(transport)?;
            if alpn == ALPN_DATA {
                // QUIC announces a stream only once it carries bytes, and the
                // server speaks first on data channels.
                send.write_all(&[DATA_OPEN]).await.map_err(transport)?;
            }
            Ok::<_, AccessError>((endpoint, connection, send, recv))
        })
        .await
        .map_err(transport)?
    })?;
    bridge(
        handle,
        &connection,
        address,
        send,
        recv,
        Some((endpoint, Arc::clone(driver))),
    )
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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct RemotePairingHello {
    invitation: PairingInvitation,
    secret: [u8; 32],
    request: PairingRequest,
    proof: SignatureBytes,
}

/// Bytes an applicant signs to bind its pairing request to one connection.
pub fn pairing_proof_message(
    invitation: &[u8; 24],
    request: &PairingRequest,
    exporter: &[u8; 48],
) -> Result<Vec<u8>, AccessError> {
    crate::wire::domain_bytes(
        PAIRING_DOMAIN,
        &(invitation.as_slice(), request, exporter.as_slice()),
    )
}

/// The first message of a remote pairing connection.
#[derive(Debug, Clone)]
pub struct PairingProof(RemotePairingHello);

impl PairingProof {
    /// Signs possession of the applicant key for this connection.
    pub fn create(
        invitation: &PairingInvitation,
        request: PairingRequest,
        application: &KeyPair,
        exporter: &[u8; 48],
    ) -> Result<Self, AccessError> {
        if application.public_key() != request.client {
            return Err(AccessError::Authentication);
        }
        let proof =
            application.sign(&pairing_proof_message(&invitation.id, &request, exporter)?)?;
        Ok(Self(RemotePairingHello {
            invitation: invitation.clone(),
            secret: invitation.secret,
            request,
            proof,
        }))
    }

    /// Sends this proof on a pairing channel.
    pub fn send(&self, channel: &mut Channel) -> Result<(), AccessError> {
        write_frame(channel, &self.0)
    }
}

fn serve_pairing(
    mut channel: Channel,
    handler: &dyn RemotePairingHandler,
) -> Result<(), AccessError> {
    let exporter = channel
        .required_exporter()?
        .ok_or(AccessError::BindingMismatch)?;
    channel.begin_handshake();
    let hello: RemotePairingHello = channel.read_handshake()?;
    let message = pairing_proof_message(&hello.invitation.id, &hello.request, &exporter)?;
    let admitted = channel.work(2, || {
        Ok(
            verify_signature(&hello.request.client, &message, &hello.proof).and_then(|()| {
                handler.submit_remote_pairing(&hello.invitation, &hello.secret, &hello.request)
            }),
        )
    })?;
    let pending = match admitted {
        Ok(pending) => pending,
        Err(error) => {
            return write_frame(&mut channel, &PairingClientResponse::from(&error));
        }
    };
    channel.established()?;
    write_frame(
        &mut channel,
        &PairingClientResponse::Pending {
            pending: pending.clone(),
        },
    )?;
    let started = channel::monotonic_now();
    while let Some(left) = Duration::from_secs(300).checked_sub(started.elapsed()) {
        channel.set_timeout(Some(left.max(Duration::from_millis(1))));
        let Ok(request) =
            read_frame_within::<PairingClientRequest, _>(&mut channel, MAX_POLL_FRAME)
        else {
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
            _ => PairingClientResponse::Notice {
                code: crate::ErrorCode::Invalid,
            },
        };
        write_frame(&mut channel, &response)?;
        if matches!(response, PairingClientResponse::Notice { .. }) {
            break;
        }
    }
    Ok(())
}

async fn serve_connection(
    connection: Connection,
    peer: SocketAddr,
    service: Arc<Mutex<AccessService>>,
    pairing: Arc<dyn RemotePairingHandler>,
    permit: Permit,
    stopping: &tokio::sync::watch::Sender<bool>,
) {
    let purpose = match negotiated_alpn(&connection).as_deref() {
        Some(ALPN_CONTROL) => Purpose::Control,
        Some(ALPN_DATA) => Purpose::Data,
        Some(ALPN_PAIRING) => Purpose::Pairing,
        _ => {
            connection.close(1_u32.into(), b"closed");
            return;
        }
    };
    if permit.assign(purpose).is_err() {
        connection.close(2_u32.into(), b"busy");
        return;
    }
    let deadline = tokio::time::Instant::from_std(permit.deadline());
    let opened = tokio::time::timeout_at(deadline, connection.accept_bi()).await;
    if let Ok(Ok((send, recv))) = opened
        && !recv.is_0rtt()
        && let Ok(bridged) = bridge(Handle::current(), &connection, peer, send, recv, None)
    {
        let mut bridged = bridged.admitted(permit);
        let watch = bridged.watch();
        let mut stopped = stopping.subscribe();
        let handler = run_blocking(move || {
            let outcome = match purpose {
                Purpose::Control => channel::serve_control(&mut bridged, &service, |_| Ok(())),
                Purpose::Data => {
                    let mut opener = [0_u8; 1];
                    match std::io::Read::read_exact(&mut bridged, &mut opener) {
                        Ok(()) if opener == [DATA_OPEN] => channel::serve_data(bridged, &service),
                        _ => Err(AccessError::Encoding("invalid data stream opener".into())),
                    }
                }
                Purpose::Pairing => serve_pairing(bridged, pairing.as_ref()),
            };
            drop(outcome);
        });
        let mut handler = core::pin::pin!(handler);
        let clean = tokio::select! {
            () = &mut handler => true,
            _ = stopped.wait_for(|stopped| *stopped) => false,
        };
        if clean {
            let mut stopped = stopping.subscribe();
            // Let the client read the final reply before the connection closes.
            tokio::select! {
                _ = tokio::time::timeout(Duration::from_secs(2), connection.closed()) => {}
                _ = stopped.wait_for(|stopped| *stopped) => {}
            }
        } else {
            watch.close();
            drop(tokio::time::timeout(Duration::from_secs(2), handler).await);
            return;
        }
    }
    connection.close(1_u32.into(), b"closed");
}

/// Running remote QUIC listener. Dropping it stops accepting new connections.
pub struct RemoteAccessServer {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
    local_addr: SocketAddr,
    admission: Arc<Admission>,
}

impl core::fmt::Debug for RemoteAccessServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemoteAccessServer")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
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
        Self::bind_with(
            listen,
            certificate_der,
            private_key_der,
            service,
            pairing,
            AdmissionLimits::default(),
        )
    }

    /// Binds with explicit admission limits.
    pub fn bind_with(
        listen: SocketAddr,
        certificate_der: Vec<u8>,
        private_key_der: Vec<u8>,
        service: Arc<Mutex<AccessService>>,
        pairing: Arc<dyn RemotePairingHandler>,
        limits: AdmissionLimits,
    ) -> Result<Self, AccessError> {
        let admission = Admission::new(limits)?;
        let held = Arc::clone(&admission);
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
                    let local = endpoint.local_addr().unwrap_or(listen);
                    let _address_result = address_sender.send(Ok(local));
                    let admission = held;
                    tokio::pin!(shutdown_receiver);
                    let stopping = Arc::new(tokio::sync::watch::Sender::new(false));
                    loop {
                        tokio::select! {
                            _ = &mut shutdown_receiver => break,
                            incoming = endpoint.accept() => {
                                let Some(incoming) = incoming else { break; };
                                let remote = incoming.remote_address();
                                // Spend nothing before the address is proven.
                                if !incoming.remote_address_validated() {
                                    if incoming.may_retry() {
                                        admission.retried();
                                        if let Err(error) = incoming.retry() {
                                            error.into_incoming().refuse();
                                        }
                                    } else {
                                        incoming.refuse();
                                    }
                                    continue;
                                }
                                let Ok(permit) = admission.begin(remote.ip()) else {
                                    incoming.refuse();
                                    continue;
                                };
                                let service = Arc::clone(&service);
                                let pairing = Arc::clone(&pairing);
                                let stopping = Arc::clone(&stopping);
                                tokio::spawn(async move {
                                    let deadline = tokio::time::Instant::from_std(permit.deadline());
                                    if let Ok(Ok(connection)) =
                                        tokio::time::timeout_at(deadline, incoming).await
                                    {
                                        serve_connection(connection, remote, service, pairing, permit, &stopping).await;
                                    }
                                });
                            }
                        }
                    }
                    stopping.send_replace(true);
                    endpoint.close(0_u32.into(), b"shutdown");
                    // Deliver the close and release handlers before the runtime ends.
                    drop(
                        tokio::time::timeout(Duration::from_secs(3), async {
                            while admission.stats().connections > 0 {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                            drop(
                                tokio::time::timeout(Duration::from_millis(200), endpoint.wait_idle())
                                    .await,
                            );
                        })
                        .await,
                    );
                });
                runtime.shutdown_background();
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
            admission,
        })
    }

    /// Admission counts of this listener.
    #[must_use]
    pub fn stats(&self) -> AdmissionStats {
        self.admission.stats()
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

/// Opens authenticated data connections to one remote node.
#[derive(Clone)]
pub struct RemoteDialer {
    driver: Arc<Driver>,
    address: SocketAddr,
    server_name: String,
    certificate_der: Vec<u8>,
}

impl core::fmt::Debug for RemoteDialer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemoteDialer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl RemoteDialer {
    fn open(&self, alpn: &[u8]) -> Result<Channel, AccessError> {
        dial(
            &self.driver,
            self.address,
            &self.server_name,
            &self.certificate_der,
            alpn,
        )
    }

    /// Prepares to dial a node without opening a session.
    pub fn new(
        address: SocketAddr,
        server_name: &str,
        certificate_der: &[u8],
    ) -> Result<Self, AccessError> {
        Ok(Self {
            driver: Driver::new()?,
            address,
            server_name: server_name.to_owned(),
            certificate_der: certificate_der.to_vec(),
        })
    }

    /// Opens an unauthenticated channel for any ALPN, such as
    /// [`ALPN_CONTROL`], [`ALPN_DATA`], or [`ALPN_PAIRING`].
    pub fn open_with(&self, alpn: &[u8]) -> Result<Channel, AccessError> {
        self.open(alpn)
    }

    /// Opens one unauthenticated data channel over a separate connection.
    ///
    /// # Errors
    ///
    /// Returns TLS or transport failure.
    pub fn data(&self) -> Result<Channel, AccessError> {
        self.open(ALPN_DATA)
    }
}

/// Client-side remote control connection.
#[derive(Debug)]
pub struct RemoteControlClient {
    session: ControlSession,
    dialer: RemoteDialer,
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
        let handshake = Handshake::new(grant.id()?, &application.public_key())?;
        Self::connect_with(
            address,
            server_name,
            certificate_der,
            grant,
            application,
            &handshake,
        )
    }

    /// Connects with a prepared handshake offer.
    ///
    /// # Errors
    ///
    /// Returns TLS, handshake, exporter, grant, or authentication failure.
    pub fn connect_with(
        address: SocketAddr,
        server_name: &str,
        certificate_der: &[u8],
        grant: &Grant,
        application: &KeyPair,
        handshake: &Handshake,
    ) -> Result<Self, AccessError> {
        let dialer = RemoteDialer::new(address, server_name, certificate_der)?;
        let session =
            ControlSession::open_with(dialer.open(ALPN_CONTROL)?, grant, application, handshake)?;
        Ok(Self { session, dialer })
    }

    /// Established session.
    #[must_use]
    pub const fn session(&self) -> &ControlSession {
        &self.session
    }

    /// Handle for opening data channels.
    #[must_use]
    pub fn dialer(&self) -> RemoteDialer {
        self.dialer.clone()
    }

    /// Sends one authenticated control request and waits for its response.
    ///
    /// # Errors
    ///
    /// Returns transport or encoding failure.
    pub fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        self.session.request(&request)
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
        channel::read_transfer(self.dialer.data()?, ticket, application, |_| Ok(()))
    }

    /// Returns the connected remote address.
    #[must_use]
    pub const fn peer_address(&self) -> SocketAddr {
        self.dialer.address
    }

    /// Opens a separate QUIC data connection for an interactive service stream
    /// and authenticates its one-use ticket with the application key.
    ///
    /// # Errors
    ///
    /// Returns TLS, proof, ticket, revocation, or handshake failure.
    pub fn open_service_stream(
        &mut self,
        ticket: &crate::stream::ServiceTicket,
        application: &KeyPair,
    ) -> Result<ServiceChannel, AccessError> {
        ServiceChannel::open(self.dialer.data()?, ticket, application)
    }
}

/// Client-side remote pairing session. The client pins the invitation's owner
/// and service key and the exact TLS certificate before submitting anything.
#[derive(Debug)]
pub struct RemotePairingClient {
    channel: Channel,
    id: [u8; 24],
    pending: PendingPairing,
    expected_service: PublicKey,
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
        application: &KeyPair,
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
        let mut channel = dial(
            &Driver::new()?,
            address,
            server_name,
            certificate_der,
            ALPN_PAIRING,
        )?;
        channel.set_timeout(Some(channel::HANDSHAKE_TIMEOUT));
        let exporter = channel
            .required_exporter()?
            .ok_or(AccessError::BindingMismatch)?;
        let applicant = request.client.clone();
        PairingProof::create(invitation, request, application, &exporter)?.send(&mut channel)?;
        let response: PairingClientResponse = read_frame(&mut channel)?;
        let PairingClientResponse::Pending { pending } = response else {
            return Err(AccessError::Authentication);
        };
        if pending.ceremony.transcript.server != invitation.server
            || pending.ceremony.transcript.client != applicant
        {
            return Err(AccessError::Authentication);
        }
        Ok(Self {
            channel,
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
        write_frame(
            &mut self.channel,
            &PairingClientRequest::Poll { id: self.id },
        )?;
        let response: PairingClientResponse = read_frame(&mut self.channel)?;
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
