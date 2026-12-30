// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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

use crate::auth::{
    SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_TELEMETRY, SCOPE_WORKLOAD, SessionAuthority,
};
use crate::error::ApiError;
use crate::messages::{
    ApiEvent, ApplyConfigRequest, ApplyConfigResponse, ApplyFastPathRendezvousRequest,
    ApplyUpdateRequest, ApplyUpdateResponse, AuthorizeSupportReaderRequest,
    BeginFastPathRendezvousRequest, ConfigPlanResponse, CreateSupportInviteRequest,
    DeleteProfileRequest, DeleteProfileResponse, DiagnosticsSnapshot, DoctorRequest,
    DoctorResponse, EmergencyStopRequest, EmergencyStopResponse, EnqueueDelegationRequest,
    EnqueueDelegationResponse, ExplainConfigRequest, ExplainConfigResponse, FastPathRendezvousInfo,
    GetDiagnosticsRequest, GetDnsPolicyRequest, GetDnsPolicyResponse, GetNodeStatusRequest,
    GetOperationRequest, GetOperationResponse, GetWorkspaceRequest, GetWorkspaceResponse,
    GrantTelemetryConsentRequest, IngestMessageFramesRequest, IngestMessageFramesResponse,
    InstallPluginRequest, InstallPluginResponse, LeakTestRequest, LeakTestResponse,
    ListDelegationsRequest, ListDelegationsResponse, ListMessagesRequest, ListMessagesResponse,
    ListSupportBundlesRequest, ListSupportBundlesResponse, ListWorkloadsRequest,
    ListWorkloadsResponse, LogTailRequest, LogTailResponse, MarkMessagesReadRequest,
    MarkMessagesReadResponse, MutateContactRequest, MutateContactResponse,
    MutateWorkspaceExtrasRequest, MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle,
    PlanConfigRequest, PlanUpdateRequest, PrepareSupportBundleRequest, ReadShareLinkRequest,
    ReadShareLinkResponse, ReadSupportBundleAsAgentRequest, RevokeDelegationRequest,
    RevokeDelegationResponse, RevokeSupportReaderRequest, RevokeTelemetryConsentRequest,
    SaveProfileRequest, SaveProfileResponse, SendMessageRequest, SendMessageResponse,
    SetConnectivityPausedRequest, SetConnectivityPausedResponse, ShareSupportBundleRequest,
    StartResourceTransferRequest, StartResourceTransferResponse, SubmitSupportSubmissionRequest,
    SubscribeRequest, SupportAgentBundleInfo, SupportBundlePreviewResponse,
    SupportInboxActionResponse, SupportShareInfo, SupportSubmissionInfo, SyncFolderExchangeRequest,
    SyncFolderExchangeResponse, TelemetryConsentInfo, TransmitMessagesRequest,
    TransmitMessagesResponse, UpdateDnsBlocklistRequest, UpdateDnsBlocklistResponse,
    UpdatePlanResponse, WorkflowCallRequest, WorkflowCallResponse, WorkloadActionRequest,
    WriteSupportBundleRequest, WriteSupportBundleResponse,
};

/// Maximum bounded log tail lines returned by the API.
pub const MAX_LOG_TAIL_LINES: u32 = 1_000;
/// Maximum accepted signed release manifest JSON bytes.
pub const MAX_UPDATE_MANIFEST_BYTES: usize = 1_048_576;
/// Maximum accepted update artifact bytes (inline or local path).
pub const MAX_UPDATE_ARTIFACT_BYTES: usize = 64 * 1024 * 1024;
/// Maximum accepted local artifact path bytes.
pub const MAX_UPDATE_ARTIFACT_PATH_BYTES: usize = 4_096;
/// Maximum accepted update source URL bytes.
pub const MAX_UPDATE_SOURCE_URL_BYTES: usize = 2_048;
/// Maximum accepted workflow operation name bytes.
pub const MAX_WORKFLOW_OPERATION_BYTES: usize = 96;
/// Maximum accepted workflow JSON argument bytes.
pub const MAX_WORKFLOW_ARGS_BYTES: usize = 1_048_576;
/// Maximum accepted workflow request payload bytes.
pub const MAX_WORKFLOW_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Returns whether a dotted workflow operation name is read-only.
///
/// An operation is read-only when its final dot-separated segment is one of
/// `list`, `get`, `status`, `snapshot`, `read`, `poll`, or `preview`.
#[must_use]
pub fn workflow_operation_is_read_only(op: &str) -> bool {
    let segment = op.rsplit('.').next().unwrap_or(op);
    matches!(
        segment,
        "list" | "get" | "status" | "snapshot" | "read" | "poll" | "preview"
    )
}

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
    /// Returns the persisted local workspace snapshot.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn get_workspace(&self) -> Result<GetWorkspaceResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace is not supported by this state source",
        )))
    }
    /// Mutates a local contact preference record.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn mutate_contact(
        &self,
        _action: &str,
        _peer: &str,
        _petname: &str,
        _claimed_name: &str,
        _endpoint: &str,
    ) -> Result<MutateContactResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace is not supported by this state source",
        )))
    }
    /// Saves or replaces a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn save_profile(
        &self,
        _name: &str,
        _description: &str,
        _toml: &str,
    ) -> Result<SaveProfileResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace is not supported by this state source",
        )))
    }
    /// Deletes a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn delete_profile(&self, _name: &str) -> Result<DeleteProfileResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace is not supported by this state source",
        )))
    }
    /// Sets persisted connectivity pause intent.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn set_connectivity_paused(
        &self,
        _paused: bool,
        _reason: &str,
        _now_ms: u64,
    ) -> Result<SetConnectivityPausedResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace is not supported by this state source",
        )))
    }
    /// Returns persisted DNS blocklist/allowlist policy and stub status.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "DNS policy is not supported by this state source",
        )))
    }
    /// Validates and persists a DNS blocklist/allowlist update.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn update_dns_blocklist(
        &self,
        _blocklist_text: &str,
        _allowlist_text: &str,
    ) -> Result<UpdateDnsBlocklistResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "DNS policy is not supported by this state source",
        )))
    }
    /// Applies or exchanges CRDT sync data for a sync folder.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, role, CRDT, or state errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "state-source sync exchange mirrors request fields for one CRDT operation"
    )]
    fn sync_folder_exchange(
        &self,
        _folder_id: &str,
        _action: &str,
        _document_id: &str,
        _index: u32,
        _text: &str,
        _state_vector_hex: &str,
        _delta_hex: &str,
    ) -> Result<SyncFolderExchangeResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "sync folder exchange is not supported by this state source",
        )))
    }
    /// Reads bounded content for a share-link descriptor.
    ///
    /// # Errors
    ///
    /// Returns auth, lookup, size, role, or state errors.
    fn read_share_link(
        &self,
        _id: &str,
        _max_bytes: u64,
    ) -> Result<ReadShareLinkResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "share link reads are not supported by this state source",
        )))
    }
    /// Installs and starts a signed plugin from host-local files.
    ///
    /// # Errors
    ///
    /// Returns validation, authorization, or state errors.
    fn install_plugin(
        &self,
        _manifest_path: &str,
        _wasm_path: &str,
        _token_chain_hex: &[String],
    ) -> Result<InstallPluginResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "plugin installation is not supported by this state source",
        )))
    }
    /// Mutates local share-link and sync-folder metadata.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "state-source mutation mirrors request fields for one workspace extras action"
    )]
    fn mutate_workspace_extras(
        &self,
        _action: &str,
        _id: &str,
        _kind: &str,
        _target: &str,
        _label: &str,
        _name: &str,
        _conflict_policy: &str,
        _expires_at_ms: u64,
        _resolution: &str,
    ) -> Result<MutateWorkspaceExtrasResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workspace extras are not supported by this state source",
        )))
    }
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
    /// Plans a signed release update without modifying slots or counters.
    ///
    /// # Errors
    ///
    /// Returns verification, channel, rollback, source, slot, or state errors.
    fn plan_update(
        &self,
        _signed_manifest_json: &str,
        _manifest_url: &str,
    ) -> Result<UpdatePlanResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "update planning is not configured on this daemon",
        )))
    }
    /// Applies a signed release update using inline bytes, a bounded local
    /// artifact path, or an allowlisted artifact URL.
    ///
    /// # Errors
    ///
    /// Returns verification, artifact, slot, health, counter, or state errors.
    fn apply_update(
        &self,
        _signed_manifest_json: &str,
        _manifest_url: &str,
        _artifact: &[u8],
        _artifact_path: &str,
        _artifact_url: &str,
    ) -> Result<ApplyUpdateResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "update apply is not configured on this daemon",
        )))
    }
    /// Returns comprehensive service diagnostics.
    ///
    /// # Errors
    ///
    /// Returns state/diagnostics errors.
    fn get_diagnostics(&self) -> Result<DiagnosticsSnapshot, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "diagnostics are not supported by this state source",
        )))
    }
    /// Grants telemetry consent after owner-scoped step-up authorization.
    ///
    /// # Errors
    ///
    /// Returns scope, expiry, persistence, or state errors.
    fn grant_telemetry_consent(
        &self,
        _private_export: bool,
        _public_publish: bool,
        _public_fields: &[String],
        _expires_at_ms: u64,
        _owner_step_up: bool,
        _authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "telemetry consent is not supported by this state source",
        )))
    }
    /// Revokes telemetry consent immediately.
    ///
    /// # Errors
    ///
    /// Returns scope, persistence, or state errors.
    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "telemetry consent is not supported by this state source",
        )))
    }
    /// Prepares a redacted support-bundle preview.
    ///
    /// # Errors
    ///
    /// Returns bundle/redaction/state errors.
    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support bundles are not supported by this state source",
        )))
    }
    /// Writes an approved support bundle after digest/reviewer checks.
    ///
    /// # Errors
    ///
    /// Returns bundle/review/digest/state errors.
    fn write_support_bundle(
        &self,
        _reviewer: &str,
        _expected_digest_hex: &str,
    ) -> Result<WriteSupportBundleResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support bundles are not supported by this state source",
        )))
    }
    /// Creates a one-use support-inbox invite.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn create_support_invite(
        &self,
        _recipient_hex: &str,
        _verification_code: u32,
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support inbox is not supported by this state source",
        )))
    }
    /// Authorizes a scoped support-inbox reader capability.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn authorize_support_reader(
        &self,
        _reader_hex: &str,
        _scopes: &[String],
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support inbox is not supported by this state source",
        )))
    }
    /// Authorizes a reader on behalf of a verified session.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn authorize_support_reader_as(
        &self,
        _caller: &net_auth::VerifiedChain,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        self.authorize_support_reader(reader_hex, scopes, ttl_seconds)
    }
    /// Revokes a support-inbox reader capability.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn revoke_support_reader(
        &self,
        _reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support inbox is not supported by this state source",
        )))
    }
    /// Lists support-inbox bundles visible to one reader.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn list_support_bundles(
        &self,
        _reader_hex: &str,
    ) -> Result<ListSupportBundlesResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support bundles are not supported by this state source",
        )))
    }
    /// Reads one bundle as an authorized agent.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn read_support_bundle_as_agent(
        &self,
        _reader_hex: &str,
        _bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support bundles are not supported by this state source",
        )))
    }
    /// Consumes one bundle read on behalf of a verified session.
    ///
    /// # Errors
    ///
    /// Returns state or validation errors.
    fn read_support_bundle_as(
        &self,
        _caller: &net_auth::VerifiedChain,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, ApiError> {
        self.read_support_bundle_as_agent(reader_hex, bundle_id_hex)
    }
    /// Lists pending capability delegations.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn list_delegations(&self) -> Result<ListDelegationsResponse, ApiError> {
        Ok(ListDelegationsResponse {
            delegations: Vec::new(),
        })
    }
    /// Revokes one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn revoke_delegation(&self, delegation_id: &str) -> Result<RevokeDelegationResponse, ApiError> {
        Ok(RevokeDelegationResponse {
            revoked: false,
            delegation_id: String::from(delegation_id),
        })
    }
    /// Runs the leak test against current host/config state.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn leak_test(&self) -> Result<LeakTestResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "leak test is not supported by this state source",
        )))
    }
    /// Sends one cross-envelope message.
    ///
    /// # Errors
    ///
    /// Returns validation, role, or state errors.
    fn send_message(
        &self,
        _destination: &str,
        _body: &str,
        _expires_in_secs: u64,
    ) -> Result<SendMessageResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "messaging is not supported by this state source",
        )))
    }
    /// Lists messages and store-and-forward status.
    ///
    /// # Errors
    ///
    /// Returns state errors.
    fn list_messages(&self) -> Result<ListMessagesResponse, ApiError> {
        Ok(ListMessagesResponse {
            local_id: String::new(),
            messages: Vec::new(),
            custody_entries: 0,
            store_forward_location: String::new(),
            store_forward_bytes: 0,
            store_forward_max_bytes: 0,
            store_forward_message_expiry_secs: 0,
        })
    }
    /// Marks inbound messages as read and queues read receipts.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn mark_messages_read(
        &self,
        _message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, ApiError> {
        Ok(MarkMessagesReadResponse { marked: 0 })
    }
    /// Drains queued messages into outbound transport frames.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn transmit_messages(
        &self,
        _now_ms: u64,
        _max_frames: u32,
    ) -> Result<TransmitMessagesResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "message transmission is not supported by this state source",
        )))
    }
    /// Ingests inbound transport frames for reassembly/delivery/relay.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn ingest_message_frames(
        &self,
        _frames: &[crate::messages::MessageFrame],
        _now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "message ingestion is not supported by this state source",
        )))
    }
    /// Enqueues one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn enqueue_delegation(
        &self,
        _record: crate::messages::DelegationRecord,
    ) -> Result<EnqueueDelegationResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "delegation inbox is not supported by this state source",
        )))
    }
    /// Seals and signs a support bundle share submission.
    ///
    /// # Errors
    ///
    /// Returns validation, crypto, or state errors.
    fn share_support_bundle(
        &self,
        _invite_message: &[u8],
        _recipient_kem_public_key: &[u8],
        _plaintext: Option<Vec<u8>>,
        _package_expires_at_ms: u64,
        _grant_expires_at_ms: u64,
        _now_ms: u64,
    ) -> Result<SupportShareInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support sharing is not supported by this state source",
        )))
    }
    /// Verifies and admits a signed support submission wire message.
    ///
    /// # Errors
    ///
    /// Returns validation, policy, or state errors.
    fn submit_support_submission(
        &self,
        _message: &[u8],
        _now_ms: u64,
    ) -> Result<SupportSubmissionInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "support submissions are not supported by this state source",
        )))
    }
    /// Starts an outbound constrained resource transfer.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn start_resource_transfer(
        &self,
        _destination_hex: &str,
        _content: &[u8],
    ) -> Result<StartResourceTransferResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "resource transfers are not supported by this state source",
        )))
    }
    /// Executes one named daemon workflow operation.
    ///
    /// # Errors
    ///
    /// Returns validation, lookup, or state errors.
    fn workflow_call(
        &self,
        _operation: &str,
        _args_json: &str,
        _payload: &[u8],
    ) -> Result<WorkflowCallResponse, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "workflow calls are not supported by this state source",
        )))
    }
    /// Executes one workflow operation on behalf of a verified session.
    ///
    /// # Errors
    ///
    /// Returns validation, lookup, or state errors.
    fn workflow_call_as(
        &self,
        _caller: &net_auth::VerifiedChain,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<WorkflowCallResponse, ApiError> {
        self.workflow_call(operation, args_json, payload)
    }
    /// Begins a fast-path rendezvous exchange.
    ///
    /// # Errors
    ///
    /// Returns validation or state errors.
    fn begin_fast_path_rendezvous(
        &self,
        _session_id_hex: &str,
        _local_candidates: &[String],
        _relay: &str,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "fast-path rendezvous is not supported by this state source",
        )))
    }
    /// Applies a peer fast-path rendezvous message and optional probe.
    ///
    /// # Errors
    ///
    /// Returns validation, network, or state errors.
    fn apply_fast_path_rendezvous(
        &self,
        _session_id_hex: &str,
        _peer_message: &[u8],
        _confirm_candidate: &str,
        _local_bind: &str,
        _probe_timeout_ms: u64,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        Err(ApiError::InvalidRequest(String::from(
            "fast-path rendezvous is not supported by this state source",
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
    /// `ApplyUpdate` response.
    Update {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached response.
        response: ApplyUpdateResponse,
    },
    /// `WriteSupportBundle` response.
    SupportBundle {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached response.
        response: WriteSupportBundleResponse,
    },
    /// JSON-serialized response for workspace/config mutations.
    Generic {
        /// Request fingerprint.
        fingerprint: String,
        /// Cached JSON-encoded response.
        response: String,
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

    /// Returns the persisted local workspace snapshot.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn get_workspace(
        &self,
        request: GetWorkspaceRequest,
    ) -> Result<GetWorkspaceResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.get_workspace()
    }

    /// Mutates a local contact preference record.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn mutate_contact(
        &self,
        request: MutateContactRequest,
    ) -> Result<MutateContactResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!(
            "contact|{}|{}|{}|{}|{}",
            request.action, request.peer, request.petname, request.claimed_name, request.endpoint
        );
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.mutate_contact(
                &request.action,
                &request.peer,
                &request.petname,
                &request.claimed_name,
                &request.endpoint,
            )
        })
    }

    /// Saves or replaces a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn save_profile(
        &self,
        request: SaveProfileRequest,
    ) -> Result<SaveProfileResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!(
            "profile|{}|{}|{}",
            request.name, request.description, request.toml
        );
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state
                .save_profile(&request.name, &request.description, &request.toml)
        })
    }

    /// Deletes a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn delete_profile(
        &self,
        request: DeleteProfileRequest,
    ) -> Result<DeleteProfileResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!("delete-profile|{}", request.name);
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.delete_profile(&request.name)
        })
    }

    /// Sets persisted connectivity pause intent.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn set_connectivity_paused(
        &self,
        request: SetConnectivityPausedRequest,
    ) -> Result<SetConnectivityPausedResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!("connectivity|{}|{}", request.paused, request.reason);
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state
                .set_connectivity_paused(request.paused, &request.reason, 0)
        })
    }

    /// Applies or exchanges CRDT sync data for a sync folder.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, role, CRDT, or state errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "sync exchange mirrors request fields for one CRDT operation"
    )]
    pub fn sync_folder_exchange(
        &self,
        request: SyncFolderExchangeRequest,
    ) -> Result<SyncFolderExchangeResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!(
            "sync|{}|{}|{}|{}|{}|{}|{}",
            request.folder_id,
            request.action,
            request.document_id,
            request.index,
            request.text,
            request.state_vector_hex,
            request.delta_hex
        );
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.sync_folder_exchange(
                &request.folder_id,
                &request.action,
                &request.document_id,
                request.index,
                &request.text,
                &request.state_vector_hex,
                &request.delta_hex,
            )
        })
    }

    /// Reads bounded content for a share-link descriptor.
    ///
    /// # Errors
    ///
    /// Returns auth, lookup, size, role, or state errors.
    pub fn read_share_link(
        &self,
        request: ReadShareLinkRequest,
    ) -> Result<ReadShareLinkResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        if request.id.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "share link id is required",
            )));
        }
        self.state.read_share_link(&request.id, request.max_bytes)
    }

    /// Installs and starts a signed plugin from host-local files.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, authorization, or state errors.
    pub fn install_plugin(
        &self,
        request: InstallPluginRequest,
    ) -> Result<InstallPluginResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        if request.manifest_path.trim().is_empty() || request.wasm_path.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "manifest_path and wasm_path are required",
            )));
        }
        let fingerprint = format!(
            "plugin|{}|{}|{}",
            request.manifest_path,
            request.wasm_path,
            request.token_chain_hex.join(",")
        );
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.install_plugin(
                &request.manifest_path,
                &request.wasm_path,
                &request.token_chain_hex,
            )
        })
    }

    /// Returns persisted DNS policy and live stub status.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn get_dns_policy(
        &self,
        request: GetDnsPolicyRequest,
    ) -> Result<GetDnsPolicyResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.get_dns_policy()
    }

    /// Validates and persists a DNS blocklist/allowlist update.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn update_dns_blocklist(
        &self,
        request: UpdateDnsBlocklistRequest,
    ) -> Result<UpdateDnsBlocklistResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!("dns|{}|{}", request.blocklist_text, request.allowlist_text);
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state
                .update_dns_blocklist(&request.blocklist_text, &request.allowlist_text)
        })
    }

    /// Mutates local share-link and sync-folder metadata.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn mutate_workspace_extras(
        &self,
        request: MutateWorkspaceExtrasRequest,
    ) -> Result<MutateWorkspaceExtrasResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = format!(
            "extras|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            request.action,
            request.id,
            request.kind,
            request.target,
            request.label,
            request.name,
            request.conflict_policy,
            request.expires_at_ms,
            request.resolution
        );
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.mutate_workspace_extras(
                &request.action,
                &request.id,
                &request.kind,
                &request.target,
                &request.label,
                &request.name,
                &request.conflict_policy,
                request.expires_at_ms,
                &request.resolution,
            )
        })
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
        self.with_idempotency(
            request.idempotency_key,
            fingerprint,
            |entry| match entry {
                IdempotencyEntry::Apply {
                    fingerprint: cached,
                    response,
                } => Some((cached, response)),
                IdempotencyEntry::Workload { .. }
                | IdempotencyEntry::Emergency { .. }
                | IdempotencyEntry::Update { .. }
                | IdempotencyEntry::Generic { .. }
                | IdempotencyEntry::SupportBundle { .. } => None,
            },
            |stored_fingerprint, response| IdempotencyEntry::Apply {
                fingerprint: stored_fingerprint,
                response,
            },
            || {
                self.state
                    .apply_config(request.expected_generation, &request.desired_toml)
            },
        )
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
        self.with_idempotency(
            request.idempotency_key,
            fingerprint,
            |entry| match entry {
                IdempotencyEntry::Workload {
                    fingerprint: cached,
                    response,
                } => Some((cached, response)),
                IdempotencyEntry::Apply { .. }
                | IdempotencyEntry::Emergency { .. }
                | IdempotencyEntry::Update { .. }
                | IdempotencyEntry::Generic { .. }
                | IdempotencyEntry::SupportBundle { .. } => None,
            },
            |stored_fingerprint, response| IdempotencyEntry::Workload {
                fingerprint: stored_fingerprint,
                response,
            },
            || {
                self.state
                    .workload_action(&request.workload_id, &request.action)
            },
        )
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
        self.with_idempotency(
            request.idempotency_key,
            fingerprint,
            |entry| match entry {
                IdempotencyEntry::Emergency {
                    fingerprint: cached,
                    response,
                } => Some((cached, response)),
                IdempotencyEntry::Apply { .. }
                | IdempotencyEntry::Workload { .. }
                | IdempotencyEntry::Update { .. }
                | IdempotencyEntry::Generic { .. }
                | IdempotencyEntry::SupportBundle { .. } => None,
            },
            |stored_fingerprint, response| IdempotencyEntry::Emergency {
                fingerprint: stored_fingerprint,
                response,
            },
            || self.state.emergency_stop(&request.reason),
        )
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

    /// Plans a signed release update after verifying manifest signature,
    /// channel, anti-rollback counter, delta base, and slot state.
    ///
    /// # Errors
    ///
    /// Returns auth, request, or state/update errors.
    pub fn plan_update(&self, request: PlanUpdateRequest) -> Result<UpdatePlanResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        validate_manifest_source(&request.signed_manifest_json, &request.manifest_url)?;
        self.state
            .plan_update(&request.signed_manifest_json, &request.manifest_url)
    }

    /// Applies a signed release update with idempotency replay protection.
    ///
    /// # Errors
    ///
    /// Returns auth, request, idempotency conflict, or state/update errors.
    pub fn apply_update(
        &self,
        request: ApplyUpdateRequest,
    ) -> Result<ApplyUpdateResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        validate_manifest_source(&request.signed_manifest_json, &request.manifest_url)?;
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        validate_artifact_source(
            &request.artifact,
            &request.artifact_path,
            &request.artifact_url,
        )?;
        let fingerprint = alloc::format!(
            "{}|{}|{}|{}|{}",
            request.signed_manifest_json,
            request.manifest_url,
            request.artifact_path,
            request.artifact_url,
            request.artifact.len()
        );
        self.with_idempotency(
            request.idempotency_key,
            fingerprint,
            |entry| match entry {
                IdempotencyEntry::Update {
                    fingerprint: cached,
                    response,
                } => Some((cached, response)),
                IdempotencyEntry::Apply { .. }
                | IdempotencyEntry::Workload { .. }
                | IdempotencyEntry::Emergency { .. }
                | IdempotencyEntry::Generic { .. }
                | IdempotencyEntry::SupportBundle { .. } => None,
            },
            |stored_fingerprint, response| IdempotencyEntry::Update {
                fingerprint: stored_fingerprint,
                response,
            },
            || {
                self.state.apply_update(
                    &request.signed_manifest_json,
                    &request.manifest_url,
                    &request.artifact,
                    &request.artifact_path,
                    &request.artifact_url,
                )
            },
        )
    }

    /// Replays a cached JSON-serialized mutation response.
    fn with_idempotency_json<T>(
        &self,
        key: String,
        fingerprint: String,
        execute: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<T, ApiError>
    where
        T: Clone + serde::Serialize + serde::de::DeserializeOwned,
    {
        {
            let cache = self
                .idempotency
                .lock()
                .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
            if let Some(entry) = cache.get(&key) {
                return match entry {
                    IdempotencyEntry::Generic {
                        fingerprint: cached,
                        response,
                    } if cached == &fingerprint => serde_json::from_str(response)
                        .map_err(|_| ApiError::Internal(String::from("idempotency cache corrupt"))),
                    _ => Err(ApiError::IdempotencyConflict(key)),
                };
            }
        }
        let response = execute()?;
        let serialized = serde_json::to_string(&response)
            .map_err(|_| ApiError::Internal(String::from("idempotency encode failed")))?;
        let mut cache = self
            .idempotency
            .lock()
            .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
        let _previous = cache.insert(
            key,
            IdempotencyEntry::Generic {
                fingerprint,
                response: serialized,
            },
        );
        drop(cache);
        Ok(response)
    }

    /// Replays a cached mutation when the idempotency key and fingerprint match.
    fn with_idempotency<T, Replay, Store, Execute>(
        &self,
        key: String,
        fingerprint: String,
        replay: Replay,
        store: Store,
        execute: Execute,
    ) -> Result<T, ApiError>
    where
        T: Clone,
        Replay: Fn(&IdempotencyEntry) -> Option<(&String, &T)>,
        Store: FnOnce(String, T) -> IdempotencyEntry,
        Execute: FnOnce() -> Result<T, ApiError>,
    {
        {
            let cache = self
                .idempotency
                .lock()
                .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
            if let Some(entry) = cache.get(&key) {
                return match replay(entry) {
                    Some((cached, response)) if cached == &fingerprint => Ok(response.clone()),
                    Some(_) | None => Err(ApiError::IdempotencyConflict(key)),
                };
            }
        }
        let response = execute()?;
        let mut cache = self
            .idempotency
            .lock()
            .map_err(|_| ApiError::Internal(String::from("idempotency lock poisoned")))?;
        let _previous = cache.insert(key, store(fingerprint, response.clone()));
        drop(cache);
        Ok(response)
    }

    /// Returns comprehensive diagnostics for this service.
    ///
    /// # Errors
    ///
    /// Returns auth or state/diagnostics errors.
    pub fn get_diagnostics(
        &self,
        request: GetDiagnosticsRequest,
    ) -> Result<DiagnosticsSnapshot, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.get_diagnostics()
    }

    /// Prepares a redacted support bundle for operator review.
    ///
    /// # Errors
    ///
    /// Returns auth or state/bundle errors.
    pub fn prepare_support_bundle(
        &self,
        request: PrepareSupportBundleRequest,
    ) -> Result<SupportBundlePreviewResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        self.state.prepare_support_bundle()
    }

    /// Writes an approved support bundle with reviewer/digest validation.
    ///
    /// # Errors
    ///
    /// Returns auth, request, idempotency, or state/bundle errors.
    pub fn write_support_bundle(
        &self,
        request: WriteSupportBundleRequest,
    ) -> Result<WriteSupportBundleResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.reviewer.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "support bundle reviewer is required",
            )));
        }
        if request.expected_digest_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "expected_digest_hex is required",
            )));
        }
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        let fingerprint = alloc::format!("{}|{}", request.reviewer, request.expected_digest_hex);
        self.with_idempotency(
            request.idempotency_key,
            fingerprint,
            |entry| match entry {
                IdempotencyEntry::SupportBundle {
                    fingerprint: cached,
                    response,
                } => Some((cached, response)),
                IdempotencyEntry::Apply { .. }
                | IdempotencyEntry::Workload { .. }
                | IdempotencyEntry::Emergency { .. }
                | IdempotencyEntry::Generic { .. }
                | IdempotencyEntry::Update { .. } => None,
            },
            |stored_fingerprint, response| IdempotencyEntry::SupportBundle {
                fingerprint: stored_fingerprint,
                response,
            },
            || {
                self.state
                    .write_support_bundle(&request.reviewer, &request.expected_digest_hex)
            },
        )
    }

    /// Grants opt-in telemetry consent for an explicit scope and expiry.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, persistence, or state errors.
    pub fn grant_telemetry_consent(
        &self,
        request: GrantTelemetryConsentRequest,
    ) -> Result<TelemetryConsentInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_TELEMETRY)?;
        if !request.owner_step_up {
            return Err(ApiError::Unauthorized(String::from(
                "owner step-up authorization is required",
            )));
        }
        if request.expires_at_ms == 0 {
            return Err(ApiError::InvalidRequest(String::from(
                "expires_at_ms must be non-zero",
            )));
        }
        self.state.grant_telemetry_consent(
            request.private_export,
            request.public_publish,
            &request.public_fields,
            request.expires_at_ms,
            request.owner_step_up,
            request.authorization_expires_at_ms,
        )
    }

    /// Revokes telemetry consent immediately.
    ///
    /// # Errors
    ///
    /// Returns auth, persistence, or state errors.
    pub fn revoke_telemetry_consent(
        &self,
        request: RevokeTelemetryConsentRequest,
    ) -> Result<TelemetryConsentInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_TELEMETRY)?;
        self.state.revoke_telemetry_consent()
    }

    /// Creates a one-use expiring support-inbox invite.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn create_support_invite(
        &self,
        request: CreateSupportInviteRequest,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.recipient_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "recipient_hex is required",
            )));
        }
        if request.ttl_seconds == 0 || request.ttl_seconds > 30 * 24 * 3_600 {
            return Err(ApiError::InvalidRequest(String::from(
                "invite ttl_seconds must be between 1 and 2592000",
            )));
        }
        self.state.create_support_invite(
            &request.recipient_hex,
            request.verification_code,
            request.ttl_seconds,
        )
    }

    /// Authorizes or replaces a scoped support-inbox reader capability.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn authorize_support_reader(
        &self,
        request: AuthorizeSupportReaderRequest,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.reader_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "reader_hex is required",
            )));
        }
        if request.scopes.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "at least one support reader scope is required",
            )));
        }
        if request.ttl_seconds == 0 || request.ttl_seconds > 30 * 24 * 3_600 {
            return Err(ApiError::InvalidRequest(String::from(
                "reader ttl_seconds must be between 1 and 2592000",
            )));
        }
        self.state.authorize_support_reader_as(
            &verified,
            &request.reader_hex,
            &request.scopes,
            request.ttl_seconds,
        )
    }

    /// Lists support-inbox bundles visible to one reader.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn list_support_bundles(
        &self,
        request: ListSupportBundlesRequest,
    ) -> Result<ListSupportBundlesResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        if request.reader_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "reader_hex is required",
            )));
        }
        self.state.list_support_bundles(&request.reader_hex)
    }

    /// Reads/consumes one bundle as an authorized agent.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn read_support_bundle_as_agent(
        &self,
        request: ReadSupportBundleAsAgentRequest,
    ) -> Result<SupportAgentBundleInfo, ApiError> {
        let verified = crate::scoped::authorize_consume(
            &self.authority,
            &request.session_chain,
            Some(&request.reader_hex),
        )?;
        if request.reader_hex.trim().is_empty() || request.bundle_id_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "reader_hex and bundle_id_hex are required",
            )));
        }
        self.state
            .read_support_bundle_as(&verified, &request.reader_hex, &request.bundle_id_hex)
    }

    /// Revokes one support-inbox reader capability immediately.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn revoke_support_reader(
        &self,
        request: RevokeSupportReaderRequest,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.reader_hex.trim().is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "reader_hex is required",
            )));
        }
        self.state.revoke_support_reader(&request.reader_hex)
    }

    /// Lists pending capability delegations.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn list_delegations(
        &self,
        request: ListDelegationsRequest,
    ) -> Result<ListDelegationsResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.list_delegations()
    }

    /// Revokes one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns auth, request, or state errors.
    pub fn revoke_delegation(
        &self,
        request: RevokeDelegationRequest,
    ) -> Result<RevokeDelegationResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.delegation_id.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "delegation_id is required",
            )));
        }
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        self.state.revoke_delegation(&request.delegation_id)
    }

    /// Runs the leak test.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn leak_test(&self, request: LeakTestRequest) -> Result<LeakTestResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.leak_test()
    }

    /// Sends one cross-envelope message with automatic envelope selection.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn send_message(
        &self,
        request: SendMessageRequest,
    ) -> Result<SendMessageResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.destination.trim().is_empty() || request.body.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "destination and body are required",
            )));
        }
        if request.body.len() > 65_536 {
            return Err(ApiError::InvalidRequest(String::from(
                "message body exceeds 65536 bytes",
            )));
        }
        self.state
            .send_message(&request.destination, &request.body, request.expires_in_secs)
    }

    /// Lists inbound, outbound, and relayed messages.
    ///
    /// # Errors
    ///
    /// Returns auth or state errors.
    pub fn list_messages(
        &self,
        request: ListMessagesRequest,
    ) -> Result<ListMessagesResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        self.state.list_messages()
    }

    /// Marks inbound messages as read.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn mark_messages_read(
        &self,
        request: MarkMessagesReadRequest,
    ) -> Result<MarkMessagesReadResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_READ)?;
        if request.message_ids.len() > 1_024 {
            return Err(ApiError::InvalidRequest(String::from(
                "message_ids exceeds 1024 entries",
            )));
        }
        for id in &request.message_ids {
            if id.is_empty() || id.len() > 128 {
                return Err(ApiError::InvalidRequest(String::from(
                    "message id must be 1-128 bytes",
                )));
            }
        }
        self.state.mark_messages_read(&request.message_ids)
    }

    /// Drains queued messages into outbound transport frames.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn transmit_messages(
        &self,
        request: TransmitMessagesRequest,
    ) -> Result<TransmitMessagesResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        let max_frames = if request.max_frames == 0 {
            256
        } else {
            request.max_frames.min(1_024)
        };
        self.state.transmit_messages(request.now_ms, max_frames)
    }

    /// Ingests inbound transport frames for reassembly, delivery, or relay.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn ingest_message_frames(
        &self,
        request: IngestMessageFramesRequest,
    ) -> Result<IngestMessageFramesResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.frames.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "frames must be non-empty",
            )));
        }
        if request.frames.len() > 4_096 {
            return Err(ApiError::InvalidRequest(String::from(
                "too many inbound frames in one request",
            )));
        }
        self.state
            .ingest_message_frames(&request.frames, request.now_ms)
    }

    /// Enqueues one pending capability delegation for review.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn enqueue_delegation(
        &self,
        request: EnqueueDelegationRequest,
    ) -> Result<EnqueueDelegationResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        let record = request.delegation.ok_or_else(|| {
            ApiError::InvalidRequest(String::from("delegation record is required"))
        })?;
        self.state.enqueue_delegation(record)
    }

    /// Shares a reviewed support bundle with a signed inbox invite.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, crypto, or state errors.
    pub fn share_support_bundle(
        &self,
        request: ShareSupportBundleRequest,
    ) -> Result<SupportShareInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        let invite = decode_hex_text(&request.invite_message_hex, "invite_message_hex")?;
        let kem = decode_hex_text(
            &request.recipient_kem_public_key_hex,
            "recipient_kem_public_key_hex",
        )?;
        let plaintext = if request.plaintext.is_empty() {
            None
        } else {
            Some(request.plaintext)
        };
        self.state.share_support_bundle(
            &invite,
            &kem,
            plaintext,
            request.package_expires_at_ms,
            request.grant_expires_at_ms,
            request.now_ms,
        )
    }

    /// Verifies and admits a signed support transport submission.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, policy, or state errors.
    pub fn submit_support_submission(
        &self,
        request: SubmitSupportSubmissionRequest,
    ) -> Result<SupportSubmissionInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        let message = decode_hex_text(&request.message_hex, "message_hex")?;
        self.state
            .submit_support_submission(&message, request.now_ms)
    }

    /// Starts an outbound constrained resource transfer.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn start_resource_transfer(
        &self,
        request: StartResourceTransferRequest,
    ) -> Result<StartResourceTransferResponse, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        if request.destination_hex.trim().len() != 32 {
            return Err(ApiError::InvalidRequest(String::from(
                "destination_hex must be a 32-character mesh endpoint id",
            )));
        }
        self.state
            .start_resource_transfer(&request.destination_hex, &request.content)
    }

    /// Executes one named daemon workflow operation.
    ///
    /// Read-only operations (see [`workflow_operation_is_read_only`]) require
    /// the read scope and bypass the idempotency cache. All other operations
    /// require the config scope and a non-empty idempotency key.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, idempotency conflict, lookup, or state errors.
    pub fn workflow_call(
        &self,
        request: WorkflowCallRequest,
    ) -> Result<WorkflowCallResponse, ApiError> {
        let read_only = workflow_operation_is_read_only(&request.operation);
        let verified = crate::scoped::authorize_workflow(
            &self.authority,
            &request.session_chain,
            &request.operation,
            read_only,
        )?;
        validate_workflow_call(&request)?;
        if read_only {
            return self.state.workflow_call(
                &request.operation,
                &request.args_json,
                &request.payload,
            );
        }
        if request.idempotency_key.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "idempotency_key is required",
            )));
        }
        // `session_chain_digest` is a plain SHA-384 over arbitrary bytes.
        let args_digest = net_auth::session_chain_digest(request.args_json.as_bytes())?;
        let payload_digest = net_auth::session_chain_digest(&request.payload)?;
        let mut fingerprint = format!(
            "workflow|{}|{args_digest:?}|{payload_digest:?}",
            request.operation
        );
        if crate::scoped::caller_bound(&request.operation) {
            let caller = format!("|{:?}", verified.token_ids().last());
            fingerprint.push_str(&caller);
        }
        self.with_idempotency_json(request.idempotency_key, fingerprint, || {
            self.state.workflow_call_as(
                &verified,
                &request.operation,
                &request.args_json,
                &request.payload,
            )
        })
    }

    /// Begins a direct-versus-relay fast-path rendezvous exchange.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, or state errors.
    pub fn begin_fast_path_rendezvous(
        &self,
        request: BeginFastPathRendezvousRequest,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        self.state.begin_fast_path_rendezvous(
            &request.session_id_hex,
            &request.local_candidates,
            &request.relay,
        )
    }

    /// Applies a peer fast-path rendezvous message and optional probe.
    ///
    /// # Errors
    ///
    /// Returns auth, validation, network, or state errors.
    pub fn apply_fast_path_rendezvous(
        &self,
        request: ApplyFastPathRendezvousRequest,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        let _verified = self
            .authority
            .authorize(&request.session_chain, SCOPE_CONFIG)?;
        let message = decode_hex_text(&request.peer_message_hex, "peer_message_hex")?;
        self.state.apply_fast_path_rendezvous(
            &request.session_id_hex,
            &message,
            &request.confirm_candidate,
            &request.local_bind,
            request.probe_timeout_ms,
        )
    }
}

/// Decodes a bounded lowercase/uppercase hex string.
#[allow(
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "hex decoding operates on a validated even-length ASCII string with bounded indices"
)]
fn decode_hex_text(text: &str, field: &str) -> Result<Vec<u8>, ApiError> {
    let trimmed = text.trim();
    if !trimmed.len().is_multiple_of(2) || !trimmed.is_ascii() {
        return Err(ApiError::InvalidRequest(alloc::format!(
            "{field} must be even-length hex"
        )));
    }
    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index + 1 < bytes.len() {
        let high = (bytes[index] as char).to_digit(16).ok_or_else(|| {
            ApiError::InvalidRequest(alloc::format!("{field} contains non-hex characters"))
        })?;
        let low = (bytes[index + 1] as char).to_digit(16).ok_or_else(|| {
            ApiError::InvalidRequest(alloc::format!("{field} contains non-hex characters"))
        })?;
        out.push(u8::try_from((high << 4) | low).map_err(|_| {
            ApiError::InvalidRequest(alloc::format!("{field} contains invalid hex"))
        })?);
        index += 2;
    }
    Ok(out)
}

/// Validates the workflow operation name and request size bounds.
fn validate_workflow_call(request: &WorkflowCallRequest) -> Result<(), ApiError> {
    let operation = request.operation.as_bytes();
    if operation.is_empty() || operation.len() > MAX_WORKFLOW_OPERATION_BYTES {
        return Err(ApiError::InvalidRequest(format!(
            "operation must be 1 to {MAX_WORKFLOW_OPERATION_BYTES} bytes"
        )));
    }
    let valid = operation
        .iter()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'));
    if !valid {
        return Err(ApiError::InvalidRequest(String::from(
            "operation may contain only [a-z0-9_.-]",
        )));
    }
    if request.args_json.len() > MAX_WORKFLOW_ARGS_BYTES {
        return Err(ApiError::InvalidRequest(format!(
            "args_json exceeds {MAX_WORKFLOW_ARGS_BYTES} byte limit"
        )));
    }
    if request.payload.len() > MAX_WORKFLOW_PAYLOAD_BYTES {
        return Err(ApiError::InvalidRequest(format!(
            "payload exceeds {MAX_WORKFLOW_PAYLOAD_BYTES} byte limit"
        )));
    }
    Ok(())
}

/// Validates manifest JSON/URL source selection and bounds.
fn validate_manifest_source(
    signed_manifest_json: &str,
    manifest_url: &str,
) -> Result<(), ApiError> {
    let has_json = !signed_manifest_json.trim().is_empty();
    let has_url = !manifest_url.trim().is_empty();
    if has_json == has_url {
        return Err(ApiError::InvalidRequest(String::from(
            "exactly one of signed_manifest_json or manifest_url is required",
        )));
    }
    if has_json {
        if signed_manifest_json.len() > MAX_UPDATE_MANIFEST_BYTES {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "signed_manifest_json exceeds {MAX_UPDATE_MANIFEST_BYTES} byte limit"
            )));
        }
    } else {
        validate_source_url(manifest_url, "manifest_url")?;
    }
    Ok(())
}

/// Validates artifact source selection and bounds.
fn validate_artifact_source(
    artifact: &[u8],
    artifact_path: &str,
    artifact_url: &str,
) -> Result<(), ApiError> {
    let has_inline = !artifact.is_empty();
    let has_path = !artifact_path.is_empty();
    let has_url = !artifact_url.is_empty();
    let selected = usize::from(has_inline)
        .saturating_add(usize::from(has_path))
        .saturating_add(usize::from(has_url));
    if selected != 1 {
        return Err(ApiError::InvalidRequest(String::from(
            "exactly one of artifact, artifact_path, or artifact_url is required",
        )));
    }
    if has_inline && artifact.len() > MAX_UPDATE_ARTIFACT_BYTES {
        return Err(ApiError::InvalidRequest(alloc::format!(
            "artifact exceeds {MAX_UPDATE_ARTIFACT_BYTES} byte limit"
        )));
    }
    if has_path {
        if artifact_path.len() > MAX_UPDATE_ARTIFACT_PATH_BYTES {
            return Err(ApiError::InvalidRequest(String::from(
                "artifact_path exceeds length limit",
            )));
        }
        if artifact_path.chars().any(char::is_control) {
            return Err(ApiError::InvalidRequest(String::from(
                "artifact_path contains control characters",
            )));
        }
    }
    if has_url {
        validate_source_url(artifact_url, "artifact_url")?;
    }
    Ok(())
}

/// Validates an update-source URL length and control characters.
fn validate_source_url(url: &str, field: &str) -> Result<(), ApiError> {
    if url.len() > MAX_UPDATE_SOURCE_URL_BYTES {
        return Err(ApiError::InvalidRequest(alloc::format!(
            "{field} exceeds length limit"
        )));
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(ApiError::InvalidRequest(alloc::format!(
            "{field} contains invalid characters"
        )));
    }
    Ok(())
}

/// Re-export helper for tests: encodes an admin session chain.
///
/// # Errors
///
/// Returns encoding errors from `net-auth`.
pub fn encode_session_chain(chain: &[net_auth::Delegation]) -> Result<Vec<u8>, ApiError> {
    net_auth::encode_e1_session_chain(chain).map_err(ApiError::Auth)
}
