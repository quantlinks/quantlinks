// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local gRPC IPC over Unix Domain Sockets and Windows Named Pipes via
//! `interprocess` and tonic. Keeps the tonic transport seam explicit so a
//! future gRPC crate migration only touches this module.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll};

use http::uri::PathAndQuery;
use hyper_util::rt::TokioIo;
use interprocess::local_socket::tokio::{Listener as LocalListener, Stream as LocalStream};
use interprocess::local_socket::traits::tokio::Listener as _;
use interprocess::local_socket::{ConnectOptions, ListenerOptions};
use prost::Message;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_stream::wrappers::ReceiverStream;
use tonic::server::{Grpc, NamedService, UnaryService};
use tonic::transport::server::Connected;
use tonic::{Request, Response, Status};
use tonic_prost::ProstCodec;
use tower_service::Service;

use crate::error::PluginError;

/// gRPC service name.
pub const PLUGIN_IPC_SERVICE_NAME: &str = "p2p.plugins.v1.PluginIpc";
/// gRPC path for `Invoke`.
pub const PLUGIN_IPC_INVOKE_PATH: &str = "/p2p.plugins.v1.PluginIpc/Invoke";
/// gRPC path for `Health`.
pub const PLUGIN_IPC_HEALTH_PATH: &str = "/p2p.plugins.v1.PluginIpc/Health";

/// Local IPC request message (mirrors `proto/plugins.proto`).
#[derive(Clone, PartialEq, Eq, Message)]
pub struct IpcRequest {
    /// Operation name.
    #[prost(string, tag = "1")]
    pub method: String,
    /// Opaque request payload.
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
    /// Idempotency/correlation request identifier.
    #[prost(string, tag = "3")]
    pub request_id: String,
}

/// Local IPC response message (mirrors `proto/plugins.proto`).
#[derive(Clone, PartialEq, Eq, Message)]
pub struct IpcResponse {
    /// Numeric status code.
    #[prost(int32, tag = "1")]
    pub status: i32,
    /// Opaque response payload.
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
    /// Error text when status is non-zero.
    #[prost(string, tag = "3")]
    pub error: String,
}

/// Health request message.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct HealthRequest {
    /// Plugin identifier.
    #[prost(string, tag = "1")]
    pub plugin_id: String,
}

/// Health response message.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct HealthResponse {
    /// Plugin identifier.
    #[prost(string, tag = "1")]
    pub plugin_id: String,
    /// Lifecycle status name.
    #[prost(string, tag = "2")]
    pub status: String,
    /// Fuel used.
    #[prost(uint64, tag = "3")]
    pub fuel_used: u64,
    /// Disk bytes charged.
    #[prost(uint64, tag = "4")]
    pub disk_bytes: u64,
}

/// Companion-daemon gRPC service trait.
#[tonic::async_trait]
pub trait PluginIpcService: Send + Sync + 'static {
    /// Handles an Invoke RPC.
    ///
    /// # Errors
    ///
    /// Returns a gRPC status on invalid or unauthorized requests.
    async fn invoke(&self, request: IpcRequest) -> Result<IpcResponse, Status>;

    /// Handles a Health RPC.
    ///
    /// # Errors
    ///
    /// Returns a gRPC status when the plugin is unknown.
    async fn health(&self, request: HealthRequest) -> Result<HealthResponse, Status>;
}

/// Tonic server service wrapper for `PluginIpcService`.
pub struct PluginIpcServer<S> {
    /// Shared service implementation.
    service: Arc<S>,
}

impl<S> core::fmt::Debug for PluginIpcServer<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PluginIpcServer").finish()
    }
}

impl<S> Clone for PluginIpcServer<S> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
        }
    }
}

impl<S> PluginIpcServer<S> {
    /// Creates a server wrapper around a service implementation.
    #[must_use]
    pub fn new(service: S) -> Self {
        Self {
            service: Arc::new(service),
        }
    }
}

impl<S> NamedService for PluginIpcServer<S> {
    const NAME: &'static str = PLUGIN_IPC_SERVICE_NAME;
}

/// Unary invoke adapter for tonic's `Grpc::unary`.
struct InvokeUnary<S> {
    /// Shared service implementation.
    service: Arc<S>,
}

impl<S: PluginIpcService> UnaryService<IpcRequest> for InvokeUnary<S> {
    type Response = IpcResponse;
    type Future = Pin<Box<dyn Future<Output = Result<Response<IpcResponse>, Status>> + Send>>;

    fn call(&mut self, request: Request<IpcRequest>) -> Self::Future {
        let service = Arc::clone(&self.service);
        Box::pin(async move {
            let response = service.invoke(request.into_inner()).await?;
            Ok(Response::new(response))
        })
    }
}

/// Unary health adapter for tonic's `Grpc::unary`.
struct HealthUnary<S> {
    /// Shared service implementation.
    service: Arc<S>,
}

impl<S: PluginIpcService> UnaryService<HealthRequest> for HealthUnary<S> {
    type Response = HealthResponse;
    type Future = Pin<Box<dyn Future<Output = Result<Response<HealthResponse>, Status>> + Send>>;

    fn call(&mut self, request: Request<HealthRequest>) -> Self::Future {
        let service = Arc::clone(&self.service);
        Box::pin(async move {
            let response = service.health(request.into_inner()).await?;
            Ok(Response::new(response))
        })
    }
}

impl<S, B> Service<http::Request<B>> for PluginIpcServer<S>
where
    S: PluginIpcService,
    B: http_body::Body + Send + 'static,
    B::Error: Into<tonic::codegen::StdError> + Send,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = core::convert::Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        let service = Arc::clone(&self.service);
        let path = request.uri().path().to_string();
        Box::pin(async move {
            let mut grpc = Grpc::new(ProstCodec::<IpcResponse, IpcRequest>::default());
            let response = match path.as_str() {
                PLUGIN_IPC_INVOKE_PATH => grpc.unary(InvokeUnary { service }, request).await,
                PLUGIN_IPC_HEALTH_PATH => {
                    let mut health_grpc =
                        Grpc::new(ProstCodec::<HealthResponse, HealthRequest>::default());
                    health_grpc.unary(HealthUnary { service }, request).await
                }
                _ => Status::unimplemented("unknown PluginIpc method").into_http(),
            };
            Ok(response)
        })
    }
}

/// Local IPC endpoint name (UDS path on Unix, Named Pipe name on Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalIpcEndpoint {
    /// Filesystem socket path or namespaced pipe name.
    name: String,
}

impl LocalIpcEndpoint {
    /// Creates a validated endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::InvalidConfig`] for empty/oversized/control names.
    pub fn new(name: &str) -> Result<Self, PluginError> {
        if name.is_empty() || name.len() > 200 {
            return Err(PluginError::InvalidConfig(
                "local IPC endpoint must be 1-200 bytes",
            ));
        }
        if name.chars().any(|ch| ch.is_control() || ch == '\0') {
            return Err(PluginError::InvalidConfig(
                "local IPC endpoint contains control characters",
            ));
        }
        Ok(Self {
            name: String::from(name),
        })
    }

    /// Returns the endpoint name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Local IPC stream wrapper implementing Tokio async I/O and tonic `Connected`.
pub struct LocalIpcStream {
    /// Underlying interprocess local socket stream.
    inner: LocalStream,
}

impl core::fmt::Debug for LocalIpcStream {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LocalIpcStream").finish()
    }
}

impl AsyncRead for LocalIpcStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for LocalIpcStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl Connected for LocalIpcStream {
    type ConnectInfo = ();

    fn connect_info(&self) -> Self::ConnectInfo {}
}

/// Local IPC listener bound to a UDS path or Named Pipe name.
pub struct LocalIpcListener {
    /// Endpoint descriptor.
    endpoint: LocalIpcEndpoint,
    /// Bound interprocess listener.
    listener: LocalListener,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts underlying listener internals"
)]
impl core::fmt::Debug for LocalIpcListener {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LocalIpcListener")
            .field("endpoint", &self.endpoint)
            .finish()
    }
}

impl LocalIpcListener {
    /// Binds a local IPC listener with restrictive Unix socket permissions.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for bind failures.
    pub fn bind(endpoint: &LocalIpcEndpoint) -> Result<Self, PluginError> {
        #[cfg(unix)]
        prepare_unix_socket_parent(endpoint)?;
        #[cfg(unix)]
        let bind_guard = unix_bind_lock()
            .lock()
            .map_err(|_| PluginError::Ipc(String::from("socket bind lock poisoned")))?;
        #[cfg(all(
            unix,
            not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
        ))]
        let previous_umask = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o177));
        let bind_result = listener_options(endpoint).and_then(|options| {
            options
                .create_tokio()
                .map_err(|error| PluginError::Ipc(format!("bind failed: {error}")))
        });
        #[cfg(all(
            unix,
            not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))
        ))]
        {
            let _restored = rustix::process::umask(previous_umask);
        }
        #[cfg(unix)]
        drop(bind_guard);
        let listener = bind_result?;
        Ok(Self {
            endpoint: endpoint.clone(),
            listener,
        })
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalIpcEndpoint {
        &self.endpoint
    }

    /// Accepts one local IPC connection.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for accept failures.
    pub async fn accept(&self) -> Result<LocalIpcStream, PluginError> {
        let stream = self
            .listener
            .accept()
            .await
            .map_err(|error| PluginError::Ipc(format!("accept failed: {error}")))?;
        Ok(LocalIpcStream { inner: stream })
    }

    /// Serves a tonic gRPC service until `shutdown` completes.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for transport errors.
    pub async fn serve_grpc<S, F>(self, service: S, shutdown: F) -> Result<(), PluginError>
    where
        S: PluginIpcService,
        F: Future<Output = ()> + Send + 'static,
    {
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        let listener = self.listener;
        let accept_task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok(stream) => {
                        if tx.send(Ok(LocalIpcStream { inner: stream })).await.is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        if tx.send(Err(error)).await.is_err() {
                            break;
                        }
                        break;
                    }
                }
            }
        });
        let result = tonic::transport::Server::builder()
            .add_service(PluginIpcServer::new(service))
            .serve_with_incoming_shutdown(ReceiverStream::new(rx), shutdown)
            .await
            .map_err(|error| PluginError::Ipc(format!("grpc server failed: {error}")));
        accept_task.abort();
        result
    }
}

/// Connects to a local IPC endpoint.
///
/// # Errors
///
/// Returns [`PluginError::Ipc`] for connection failures.
pub async fn connect_local(endpoint: &LocalIpcEndpoint) -> Result<LocalIpcStream, PluginError> {
    let stream = connect_io(endpoint)
        .await
        .map_err(|error| PluginError::Ipc(format!("connect failed: {error}")))?;
    Ok(stream)
}

/// Tonic client for the local `PluginIpc` gRPC service.
#[derive(Debug, Clone)]
pub struct PluginIpcClient {
    /// Tonic channel over the local socket stream.
    channel: tonic::transport::Channel,
}

impl PluginIpcClient {
    /// Connects to a local IPC endpoint over UDS or Named Pipe.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for connection/channel errors.
    pub async fn connect(endpoint: &LocalIpcEndpoint) -> Result<Self, PluginError> {
        let connector = LocalIpcConnector {
            endpoint: endpoint.clone(),
        };
        let channel = tonic::transport::Endpoint::from_static("http://[::]:50051")
            .connect_with_connector(connector)
            .await
            .map_err(|error| PluginError::Ipc(format!("channel connect failed: {error}")))?;
        Ok(Self { channel })
    }

    /// Calls the `Invoke` RPC.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for transport or gRPC status errors.
    pub async fn invoke(&mut self, request: IpcRequest) -> Result<IpcResponse, PluginError> {
        let mut grpc = tonic::client::Grpc::new(self.channel.clone());
        grpc.ready()
            .await
            .map_err(|error| PluginError::Ipc(format!("grpc client not ready: {error}")))?;
        let response = grpc
            .unary(
                Request::new(request),
                PathAndQuery::from_static(PLUGIN_IPC_INVOKE_PATH),
                ProstCodec::<IpcRequest, IpcResponse>::default(),
            )
            .await
            .map_err(|status| PluginError::Ipc(format!("invoke rpc failed: {status}")))?;
        Ok(response.into_inner())
    }

    /// Calls the `Health` RPC.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Ipc`] for transport or gRPC status errors.
    pub async fn health(&mut self, request: HealthRequest) -> Result<HealthResponse, PluginError> {
        let mut grpc = tonic::client::Grpc::new(self.channel.clone());
        grpc.ready()
            .await
            .map_err(|error| PluginError::Ipc(format!("grpc client not ready: {error}")))?;
        let response = grpc
            .unary(
                Request::new(request),
                PathAndQuery::from_static(PLUGIN_IPC_HEALTH_PATH),
                ProstCodec::<HealthRequest, HealthResponse>::default(),
            )
            .await
            .map_err(|status| PluginError::Ipc(format!("health rpc failed: {status}")))?;
        Ok(response.into_inner())
    }
}

/// Tonic connector for interprocess local sockets.
#[derive(Debug, Clone)]
struct LocalIpcConnector {
    /// Endpoint to connect to.
    endpoint: LocalIpcEndpoint,
}

impl Service<http::Uri> for LocalIpcConnector {
    type Response = TokioIo<LocalIpcStream>;
    type Error = std::io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: http::Uri) -> Self::Future {
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            let stream = connect_io(&endpoint).await?;
            Ok(TokioIo::new(stream))
        })
    }
}

/// Builds local socket listener options with ACL-safe Unix permissions.
fn listener_options(endpoint: &LocalIpcEndpoint) -> Result<ListenerOptions<'_>, PluginError> {
    let name = socket_name(endpoint)
        .map_err(|error| PluginError::Ipc(format!("endpoint name invalid: {error}")))?;
    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))]
    {
        use interprocess::os::unix::local_socket::ListenerOptionsExt;
        Ok(ListenerOptions::new().name(name).mode(0o600))
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd")))]
    {
        Ok(ListenerOptions::new().name(name))
    }
}

/// Serializes Unix socket binds that temporarily change the process umask.
#[cfg(unix)]
fn unix_bind_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    &LOCK
}

/// Ensures a Unix socket parent directory exists with owner-only permissions.
#[cfg(unix)]
fn prepare_unix_socket_parent(endpoint: &LocalIpcEndpoint) -> Result<(), PluginError> {
    use std::os::unix::fs::DirBuilderExt;
    let path = std::path::Path::new(endpoint.name());
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    if !parent.exists() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(parent).map_err(|error| {
            PluginError::Ipc(format!("socket directory create failed: {error}"))
        })?;
    }
    Ok(())
}

/// Converts an endpoint into an interprocess `Name`.
#[cfg(unix)]
fn socket_name(
    endpoint: &LocalIpcEndpoint,
) -> std::io::Result<interprocess::local_socket::Name<'_>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName};
    endpoint.name.as_str().to_fs_name::<GenericFilePath>()
}

/// Converts a Windows endpoint into a namespaced Named Pipe `Name`.
#[cfg(windows)]
fn socket_name(
    endpoint: &LocalIpcEndpoint,
) -> std::io::Result<interprocess::local_socket::Name<'_>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName};
    endpoint.name.as_str().to_ns_name::<GenericNamespaced>()
}

/// Async connect using interprocess options.
async fn connect_io(endpoint: &LocalIpcEndpoint) -> std::io::Result<LocalIpcStream> {
    let name = socket_name(endpoint)?;
    let stream = ConnectOptions::new().name(name).connect_tokio().await?;
    Ok(LocalIpcStream { inner: stream })
}
