// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live DNS-over-QUIC (`DoQ`, RFC 9250) query backend using `noq`.
//!
//! Each query opens a TLS 1.3/QUIC connection with ALPN `"doq"`, sends one
//! two-byte length-prefixed DNS message on a bidirectional stream, verifies
//! and parses the response with `net-resolver`'s strict wire codec, and closes
//! the stream/connection. Timeouts are bounded and explicit.

use alloc::collections::BTreeMap;
use alloc::fmt;
use alloc::string::String;
use alloc::vec::Vec;
use core::net::SocketAddr;
use core::time::Duration;
use tokio::time::Instant;

use net_resolver::{
    DnsRecord, DoqQueryBackend, DoqUpstream, MAX_DNS_WIRE_BYTES, RecordType, ResolverError,
    decode_response, encode_query,
};
use net_transport_proto::TransportTuning;
use noq::rustls::RootCertStore;
use noq::{ConnectError, Connection, Endpoint, VarInt};

use crate::error::IoError;
use crate::live::build_client_config_with_alpn;

/// RFC 9250 DNS-over-QUIC ALPN protocol identifier.
pub const DOQ_ALPN: &[u8] = b"doq";
/// Default timeout applied to each `DoQ` handshake/query step.
pub const DEFAULT_DOQ_TIMEOUT: Duration = Duration::from_secs(5);
/// Idle lifetime after which a pooled upstream connection is closed.
const DOQ_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum pooled `DoQ` upstream connections retained by one client.
const MAX_DOQ_POOL_CONNECTIONS: usize = 32;

/// Cached QUIC connection to one `DoQ` upstream.
struct PooledConnection {
    /// Live QUIC connection carrying multiple DNS query streams.
    connection: Connection,
    /// Monotonic time when the connection was last used successfully.
    last_used: Instant,
}

/// Synchronous `DoQ` backend backed by a real `noq` endpoint/runtime.
pub struct LiveDoqClient {
    /// Dedicated current-thread tokio runtime owning endpoint tasks.
    runtime: tokio::runtime::Runtime,
    /// QUIC endpoint bound to an ephemeral local UDP port.
    endpoint: Endpoint,
    /// Client TLS/QUIC config with ALPN `doq`.
    client_config: noq::ClientConfig,
    /// Pooled connections keyed by upstream server name and address.
    connections: BTreeMap<(String, SocketAddr), PooledConnection>,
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

impl Drop for LiveDoqClient {
    fn drop(&mut self) {
        while let Some((_, entry)) = self.connections.pop_first() {
            entry.connection.close(VarInt::from_u32(0), b"doq-shutdown");
        }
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
            Endpoint::client(SocketAddr::from(([0, 0, 0, 0], 0)))?
        };
        Ok(Self {
            runtime,
            endpoint,
            client_config,
            connections: BTreeMap::new(),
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
    pub fn local_addr(&self) -> Result<SocketAddr, IoError> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Closes the oldest idle pooled connection when the pool is at capacity.
    fn evict_oldest_idle_if_full(&mut self) {
        if self.connections.len() < MAX_DOQ_POOL_CONNECTIONS {
            return;
        }
        let oldest = self
            .connections
            .iter()
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(key, _)| key.clone());
        if let Some(key) = oldest
            && let Some(entry) = self.connections.remove(&key)
        {
            entry
                .connection
                .close(VarInt::from_u32(0), b"doq-pool-full");
        }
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

        let now = Instant::now();
        let mut expired = Vec::new();
        for (key, entry) in &self.connections {
            if now.saturating_duration_since(entry.last_used) >= DOQ_POOL_IDLE_TIMEOUT
                || entry.connection.close_reason().is_some()
            {
                expired.push(key.clone());
            }
        }
        for key in expired {
            if let Some(entry) = self.connections.remove(&key) {
                entry.connection.close(VarInt::from_u32(0), b"doq-idle");
            }
        }

        let key = (String::from(upstream.server_name()), upstream.address());
        let reusable = self.connections.remove(&key).map(|entry| entry.connection);
        let endpoint = &self.endpoint;
        let config = &self.client_config;
        let timeout = self.timeout;
        let server_name = upstream.server_name();
        let address = upstream.address();
        let (result, kept_connection) = self.runtime.block_on(async {
            let candidate = match reusable {
                Some(existing) if existing.close_reason().is_none() => Some(existing),
                Some(existing) => {
                    existing.close(VarInt::from_u32(0), b"doq-closed");
                    None
                }
                None => None,
            };
            let active = match candidate {
                Some(existing) => existing,
                None => match connect_doq(endpoint, config, address, server_name, timeout).await {
                    Ok(created) => created,
                    Err(error) => return (Err(error), None),
                },
            };
            match run_query(&active, &framed, query_id, name, record_type, timeout).await {
                Ok(record) => (Ok(record), Some(active)),
                Err(error) => {
                    active.close(VarInt::from_u32(0), b"doq-error");
                    (Err(error), None)
                }
            }
        });
        if let Some(connection) = kept_connection {
            self.evict_oldest_idle_if_full();
            self.connections.insert(
                key,
                PooledConnection {
                    connection,
                    last_used: Instant::now(),
                },
            );
        }
        result
    }
}

/// Establishes a new `DoQ` QUIC connection within the step timeout.
async fn connect_doq(
    endpoint: &Endpoint,
    config: &noq::ClientConfig,
    address: SocketAddr,
    server_name: &str,
    timeout: Duration,
) -> Result<Connection, ResolverError> {
    let connecting = endpoint
        .connect_with(config.clone(), address, server_name)
        .map_err(|error| map_connect_error(&error))?;
    tokio::time::timeout(timeout, connecting)
        .await
        .map_err(|_| ResolverError::Backend("DoQ handshake timeout"))?
        .map_err(|_| ResolverError::Backend("DoQ handshake failed"))
}

/// Executes one query on a pooled connection and reads the framed response.
async fn run_query(
    connection: &Connection,
    framed: &[u8],
    query_id: u16,
    name: &str,
    record_type: RecordType,
    timeout: Duration,
) -> Result<Option<DnsRecord>, ResolverError> {
    let (mut send, mut recv) = tokio::time::timeout(timeout, connection.open_bi())
        .await
        .map_err(|_| ResolverError::Backend("DoQ stream open timeout"))?
        .map_err(|_| ResolverError::Backend("DoQ stream open failed"))?;
    tokio::time::timeout(timeout, send.write_all(framed))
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
    decode_response(query_id, name, record_type, &response)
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
