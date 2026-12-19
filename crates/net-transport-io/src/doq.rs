//! Live DNS-over-QUIC (`DoQ`, RFC 9250) query backend using `noq`.
//!
//! Each query opens a TLS 1.3/QUIC connection with ALPN `"doq"`, sends one
//! two-byte length-prefixed DNS message on a bidirectional stream, verifies
//! and parses the response with `net-resolver`'s strict wire codec, and closes
//! the stream/connection. Timeouts are bounded and explicit.

use alloc::fmt;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use net_resolver::{
    DnsRecord, DoqQueryBackend, DoqUpstream, MAX_DNS_WIRE_BYTES, RecordType, ResolverError,
    decode_response, encode_query,
};
use net_transport_proto::TransportTuning;
use noq::rustls::RootCertStore;
use noq::{ConnectError, Endpoint, VarInt};

use crate::error::IoError;
use crate::live::build_client_config_with_alpn;

/// RFC 9250 DNS-over-QUIC ALPN protocol identifier.
pub const DOQ_ALPN: &[u8] = b"doq";
/// Default timeout applied to each `DoQ` handshake/query step.
pub const DEFAULT_DOQ_TIMEOUT: Duration = Duration::from_secs(5);

/// Synchronous `DoQ` backend backed by a real `noq` endpoint/runtime.
pub struct LiveDoqClient {
    /// Dedicated current-thread tokio runtime owning endpoint tasks.
    runtime: tokio::runtime::Runtime,
    /// QUIC endpoint bound to an ephemeral local UDP port.
    endpoint: Endpoint,
    /// Client TLS/QUIC config with ALPN `doq`.
    client_config: noq::ClientConfig,
    /// Next DNS transaction ID.
    next_id: u16,
    /// Step timeout for handshake, stream, and response operations.
    timeout: Duration,
}

impl fmt::Debug for LiveDoqClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveDoqClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl LiveDoqClient {
    /// Creates a `DoQ` client trusting only the supplied TLS root certificates.
    ///
    /// # Errors
    ///
    /// Returns configuration/socket/runtime errors when the TLS/QUIC stack or
    /// local ephemeral UDP endpoint cannot be created.
    pub fn new(roots: RootCertStore) -> Result<Self, IoError> {
        let tuning = TransportTuning::default();
        let client_config = build_client_config_with_alpn(roots, &[DOQ_ALPN.to_vec()], &tuning)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(IoError::Io)?;
        let endpoint = {
            let _guard = runtime.enter();
            Endpoint::client(core::net::SocketAddr::from(([0, 0, 0, 0], 0)))?
        };
        Ok(Self {
            runtime,
            endpoint,
            client_config,
            next_id: 1,
            timeout: DEFAULT_DOQ_TIMEOUT,
        })
    }

    /// Overrides the per-step query timeout.
    ///
    /// # Errors
    ///
    /// Returns a configuration error for a zero timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, IoError> {
        if timeout.is_zero() {
            return Err(IoError::InvalidConfig("DoQ timeout must be non-zero"));
        }
        self.timeout = timeout;
        Ok(self)
    }

    /// Returns the configured per-step timeout.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the local endpoint address.
    ///
    /// # Errors
    ///
    /// Returns an OS error if the socket is closed.
    pub fn local_addr(&self) -> Result<core::net::SocketAddr, IoError> {
        Ok(self.endpoint.local_addr()?)
    }
}

impl DoqQueryBackend for LiveDoqClient {
    fn query(
        &mut self,
        upstream: &DoqUpstream,
        name: &str,
        record_type: RecordType,
    ) -> Result<Option<DnsRecord>, ResolverError> {
        let query_id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let wire = encode_query(query_id, name, record_type)?;
        let frame_len = u16::try_from(wire.len())
            .map_err(|_| ResolverError::InvalidEncoding("DNS query exceeds DoQ frame limit"))?;
        let mut framed = Vec::with_capacity(2_usize.saturating_add(wire.len()));
        framed.extend_from_slice(&frame_len.to_be_bytes());
        framed.extend_from_slice(&wire);

        let endpoint = &self.endpoint;
        let config = self.client_config.clone();
        let target_upstream = upstream.clone();
        let target_name = String::from(name);
        let timeout = self.timeout;
        self.runtime.block_on(async move {
            let connecting = endpoint
                .connect_with(
                    config,
                    target_upstream.address(),
                    target_upstream.server_name(),
                )
                .map_err(|error| map_connect_error(&error))?;
            let connection = tokio::time::timeout(timeout, connecting)
                .await
                .map_err(|_| ResolverError::Backend("DoQ handshake timeout"))?
                .map_err(|_| ResolverError::Backend("DoQ handshake failed"))?;
            let (mut send, mut recv) = tokio::time::timeout(timeout, connection.open_bi())
                .await
                .map_err(|_| ResolverError::Backend("DoQ stream open timeout"))?
                .map_err(|_| ResolverError::Backend("DoQ stream open failed"))?;
            tokio::time::timeout(timeout, send.write_all(&framed))
                .await
                .map_err(|_| ResolverError::Backend("DoQ query write timeout"))?
                .map_err(|_| ResolverError::Backend("DoQ query write failed"))?;
            send.finish()
                .map_err(|_| ResolverError::Backend("DoQ query finish failed"))?;

            let mut length_bytes = [0_u8; 2];
            tokio::time::timeout(timeout, recv.read_exact(&mut length_bytes))
                .await
                .map_err(|_| ResolverError::Backend("DoQ response length timeout"))?
                .map_err(|_| ResolverError::Backend("DoQ response length failed"))?;
            let response_len = usize::from(u16::from_be_bytes(length_bytes));
            if response_len == 0 || response_len > MAX_DNS_WIRE_BYTES {
                return Err(ResolverError::InvalidEncoding(
                    "DoQ response length out of bounds",
                ));
            }
            let mut response = alloc::vec![0_u8; response_len];
            tokio::time::timeout(timeout, recv.read_exact(&mut response))
                .await
                .map_err(|_| ResolverError::Backend("DoQ response read timeout"))?
                .map_err(|_| ResolverError::Backend("DoQ response read failed"))?;
            connection.close(VarInt::from_u32(0), b"doq-complete");
            decode_response(query_id, &target_name, record_type, &response)
        })
    }
}

/// Maps connection setup errors into static resolver backend errors.
const fn map_connect_error(error: &ConnectError) -> ResolverError {
    match error {
        ConnectError::NoDefaultClientConfig => ResolverError::Backend("DoQ client config missing"),
        ConnectError::InvalidServerName(_) => {
            ResolverError::InvalidConfig("DoQ server name invalid")
        }
        _ => ResolverError::Backend("DoQ connect setup failed"),
    }
}
