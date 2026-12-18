//! JSON binding between the platform local IPC primitives and `net-api` via
//! the daemon's per-launch bearer token and admin session authority.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use core::pin::Pin;
use core::task::{Context, Poll};

use net_api::{
    ApiEvent, ApiStateSource, ApplyConfigRequest, DoctorRequest, EmergencyStopRequest, EventStream,
    ExplainConfigRequest, GetNodeStatusRequest, GetOperationRequest, ListWorkloadsRequest,
    LogTailRequest, NodeApi, OperationHandle, PlanConfigRequest, SubscribeRequest,
    WorkloadActionRequest, to_json,
};
use serde::{Deserialize, Serialize};
use tokio_stream::Stream;

use crate::error::DaemonError;
use crate::local_auth::SessionToken;

pub use net_local_ipc::{LocalConnection, LocalEndpoint, LocalListener, MAX_LOCAL_LINE_BYTES};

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
    /// Explain effective configuration with provenance.
    ExplainConfig {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Run doctor inspect/repair.
    Doctor {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Whether to apply repairs.
        repair: bool,
    },
    /// Fetch currently buffered push events after a sequence.
    Subscribe {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Last seen sequence.
        after_sequence: u64,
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

/// Local IPC listener service validating peer credentials and bearer tokens.
pub struct LocalServer<S: ApiStateSource + 'static> {
    /// Bound platform listener.
    listener: LocalListener,
    /// Expected peer credentials.
    validator: net_local_ipc::PeerValidator,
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
        validator: net_local_ipc::PeerValidator,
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
        let peer_check = connection
            .peer_credentials()
            .and_then(|credentials| self.validator.validate(&credentials));
        if let Err(ipc_error) = peer_check {
            let error = DaemonError::from(ipc_error);
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let request: LocalRequest = match connection.read_json_line() {
            Ok(request) => request,
            Err(ipc_error) => {
                let error = DaemonError::from(ipc_error);
                let response = LocalResponse::failure(error.to_string());
                drop(connection.write_json_line(&response));
                return Err(error);
            }
        };
        if let Err(error) = self.token.validate(&request.bearer_token) {
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let response = dispatch_call(&self.api, request.call);
        connection.write_json_line(&response)?;
        Ok(())
    }
}

/// Dispatches a validated local call to the management API.
#[allow(
    clippy::too_many_lines,
    reason = "local dispatch enumerates every net-api method"
)]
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
            .and_then(|workloads| to_json(&workloads).map_err(|error| error.to_string())),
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
        LocalCall::ExplainConfig { session_chain } => api
            .explain_config(ExplainConfigRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::Doctor {
            session_chain,
            repair,
        } => api
            .doctor(DoctorRequest {
                session_chain,
                repair,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::Subscribe {
            session_chain,
            after_sequence,
        } => api
            .subscribe(SubscribeRequest {
                session_chain,
                after_sequence,
            })
            .map_err(|error| error.to_string())
            .and_then(|stream| {
                collect_events(stream)
                    .and_then(|events| to_json(&events).map_err(|error| error.to_string()))
            }),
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

/// Collects currently ready events from the push stream.
pub(crate) fn collect_events(stream: EventStream) -> Result<Vec<ApiEvent>, String> {
    let mut pinned = Box::pin(stream);
    let waker = core::task::Waker::noop();
    let mut context = Context::from_waker(waker);
    let mut events = Vec::new();
    while events.len() < 4_096 {
        match Pin::new(&mut pinned).poll_next(&mut context) {
            Poll::Ready(Some(Ok(event))) => events.push(event),
            Poll::Ready(Some(Err(status))) => return Err(status.message().to_string()),
            Poll::Ready(None) | Poll::Pending => break,
        }
    }
    Ok(events)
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
        let mut connection = LocalConnection::connect(endpoint)?;
        connection.write_json_line(request)?;
        let response = connection.read_json_line()?;
        Ok(response)
    }
}
