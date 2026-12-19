//! API reference generation hooks and proto compatibility checks.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::ApiError;
use crate::messages::EventClass;

/// Required RPC names in the proto schema.
pub const REQUIRED_RPCS: &[(&str, &str, &str)] = &[
    ("GetNodeStatus", "GetNodeStatusRequest", "NodeStatus"),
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
    Ok(())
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
    out.push_str("## Service `quantlinks.api.v1.NodeApi`\n\n");
    out.push_str("| RPC | Request | Response |\n| --- | --- | --- |\n");
    for (rpc, request, response) in REQUIRED_RPCS {
        out.push_str(&format!("| `{rpc}` | `{request}` | `{response}` |\n"));
    }
    out.push_str("\n## Subscribe event classes\n\n");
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
    let mut messages: Vec<&str> = REQUIRED_MESSAGES.to_vec();
    messages.sort_unstable();
    for message in messages {
        out.push_str(&format!("- `{message}`\n"));
    }
    out.push_str("\n## JSON transcoding\n\n");
    out.push_str(
        "Webview clients use the same proto3 messages with serde JSON field names; \
         `session_chain` bytes are represented as byte arrays.\n",
    );
    out
}
