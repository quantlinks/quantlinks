//! User-scoped local socket / Windows Named Pipe transport with OS peer
//! validation, per-launch bearer token, and JSON binding to `net-api`.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::io::{Read, Write};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use net_api::{
    ApplyConfigRequest, EmergencyStopRequest, GetNodeStatusRequest, GetOperationRequest,
    ListWorkloadsRequest, ListWorkloadsResponse, LogTailRequest, NodeApi, OperationHandle,
    PlanConfigRequest, WorkloadActionRequest, to_json,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;
use crate::local_auth::{PeerCredentials, PeerValidator, SessionToken};
use net_api::ApiStateSource;

/// Maximum accepted local IPC request/response line bytes.
pub const MAX_LOCAL_LINE_BYTES: usize = 1_048_576;

/// Local socket endpoint name (filesystem path on Unix, pipe name on Windows).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LocalEndpoint {
    /// Socket path or namespace name.
    name: String,
}

impl LocalEndpoint {
    /// Creates an endpoint from a path or namespace name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// Returns the endpoint name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the interprocess socket name on this platform.
    fn socket_name(&self) -> Result<Name<'_>, DaemonError> {
        #[cfg(unix)]
        {
            use interprocess::local_socket::{GenericFilePath, ToFsName};
            self.name
                .as_str()
                .to_fs_name::<GenericFilePath>()
                .map_err(|error| DaemonError::LocalIpc(error.to_string()))
        }
        #[cfg(windows)]
        {
            use interprocess::local_socket::{GenericNamespaced, ToNsName};
            self.name
                .as_str()
                .to_ns_name::<GenericNamespaced>()
                .map_err(|error| DaemonError::LocalIpc(error.to_string()))
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(DaemonError::LocalIpc(String::from(
                "local sockets unsupported on this platform",
            )))
        }
    }

    /// Builds the default endpoint under a state directory.
    #[must_use]
    pub fn for_state_dir(state_dir: &std::path::Path, role: &str) -> Self {
        #[cfg(unix)]
        {
            Self::new(
                state_dir
                    .join(alloc::format!("netd-{role}.sock"))
                    .display()
                    .to_string(),
            )
        }
        #[cfg(not(unix))]
        {
            let _state = state_dir;
            Self::new(alloc::format!("quantlinks-netd-{role}"))
        }
    }
}

/// Local IPC request envelope.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalRequest {
    /// Per-launch bearer token.
    pub bearer_token: String,
    /// RPC call.
    pub call: LocalCall,
}

impl LocalRequest {
    /// Creates a request envelope.
    #[must_use]
    pub fn new(bearer_token: &str, call: LocalCall) -> Self {
        Self {
            bearer_token: String::from(bearer_token),
            call,
        }
    }
}

/// Local RPC calls corresponding to `net-api` messages.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocalCall {
    /// Fetch node status.
    GetNodeStatus {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Plan a config change.
    PlanConfig {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Expected generation.
        expected_generation: u64,
        /// Desired TOML patch.
        desired_toml: String,
    },
    /// Apply a config change.
    ApplyConfig {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Expected generation.
        expected_generation: u64,
        /// Desired TOML patch.
        desired_toml: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// List workloads.
    ListWorkloads {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Perform a workload action.
    WorkloadAction {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Workload identifier.
        workload_id: String,
        /// Action name.
        action: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch an operation handle.
    GetOperation {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Operation identifier.
        operation_id: String,
    },
    /// Trigger emergency stop (destructive; scope required by `net-api`).
    EmergencyStop {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Reason.
        reason: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Return a bounded log tail.
    LogTail {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Maximum lines.
        max_lines: u32,
    },
}

/// Local IPC response envelope.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalResponse {
    /// Whether the call succeeded.
    pub ok: bool,
    /// JSON-encoded result payload when successful.
    pub result_json: String,
    /// Error description when unsuccessful.
    pub error: Option<String>,
}

impl LocalResponse {
    /// Builds a successful response.
    #[must_use]
    pub const fn success(result_json: String) -> Self {
        Self {
            ok: true,
            result_json,
            error: None,
        }
    }

    /// Builds an error response.
    #[must_use]
    pub fn failure(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            result_json: String::new(),
            error: Some(error.into()),
        }
    }
}

/// User-scoped local listener using Unix domain sockets or Named Pipes.
pub struct LocalListener {
    /// Underlying interprocess listener.
    inner: interprocess::local_socket::Listener,
    /// Endpoint bound by this listener.
    endpoint: LocalEndpoint,
}

impl fmt::Debug for LocalListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalListener")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl LocalListener {
    /// Binds a user-scoped local listener.
    ///
    /// Unix listeners use mode 0600 (Socket path is cleaned up on drop);
    /// Windows Named Pipe listeners use an SDDL descriptor granting access
    /// only to SYSTEM and the pipe owner.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::LocalIpc`] for bind/permission failures.
    pub fn bind(endpoint: LocalEndpoint) -> Result<Self, DaemonError> {
        let name = endpoint.socket_name()?;
        let options = ListenerOptions::new().name(name);
        #[cfg(target_os = "linux")]
        let options = {
            use interprocess::os::unix::local_socket::ListenerOptionsExt;
            options.mode(0o600)
        };
        #[cfg(windows)]
        let options = {
            use interprocess::os::windows::local_socket::ListenerOptionsExt;
            use interprocess::os::windows::security_descriptor::SecurityDescriptor;
            use widestring::U16CString;
            let wide = U16CString::from_str(WINDOWS_USER_SDDL)
                .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
            let descriptor = SecurityDescriptor::deserialize(wide.as_ucstr())
                .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
            options.security_descriptor(descriptor)
        };
        let inner = options
            .create_sync()
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        #[cfg(all(unix, not(target_os = "linux")))]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = std::fs::metadata(endpoint.name()) {
                let mut permissions = metadata.permissions();
                permissions.set_mode(0o600);
                if let Err(error) = std::fs::set_permissions(endpoint.name(), permissions) {
                    return Err(DaemonError::LocalIpc(error.to_string()));
                }
            }
        }
        Ok(Self { inner, endpoint })
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        &self.endpoint
    }

    /// Accepts one local connection.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::LocalIpc`] on accept failure.
    pub fn accept(&self) -> Result<LocalConnection, DaemonError> {
        let stream = self
            .inner
            .accept()
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        Ok(LocalConnection { stream })
    }
}

/// SDDL descriptor scoping a named pipe to SYSTEM and the object owner.
#[cfg(windows)]
pub const WINDOWS_USER_SDDL: &str = "D:P(A;;GA;;;SY)(A;;GA;;;OW)";

/// Accepted local IPC connection.
pub struct LocalConnection {
    /// Underlying interprocess stream.
    stream: Stream,
}

impl fmt::Debug for LocalConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalConnection")
    }
}

impl LocalConnection {
    /// Reads OS peer credentials for this connection.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::LocalIpc`] if the OS credential query fails.
    pub fn peer_credentials(&self) -> Result<PeerCredentials, DaemonError> {
        let credentials = self
            .stream
            .peer_creds()
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        #[cfg(unix)]
        let uid = credentials.euid();
        #[cfg(not(unix))]
        let uid = None;
        #[cfg(unix)]
        let pid = credentials
            .pid()
            .and_then(|value| u32::try_from(value).ok());
        #[cfg(windows)]
        let pid = credentials.pid();
        #[cfg(not(any(unix, windows)))]
        let pid = None;
        Ok(PeerCredentials::new(uid, pid))
    }

    /// Reads a bounded newline-terminated JSON request.
    fn read_json_line<T: serde::de::DeserializeOwned>(&mut self) -> Result<T, DaemonError> {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let read = self
                .stream
                .read(&mut buffer)
                .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
            if read == 0 {
                break;
            }
            let chunk = buffer
                .get(..read)
                .ok_or_else(|| DaemonError::LocalIpc(String::from("invalid read count")))?;
            if let Some(position) = chunk.iter().position(|byte| *byte == b'\n') {
                let prefix = chunk.get(..position).ok_or_else(|| {
                    DaemonError::LocalIpc(String::from("invalid newline position"))
                })?;
                bytes.extend_from_slice(prefix);
                break;
            }
            if bytes.len().saturating_add(chunk.len()) > MAX_LOCAL_LINE_BYTES {
                return Err(DaemonError::LocalIpc(String::from(
                    "local IPC line exceeds bound",
                )));
            }
            bytes.extend_from_slice(chunk);
        }
        if bytes.is_empty() {
            return Err(DaemonError::LocalIpc(String::from(
                "empty local IPC request",
            )));
        }
        serde_json::from_slice(&bytes).map_err(|error| DaemonError::LocalIpc(error.to_string()))
    }

    /// Writes a JSON response line.
    fn write_json_line<T: Serialize>(&mut self, value: &T) -> Result<(), DaemonError> {
        let mut encoded = serde_json::to_string(value)
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        encoded.push('\n');
        self.stream
            .write_all(encoded.as_bytes())
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))
    }
}

/// Local IPC listener service validating peer credentials and bearer tokens.
pub struct LocalServer<S: ApiStateSource + 'static> {
    /// Bound platform listener.
    listener: LocalListener,
    /// Expected peer credentials.
    validator: PeerValidator,
    /// Per-launch bearer token.
    token: SessionToken,
    /// Shared API implementation.
    api: Arc<NodeApi<S>>,
}

impl<S: ApiStateSource + 'static> fmt::Debug for LocalServer<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalServer")
            .field("endpoint", &self.listener.endpoint())
            .finish_non_exhaustive()
    }
}

impl<S: ApiStateSource + 'static> LocalServer<S> {
    /// Binds a local server over an existing API.
    ///
    /// # Errors
    ///
    /// Returns local bind errors.
    pub fn bind(
        endpoint: LocalEndpoint,
        validator: PeerValidator,
        token: SessionToken,
        api: Arc<NodeApi<S>>,
    ) -> Result<Self, DaemonError> {
        let listener = LocalListener::bind(endpoint)?;
        Ok(Self {
            listener,
            validator,
            token,
            api,
        })
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        self.listener.endpoint()
    }

    /// Accepts and handles one connection, returning its outcome.
    ///
    /// # Errors
    ///
    /// Returns peer validation or I/O errors (an error response is still sent
    /// where possible).
    pub fn accept_one(&self) -> Result<(), DaemonError> {
        let connection = self.listener.accept()?;
        self.handle_connection(connection)
    }

    /// Serves local clients until an accept error occurs.
    ///
    /// # Errors
    ///
    /// Returns local IPC errors.
    pub fn serve_forever(&self) -> Result<(), DaemonError> {
        loop {
            let connection = self.listener.accept()?;
            let outcome = self.handle_connection(connection);
            if let Err(error) = outcome {
                if matches!(
                    error,
                    DaemonError::UnauthenticatedPeer
                        | DaemonError::UnauthorizedPeer(_)
                        | DaemonError::UnauthorizedSession(_)
                ) {
                    continue;
                }
                return Err(error);
            }
        }
    }

    /// Validates and dispatches one local connection.
    fn handle_connection(&self, mut connection: LocalConnection) -> Result<(), DaemonError> {
        if let Err(error) = connection
            .peer_credentials()
            .and_then(|credentials| self.validator.validate(&credentials))
        {
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let request: LocalRequest = match connection.read_json_line() {
            Ok(request) => request,
            Err(error) => {
                let response = LocalResponse::failure(error.to_string());
                let _written = connection.write_json_line(&response);
                return Err(error);
            }
        };
        if let Err(error) = self.token.validate(&request.bearer_token) {
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let response = dispatch_call(&self.api, request.call);
        connection.write_json_line(&response)
    }
}

/// Dispatches a validated local call to the management API.
fn dispatch_call<S: ApiStateSource>(api: &NodeApi<S>, call: LocalCall) -> LocalResponse {
    let outcome: Result<String, String> = match call {
        LocalCall::GetNodeStatus { session_chain } => api
            .get_node_status(GetNodeStatusRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|status| to_json(&status).map_err(|error| error.to_string())),
        LocalCall::PlanConfig {
            session_chain,
            expected_generation,
            desired_toml,
        } => api
            .plan_config(PlanConfigRequest {
                session_chain,
                expected_generation,
                desired_toml,
            })
            .map_err(|error| error.to_string())
            .and_then(|plan| to_json(&plan).map_err(|error| error.to_string())),
        LocalCall::ApplyConfig {
            session_chain,
            expected_generation,
            desired_toml,
            idempotency_key,
        } => api
            .apply_config(ApplyConfigRequest {
                session_chain,
                expected_generation,
                desired_toml,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ListWorkloads { session_chain } => api
            .list_workloads(ListWorkloadsRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|workloads: ListWorkloadsResponse| {
                to_json(&workloads).map_err(|error| error.to_string())
            }),
        LocalCall::WorkloadAction {
            session_chain,
            workload_id,
            action,
            idempotency_key,
        } => {
            api.workload_action(WorkloadActionRequest {
                session_chain,
                workload_id,
                action,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|handle: OperationHandle| to_json(&handle).map_err(|error| error.to_string()))
        }
        LocalCall::GetOperation {
            session_chain,
            operation_id,
        } => api
            .get_operation(GetOperationRequest {
                session_chain,
                operation_id,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::EmergencyStop {
            session_chain,
            reason,
            idempotency_key,
        } => api
            .emergency_stop(EmergencyStopRequest {
                session_chain,
                reason,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::LogTail {
            session_chain,
            max_lines,
        } => api
            .log_tail(LogTailRequest {
                session_chain,
                max_lines,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
    };
    match outcome {
        Ok(result_json) => LocalResponse::success(result_json),
        Err(error) => LocalResponse::failure(error),
    }
}

/// Local IPC client used by smoke tests and thin CLI clients.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalClient;

impl LocalClient {
    /// Sends one request to a local daemon endpoint and returns its response.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::LocalIpc`] for connect/read/write/parse failures.
    pub fn call(
        endpoint: &LocalEndpoint,
        request: &LocalRequest,
    ) -> Result<LocalResponse, DaemonError> {
        let name = endpoint.socket_name()?;
        let mut stream =
            Stream::connect(name).map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        let mut encoded = serde_json::to_string(request)
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        encoded.push('\n');
        stream
            .write_all(encoded.as_bytes())
            .map_err(|error| DaemonError::LocalIpc(error.to_string()))?;
        let mut connection = LocalConnection { stream };
        connection.read_json_line()
    }
}
