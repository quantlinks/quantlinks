// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-api`: versioned proto3 management API with JSON transcoding, admin
//! session authority, idempotent plan/apply, workload/emergency operations, and
//! a single server-streaming push `Subscribe` RPC.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod actions;
pub mod auth;
pub mod docs;
pub mod error;
pub mod json;
pub mod local_protocol;
pub mod messages;
pub mod scoped;
pub mod service;
pub mod tonic_service;

pub use actions::{ACTION_DESCRIPTORS, ActionDescriptor, action_for_rpc, check_action_schema};
pub use auth::{
    SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_TELEMETRY, SCOPE_WORKLOAD, SessionAuthority,
    scope_covers,
};
pub use docs::{
    REQUIRED_MESSAGES, REQUIRED_RPCS, check_proto_schema, proto_text, reference_markdown,
};
pub use error::ApiError;
pub use json::{from_json, to_json};
pub use local_protocol::{LocalCall, LocalRequest, LocalResponse};
pub use messages::{
    AirtimeEvent, ApiEvent, ApplyConfigRequest, ApplyConfigResponse,
    ApplyFastPathRendezvousRequest, ApplyUpdateRequest, ApplyUpdateResponse,
    AuthorizeSupportReaderRequest, BeginFastPathRendezvousRequest, ConfigChange,
    ConfigExplainEntry, ConfigPlanResponse, ConnectivityStatus, ContactWindowEvent,
    CreateSupportInviteRequest, DelegationDisclosure, DelegationEffect, DelegationProvenance,
    DelegationRecord, DeleteProfileRequest, DeleteProfileResponse, DiagnosticsMetric,
    DiagnosticsMetricLabel, DiagnosticsService, DiagnosticsSnapshot, DiagnosticsSubsystem,
    DiagnosticsUpdateSummary, DnsPolicyStatus, DoctorRequest, DoctorResponse, DutyCycleEvent,
    EmergencyStopEvent, EmergencyStopRequest, EmergencyStopResponse, EnqueueDelegationRequest,
    EnqueueDelegationResponse, EventClass, ExplainConfigRequest, ExplainConfigResponse,
    FastPathRendezvousInfo, FastPathSessionInfo, GetDiagnosticsRequest, GetDnsPolicyRequest,
    GetDnsPolicyResponse, GetNodeStatusRequest, GetOperationRequest, GetOperationResponse,
    GetWorkspaceRequest, GetWorkspaceResponse, GrantTelemetryConsentRequest,
    IngestMessageFramesRequest, IngestMessageFramesResponse, InstallPluginRequest,
    InstallPluginResponse, LeakCheckResult, LeakTestRequest, LeakTestResponse,
    ListDelegationsRequest, ListDelegationsResponse, ListMessagesRequest, ListMessagesResponse,
    ListSupportBundlesRequest, ListSupportBundlesResponse, ListWorkloadsRequest,
    ListWorkloadsResponse, LogLine, LogTailEvent, LogTailRequest, LogTailResponse,
    MarkMessagesReadRequest, MarkMessagesReadResponse, MediaStateEvent, MeshPathInfo, MessageFrame,
    MessageRecord, MutateContactRequest, MutateContactResponse, MutateWorkspaceExtrasRequest,
    MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle, PathChurnEvent, PeerPathEvent,
    PlanConfigRequest, PlanUpdateRequest, PluginLifecycleEvent, PolicyProvenanceEvent,
    PrepareSupportBundleRequest, QueueDepthEvent, ReadShareLinkRequest, ReadShareLinkResponse,
    ReadSupportBundleAsAgentRequest, ResourceTransferInfo, RevokeDelegationRequest,
    RevokeDelegationResponse, RevokeSupportReaderRequest, RevokeTelemetryConsentRequest,
    SaveProfileRequest, SaveProfileResponse, SendMessageRequest, SendMessageResponse,
    SetConnectivityPausedRequest, SetConnectivityPausedResponse, ShareSupportBundleRequest,
    StartResourceTransferRequest, StartResourceTransferResponse, SubmitSupportSubmissionRequest,
    SubscribeRequest, SuiteStatusEvent, SupportAgentBundleInfo, SupportBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, SupportInboxInfo,
    SupportRedactionCount, SupportRedactionSummary, SupportShareInfo, SupportSubmissionInfo,
    SyncFolderExchangeRequest, SyncFolderExchangeResponse, TelemetryConsentInfo,
    TelemetryIngestInfo, TimeToCompleteEvent, TransferProgressEvent, TransmitMessagesRequest,
    TransmitMessagesResponse, UpdateDiffEntry, UpdateDnsBlocklistRequest,
    UpdateDnsBlocklistResponse, UpdateInstalledRelease, UpdatePlanResponse, WorkflowCallRequest,
    WorkflowCallResponse, WorkloadActionRequest, WorkloadStatus, WorkloadTransitionEvent,
    WorkspaceAttachment, WorkspaceContact, WorkspaceInstalledPlugin, WorkspaceProfile,
    WorkspaceServiceDescriptor, WorkspaceShareLink, WorkspaceSyncConflict, WorkspaceSyncFolder,
    WriteSupportBundleRequest, WriteSupportBundleResponse,
};
pub use scoped::{SCOPE_SUPPORT_CONSUME, support_consume_reader};
pub use service::{
    ApiStateSource, EventStream, MAX_LOG_TAIL_LINES, MAX_UPDATE_ARTIFACT_BYTES,
    MAX_UPDATE_ARTIFACT_PATH_BYTES, MAX_UPDATE_MANIFEST_BYTES, MAX_UPDATE_SOURCE_URL_BYTES,
    MAX_WORKFLOW_ARGS_BYTES, MAX_WORKFLOW_OPERATION_BYTES, MAX_WORKFLOW_PAYLOAD_BYTES, NodeApi,
    encode_session_chain, workflow_operation_is_read_only,
};
pub use tonic_service::{NODE_API_SERVICE_NAME, NodeApiServer};
