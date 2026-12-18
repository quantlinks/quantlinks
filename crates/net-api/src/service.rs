//! Server-side API service skeleton with injectable state sources, session
//! authority, idempotency keys, and operation handles.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::pin::Pin;
use core::task::{Context, Poll};
use std::sync::Mutex;

use tokio_stream::Stream;

use crate::auth::{SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_WORKLOAD, SessionAuthority};
use crate::error::ApiError;
use crate::messages::{
    ApiEvent, ApplyConfigRequest, ApplyConfigResponse, ConfigPlanResponse, DoctorRequest,
    DoctorResponse, EmergencyStopRequest, EmergencyStopResponse, ExplainConfigRequest,
    ExplainConfigResponse, GetNodeStatusRequest, GetOperationRequest, GetOperationResponse,
    ListWorkloadsRequest, ListWorkloadsResponse, LogTailRequest, LogTailResponse, NodeStatus,
    OperationHandle, PlanConfigRequest, SubscribeRequest, WorkloadActionRequest,
};

/// Maximum bounded log tail lines returned by the API.
pub const MAX_LOG_TAIL_LINES: u32 = 1_000;

/// Boxed push event stream.
pub struct EventStream {
    /// Inner boxed stream.
    inner: Pin<Box<dyn Stream<Item = Result<ApiEvent, tonic::Status>> + Send>>,
}

impl EventStream {
    /// Creates an event stream from any compatible stream.
    #[must_use]
    pub fn new(
        stream: impl Stream<Item = Result<ApiEvent, tonic::Status>> + Send + 'static,
    ) -> Self {
        Self {
            inner: Box::pin(stream),
        }
    }
}

impl fmt::Debug for EventStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventStream").finish()
    }
}

impl Stream for EventStream {
    type Item = Result<ApiEvent, tonic::Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}

/// Injectable state source consumed by the API service.
pub trait ApiStateSource: Send + Sync {
    /// Returns current node status.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn node_status(&self) -> Result<NodeStatus, ApiError>;
    /// Returns a push event stream after a sequence number.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn subscribe(&self, after_sequence: u64) -> Result<EventStream, ApiError>;
    /// Plans a config change against expected generation.
    ///
    /// # Errors
    ///
    /// Returns state/generation errors.
    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, ApiError>;
    /// Applies a config change against expected generation.
    ///
    /// # Errors
    ///
    /// Returns state/generation errors.
    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ApplyConfigResponse, ApiError>;
    /// Lists workloads.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn list_workloads(&self) -> Result<ListWorkloadsResponse, ApiError>;
    /// Performs a workload action and returns an operation handle.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn workload_action(&self, workload_id: &str, action: &str)
    -> Result<OperationHandle, ApiError>;
    /// Returns an operation handle by id.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn get_operation(&self, operation_id: &str) -> Result<Option<OperationHandle>, ApiError>;
    /// Triggers emergency stop.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn emergency_stop(&self, reason: &str) -> Result<EmergencyStopResponse, ApiError>;
    /// Returns a bounded log tail.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, ApiError>;
    /// Returns effective configuration key explanations with provenance.
    ///
    /// # Errors
    ///
    /// Returns state/explain errors.
    fn explain_config(&self) -> Result<ExplainConfigResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "config explain is not supported by this state source",
        )))
    }
    /// Runs doctor inspection or repair.
    ///
    /// # Errors
    ///
    /// Returns state/doctor errors.
    fn doctor(&self, _repair: bool) -> Result<DoctorResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "doctor is not supported by this state source",
        )))
    }
}

/// Cached idempotent mutation response.
enum IdempotencyEntry {
    /// `ApplyConfig` response.
    Apply {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached response.
        response: ApplyConfigResponse,
    },
    /// `WorkloadAction` response.
    Workload {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached response.
        response: OperationHandle,
    },
    /// `EmergencyStop` response.
    Emergency {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached response.
        response: EmergencyStopResponse,
    },
}

/// API service implementation with injectable state source.
pub struct NodeApi<S: ApiStateSource> {
    /// Injected state source.
    state: Arc<S>,
    /// Admin session authority.
    authority: SessionAuthority,
    /// Idempotency cache for mutations.
    idempotency: Mutex<BTreeMap<String, IdempotencyEntry>>,
}

impl<S: ApiStateSource> fmt::Debug for NodeApi<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let idempotency_count = self.idempotency.lock().map_or(0, |map| map.len());
        f.debug_struct("NodeApi")
            .field("state", &"<injected>")
            .field("authority", &self.authority)
            .field("idempotency_entries", &idempotency_count)
            .finish()
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "RPC request message structs mirror tonic/proto service signatures"
)]
impl<S: ApiStateSource> NodeApi<S> {
    /// Creates an API service over an injected state source and authority.
    #[must_use]
    pub fn new(state: S, authority: SessionAuthority) -> Self {
        Self {
            state: Arc::new(state),
            authority,
            idempotency: Mutex::new(BTreeMap::new()),
        }
    }

    /// Returns a shared handle to the injected state source.
    #[must_use]
    pub fn state(&self) -> Arc<S> {
        Arc::clone(&self.state)
    }

    /// Returns the node status.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn get_node_status(&self, request: GetNodeStatusRequest) -> Result<NodeStatus, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.node_status()
    }

    /// Returns the single push event stream.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn subscribe(&self, request: SubscribeRequest) -> Result<EventStream, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.subscribe(request.after_sequence)
    }

    /// Plans a config change against expected generation.
    ///
    /// # Errors
    ///
    /// Returns auth, request, or state errors.
    pub fn plan_config(&self, request: PlanConfigRequest) -> Result<ConfigPlanResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.desired_toml.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "desired_toml must be non-empty",
            )));
        }
        self.state
            .plan_config(request.expected_generation, &request.desired_toml)
    }

    /// Applies a config change with generation check and idempotency key.
    ///
    /// # Errors
    ///
    /// Returns auth, idempotency conflict, generation, or state errors.
    pub fn apply_config(
        &self,
        request: ApplyConfigRequest,
    ) -> Result<ApplyConfigResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!("{}:{}", request.expected_generation, request.desired_toml);
        {
            let cache = self
                .idempotency
                .lock()
                .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
            if let Some(entry) = cache.get(&request.idempotency_key) {
                return match entry {
                    IdempotencyEntry::Apply {
                        fingerprint: cached,
                        response,
                    } if cached == &fingerprint => Ok(response.clone()),
                    _ => Err(ApiError::IdempotencyConflict(
                        request.idempotency_key.clone(),
                    )),
                };
            }
        }
        let response = self
            .state
            .apply_config(request.expected_generation, &request.desired_toml)?;
        let mut cache = self
            .idempotency
            .lock()
            .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
        let _previous = cache.insert(
            request.idempotency_key,
            IdempotencyEntry::Apply {
                fingerprint,
                response: response.clone(),
            },
        );
        drop(cache);
        Ok(response)
    }

    /// Lists workloads.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn list_workloads(
        &self,
        request: ListWorkloadsRequest,
    ) -> Result<ListWorkloadsResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.list_workloads()
    }

    /// Performs a workload action with idempotency key.
    ///
    /// # Errors
    ///
    /// Returns auth, request, idempotency, or state errors.
    pub fn workload_action(
        &self,
        request: WorkloadActionRequest,
    ) -> Result<OperationHandle, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_WORKLOAD)?;
        if request.workload_id.is_empty() || request.action.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "workload_id and action are required",
            )));
        }
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!("{}:{}", request.workload_id, request.action);
        {
            let cache = self
                .idempotency
                .lock()
                .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
            if let Some(entry) = cache.get(&request.idempotency_key) {
                return match entry {
                    IdempotencyEntry::Workload {
                        fingerprint: cached,
                        response,
                    } if cached == &fingerprint => Ok(response.clone()),
                    _ => Err(ApiError::IdempotencyConflict(
                        request.idempotency_key.clone(),
                    )),
                };
            }
        }
        let response = self
            .state
            .workload_action(&request.workload_id, &request.action)?;
        let mut cache = self
            .idempotency
            .lock()
            .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
        let _previous = cache.insert(
            request.idempotency_key,
            IdempotencyEntry::Workload {
                fingerprint,
                response: response.clone(),
            },
        );
        drop(cache);
        Ok(response)
    }

    /// Returns an operation handle.
    ///
    /// # Errors
    ///
    /// Returns auth, not-found, or state errors.
    pub fn get_operation(
        &self,
        request: GetOperationRequest,
    ) -> Result<GetOperationResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        let operation = self
            .state
            .get_operation(&request.operation_id)?
            .ok_or_else(|| ApiError::NotFound(request.operation_id.clone()))?;
        Ok(GetOperationResponse {
            operation: Some(operation),
        })
    }

    /// Triggers emergency stop with idempotency key.
    ///
    /// # Errors
    ///
    /// Returns auth, request, idempotency, or state errors.
    pub fn emergency_stop(
        &self,
        request: EmergencyStopRequest,
    ) -> Result<EmergencyStopResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_EMERGENCY)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = request.reason.clone();
        {
            let cache = self
                .idempotency
                .lock()
                .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
            if let Some(entry) = cache.get(&request.idempotency_key) {
                return match entry {
                    IdempotencyEntry::Emergency {
                        fingerprint: cached,
                        response,
                    } if cached == &fingerprint => Ok(response.clone()),
                    _ => Err(ApiError::IdempotencyConflict(
                        request.idempotency_key.clone(),
                    )),
                };
            }
        }
        let response = self.state.emergency_stop(&request.reason)?;
        let mut cache = self
            .idempotency
            .lock()
            .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
        let _previous = cache.insert(
            request.idempotency_key,
            IdempotencyEntry::Emergency {
                fingerprint,
                response: response.clone(),
            },
        );
        drop(cache);
        Ok(response)
    }

    /// Returns effective configuration explanations with complete provenance.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn explain_config(
        &self,
        request: ExplainConfigRequest,
    ) -> Result<ExplainConfigResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.explain_config()
    }

    /// Runs doctor inspection/repair; repair requires config authority.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn doctor(&self, request: DoctorRequest) -> Result<DoctorResponse, ApiError> {
        let scope = if request.repair {
            SCOPE_CONFIG
        } else {
            SCOPE_READ
        };
        let _verified = self.authority.authorize(&request.session_chain, scope)?;
        self.state.doctor(request.repair)
    }

    /// Returns a bounded log tail.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn log_tail(&self, request: LogTailRequest) -> Result<LogTailResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        let max_lines = request.max_lines.min(MAX_LOG_TAIL_LINES);
        if max_lines == 0 {
            return Err(ApiError::InvalidRequest(String::from(
                "max_lines must be non-zero",
            )));
        }
        let mut response = self.state.log_tail(max_lines)?;
        if response.lines.len() > usize::try_from(MAX_LOG_TAIL_LINES).unwrap_or(1_000) {
            let excess = response
                .lines
                .len()
                .saturating_sub(usize::try_from(MAX_LOG_TAIL_LINES).unwrap_or(1_000));
            response.dropped_lines = response
                .dropped_lines
                .saturating_add(u32::try_from(excess).unwrap_or(u32::MAX));
            let keep = usize::try_from(MAX_LOG_TAIL_LINES).unwrap_or(1_000);
            response.lines.truncate(keep);
        }
        Ok(response)
    }
}

/// Re-export helper for tests: encodes an admin session chain.
///
/// # Errors
///
/// Returns encoding errors from `net-auth`.
pub fn encode_session_chain(chain: &[net_auth::Delegation]) -> Result<Vec<u8>, ApiError> {
    net_auth::encode_e1_session_chain(chain).map_err(ApiError::Auth)
}

/// Convenience for building an idempotency conflict message.
#[must_use]
pub fn idempotency_conflict_message(key: &str) -> String {
    format!("idempotency key conflict for {key}")
}
