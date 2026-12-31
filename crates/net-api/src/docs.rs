// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! API reference generation hooks and proto compatibility checks.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::auth::{SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_TELEMETRY, SCOPE_WORKLOAD};
use crate::error::ApiError;
use crate::messages::EventClass;
use crate::service::{
    MAX_LOG_TAIL_LINES, MAX_UPDATE_ARTIFACT_BYTES, MAX_UPDATE_ARTIFACT_PATH_BYTES,
    MAX_UPDATE_MANIFEST_BYTES, MAX_UPDATE_SOURCE_URL_BYTES, MAX_WORKFLOW_ARGS_BYTES,
    MAX_WORKFLOW_OPERATION_BYTES, MAX_WORKFLOW_PAYLOAD_BYTES,
};

/// Required RPC names in the proto schema.
pub const REQUIRED_RPCS: &[(&str, &str, &str)] = &[
    ("GetNodeStatus", "GetNodeStatusRequest", "NodeStatus"),
    (
        "GetWorkspace",
        "GetWorkspaceRequest",
        "GetWorkspaceResponse",
    ),
    (
        "MutateContact",
        "MutateContactRequest",
        "MutateContactResponse",
    ),
    ("SaveProfile", "SaveProfileRequest", "SaveProfileResponse"),
    (
        "DeleteProfile",
        "DeleteProfileRequest",
        "DeleteProfileResponse",
    ),
    (
        "SetConnectivityPaused",
        "SetConnectivityPausedRequest",
        "SetConnectivityPausedResponse",
    ),
    (
        "MutateWorkspaceExtras",
        "MutateWorkspaceExtrasRequest",
        "MutateWorkspaceExtrasResponse",
    ),
    (
        "GetDnsPolicy",
        "GetDnsPolicyRequest",
        "GetDnsPolicyResponse",
    ),
    (
        "UpdateDnsBlocklist",
        "UpdateDnsBlocklistRequest",
        "UpdateDnsBlocklistResponse",
    ),
    (
        "InstallPlugin",
        "InstallPluginRequest",
        "InstallPluginResponse",
    ),
    (
        "ReadShareLink",
        "ReadShareLinkRequest",
        "ReadShareLinkResponse",
    ),
    (
        "SyncFolderExchange",
        "SyncFolderExchangeRequest",
        "SyncFolderExchangeResponse",
    ),
    ("Subscribe", "SubscribeRequest", "stream ApiEvent"),
    ("PlanConfig", "PlanConfigRequest", "ConfigPlanResponse"),
    ("ApplyConfig", "ApplyConfigRequest", "ApplyConfigResponse"),
    (
        "ListWorkloads",
        "ListWorkloadsRequest",
        "ListWorkloadsResponse",
    ),
    ("WorkloadAction", "WorkloadActionRequest", "OperationHandle"),
    (
        "GetOperation",
        "GetOperationRequest",
        "GetOperationResponse",
    ),
    (
        "EmergencyStop",
        "EmergencyStopRequest",
        "EmergencyStopResponse",
    ),
    ("LogTail", "LogTailRequest", "LogTailResponse"),
    (
        "ExplainConfig",
        "ExplainConfigRequest",
        "ExplainConfigResponse",
    ),
    ("Doctor", "DoctorRequest", "DoctorResponse"),
    ("PlanUpdate", "PlanUpdateRequest", "UpdatePlanResponse"),
    ("ApplyUpdate", "ApplyUpdateRequest", "ApplyUpdateResponse"),
    (
        "GetDiagnostics",
        "GetDiagnosticsRequest",
        "DiagnosticsSnapshot",
    ),
    (
        "GrantTelemetryConsent",
        "GrantTelemetryConsentRequest",
        "TelemetryConsentInfo",
    ),
    (
        "RevokeTelemetryConsent",
        "RevokeTelemetryConsentRequest",
        "TelemetryConsentInfo",
    ),
    (
        "PrepareSupportBundle",
        "PrepareSupportBundleRequest",
        "SupportBundlePreviewResponse",
    ),
    (
        "WriteSupportBundle",
        "WriteSupportBundleRequest",
        "WriteSupportBundleResponse",
    ),
    (
        "CreateSupportInvite",
        "CreateSupportInviteRequest",
        "SupportInboxActionResponse",
    ),
    (
        "AuthorizeSupportReader",
        "AuthorizeSupportReaderRequest",
        "SupportInboxActionResponse",
    ),
    (
        "RevokeSupportReader",
        "RevokeSupportReaderRequest",
        "SupportInboxActionResponse",
    ),
    (
        "ListSupportBundles",
        "ListSupportBundlesRequest",
        "ListSupportBundlesResponse",
    ),
    (
        "ReadSupportBundleAsAgent",
        "ReadSupportBundleAsAgentRequest",
        "SupportAgentBundleInfo",
    ),
    (
        "ListDelegations",
        "ListDelegationsRequest",
        "ListDelegationsResponse",
    ),
    (
        "RevokeDelegation",
        "RevokeDelegationRequest",
        "RevokeDelegationResponse",
    ),
    ("LeakTest", "LeakTestRequest", "LeakTestResponse"),
    ("SendMessage", "SendMessageRequest", "SendMessageResponse"),
    (
        "ListMessages",
        "ListMessagesRequest",
        "ListMessagesResponse",
    ),
    (
        "MarkMessagesRead",
        "MarkMessagesReadRequest",
        "MarkMessagesReadResponse",
    ),
    (
        "TransmitMessages",
        "TransmitMessagesRequest",
        "TransmitMessagesResponse",
    ),
    (
        "IngestMessageFrames",
        "IngestMessageFramesRequest",
        "IngestMessageFramesResponse",
    ),
    (
        "EnqueueDelegation",
        "EnqueueDelegationRequest",
        "EnqueueDelegationResponse",
    ),
    (
        "ShareSupportBundle",
        "ShareSupportBundleRequest",
        "SupportShareInfo",
    ),
    (
        "SubmitSupportSubmission",
        "SubmitSupportSubmissionRequest",
        "SupportSubmissionInfo",
    ),
    (
        "StartResourceTransfer",
        "StartResourceTransferRequest",
        "StartResourceTransferResponse",
    ),
    (
        "BeginFastPathRendezvous",
        "BeginFastPathRendezvousRequest",
        "FastPathRendezvousInfo",
    ),
    (
        "ApplyFastPathRendezvous",
        "ApplyFastPathRendezvousRequest",
        "FastPathRendezvousInfo",
    ),
    (
        "WorkflowCall",
        "WorkflowCallRequest",
        "WorkflowCallResponse",
    ),
];

/// RPC documentation metadata: name, required admin scope, and summary.
const RPC_METADATA: &[(&str, &str, &str)] = &[
    (
        "GetNodeStatus",
        SCOPE_READ,
        "Read node role, envelope, preset, generation, peers, queue, airtime, suite, contact window, and policy provenance.",
    ),
    (
        "GetWorkspace",
        SCOPE_READ,
        "Read persisted local contacts, saved profiles, and pause intent.",
    ),
    (
        "MutateContact",
        SCOPE_CONFIG,
        "Upsert, verify, block, remove, or refresh signed service descriptors for a local contact preference record.",
    ),
    (
        "SaveProfile",
        SCOPE_CONFIG,
        "Save or replace a validated local connection profile.",
    ),
    (
        "DeleteProfile",
        SCOPE_CONFIG,
        "Delete a saved local connection profile.",
    ),
    (
        "SetConnectivityPaused",
        SCOPE_CONFIG,
        "Persist connectivity pause intent and reason for fail-safe startup behavior.",
    ),
    (
        "MutateWorkspaceExtras",
        SCOPE_CONFIG,
        "Create or delete local file/site share-link descriptors and sync-folder metadata, rotate invites, or resolve recorded sync conflicts.",
    ),
    (
        "GetDnsPolicy",
        SCOPE_READ,
        "Read persisted DNS blocklist/allowlist policy plus live stub and forwarder counters.",
    ),
    (
        "UpdateDnsBlocklist",
        SCOPE_CONFIG,
        "Validate and persist DNS blocklist/allowlist rules with immediate stub enforcement.",
    ),
    (
        "InstallPlugin",
        SCOPE_CONFIG,
        "Install a signed plugin manifest and wasm component from host-local files, persist them, verify the bound pq-UCAN token chain, and start the sandboxed plugin.",
    ),
    (
        "ReadShareLink",
        SCOPE_READ,
        "Read bounded file or site content for a persisted share-link descriptor with size limit and content digest.",
    ),
    (
        "SyncFolderExchange",
        SCOPE_CONFIG,
        "Create CRDT sync documents for persisted sync folders, append local text, generate delta payloads, and apply remote deltas.",
    ),
    (
        "Subscribe",
        SCOPE_READ,
        "Server-stream `ApiEvent` records after a sequence number (one push stream per client).",
    ),
    (
        "PlanConfig",
        SCOPE_CONFIG,
        "Plan a desired TOML patch against the expected generation and return typed diffs and implications without mutating state.",
    ),
    (
        "ApplyConfig",
        SCOPE_CONFIG,
        "Apply a reviewed config plan using the expected generation and an idempotency key.",
    ),
    (
        "ListWorkloads",
        SCOPE_READ,
        "List role-scoped supervised workloads with lifecycle state, failure cause, and restart count.",
    ),
    (
        "WorkloadAction",
        SCOPE_WORKLOAD,
        "Start, stop, or restart one workload by idempotency key (requires explicit confirmation in netctl).",
    ),
    (
        "GetOperation",
        SCOPE_READ,
        "Fetch the bounded progress handle for a configuration, workload, or update operation.",
    ),
    (
        "EmergencyStop",
        SCOPE_EMERGENCY,
        "Idempotently abort transfers, tear down tunnels, unannounce, restore host routing/resolver/firewall, and clear the transmit queue.",
    ),
    (
        "LogTail",
        SCOPE_READ,
        "Return a bounded log tail (clamped to 1000 response lines).",
    ),
    (
        "ExplainConfig",
        SCOPE_READ,
        "Explain effective configuration keys with their complete ordered provenance chain.",
    ),
    (
        "Doctor",
        "session:read / session:config",
        "Inspect or repair journaled host-network state (`session:read` for inspect, `session:config` for repair).",
    ),
    (
        "PlanUpdate",
        SCOPE_CONFIG,
        "Verify a signed release manifest (inline or checked-in signed manifest JSON) and return the anti-rollback plan and diff without mutating slots.",
    ),
    (
        "ApplyUpdate",
        SCOPE_CONFIG,
        "Apply a reviewed signed release update from inline bytes, a bounded local artifact path, or an allowlisted URL; activates only after health checks and rolls back on failure.",
    ),
    (
        "GetDiagnostics",
        SCOPE_READ,
        "Return service metadata, subsystems, collected metrics, qlog retention counters, logs, update state, and workload/subscriber counts.",
    ),
    (
        "GrantTelemetryConsent",
        SCOPE_TELEMETRY,
        "Grant opt-in telemetry consent for an explicit scope and expiry after owner-scoped step-up authorization.",
    ),
    (
        "RevokeTelemetryConsent",
        SCOPE_TELEMETRY,
        "Revoke telemetry consent immediately and clear persisted owner grant state.",
    ),
    (
        "PrepareSupportBundle",
        SCOPE_CONFIG,
        "Assemble and defensively redact support-bundle artifacts and return digest/redaction preview for review.",
    ),
    (
        "WriteSupportBundle",
        SCOPE_CONFIG,
        "Write a reviewed support bundle after matching its expected digest, naming the reviewer, and using an idempotency key.",
    ),
    (
        "CreateSupportInvite",
        SCOPE_CONFIG,
        "Create a one-use expiring support-inbox invite for a named recipient reader.",
    ),
    (
        "AuthorizeSupportReader",
        SCOPE_CONFIG,
        "Authorize or replace an expiring scoped support-inbox reader capability.",
    ),
    (
        "RevokeSupportReader",
        SCOPE_CONFIG,
        "Revoke one support-inbox reader capability immediately.",
    ),
    (
        "ListSupportBundles",
        SCOPE_READ,
        "List support-inbox bundle metadata visible to one authorized reader.",
    ),
    (
        "ReadSupportBundleAsAgent",
        crate::scoped::SCOPE_SUPPORT_CONSUME,
        "Consume one authorized one-time bundle read and return an untrusted-content agent envelope with tool calls disabled.",
    ),
    (
        "ListDelegations",
        SCOPE_READ,
        "List pending capability delegations as effect previews with provenance, scopes, and disclosure metadata (never raw tokens).",
    ),
    (
        "RevokeDelegation",
        SCOPE_CONFIG,
        "Revoke one pending delegation by idempotency key; future use is rejected immediately.",
    ),
    (
        "LeakTest",
        SCOPE_READ,
        "Run resolver/route/kill-switch leak checks and return per-check results.",
    ),
    (
        "SendMessage",
        SCOPE_CONFIG,
        "Send a cross-envelope message; the daemon automatically selects E0 store-and-forward parcels, an E3+ direct stream, or a learned E0 peer route.",
    ),
    (
        "ListMessages",
        SCOPE_READ,
        "List inbound, outbound, and relayed messages with envelope, status, and store-and-forward location/quota/expiry state.",
    ),
    (
        "MarkMessagesRead",
        SCOPE_READ,
        "Mark listed inbound messages as read and queue one read receipt per newly acknowledged message.",
    ),
    (
        "TransmitMessages",
        SCOPE_CONFIG,
        "Drain due queued messages into canonical E0 parcel frames or direct-stream frames for transport/radio delivery.",
    ),
    (
        "IngestMessageFrames",
        SCOPE_CONFIG,
        "Ingest inbound frames, reassemble E0 parcels, deliver local messages to the inbox, and automatically relay messages addressed to other peers across envelopes.",
    ),
    (
        "EnqueueDelegation",
        SCOPE_CONFIG,
        "Enqueue one pending capability delegation effect preview for operator review, persisted under the state directory.",
    ),
    (
        "ShareSupportBundle",
        SCOPE_CONFIG,
        "Verify a signed support inbox invite, seal and sign a reviewed bundle for private sharing, and return the signed transport message and verification code.",
    ),
    (
        "SubmitSupportSubmission",
        SCOPE_CONFIG,
        "Verify a signed support transport submission and admit its one-time encrypted bundle into the local support inbox.",
    ),
    (
        "StartResourceTransfer",
        SCOPE_CONFIG,
        "Start an outbound constrained resumable resource transfer to a mesh endpoint.",
    ),
    (
        "BeginFastPathRendezvous",
        SCOPE_CONFIG,
        "Begin a direct-versus-relay fast-path rendezvous exchange and return the encoded offer message.",
    ),
    (
        "ApplyFastPathRendezvous",
        SCOPE_CONFIG,
        "Apply a peer rendezvous answer, attempt optional direct UDP hole-punch confirmation, and select direct or relay path.",
    ),
    (
        "WorkflowCall",
        "session:read / session:config",
        "Invoke a named daemon workflow operation with JSON arguments and an optional binary payload (`session:read` for read-only operations, `session:config` and an idempotency key otherwise).",
    ),
];

/// Required message names in the proto schema.
pub const REQUIRED_MESSAGES: &[&str] = &[
    "GetNodeStatusRequest",
    "NodeStatus",
    "SubscribeRequest",
    "ApiEvent",
    "PeerPathEvent",
    "WorkloadTransitionEvent",
    "TransferProgressEvent",
    "MediaStateEvent",
    "PluginLifecycleEvent",
    "LogTailEvent",
    "AirtimeEvent",
    "DutyCycleEvent",
    "QueueDepthEvent",
    "PathChurnEvent",
    "TimeToCompleteEvent",
    "SuiteStatusEvent",
    "ContactWindowEvent",
    "PolicyProvenanceEvent",
    "EmergencyStopEvent",
    "ConfigChange",
    "CreateSupportInviteRequest",
    "AuthorizeSupportReaderRequest",
    "RevokeSupportReaderRequest",
    "SupportInboxActionResponse",
    "ConfigPlanResponse",
    "ApplyConfigResponse",
    "OperationHandle",
    "WorkloadStatus",
    "EmergencyStopResponse",
    "LogLine",
    "ConfigExplainEntry",
    "DoctorResponse",
    "PlanUpdateRequest",
    "UpdateInstalledRelease",
    "UpdateDiffEntry",
    "UpdatePlanResponse",
    "ApplyUpdateRequest",
    "ApplyUpdateResponse",
    "GetDiagnosticsRequest",
    "GrantTelemetryConsentRequest",
    "RevokeTelemetryConsentRequest",
    "DiagnosticsMetricLabel",
    "DiagnosticsMetric",
    "DiagnosticsSubsystem",
    "DiagnosticsService",
    "DiagnosticsUpdateSummary",
    "DiagnosticsSnapshot",
    "PrepareSupportBundleRequest",
    "SupportRedactionCount",
    "SupportRedactionSummary",
    "SupportBundlePreviewResponse",
    "WriteSupportBundleRequest",
    "WriteSupportBundleResponse",
    "ListDelegationsRequest",
    "DelegationProvenance",
    "DelegationEffect",
    "DelegationDisclosure",
    "DelegationRecord",
    "ListDelegationsResponse",
    "RevokeDelegationRequest",
    "RevokeDelegationResponse",
    "LeakTestRequest",
    "LeakCheckResult",
    "LeakTestResponse",
    "SendMessageRequest",
    "SendMessageResponse",
    "MessageRecord",
    "ListMessagesRequest",
    "ListMessagesResponse",
    "MarkMessagesReadRequest",
    "MarkMessagesReadResponse",
    "MessageFrame",
    "TransmitMessagesRequest",
    "TransmitMessagesResponse",
    "IngestMessageFramesRequest",
    "IngestMessageFramesResponse",
    "ApplyConfigRequest",
    "DoctorRequest",
    "EmergencyStopRequest",
    "ExplainConfigRequest",
    "ExplainConfigResponse",
    "GetOperationRequest",
    "GetOperationResponse",
    "ListWorkloadsRequest",
    "ListWorkloadsResponse",
    "LogTailRequest",
    "LogTailResponse",
    "PlanConfigRequest",
    "WorkloadActionRequest",
    "MeshPathInfo",
    "ResourceTransferInfo",
    "FastPathSessionInfo",
    "TelemetryConsentInfo",
    "SupportInboxInfo",
    "ListSupportBundlesRequest",
    "ListSupportBundlesResponse",
    "SupportBundleInfo",
    "ReadSupportBundleAsAgentRequest",
    "SupportAgentBundleInfo",
    "TelemetryIngestInfo",
    "EnqueueDelegationRequest",
    "EnqueueDelegationResponse",
    "ShareSupportBundleRequest",
    "SupportShareInfo",
    "SubmitSupportSubmissionRequest",
    "SupportSubmissionInfo",
    "StartResourceTransferRequest",
    "StartResourceTransferResponse",
    "BeginFastPathRendezvousRequest",
    "FastPathRendezvousInfo",
    "ApplyFastPathRendezvousRequest",
    "WorkspaceContact",
    "WorkspaceServiceDescriptor",
    "WorkspaceProfile",
    "ConnectivityStatus",
    "GetWorkspaceRequest",
    "GetWorkspaceResponse",
    "MutateContactRequest",
    "MutateContactResponse",
    "SaveProfileRequest",
    "SaveProfileResponse",
    "DeleteProfileRequest",
    "DeleteProfileResponse",
    "SetConnectivityPausedRequest",
    "SetConnectivityPausedResponse",
    "WorkspaceAttachment",
    "WorkspaceShareLink",
    "WorkspaceSyncFolder",
    "WorkspaceSyncConflict",
    "MutateWorkspaceExtrasRequest",
    "MutateWorkspaceExtrasResponse",
    "DnsPolicyStatus",
    "GetDnsPolicyRequest",
    "GetDnsPolicyResponse",
    "UpdateDnsBlocklistRequest",
    "UpdateDnsBlocklistResponse",
    "WorkspaceInstalledPlugin",
    "InstallPluginRequest",
    "InstallPluginResponse",
    "ReadShareLinkRequest",
    "ReadShareLinkResponse",
    "SyncFolderExchangeRequest",
    "SyncFolderExchangeResponse",
    "WorkflowCallRequest",
    "WorkflowCallResponse",
];

/// Returns the checked-in proto3 IDL text.
#[must_use]
pub const fn proto_text() -> &'static str {
    include_str!("../proto/quantlinks_api.proto")
}

/// Returns the proto enum identifier for an event class.
#[must_use]
pub const fn proto_event_class_name(class: EventClass) -> &'static str {
    match class {
        EventClass::Unspecified => "EVENT_CLASS_UNSPECIFIED",
        EventClass::PeerPath => "EVENT_CLASS_PEER_PATH",
        EventClass::WorkloadTransition => "EVENT_CLASS_WORKLOAD_TRANSITION",
        EventClass::TransferProgress => "EVENT_CLASS_TRANSFER_PROGRESS",
        EventClass::MediaState => "EVENT_CLASS_MEDIA_STATE",
        EventClass::PluginLifecycle => "EVENT_CLASS_PLUGIN_LIFECYCLE",
        EventClass::LogTail => "EVENT_CLASS_LOG_TAIL",
        EventClass::AirtimeUtilization => "EVENT_CLASS_AIRTIME_UTILIZATION",
        EventClass::DutyCycleCompliance => "EVENT_CLASS_DUTY_CYCLE_COMPLIANCE",
        EventClass::QueueDepth => "EVENT_CLASS_QUEUE_DEPTH",
        EventClass::PathChurn => "EVENT_CLASS_PATH_CHURN",
        EventClass::TimeToComplete => "EVENT_CLASS_TIME_TO_COMPLETE",
        EventClass::SuiteStatus => "EVENT_CLASS_SUITE_STATUS",
        EventClass::ContactWindow => "EVENT_CLASS_CONTACT_WINDOW",
        EventClass::PolicyProvenance => "EVENT_CLASS_POLICY_PROVENANCE",
        EventClass::EmergencyStop => "EVENT_CLASS_EMERGENCY_STOP",
    }
}

/// Checks that a proto text contains every required RPC/message/event class.
///
/// # Errors
///
/// Returns [`ApiError::InvalidRequest`] listing the first missing item.
pub fn check_proto_schema(proto: &str) -> Result<(), ApiError> {
    for (rpc, request, response) in REQUIRED_RPCS {
        let rpc_pattern = format!("rpc {rpc}(");
        if !proto.contains(&rpc_pattern) {
            return Err(ApiError::InvalidRequest(format!("missing RPC {rpc}")));
        }
        if !proto.contains(request) || !proto.contains(response) {
            return Err(ApiError::InvalidRequest(format!(
                "RPC {rpc} message types missing"
            )));
        }
    }
    for message in REQUIRED_MESSAGES {
        if !proto.contains(&format!("message {message} ")) {
            return Err(ApiError::InvalidRequest(format!(
                "missing message {message}"
            )));
        }
    }
    for class in EventClass::all() {
        let proto_name = proto_event_class_name(class);
        if !proto.contains(proto_name) {
            return Err(ApiError::InvalidRequest(format!(
                "missing event class {proto_name}"
            )));
        }
    }
    crate::actions::check_action_schema()?;
    for (rpc, _request, _response) in REQUIRED_RPCS {
        let (scope, summary) = rpc_metadata(rpc);
        if scope == "—" || summary.is_empty() {
            return Err(ApiError::InvalidRequest(format!(
                "RPC {rpc} is missing scope/description metadata"
            )));
        }
    }
    for line in proto.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("rpc ") {
            let Some((name, _args)) = rest.split_once('(') else {
                return Err(ApiError::InvalidRequest(String::from(
                    "malformed rpc declaration in proto schema",
                )));
            };
            if !REQUIRED_RPCS.iter().any(|(rpc, _, _)| *rpc == name) {
                return Err(ApiError::InvalidRequest(format!(
                    "RPC {name} is missing from REQUIRED_RPCS"
                )));
            }
            if !RPC_METADATA.iter().any(|(rpc, _, _)| *rpc == name) {
                return Err(ApiError::InvalidRequest(format!(
                    "RPC {name} is missing from RPC_METADATA"
                )));
            }
        }
        if let Some(rest) = trimmed.strip_prefix("message ") {
            let Some((name, _body)) = rest.split_once(' ') else {
                return Err(ApiError::InvalidRequest(String::from(
                    "malformed message declaration in proto schema",
                )));
            };
            if !REQUIRED_MESSAGES.contains(&name) {
                return Err(ApiError::InvalidRequest(format!(
                    "message {name} is missing from REQUIRED_MESSAGES"
                )));
            }
        }
    }
    Ok(())
}

/// Returns required scope and summary documentation for an RPC.
#[must_use]
pub fn rpc_metadata_public(rpc: &str) -> (&'static str, &'static str) {
    rpc_metadata(rpc)
}

/// Returns required scope and summary documentation for an RPC.
fn rpc_metadata(rpc: &str) -> (&'static str, &'static str) {
    RPC_METADATA
        .iter()
        .find(|(name, _scope, _summary)| *name == rpc)
        .map_or(("—", ""), |(_name, scope, summary)| (*scope, *summary))
}

/// Extracts proto3 field declarations for one message as `name: type` strings.
fn proto_message_fields(proto: &str, message: &str) -> Vec<String> {
    let header = format!("message {message} {{");
    let mut fields = Vec::new();
    let mut inside = false;
    for line in proto.lines() {
        let trimmed = line.trim();
        if !inside {
            if trimmed == header {
                inside = true;
            }
            continue;
        }
        if trimmed == "}" {
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let Some((left, _right)) = trimmed.split_once('=') else {
            continue;
        };
        let mut tokens = left.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        if first == "reserved" {
            continue;
        }
        let field_type = if first == "repeated" {
            let Some(inner) = tokens.next() else {
                continue;
            };
            format!("repeated {inner}")
        } else {
            String::from(first)
        };
        let Some(name) = tokens.next_back() else {
            continue;
        };
        fields.push(format!("`{name}`: `{field_type}`"));
    }
    fields
}

/// Renders the API reference markdown from the checked-in schema metadata.
#[must_use]
#[allow(
    clippy::format_push_string,
    reason = "small deterministic markdown builder"
)]
pub fn reference_markdown() -> String {
    let mut out = String::new();
    out.push_str("# quantlinks API reference\n\n");
    out.push_str("Generated from `crates/net-api/proto/quantlinks_api.proto`.\n\n");
    out.push_str("## Authentication and scopes\n\n");
    out.push_str(
        "Every RPC carries an encoded E1 pq-UCAN `session_chain` scoped to \
         `session:read`, `session:config`, `session:workload`, \
         `session:emergency`, or the separate owner capability \
         `telemetry:owner` (admin chain only; the read-only chain cannot \
         change telemetry consent). The daemon mints a per-launch bearer token and \
         scoped admin/read-only chains in its user-private session file; the \
         loopback web bridge and desktop shell inject them server-side and \
         never expose them to renderer code. Chain verification enforces \
         attenuation, lease time confidence, and revocation; mutating RPCs \
         require the matching scope and write idempotency keys.\n\n",
    );
    out.push_str("## Service `quantlinks.api.v1.NodeApi`\n\n");
    out.push_str(
        "| RPC | Scope | Request | Response | Description |\n| --- | --- | --- | --- | --- |\n",
    );
    for (rpc, request, response) in REQUIRED_RPCS {
        let (scope, summary) = rpc_metadata(rpc);
        out.push_str(&format!(
            "| `{rpc}` | `{scope}` | `{request}` | `{response}` | {summary} |\n"
        ));
    }
    out.push_str("\n## Control actions\n\n");
    out.push_str(
        "| Action | Surface | Mutating | Confirm | Idempotency | Audit | Scope |\n| --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for action in crate::actions::ACTION_DESCRIPTORS {
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} | {} | `{}` |\n",
            action.rpc,
            action.ui_surface,
            action.mutating,
            action.requires_confirmation,
            action.idempotency_key,
            action.audit,
            action.scope
        ));
    }
    out.push_str("\n## Limits and mutation safety\n\n");
    out.push_str(&format!(
        "- `LogTail.max_lines` is clamped to `{MAX_LOG_TAIL_LINES}` response lines.\n\
         - Signed update manifests are limited to {MAX_UPDATE_MANIFEST_BYTES} bytes; inline artifacts to {MAX_UPDATE_ARTIFACT_BYTES} bytes; artifact paths to {MAX_UPDATE_ARTIFACT_PATH_BYTES} bytes; allowlisted source URLs to {MAX_UPDATE_SOURCE_URL_BYTES} bytes.\n\
         - `ApplyConfig` requires the expected generation and an idempotent request key; stale plans fail instead of overwriting newer state.\n\
         - `WorkflowCall.operation` is 1 to {MAX_WORKFLOW_OPERATION_BYTES} bytes of `[a-z0-9_.-]`; `args_json` is limited to {MAX_WORKFLOW_ARGS_BYTES} bytes and `payload` to {MAX_WORKFLOW_PAYLOAD_BYTES} bytes. Operations whose final dot-separated segment is `list`, `get`, `status`, `snapshot`, `read`, `poll`, or `preview` are read-only and bypass the idempotency cache.\n\
         - `Subscribe` events carry monotonically increasing `sequence` values; clients resubscribe from the last seen sequence.\n\
         - Raw bearer tokens, session chains, keys, and plaintext payloads are never returned by status, explain, diagnostics, or support-bundle preview RPCs.\n\n"
    ));
    out.push_str("## Subscribe event classes\n\n");
    out.push_str(
        "`Subscribe` is the single server-streaming push RPC. `ApiEvent.class` covers:\n\n",
    );
    for class in EventClass::all() {
        out.push_str(&format!(
            "- `{}` (`{}`)\n",
            proto_event_class_name(class),
            class.name()
        ));
    }
    out.push_str("\n## Messages\n\n");
    out.push_str("Each message lists its proto3 fields; `bytes session_chain` carries an encoded E1 admin session chain.\n\n");
    let proto = proto_text();
    let mut messages: Vec<&str> = REQUIRED_MESSAGES.to_vec();
    messages.sort_unstable();
    for message in messages {
        let fields = proto_message_fields(proto, message);
        out.push_str(&format!("### `{message}`\n\n"));
        if fields.is_empty() {
            out.push_str("_No fields._\n\n");
        } else {
            out.push_str("Fields: ");
            out.push_str(&fields.join(", "));
            out.push_str(".\n\n");
        }
    }
    out.push_str("## JSON transcoding\n\n");
    out.push_str(
        "Webview clients use the same proto3 messages with serde JSON field names; \
         `session_chain` bytes are represented as byte arrays.\n",
    );
    out
}
