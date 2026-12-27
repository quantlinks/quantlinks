// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live QUIC endpoint/connection adapter over the `noq` runtime.
//!
//! This module is the OS-I/O side counterpart to `net-transport-proto`'s
//! deterministic sans-io `SessionEngine`. It builds TLS/QUIC configurations
//! from the agreed ALPN planes and transport tuning, drives a real
//! `noq-proto` endpoint over OS UDP sockets, validates the negotiated ALPN
//! plane, and exposes bounded stream/datagram operations for live workloads.

use alloc::format;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::SocketAddr;

use bytes::Bytes;
use net_transport_proto::{Plane, TransportError, TransportTuning};
use noq::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use noq::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use noq::rustls::{RootCertStore, version};
use noq::{Connection, Endpoint, RecvStream, SendStream, VarInt};

use crate::error::IoError;

/// Converts a transport/proto error into a typed I/O configuration error.
const fn map_transport_error(error: &TransportError) -> IoError {
    match error {
        TransportError::InvalidConfig(reason) | TransportError::InvalidPolicy(reason) => {
            IoError::InvalidConfig(reason)
        }
        _ => IoError::InvalidConfig("transport policy validation failed"),
    }
}

/// Wraps a transport-level failure with enough context for diagnostics.
fn transport_failure(context: &'static str, error: impl core::fmt::Display) -> IoError {
    IoError::Io(std::io::Error::other(format!("{context}: {error}")))
}

/// Validates allowed ALPN plane selection.
fn validate_planes(planes: &[Plane]) -> Result<Vec<Vec<u8>>, IoError> {
    if planes.is_empty() {
        return Err(IoError::InvalidConfig(
            "at least one allowed ALPN plane is required",
        ));
    }
    let mut encoded = Vec::with_capacity(planes.len());
    for plane in planes {
        let alpn = plane.alpn().to_vec();
        if encoded.contains(&alpn) {
            return Err(IoError::InvalidConfig("duplicate allowed ALPN plane"));
        }
        encoded.push(alpn);
    }
    Ok(encoded)
}

/// Builds a rustls/QUIC client configuration trusting only `roots`.
///
/// # Errors
///
/// Returns configuration errors for an empty/invalid plane list, TLS setup
/// failures, or rejected transport tuning.
pub fn build_client_config(
    roots: RootCertStore,
    planes: &[Plane],
    tuning: &TransportTuning,
) -> Result<noq::ClientConfig, IoError> {
    let alpn = validate_planes(planes)?;
    build_client_config_with_alpn(roots, &alpn, tuning)
}

/// Validates a raw ALPN protocol list.
fn validate_alpn_protocols(protocols: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, IoError> {
    if protocols.is_empty() {
        return Err(IoError::InvalidConfig(
            "at least one ALPN protocol is required",
        ));
    }
    let mut encoded = Vec::with_capacity(protocols.len());
    for protocol in protocols {
        if protocol.is_empty() || protocol.len() > 255 {
            return Err(IoError::InvalidConfig("ALPN protocol length out of range"));
        }
        if encoded.contains(protocol) {
            return Err(IoError::InvalidConfig("duplicate ALPN protocol"));
        }
        encoded.push(protocol.clone());
    }
    Ok(encoded)
}

/// Builds a rustls/QUIC client configuration with explicit ALPN byte strings.
///
/// # Errors
///
/// Returns configuration errors for an empty/oversized ALPN list, TLS setup
/// failures, or rejected transport tuning.
pub fn build_client_config_with_alpn(
    roots: RootCertStore,
    alpn_protocols: &[Vec<u8>],
    tuning: &TransportTuning,
) -> Result<noq::ClientConfig, IoError> {
    let alpn = validate_alpn_protocols(alpn_protocols)?;
    let provider = Arc::new(
        net_crypto::tls::crypto_provider()
            .map_err(|_| IoError::InvalidConfig("TLS Suite v1 provider unavailable"))?,
    );
    let mut tls = noq::rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|error| transport_failure("TLS 1.3 client configuration", error))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = alpn;
    let quic = QuicClientConfig::try_from(tls)
        .map_err(|error| transport_failure("QUIC client TLS configuration", error))?;
    let transport = tuning
        .to_noq_transport_config()
        .map_err(|error| map_transport_error(&error))?;
    let mut config = noq::ClientConfig::new(Arc::new(quic));
    config.transport_config(Arc::new(transport));
    Ok(config)
}

/// Builds a rustls/QUIC server configuration with one certificate chain and key.
///
/// # Errors
///
/// Returns configuration errors for an invalid plane list, TLS/certificate
/// setup failures, or rejected transport tuning.
pub fn build_server_config(
    certificates: Vec<CertificateDer<'static>>,
    private_key: PrivateKeyDer<'static>,
    planes: &[Plane],
    tuning: &TransportTuning,
) -> Result<noq::ServerConfig, IoError> {
    let alpn = validate_planes(planes)?;
    build_server_config_with_alpn(certificates, private_key, &alpn, tuning)
}

/// Builds a rustls/QUIC server configuration with explicit ALPN byte strings.
///
/// # Errors
///
/// Returns configuration errors for an empty/oversized ALPN list, TLS or
/// certificate failures, or rejected transport tuning.
pub fn build_server_config_with_alpn(
    certificates: Vec<CertificateDer<'static>>,
    private_key: PrivateKeyDer<'static>,
    alpn_protocols: &[Vec<u8>],
    tuning: &TransportTuning,
) -> Result<noq::ServerConfig, IoError> {
    let alpn = validate_alpn_protocols(alpn_protocols)?;
    let provider = Arc::new(
        net_crypto::tls::crypto_provider()
            .map_err(|_| IoError::InvalidConfig("TLS Suite v1 provider unavailable"))?,
    );
    let mut tls = noq::rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|error| transport_failure("TLS 1.3 server configuration", error))?
        .with_no_client_auth()
        .with_single_cert(certificates, private_key)
        .map_err(|error| transport_failure("TLS certificate configuration", error))?;
    tls.alpn_protocols = alpn;
    let quic = QuicServerConfig::try_from(tls)
        .map_err(|error| transport_failure("QUIC server TLS configuration", error))?;
    let transport = tuning
        .to_noq_transport_config()
        .map_err(|error| map_transport_error(&error))?;
    let mut config = noq::ServerConfig::with_crypto(Arc::new(quic));
    config.transport_config(Arc::new(transport));
    Ok(config)
}

/// Builds a client root store containing the supplied DER certificates.
///
/// # Errors
///
/// Returns an I/O/config error if the certificate list is empty or any DER
/// certificate is rejected by the trust store.
pub fn root_store_from_certificates(
    certificates: &[CertificateDer<'static>],
) -> Result<RootCertStore, IoError> {
    if certificates.is_empty() {
        return Err(IoError::InvalidConfig(
            "at least one trusted certificate is required",
        ));
    }
    let mut roots = RootCertStore::empty();
    for certificate in certificates {
        roots
            .add(certificate.clone())
            .map_err(|error| transport_failure("trusted certificate rejected", error))?;
    }
    Ok(roots)
}

/// Live QUIC endpoint with allowed-plane enforcement on accepted/connected peers.
#[derive(Debug, Clone)]
pub struct LiveEndpoint {
    /// Underlying `noq` endpoint driving OS UDP I/O and `noq-proto`.
    inner: Endpoint,
    /// ALPN planes permitted for connections through this endpoint wrapper.
    allowed_planes: Vec<Plane>,
}

impl LiveEndpoint {
    /// Creates a client-only live endpoint bound to `bind_addr`.
    ///
    /// # Errors
    ///
    /// Returns configuration/socket errors when the bind fails or ALPN selection
    /// is invalid.
    pub fn client(
        bind_addr: SocketAddr,
        config: noq::ClientConfig,
        allowed_planes: &[Plane],
    ) -> Result<Self, IoError> {
        let _alpn = validate_planes(allowed_planes)?;
        let endpoint = Endpoint::client(bind_addr)?;
        endpoint.set_default_client_config(config);
        Ok(Self {
            inner: endpoint,
            allowed_planes: allowed_planes.to_vec(),
        })
    }

    /// Creates a dual client/server live endpoint bound to `bind_addr`.
    ///
    /// # Errors
    ///
    /// Returns configuration/socket errors when the bind fails or ALPN selection
    /// is invalid.
    pub fn server(
        bind_addr: SocketAddr,
        config: noq::ServerConfig,
        allowed_planes: &[Plane],
    ) -> Result<Self, IoError> {
        let _alpn = validate_planes(allowed_planes)?;
        let endpoint = Endpoint::server(config, bind_addr)?;
        Ok(Self {
            inner: endpoint,
            allowed_planes: allowed_planes.to_vec(),
        })
    }

    /// Returns the bound local socket address.
    ///
    /// # Errors
    ///
    /// Returns an OS error if the endpoint socket is closed.
    pub fn local_addr(&self) -> Result<SocketAddr, IoError> {
        Ok(self.inner.local_addr()?)
    }

    /// Returns the number of currently open connections.
    #[must_use]
    pub fn open_connections(&self) -> usize {
        self.inner.open_connections()
    }

    /// Returns the ALPN planes permitted by this endpoint wrapper.
    #[must_use]
    pub fn allowed_planes(&self) -> &[Plane] {
        &self.allowed_planes
    }

    /// Connects to a remote QUIC endpoint and validates the negotiated ALPN.
    ///
    /// # Errors
    ///
    /// Returns connection/handshake errors or an explicit unsupported error if
    /// the peer negotiates a plane outside `allowed_planes`.
    pub async fn connect(
        &self,
        remote: SocketAddr,
        server_name: &str,
    ) -> Result<LiveConnection, IoError> {
        let connection = self
            .inner
            .connect(remote, server_name)
            .map_err(|error| transport_failure("QUIC connect setup", error))?
            .await
            .map_err(|error| transport_failure("QUIC handshake", error))?;
        let plane = negotiate_plane(&connection, &self.allowed_planes)?;
        Ok(LiveConnection {
            inner: connection,
            plane,
            remote_address: remote,
        })
    }

    /// Accepts the next incoming QUIC connection and validates its ALPN.
    ///
    /// # Errors
    ///
    /// Returns accept/handshake errors or an unsupported error for an
    /// unapproved negotiated ALPN plane.
    pub async fn accept(&self) -> Result<LiveConnection, IoError> {
        let incoming = self.inner.accept().await.ok_or(IoError::ChannelClosed)?;
        let remote_address = incoming.remote_address();
        let connection = incoming
            .accept()
            .map_err(|error| transport_failure("QUIC accept", error))?
            .await
            .map_err(|error| transport_failure("QUIC server handshake", error))?;
        let plane = negotiate_plane(&connection, &self.allowed_planes)?;
        Ok(LiveConnection {
            inner: connection,
            plane,
            remote_address,
        })
    }

    /// Closes the endpoint and all active connections with a QUIC application code.
    ///
    /// # Errors
    ///
    /// Returns a configuration error when the application close code cannot be
    /// represented as a QUIC `VarInt`.
    pub fn close(&self, code: u32, reason: &[u8]) -> Result<(), IoError> {
        let error_code = VarInt::from(code);
        self.inner.close(error_code, reason);
        Ok(())
    }
}

/// Extracts and validates the peer-negotiated ALPN plane from TLS handshake data.
fn negotiate_plane(connection: &Connection, allowed_planes: &[Plane]) -> Result<Plane, IoError> {
    let data = connection
        .handshake_data()
        .ok_or(IoError::Unsupported("QUIC handshake data unavailable"))?;
    let handshake = data
        .downcast::<noq::crypto::rustls::HandshakeData>()
        .map_err(|_| IoError::Unsupported("handshake did not use a rustls TLS session"))?;
    let protocol = handshake.protocol.ok_or(IoError::Unsupported(
        "peer did not negotiate an ALPN protocol",
    ))?;
    let plane = Plane::from_alpn(&protocol)
        .map_err(|_| IoError::Unsupported("peer negotiated an unknown ALPN plane"))?;
    if !allowed_planes.contains(&plane) {
        connection.close(VarInt::from_u32(0), b"alpn-plane-not-allowed");
        return Err(IoError::Unsupported(
            "peer negotiated an ALPN plane not allowed by session policy",
        ));
    }
    Ok(plane)
}

/// Live authenticated QUIC connection bound to a negotiated ALPN plane.
#[derive(Debug, Clone)]
pub struct LiveConnection {
    /// Underlying `noq` connection.
    inner: Connection,
    /// Negotiated/validated application plane.
    plane: Plane,
    /// Peer socket address captured during connect/accept.
    remote_address: SocketAddr,
}

impl LiveConnection {
    /// Returns the negotiated application plane.
    #[must_use]
    pub const fn plane(&self) -> Plane {
        self.plane
    }

    /// Returns the remote socket address.
    #[must_use]
    pub const fn remote_address(&self) -> SocketAddr {
        self.remote_address
    }

    /// Returns the negotiated maximum datagram payload size, if supported.
    #[must_use]
    pub fn max_datagram_size(&self) -> Option<usize> {
        self.inner.max_datagram_size()
    }

    /// Exports TLS keying material unique to this live QUIC connection.
    ///
    /// # Errors
    ///
    /// Returns a transport error if the handshake is incomplete or the exporter
    /// rejects the requested label/context.
    pub fn export_keying_material(
        &self,
        output: &mut [u8],
        label: &[u8],
        context: &[u8],
    ) -> Result<(), IoError> {
        self.inner
            .export_keying_material(output, label, context)
            .map_err(|_| IoError::Unsupported("TLS exporter unavailable"))
    }

    /// Opens a bidirectional QUIC stream.
    ///
    /// # Errors
    ///
    /// Returns connection/stream errors.
    pub async fn open_bi(&self) -> Result<LiveBiStream, IoError> {
        let (send, recv) = self
            .inner
            .open_bi()
            .await
            .map_err(|error| transport_failure("open bidirectional stream", error))?;
        Ok(LiveBiStream { send, recv })
    }

    /// Accepts the next peer-opened bidirectional QUIC stream.
    ///
    /// # Errors
    ///
    /// Returns connection/stream errors.
    pub async fn accept_bi(&self) -> Result<LiveBiStream, IoError> {
        let (send, recv) = self
            .inner
            .accept_bi()
            .await
            .map_err(|error| transport_failure("accept bidirectional stream", error))?;
        Ok(LiveBiStream { send, recv })
    }

    /// Sends one RFC 9221 unreliable QUIC datagram without copying `payload`.
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error if the payload exceeds the negotiated
    /// datagram limit or a transport error when the datagram is rejected.
    pub async fn send_datagram_bytes(&self, payload: Bytes) -> Result<(), IoError> {
        if let Some(limit) = self.max_datagram_size()
            && payload.len() > limit
        {
            return Err(IoError::InvalidConfig(
                "payload exceeds negotiated QUIC datagram size",
            ));
        }
        self.inner
            .send_datagram_wait(payload)
            .await
            .map_err(|error| transport_failure("send QUIC datagram", error))
    }

    /// Sends one RFC 9221 unreliable QUIC datagram.
    ///
    /// This is a thin wrapper over [`Self::send_datagram_bytes`].
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error if the payload exceeds the negotiated
    /// datagram limit or a transport error when the datagram is rejected.
    pub async fn send_datagram(&self, payload: &[u8]) -> Result<(), IoError> {
        self.send_datagram_bytes(Bytes::copy_from_slice(payload))
            .await
    }

    /// Receives the next QUIC datagram payload as `Bytes` without copying.
    ///
    /// # Errors
    ///
    /// Returns transport errors if the connection closes or datagram support is
    /// unavailable.
    pub async fn read_datagram_bytes(&self) -> Result<Bytes, IoError> {
        self.inner
            .read_datagram()
            .await
            .map_err(|error| transport_failure("read QUIC datagram", error))
    }

    /// Receives the next QUIC datagram payload.
    ///
    /// This is a thin wrapper over [`Self::read_datagram_bytes`].
    ///
    /// # Errors
    ///
    /// Returns transport errors if the connection closes or datagram support is
    /// unavailable.
    pub async fn read_datagram(&self) -> Result<Vec<u8>, IoError> {
        Ok(self.read_datagram_bytes().await?.to_vec())
    }

    /// Closes the connection with a QUIC application code and reason.
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error when `code` exceeds a QUIC `VarInt`.
    pub fn close(&self, code: u32, reason: &[u8]) -> Result<(), IoError> {
        let error_code = VarInt::from(code);
        self.inner.close(error_code, reason);
        Ok(())
    }
}

/// Live bidirectional QUIC stream pair.
#[derive(Debug)]
pub struct LiveBiStream {
    /// Outbound stream half.
    send: SendStream,
    /// Inbound stream half.
    recv: RecvStream,
}

impl LiveBiStream {
    /// Writes all bytes to the send half.
    ///
    /// # Errors
    ///
    /// Returns stream/connection write errors.
    pub async fn write_all(&mut self, bytes: &[u8]) -> Result<(), IoError> {
        self.send
            .write_all(bytes)
            .await
            .map_err(|error| transport_failure("stream write", error))
    }

    /// Gracefully finishes the send half.
    ///
    /// # Errors
    ///
    /// Returns a stream/connection error if the stream is already closed.
    pub fn finish(&mut self) -> Result<(), IoError> {
        self.send
            .finish()
            .map_err(|error| transport_failure("stream finish", error))
    }

    /// Reads exactly `buffer.len()` bytes from the receive half.
    ///
    /// # Errors
    ///
    /// Returns stream/connection read errors.
    pub async fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), IoError> {
        self.recv
            .read_exact(buffer)
            .await
            .map_err(|error| transport_failure("stream read", error))
    }

    /// Reads the receive half to end with an explicit size limit.
    ///
    /// # Errors
    ///
    /// Returns stream/connection errors when the peer resets/closes or the
    /// response exceeds `size_limit`.
    pub async fn read_to_end(&mut self, size_limit: usize) -> Result<Vec<u8>, IoError> {
        self.recv
            .read_to_end(size_limit)
            .await
            .map_err(|error| transport_failure("stream read to end", error))
    }
}
