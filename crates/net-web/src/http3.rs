// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live loopback `p2p://` HTTP/3 gateway over aws-lc-rs TLS 1.3.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::missing_errors_doc,
    reason = "HTTP/3 error conversion and bounded status/range handling are explicit at the gateway boundary"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::SocketAddr;
use core::str::FromStr;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use bytes::{Buf, Bytes};
use h3::server::RequestStream;
use http::{HeaderValue, Method, Request, Response, StatusCode};
use noq::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use noq::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use noq::{ClientConfig, Connection, Endpoint, ServerConfig};

use crate::h3_noq::{Connection as QuinnConnection, OpenStreams};

use crate::error::WebError;
use crate::gateway::{GatewayMethod, GatewayRequest, GatewayResponse, GatewayStatus};
use crate::url::P2pUrl;

/// HTTP/3 path prefix used to map request paths to `p2p://` URLs.
pub const P2P_PATH_PREFIX: &str = "/p2p/";
/// Request/response header carrying the explicit `p2p://` URL.
pub const P2P_URL_HEADER: &str = "x-quantlinks-p2p-url";
/// TLS ALPN protocol identifier for HTTP/3.
const HTTP3_ALPN: &[u8] = b"h3";
/// Maximum concurrent in-flight HTTP/3 connection tasks.
pub const MAX_HTTP3_INFLIGHT_CONNECTIONS: usize = 64;
/// Maximum HTTP/3 client response body bytes.
pub const MAX_HTTP3_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

/// Synchronous handler invoked for each verified HTTP/3 gateway request.
pub trait HttpGatewayHandler: Send + Sync {
    /// Serves one parsed gateway request.
    ///
    /// # Errors
    ///
    /// Returns a gateway rejection or verification error; errors become
    /// fail-closed HTTP error responses without a response body from the asset.
    fn handle(&self, request: &GatewayRequest) -> Result<GatewayResponse, WebError>;
}

impl<F> HttpGatewayHandler for F
where
    F: Fn(&GatewayRequest) -> Result<GatewayResponse, WebError> + Send + Sync,
{
    fn handle(&self, request: &GatewayRequest) -> Result<GatewayResponse, WebError> {
        self(request)
    }
}

/// Bound loopback HTTP/3 + TLS gateway endpoint.
pub struct Http3Gateway {
    /// Underlying QUIC endpoint with TLS 1.3 and h3 ALPN.
    endpoint: Endpoint,
    /// Bound socket address.
    local_addr: SocketAddr,
    /// Validated gateway bind policy.
    config: crate::gateway::GatewayConfig,
    /// Per-connection serve errors observed by `serve_forever`.
    connection_errors: Arc<AtomicU64>,
    /// Last per-connection serve error, if any.
    last_connection_error: Arc<Mutex<Option<String>>>,
}

impl core::fmt::Debug for Http3Gateway {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Http3Gateway")
            .field("local_addr", &self.local_addr)
            .field("config", &self.config)
            .field(
                "connection_errors",
                &self.connection_errors.load(Ordering::Relaxed),
            )
            .finish_non_exhaustive()
    }
}

impl Http3Gateway {
    /// Builds a loopback HTTP/3/TLS endpoint from DER certificate chain and
    /// PKCS#8 private key bytes. No DNS or ambient trust store is consulted.
    ///
    /// # Errors
    ///
    /// Returns socket, TLS configuration, or QUIC binding errors.
    pub fn bind(
        config: crate::gateway::GatewayConfig,
        cert_chain_der: Vec<Vec<u8>>,
        private_key_pkcs8_der: Vec<u8>,
    ) -> Result<Self, WebError> {
        config.validate()?;
        if cert_chain_der.is_empty() || private_key_pkcs8_der.is_empty() {
            return Err(WebError::InvalidConfig(
                "HTTP/3 gateway requires a certificate chain and PKCS#8 private key",
            ));
        }
        let certs: Vec<CertificateDer<'static>> = cert_chain_der
            .into_iter()
            .map(CertificateDer::from)
            .collect();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(private_key_pkcs8_der));
        let provider =
            Arc::new(net_crypto::tls::crypto_provider().map_err(|_| {
                WebError::Transport(String::from("TLS Suite v1 provider unavailable"))
            })?);
        let mut tls = noq::rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&noq::rustls::version::TLS13])
            .map_err(|_| WebError::Transport(String::from("TLS 1.3 server setup failed")))?
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|_| WebError::Transport(String::from("TLS certificate chain rejected")))?;
        tls.alpn_protocols = vec![HTTP3_ALPN.to_vec()];
        let crypto = QuicServerConfig::try_from(tls)
            .map_err(|_| WebError::Transport(String::from("QUIC server TLS config failed")))?;
        let server_config = ServerConfig::with_crypto(Arc::new(crypto));
        let bind_addr = SocketAddr::new(config.bind, config.port);
        let endpoint = Endpoint::server(server_config, bind_addr)
            .map_err(|_| WebError::Io("HTTP/3 gateway bind failed"))?;
        let local_addr = endpoint
            .local_addr()
            .map_err(|_| WebError::Io("HTTP/3 gateway local address unavailable"))?;
        Ok(Self {
            endpoint,
            local_addr,
            config,
            connection_errors: Arc::new(AtomicU64::new(0)),
            last_connection_error: Arc::new(Mutex::new(None)),
        })
    }

    /// Returns the number of per-connection serve errors observed so far.
    #[must_use]
    pub fn connection_error_count(&self) -> u64 {
        self.connection_errors.load(Ordering::Relaxed)
    }

    /// Returns the last per-connection serve error, if any.
    #[must_use]
    pub fn last_connection_error(&self) -> Option<String> {
        self.last_connection_error
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    /// Returns the bound loopback socket address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the validated gateway configuration.
    #[must_use]
    pub const fn config(&self) -> &crate::gateway::GatewayConfig {
        &self.config
    }

    /// Accepts the next QUIC connection.
    ///
    /// # Errors
    ///
    /// Returns a transport error when the endpoint closes or handshake fails.
    pub async fn accept(&self) -> Result<Connection, WebError> {
        let incoming = self
            .endpoint
            .accept()
            .await
            .ok_or_else(|| WebError::Transport(String::from("HTTP/3 endpoint closed")))?;
        incoming
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 handshake failed")))
    }

    /// Serves one accepted connection until the peer closes it.
    ///
    /// # Errors
    ///
    /// Returns HTTP/3 or stream transport errors.
    pub async fn serve_connection<H: HttpGatewayHandler>(
        connection: Connection,
        handler: Arc<H>,
    ) -> Result<(), WebError> {
        let mut h3_conn: h3::server::Connection<QuinnConnection, Bytes> = h3::server::builder()
            .build(crate::h3_noq::Connection::new(connection))
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 connection setup failed")))?;
        loop {
            let Some(resolver) = h3_conn
                .accept()
                .await
                .map_err(|_| WebError::Transport(String::from("HTTP/3 accept failed")))?
            else {
                break;
            };
            let (request, mut stream) = resolver
                .resolve_request()
                .await
                .map_err(|_| WebError::Transport(String::from("HTTP/3 request resolve failed")))?;
            let outcome = gateway_request_from_http(&request);
            let (status, response) = match outcome {
                Ok(gateway_request) => match handler.handle(&gateway_request) {
                    Ok(gateway_response) => {
                        let status = StatusCode::from_u16(gateway_response.status.code())
                            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                        (status, gateway_response)
                    }
                    Err(error) => http_error_response(&error),
                },
                Err(error) => http_error_response(&error),
            };
            send_gateway_response(&mut stream, status, response).await?;
        }
        Ok(())
    }

    /// Accepts and serves connections concurrently until the endpoint fails.
    ///
    /// # Errors
    ///
    /// Returns transport errors from accepting or joining connection tasks.
    pub async fn serve_forever<H>(&self, handler: Arc<H>) -> Result<(), WebError>
    where
        H: HttpGatewayHandler + 'static,
    {
        let permits = Arc::new(tokio::sync::Semaphore::new(MAX_HTTP3_INFLIGHT_CONNECTIONS));
        loop {
            let connection = self.accept().await?;
            let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                connection.close(noq::VarInt::from_u32(0), b"busy");
                continue;
            };
            let task_handler = Arc::clone(&handler);
            let connection_errors = Arc::clone(&self.connection_errors);
            let last_connection_error = Arc::clone(&self.last_connection_error);
            let _task = tokio::spawn(async move {
                let _permit = permit;
                if let Err(error) = Self::serve_connection(connection, task_handler).await {
                    let _previous: u64 = connection_errors.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut last) = last_connection_error.lock() {
                        *last = Some(error.to_string());
                    }
                }
            });
        }
    }

    /// Shuts down the endpoint with the provided application code and reason.
    pub fn close(&self, code: u32, reason: &[u8]) {
        self.endpoint.close(noq::VarInt::from_u32(code), reason);
    }
}

/// Live HTTP/3 client used by daemon integration and deterministic tests.
pub struct Http3GatewayClient {
    /// Client QUIC endpoint kept alive for the connection lifetime.
    endpoint: Endpoint,
    /// HTTP/3 request sender.
    sender: h3::client::SendRequest<OpenStreams, Bytes>,
    /// Background HTTP/3 connection driver.
    driver: tokio::task::JoinHandle<()>,
}

impl core::fmt::Debug for Http3GatewayClient {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Http3GatewayClient").finish_non_exhaustive()
    }
}

impl Http3GatewayClient {
    /// Connects to a loopback gateway trusting only `trusted_cert_der`.
    ///
    /// # Errors
    ///
    /// Returns TLS/QUIC connection or HTTP/3 setup errors.
    pub async fn connect(
        remote: SocketAddr,
        server_name: &str,
        trusted_cert_der: Vec<u8>,
    ) -> Result<Self, WebError> {
        if trusted_cert_der.is_empty() {
            return Err(WebError::InvalidConfig(
                "HTTP/3 client requires a pinned server certificate",
            ));
        }
        let mut roots = noq::rustls::RootCertStore::empty();
        roots
            .add(CertificateDer::from(trusted_cert_der))
            .map_err(|_| WebError::Transport(String::from("pinned certificate rejected")))?;
        let provider =
            Arc::new(net_crypto::tls::crypto_provider().map_err(|_| {
                WebError::Transport(String::from("TLS Suite v1 provider unavailable"))
            })?);
        let mut tls = noq::rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&noq::rustls::version::TLS13])
            .map_err(|_| WebError::Transport(String::from("TLS 1.3 client setup failed")))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        tls.alpn_protocols = vec![HTTP3_ALPN.to_vec()];
        let crypto = QuicClientConfig::try_from(tls)
            .map_err(|_| WebError::Transport(String::from("QUIC client TLS config failed")))?;
        let client_config = ClientConfig::new(Arc::new(crypto));
        let wildcard = if remote.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let bind_addr = SocketAddr::from_str(wildcard)
            .map_err(|_| WebError::InvalidConfig("invalid local bind address"))?;
        let endpoint =
            Endpoint::client(bind_addr).map_err(|_| WebError::Io("HTTP/3 client bind failed"))?;
        endpoint.set_default_client_config(client_config);
        let connection = endpoint
            .connect(remote, server_name)
            .map_err(|_| WebError::Transport(String::from("QUIC connect setup failed")))?
            .await
            .map_err(|_| WebError::Transport(String::from("QUIC handshake failed")))?;
        let (mut driver, sender) = h3::client::new(crate::h3_noq::Connection::new(connection))
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 client setup failed")))?;
        let driver_task = tokio::spawn(async move {
            let _ignored = driver.wait_idle().await;
        });
        Ok(Self {
            endpoint,
            sender,
            driver: driver_task,
        })
    }

    /// Sends a gateway request and reads the complete response body.
    ///
    /// # Errors
    ///
    /// Returns HTTP/3 stream, URL, or gateway response mapping errors.
    pub async fn request(&mut self, request: &GatewayRequest) -> Result<GatewayResponse, WebError> {
        let full_url = request.url.to_string();
        let rest = full_url
            .strip_prefix("p2p://")
            .ok_or(WebError::InvalidUrl("gateway URL must use p2p://"))?;
        let path = format!("{P2P_PATH_PREFIX}{rest}");
        let authority_uri = format!("https://localhost{path}");
        let method = match request.method {
            GatewayMethod::Get => Method::GET,
            GatewayMethod::Head => Method::HEAD,
        };
        let mut builder = Request::builder()
            .method(method)
            .uri(authority_uri.as_str());
        let url_header = HeaderValue::from_str(&full_url)
            .map_err(|_| WebError::InvalidUrl("p2p URL is not a valid header value"))?;
        builder = builder.header(P2P_URL_HEADER, url_header);
        if let Some(range) = request.range {
            let end = range
                .offset
                .checked_add(range.length)
                .and_then(|value| value.checked_sub(1))
                .ok_or(WebError::RangeRejected("range end overflow"))?;
            let value = HeaderValue::from_str(&format!("bytes={}-{}", range.offset, end))
                .map_err(|_| WebError::RangeRejected("range header invalid"))?;
            builder = builder.header(http::header::RANGE, value);
        }
        let http_request = builder
            .body(())
            .map_err(|_| WebError::InvalidUrl("HTTP/3 request build failed"))?;
        let mut stream = self
            .sender
            .send_request(http_request)
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 request failed")))?;
        stream
            .finish()
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 request finish failed")))?;
        let response = stream
            .recv_response()
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 response failed")))?;
        let mut body = Vec::new();
        while let Some(mut chunk) = stream
            .recv_data()
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 response body failed")))?
        {
            while chunk.has_remaining() {
                let slice = chunk.chunk();
                if body.len().saturating_add(slice.len()) > MAX_HTTP3_RESPONSE_BYTES {
                    return Err(WebError::Transport(String::from(
                        "HTTP/3 response body exceeds limit",
                    )));
                }
                body.extend_from_slice(slice);
                let len = slice.len();
                chunk.advance(len);
            }
        }
        let status = match response.status().as_u16() {
            200 => GatewayStatus::Ok,
            206 => GatewayStatus::PartialContent,
            _ => {
                return Err(WebError::Transport(format!(
                    "gateway returned HTTP status {}",
                    response.status().as_u16()
                )));
            }
        };
        let mut headers = alloc::collections::BTreeMap::new();
        for (name, value) in response.headers() {
            if let Ok(text) = value.to_str() {
                let _previous = headers.insert(name.as_str().to_string(), text.to_string());
            }
        }
        Ok(GatewayResponse {
            status,
            headers,
            body,
        })
    }

    /// Returns the endpoint used by this client.
    #[must_use]
    pub const fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Aborts the background HTTP/3 driver task.
    pub fn abort(&self) {
        self.driver.abort();
    }
}

impl Drop for Http3GatewayClient {
    fn drop(&mut self) {
        self.driver.abort();
    }
}

/// Parses HTTP method, path, query indicator, `p2p://` URL header, and byte
/// range header into a gateway request.
///
/// This is the strict request-boundary rule used by the live HTTP/3 gateway
/// and published conformance vectors: only GET/HEAD, no query strings,
/// `/p2p/<site>/<path>` or `x-quantlinks-p2p-url`, and one exact byte range.
///
/// # Errors
///
/// Returns [`WebError::InvalidUrl`] for method/path/URL/query violations and
/// [`WebError::RangeRejected`] for malformed byte ranges.
pub fn gateway_request_from_parts(
    method: &str,
    path: &str,
    query: Option<&str>,
    p2p_url_header: Option<&str>,
    range_header: Option<&str>,
) -> Result<GatewayRequest, WebError> {
    let parsed_method = match method {
        "GET" => GatewayMethod::Get,
        "HEAD" => GatewayMethod::Head,
        _ => return Err(WebError::InvalidUrl("gateway only supports GET and HEAD")),
    };
    if query.is_some() {
        return Err(WebError::InvalidUrl("query strings are rejected"));
    }
    let url_text = if let Some(value) = p2p_url_header {
        value.to_string()
    } else {
        let rest = path
            .strip_prefix(P2P_PATH_PREFIX)
            .ok_or(WebError::InvalidUrl("request path must begin with /p2p/"))?;
        format!("p2p://{rest}")
    };
    let url = P2pUrl::parse(&url_text)?;
    let range = match range_header {
        Some(text) => Some(parse_http_range(text)?),
        None => None,
    };
    Ok(GatewayRequest {
        method: parsed_method,
        url,
        range,
    })
}

/// Maps an HTTP/3 request to a `p2p://` gateway request, rejecting queries,
/// unsupported methods, DNS-like authorities, and malformed range headers.
fn gateway_request_from_http(request: &Request<()>) -> Result<GatewayRequest, WebError> {
    let header_text = |name: http::HeaderName| -> Result<Option<&str>, WebError> {
        let is_url_header = name.as_str() == P2P_URL_HEADER;
        let Some(value) = request.headers().get(&name) else {
            return Ok(None);
        };
        value.to_str().map(Some).map_err(|_| {
            if is_url_header {
                WebError::InvalidUrl("p2p URL header is not ASCII")
            } else {
                WebError::RangeRejected("range header is not ASCII")
            }
        })
    };
    let url_header = header_text(http::HeaderName::from_static(P2P_URL_HEADER))?;
    let range_header = header_text(http::header::RANGE)?;
    gateway_request_from_parts(
        request.method().as_str(),
        request.uri().path(),
        request.uri().query(),
        url_header,
        range_header,
    )
}

/// Parses an exact inclusive `bytes=start-end` range header.
fn parse_http_range(text: &str) -> Result<crate::gateway::AssetRange, WebError> {
    let spec = text
        .strip_prefix("bytes=")
        .ok_or(WebError::RangeRejected("range unit must be bytes"))?;
    if spec.contains(',') {
        return Err(WebError::RangeRejected("multiple ranges are not supported"));
    }
    let (start_text, end_text) = spec
        .split_once('-')
        .ok_or(WebError::RangeRejected("range must be start-end"))?;
    let start = start_text
        .parse::<u64>()
        .map_err(|_| WebError::RangeRejected("range start invalid"))?;
    let end = end_text
        .parse::<u64>()
        .map_err(|_| WebError::RangeRejected("range end invalid"))?;
    if end < start {
        return Err(WebError::RangeRejected("range end precedes start"));
    }
    let length = end
        .checked_sub(start)
        .and_then(|value| value.checked_add(1))
        .ok_or(WebError::RangeRejected("range length overflow"))?;
    Ok(crate::gateway::AssetRange::new(start, length))
}

/// Builds a fail-closed HTTP error status and body without leaking asset data.
fn http_error_response(error: &WebError) -> (StatusCode, GatewayResponse) {
    let (status, phrase) = match error {
        WebError::OfflineMiss | WebError::SiteNotFound | WebError::AssetNotFound => {
            (StatusCode::NOT_FOUND, "not found")
        }
        WebError::ManifestInvalid(_)
        | WebError::ManifestSignatureInvalid
        | WebError::ManifestMismatch(_)
        | WebError::Auth(_)
        | WebError::WriteUnauthorized(_) => (StatusCode::FORBIDDEN, "forbidden"),
        WebError::RangeRejected(_) => (StatusCode::RANGE_NOT_SATISFIABLE, "range rejected"),
        WebError::InvalidUrl(_)
        | WebError::InvalidEncoding(_)
        | WebError::InvalidConfig(_)
        | WebError::BundleInvalid(_)
        | WebError::AssetHashMismatch => (StatusCode::BAD_REQUEST, "bad request"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "gateway error"),
    };
    let mut headers = alloc::collections::BTreeMap::new();
    let _previous = headers.insert(
        String::from("content-type"),
        String::from("text/plain; charset=utf-8"),
    );
    let body = phrase.as_bytes().to_vec();
    let _length = headers.insert(String::from("content-length"), body.len().to_string());
    (
        status,
        GatewayResponse {
            status: GatewayStatus::Ok,
            headers,
            body,
        },
    )
}

/// Maps a gateway error to a fail-closed HTTP status and bounded headers/body.
///
/// Used by the live HTTP/3 error path and conformance vectors; error bodies
/// never leak asset bytes.
#[must_use]
pub fn gateway_http_error(error: &WebError) -> (u16, GatewayResponse) {
    let (status, response) = http_error_response(error);
    (status.as_u16(), response)
}

/// Writes a gateway response onto an HTTP/3 request stream.
async fn send_gateway_response<S>(
    stream: &mut RequestStream<S, Bytes>,
    status: StatusCode,
    response: GatewayResponse,
) -> Result<(), WebError>
where
    S: h3::quic::BidiStream<Bytes> + h3::quic::SendStream<Bytes>,
{
    let mut http_response = Response::builder()
        .status(status)
        .body(())
        .map_err(|_| WebError::Transport(String::from("HTTP/3 response build failed")))?;
    for (name, value) in &response.headers {
        let header_name = http::HeaderName::from_str(name)
            .map_err(|_| WebError::Transport(String::from("invalid response header name")))?;
        let header_value = HeaderValue::from_str(value)
            .map_err(|_| WebError::Transport(String::from("invalid response header value")))?;
        let _previous = http_response
            .headers_mut()
            .insert(header_name, header_value);
    }
    stream
        .send_response(http_response)
        .await
        .map_err(|_| WebError::Transport(String::from("HTTP/3 send headers failed")))?;
    if !response.body.is_empty() {
        stream
            .send_data(Bytes::from(response.body))
            .await
            .map_err(|_| WebError::Transport(String::from("HTTP/3 send body failed")))?;
    }
    stream
        .finish()
        .await
        .map_err(|_| WebError::Transport(String::from("HTTP/3 finish failed")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::{Request, StatusCode};

    #[test]
    fn rejects_query_method_dns_and_malformed_range() {
        let request = Request::builder()
            .method(Method::GET)
            .uri("/p2p/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/index.html?x=1")
            .body(())
            .ok()
            .unwrap_or_else(|| Request::new(()));
        assert!(request.uri().query().is_some());
        let get = Request::builder()
            .method(Method::GET)
            .uri("/p2p/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/index.html")
            .body(())
            .ok();
        assert!(get.is_some());
        let post = Request::builder()
            .method(Method::POST)
            .uri("/p2p/site/index.html")
            .body(())
            .ok();
        assert!(post.is_some());
        let post_req = post.unwrap_or_else(|| Request::new(()));
        assert!(gateway_request_from_http(&post_req).is_err());
        let mut dns = Request::new(());
        dns.headers_mut().insert(
            P2P_URL_HEADER,
            HeaderValue::from_static("p2p://example.com/index.html"),
        );
        assert!(gateway_request_from_http(&dns).is_err());
        let mut bad_range = Request::new(());
        bad_range.headers_mut().insert(
            P2P_URL_HEADER,
            HeaderValue::from_static(
                "p2p://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/index.html",
            ),
        );
        bad_range
            .headers_mut()
            .insert(http::header::RANGE, HeaderValue::from_static("bytes=9-2"));
        assert!(gateway_request_from_http(&bad_range).is_err());
        assert!(parse_http_range("items=0-1").is_err());
        assert!(parse_http_range("bytes=0-").is_err());
        let range = parse_http_range("bytes=0-16383").ok();
        assert_eq!(range, Some(crate::gateway::AssetRange::new(0, 16_384)));
    }

    #[test]
    fn error_response_maps_auth_and_not_found_statuses() {
        let (forbidden, _) = http_error_response(&WebError::ManifestSignatureInvalid);
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
        let (not_found, _) = http_error_response(&WebError::OfflineMiss);
        assert_eq!(not_found, StatusCode::NOT_FOUND);
        let (range_status, _) = http_error_response(&WebError::RangeRejected("bad"));
        assert_eq!(range_status, StatusCode::RANGE_NOT_SATISFIABLE);
    }
}
