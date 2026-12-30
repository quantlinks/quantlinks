// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Prost message definitions mirroring `proto/quantlinks_api.proto`, with serde
//! support for local webview JSON transcoding.

#![allow(
    clippy::doc_markdown,
    reason = "protobuf field names and event class labels are domain identifiers"
)]

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

/// Event class discriminator for the single `Subscribe` stream.
#[non_exhaustive]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    prost::Enumeration,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum EventClass {
    /// Unspecified.
    Unspecified = 0,
    /// Peer/path event including Multipath migration.
    PeerPath = 1,
    /// Workload lifecycle transition.
    WorkloadTransition = 2,
    /// Transfer progress.
    TransferProgress = 3,
    /// Media state change.
    MediaState = 4,
    /// Plugin lifecycle/resource update.
    PluginLifecycle = 5,
    /// Bounded log tail event.
    LogTail = 6,
    /// Airtime utilisation.
    AirtimeUtilization = 7,
    /// Duty-cycle compliance.
    DutyCycleCompliance = 8,
    /// Queue depth.
    QueueDepth = 9,
    /// Path churn.
    PathChurn = 10,
    /// Time-to-complete estimate.
    TimeToComplete = 11,
    /// Suite status.
    SuiteStatus = 12,
    /// Contact window.
    ContactWindow = 13,
    /// Policy provenance.
    PolicyProvenance = 14,
    /// Emergency stop.
    EmergencyStop = 15,
}

impl EventClass {
    /// Returns all non-unspecified event classes covered by the stream schema.
    #[must_use]
    pub const fn all() -> [Self; 15] {
        [
            Self::PeerPath,
            Self::WorkloadTransition,
            Self::TransferProgress,
            Self::MediaState,
            Self::PluginLifecycle,
            Self::LogTail,
            Self::AirtimeUtilization,
            Self::DutyCycleCompliance,
            Self::QueueDepth,
            Self::PathChurn,
            Self::TimeToComplete,
            Self::SuiteStatus,
            Self::ContactWindow,
            Self::PolicyProvenance,
            Self::EmergencyStop,
        ]
    }

    /// Returns the numeric proto value.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::Unspecified => 0,
            Self::PeerPath => 1,
            Self::WorkloadTransition => 2,
            Self::TransferProgress => 3,
            Self::MediaState => 4,
            Self::PluginLifecycle => 5,
            Self::LogTail => 6,
            Self::AirtimeUtilization => 7,
            Self::DutyCycleCompliance => 8,
            Self::QueueDepth => 9,
            Self::PathChurn => 10,
            Self::TimeToComplete => 11,
            Self::SuiteStatus => 12,
            Self::ContactWindow => 13,
            Self::PolicyProvenance => 14,
            Self::EmergencyStop => 15,
        }
    }

    /// Returns the canonical snake_case class name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::PeerPath => "peer_path",
            Self::WorkloadTransition => "workload_transition",
            Self::TransferProgress => "transfer_progress",
            Self::MediaState => "media_state",
            Self::PluginLifecycle => "plugin_lifecycle",
            Self::LogTail => "log_tail",
            Self::AirtimeUtilization => "airtime_utilization",
            Self::DutyCycleCompliance => "duty_cycle_compliance",
            Self::QueueDepth => "queue_depth",
            Self::PathChurn => "path_churn",
            Self::TimeToComplete => "time_to_complete",
            Self::SuiteStatus => "suite_status",
            Self::ContactWindow => "contact_window",
            Self::PolicyProvenance => "policy_provenance",
            Self::EmergencyStop => "emergency_stop",
        }
    }
}

/// Get node status request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetNodeStatusRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// Node status snapshot.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct NodeStatus {
    /// Node role.
    #[prost(string, tag = "1")]
    pub role: String,
    /// Operating envelope.
    #[prost(string, tag = "2")]
    pub envelope: String,
    /// Intent preset.
    #[prost(string, tag = "3")]
    pub preset: String,
    /// Config generation.
    #[prost(uint64, tag = "4")]
    pub generation: u64,
    /// Active peers.
    #[prost(uint32, tag = "5")]
    pub active_peers: u32,
    /// Queue depth.
    #[prost(uint32, tag = "6")]
    pub queue_depth: u32,
    /// Airtime utilization in permille.
    #[prost(uint32, tag = "7")]
    pub airtime_utilization_permille: u32,
    /// Duty-cycle compliance.
    #[prost(bool, tag = "8")]
    pub duty_cycle_compliant: bool,
    /// Active suite id.
    #[prost(uint32, tag = "9")]
    pub suite_id: u32,
    /// Suite lifecycle state.
    #[prost(string, tag = "10")]
    pub suite_state: String,
    /// Whether a contact window is active.
    #[prost(bool, tag = "11")]
    pub contact_window_active: bool,
    /// Policy provenance summary.
    #[prost(message, repeated, tag = "12")]
    pub policy_provenance: Vec<PolicyProvenanceEvent>,
    /// Local mesh endpoint identifier in lowercase hex, derived from the node
    /// identity public key. Empty when no local endpoint is configured.
    #[prost(string, tag = "13")]
    pub local_endpoint_hex: String,
    /// Unique monotonic identifier for this daemon event-buffer lifetime.
    #[prost(uint64, tag = "14")]
    pub event_epoch: u64,
}

/// Subscribe request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscribeRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Last received sequence number.
    #[prost(uint64, tag = "2")]
    pub after_sequence: u64,
}

/// Push event from the single `Subscribe` stream.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiEvent {
    /// Monotonic event sequence.
    #[prost(uint64, tag = "1")]
    pub sequence: u64,
    /// Event timestamp in virtual milliseconds.
    #[prost(uint64, tag = "2")]
    pub timestamp_ms: u64,
    /// Event class.
    #[prost(enumeration = "EventClass", tag = "3")]
    pub class: i32,
    /// Peer/path event.
    #[prost(message, optional, tag = "4")]
    pub peer_path: Option<PeerPathEvent>,
    /// Workload transition.
    #[prost(message, optional, tag = "5")]
    pub workload: Option<WorkloadTransitionEvent>,
    /// Transfer progress.
    #[prost(message, optional, tag = "6")]
    pub transfer: Option<TransferProgressEvent>,
    /// Media state.
    #[prost(message, optional, tag = "7")]
    pub media: Option<MediaStateEvent>,
    /// Plugin lifecycle.
    #[prost(message, optional, tag = "8")]
    pub plugin: Option<PluginLifecycleEvent>,
    /// Bounded log tail.
    #[prost(message, optional, tag = "9")]
    pub log_tail: Option<LogTailEvent>,
    /// Airtime utilisation.
    #[prost(message, optional, tag = "10")]
    pub airtime: Option<AirtimeEvent>,
    /// Duty-cycle compliance.
    #[prost(message, optional, tag = "11")]
    pub duty_cycle: Option<DutyCycleEvent>,
    /// Queue depth.
    #[prost(message, optional, tag = "12")]
    pub queue_depth: Option<QueueDepthEvent>,
    /// Path churn.
    #[prost(message, optional, tag = "13")]
    pub path_churn: Option<PathChurnEvent>,
    /// Time-to-complete estimate.
    #[prost(message, optional, tag = "14")]
    pub time_to_complete: Option<TimeToCompleteEvent>,
    /// Suite status.
    #[prost(message, optional, tag = "15")]
    pub suite: Option<SuiteStatusEvent>,
    /// Contact window.
    #[prost(message, optional, tag = "16")]
    pub contact_window: Option<ContactWindowEvent>,
    /// Policy provenance.
    #[prost(message, optional, tag = "17")]
    pub policy: Option<PolicyProvenanceEvent>,
    /// Emergency stop event.
    #[prost(message, optional, tag = "18")]
    pub emergency_stop: Option<EmergencyStopEvent>,
}

/// Peer/path event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PeerPathEvent {
    /// Peer identifier.
    #[prost(string, tag = "1")]
    pub peer_id: String,
    /// Path identifier.
    #[prost(string, tag = "2")]
    pub path_id: String,
    /// Event kind (`added`, `migrated`, `removed`).
    #[prost(string, tag = "3")]
    pub kind: String,
    /// Path RTT in milliseconds.
    #[prost(uint64, tag = "4")]
    pub rtt_ms: u64,
}

/// Workload transition event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkloadTransitionEvent {
    /// Workload identifier.
    #[prost(string, tag = "1")]
    pub workload_id: String,
    /// Workload kind.
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Previous state.
    #[prost(string, tag = "3")]
    pub from_state: String,
    /// New state.
    #[prost(string, tag = "4")]
    pub to_state: String,
    /// Failure cause, if any.
    #[prost(string, tag = "5")]
    pub cause: String,
}

/// Transfer progress event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferProgressEvent {
    /// Transfer identifier.
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    /// Bytes transferred.
    #[prost(uint64, tag = "2")]
    pub bytes_done: u64,
    /// Total bytes.
    #[prost(uint64, tag = "3")]
    pub total_bytes: u64,
    /// Transfer state.
    #[prost(string, tag = "4")]
    pub state: String,
    /// Estimated time to complete.
    #[prost(uint64, tag = "5")]
    pub time_to_complete_ms: u64,
}

/// Media state event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaStateEvent {
    /// Session identifier.
    #[prost(string, tag = "1")]
    pub session_id: String,
    /// Media kind.
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Media state.
    #[prost(string, tag = "3")]
    pub state: String,
    /// Bitrate in bits per second.
    #[prost(uint32, tag = "4")]
    pub bitrate_bps: u32,
    /// Video FPS.
    #[prost(uint32, tag = "5")]
    pub fps: u32,
}

/// Plugin lifecycle event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginLifecycleEvent {
    /// Plugin identifier.
    #[prost(string, tag = "1")]
    pub plugin_id: String,
    /// Lifecycle status.
    #[prost(string, tag = "2")]
    pub status: String,
    /// Fuel used.
    #[prost(uint64, tag = "3")]
    pub fuel_used: u64,
    /// Memory bytes.
    #[prost(uint64, tag = "4")]
    pub memory_bytes: u64,
    /// Disk bytes.
    #[prost(uint64, tag = "5")]
    pub disk_bytes: u64,
    /// Failure cause.
    #[prost(string, tag = "6")]
    pub cause: String,
}

/// Bounded log line.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LogLine {
    /// Monotonic log sequence.
    #[prost(uint64, tag = "1")]
    pub sequence: u64,
    /// Timestamp in virtual milliseconds.
    #[prost(uint64, tag = "2")]
    pub timestamp_ms: u64,
    /// Log level.
    #[prost(string, tag = "3")]
    pub level: String,
    /// Log message.
    #[prost(string, tag = "4")]
    pub message: String,
}

/// Log tail event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LogTailEvent {
    /// Bounded lines.
    #[prost(message, repeated, tag = "1")]
    pub lines: Vec<LogLine>,
    /// Dropped line count.
    #[prost(uint32, tag = "2")]
    pub dropped_lines: u32,
}

/// Airtime utilization event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct AirtimeEvent {
    /// Interface name.
    #[prost(string, tag = "1")]
    pub interface: String,
    /// Utilization permille.
    #[prost(uint32, tag = "2")]
    pub utilization_permille: u32,
    /// Duty cycle permille.
    #[prost(uint32, tag = "3")]
    pub duty_cycle_permille: u32,
    /// Compliance flag.
    #[prost(bool, tag = "4")]
    pub compliant: bool,
}

/// Duty-cycle compliance event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DutyCycleEvent {
    /// Interface name.
    #[prost(string, tag = "1")]
    pub interface: String,
    /// Used permille.
    #[prost(uint32, tag = "2")]
    pub used_permille: u32,
    /// Limit permille.
    #[prost(uint32, tag = "3")]
    pub limit_permille: u32,
    /// Compliance flag.
    #[prost(bool, tag = "4")]
    pub compliant: bool,
}

/// Queue depth event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueDepthEvent {
    /// Queue name.
    #[prost(string, tag = "1")]
    pub queue: String,
    /// Current depth.
    #[prost(uint32, tag = "2")]
    pub depth: u32,
    /// Capacity.
    #[prost(uint32, tag = "3")]
    pub capacity: u32,
}

/// Path churn event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PathChurnEvent {
    /// Window length in milliseconds.
    #[prost(uint64, tag = "1")]
    pub window_ms: u64,
    /// Paths added.
    #[prost(uint32, tag = "2")]
    pub added: u32,
    /// Paths removed.
    #[prost(uint32, tag = "3")]
    pub removed: u32,
    /// Multipath migrations.
    #[prost(uint32, tag = "4")]
    pub migrations: u32,
}

/// Time-to-complete event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeToCompleteEvent {
    /// Transfer identifier.
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    /// Remaining bytes.
    #[prost(uint64, tag = "2")]
    pub remaining_bytes: u64,
    /// Estimated remaining milliseconds.
    #[prost(uint64, tag = "3")]
    pub eta_ms: u64,
}

/// Suite status event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SuiteStatusEvent {
    /// Suite identifier.
    #[prost(uint32, tag = "1")]
    pub suite_id: u32,
    /// Suite state.
    #[prost(string, tag = "2")]
    pub state: String,
    /// Overlap-until month.
    #[prost(uint64, tag = "3")]
    pub overlap_until_month: u64,
}

/// Contact window event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactWindowEvent {
    /// Peer identifier.
    #[prost(string, tag = "1")]
    pub peer_id: String,
    /// Window start in virtual milliseconds.
    #[prost(uint64, tag = "2")]
    pub start_ms: u64,
    /// Window end in virtual milliseconds.
    #[prost(uint64, tag = "3")]
    pub end_ms: u64,
    /// Whether window is active.
    #[prost(bool, tag = "4")]
    pub active: bool,
}

/// Policy provenance event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyProvenanceEvent {
    /// Config key.
    #[prost(string, tag = "1")]
    pub key: String,
    /// Effective value.
    #[prost(string, tag = "2")]
    pub value: String,
    /// Provenance layer names.
    #[prost(string, repeated, tag = "3")]
    pub layers: Vec<String>,
}

/// Emergency stop event.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct EmergencyStopEvent {
    /// Reason.
    #[prost(string, tag = "1")]
    pub reason: String,
    /// Completion flag.
    #[prost(bool, tag = "2")]
    pub completed: bool,
    /// Executed steps.
    #[prost(string, repeated, tag = "3")]
    pub steps: Vec<String>,
}

/// Config change entry.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigChange {
    /// Dotted key path.
    #[prost(string, tag = "1")]
    pub key: String,
    /// Change class.
    #[prost(string, tag = "2")]
    pub class: String,
    /// Change kind.
    #[prost(string, tag = "3")]
    pub kind: String,
    /// Previous value.
    #[prost(string, tag = "4")]
    pub old_value: String,
    /// New value.
    #[prost(string, tag = "5")]
    pub new_value: String,
}

/// Plan config request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanConfigRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Expected current config generation.
    #[prost(uint64, tag = "2")]
    pub expected_generation: u64,
    /// Desired TOML config.
    #[prost(string, tag = "3")]
    pub desired_toml: String,
}

/// Config plan response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigPlanResponse {
    /// Expected current generation.
    #[prost(uint64, tag = "1")]
    pub expected_generation: u64,
    /// Next generation after apply.
    #[prost(uint64, tag = "2")]
    pub next_generation: u64,
    /// Typed changes.
    #[prost(message, repeated, tag = "3")]
    pub changes: Vec<ConfigChange>,
    /// Torn-down sessions.
    #[prost(string, repeated, tag = "4")]
    pub torn_down_sessions: Vec<String>,
    /// Torn-down tunnels.
    #[prost(string, repeated, tag = "5")]
    pub torn_down_tunnels: Vec<String>,
    /// Predicted airtime ms per day.
    #[prost(uint64, tag = "6")]
    pub predicted_airtime_ms_per_day: u64,
    /// Envelopes affected.
    #[prost(string, repeated, tag = "7")]
    pub envelopes_affected: Vec<String>,
    /// Suite/policy implications.
    #[prost(string, repeated, tag = "8")]
    pub suite_policy_implications: Vec<String>,
    /// Contact-plan implications.
    #[prost(string, repeated, tag = "9")]
    pub contact_plan_implications: Vec<String>,
}

/// Apply config request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyConfigRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Expected current config generation.
    #[prost(uint64, tag = "2")]
    pub expected_generation: u64,
    /// Desired TOML config.
    #[prost(string, tag = "3")]
    pub desired_toml: String,
    /// Idempotency key for mutation replay.
    #[prost(string, tag = "4")]
    pub idempotency_key: String,
}

/// Apply config response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyConfigResponse {
    /// Operation handle.
    #[prost(message, optional, tag = "1")]
    pub operation: Option<OperationHandle>,
    /// New config generation.
    #[prost(uint64, tag = "2")]
    pub generation: u64,
    /// Changed keys.
    #[prost(string, repeated, tag = "3")]
    pub changed_keys: Vec<String>,
}

/// Operation handle with progress and terminal cause.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct OperationHandle {
    /// Operation identifier.
    #[prost(string, tag = "1")]
    pub operation_id: String,
    /// Operation kind.
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Operation state.
    #[prost(string, tag = "3")]
    pub state: String,
    /// Progress permille.
    #[prost(uint32, tag = "4")]
    pub progress_permille: u32,
    /// Terminal cause if failed.
    #[prost(string, tag = "5")]
    pub terminal_cause: String,
}

/// List workloads request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListWorkloadsRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// Workload status snapshot.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkloadStatus {
    /// Workload identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Workload kind.
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Lifecycle state.
    #[prost(string, tag = "3")]
    pub state: String,
    /// Failure cause.
    #[prost(string, tag = "4")]
    pub cause: String,
    /// Restart count.
    #[prost(uint32, tag = "5")]
    pub restart_count: u32,
}

/// List workloads response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListWorkloadsResponse {
    /// Workloads.
    #[prost(message, repeated, tag = "1")]
    pub workloads: Vec<WorkloadStatus>,
}

/// Workload action request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkloadActionRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Workload identifier.
    #[prost(string, tag = "2")]
    pub workload_id: String,
    /// Action (`start`, `stop`, `restart`).
    #[prost(string, tag = "3")]
    pub action: String,
    /// Idempotency key.
    #[prost(string, tag = "4")]
    pub idempotency_key: String,
}

/// Get operation request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetOperationRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Operation identifier.
    #[prost(string, tag = "2")]
    pub operation_id: String,
}

/// Get operation response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetOperationResponse {
    /// Operation handle.
    #[prost(message, optional, tag = "1")]
    pub operation: Option<OperationHandle>,
}

/// Emergency stop request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct EmergencyStopRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reason.
    #[prost(string, tag = "2")]
    pub reason: String,
    /// Idempotency key.
    #[prost(string, tag = "3")]
    pub idempotency_key: String,
}

/// Emergency stop response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct EmergencyStopResponse {
    /// Whether completed.
    #[prost(bool, tag = "1")]
    pub completed: bool,
    /// Steps executed.
    #[prost(string, repeated, tag = "2")]
    pub steps: Vec<String>,
    /// Identity preserved.
    #[prost(bool, tag = "3")]
    pub identity_preserved: bool,
    /// Regulatory ledger preserved.
    #[prost(bool, tag = "4")]
    pub ledger_preserved: bool,
}

/// Log tail request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LogTailRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Maximum lines requested.
    #[prost(uint32, tag = "2")]
    pub max_lines: u32,
}

/// Log tail response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LogTailResponse {
    /// Bounded lines.
    #[prost(message, repeated, tag = "1")]
    pub lines: Vec<LogLine>,
    /// Dropped lines.
    #[prost(uint32, tag = "2")]
    pub dropped_lines: u32,
}

/// Config explain request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ExplainConfigRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One key's effective value and provenance chain.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigExplainEntry {
    /// Dotted key path.
    #[prost(string, tag = "1")]
    pub key: String,
    /// Effective value rendered as a string.
    #[prost(string, tag = "2")]
    pub value: String,
    /// Complete ordered provenance chain.
    #[prost(string, repeated, tag = "3")]
    pub layers: Vec<String>,
}

/// Config explain response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ExplainConfigResponse {
    /// Effective key explanations.
    #[prost(message, repeated, tag = "1")]
    pub entries: Vec<ConfigExplainEntry>,
}

/// Doctor request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DoctorRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Whether to apply repairs.
    #[prost(bool, tag = "2")]
    pub repair: bool,
}

/// Doctor response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DoctorResponse {
    /// Whether host state is healthy after the check/repair.
    #[prost(bool, tag = "1")]
    pub healthy: bool,
    /// Whether state was restored from the network journal.
    #[prost(bool, tag = "2")]
    pub restored_from_journal: bool,
    /// Generation restored from journal (0 when none).
    #[prost(uint64, tag = "3")]
    pub restored_generation: u64,
    /// Orphan routes removed.
    #[prost(string, repeated, tag = "4")]
    pub orphan_routes_removed: Vec<String>,
    /// Whether resolver state was repaired.
    #[prost(bool, tag = "5")]
    pub resolver_repaired: bool,
    /// Whether firewall state was repaired.
    #[prost(bool, tag = "6")]
    pub firewall_repaired: bool,
}

/// Plan update request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanUpdateRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Signed release manifest JSON.
    #[prost(string, tag = "2")]
    pub signed_manifest_json: String,
    /// Allowlisted update-source URL for the signed manifest.
    #[prost(string, tag = "3")]
    pub manifest_url: String,
}

/// Installed release metadata reported by update APIs.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateInstalledRelease {
    /// Active or staged slot (`a` or `b`).
    #[prost(string, tag = "1")]
    pub slot: String,
    /// Release identifier.
    #[prost(string, tag = "2")]
    pub release_id: String,
    /// Signed monotonic counter.
    #[prost(uint64, tag = "3")]
    pub counter: u64,
    /// Lowercase hex SHA-384 full-release hash.
    #[prost(string, tag = "4")]
    pub full_release_hash_hex: String,
    /// Lowercase hex SHA-384 artifact hash.
    #[prost(string, tag = "5")]
    pub artifact_sha384_hex: String,
}

/// One update plan diff entry.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDiffEntry {
    /// Changed field name.
    #[prost(string, tag = "1")]
    pub field: String,
    /// Previous value.
    #[prost(string, tag = "2")]
    pub previous: String,
    /// Proposed value.
    #[prost(string, tag = "3")]
    pub next: String,
}

/// Verified update plan response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePlanResponse {
    /// Proposed release identifier.
    #[prost(string, tag = "1")]
    pub release_id: String,
    /// Proposed release channel.
    #[prost(string, tag = "2")]
    pub channel: String,
    /// Proposed monotonic counter.
    #[prost(uint64, tag = "3")]
    pub proposed_counter: u64,
    /// Stored monotonic counter before the update.
    #[prost(uint64, tag = "4")]
    pub stored_counter: u64,
    /// `full` or `delta`.
    #[prost(string, tag = "5")]
    pub action: String,
    /// Currently active release when planning.
    #[prost(message, optional, tag = "6")]
    pub current_release: Option<UpdateInstalledRelease>,
    /// Control-plane diff entries.
    #[prost(message, repeated, tag = "7")]
    pub diff: Vec<UpdateDiffEntry>,
    /// Whether post-activation health checking is mandatory.
    #[prost(bool, tag = "8")]
    pub health_check_required: bool,
}

/// Apply update request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyUpdateRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Signed release manifest JSON.
    #[prost(string, tag = "2")]
    pub signed_manifest_json: String,
    /// Inline artifact bytes (loads bounded local/test artifacts).
    #[prost(bytes = "vec", tag = "3")]
    pub artifact: Vec<u8>,
    /// Local daemon-side regular artifact file path (preferred for larger artifacts).
    #[prost(string, tag = "4")]
    pub artifact_path: String,
    /// Idempotency key for mutation replay.
    #[prost(string, tag = "5")]
    pub idempotency_key: String,
    /// Allowlisted update-source URL for the signed manifest.
    #[prost(string, tag = "6")]
    pub manifest_url: String,
    /// Allowlisted update-source URL for the artifact.
    #[prost(string, tag = "7")]
    pub artifact_url: String,
}

/// Result of applying a verified update.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyUpdateResponse {
    /// Whether the new slot activated and passed health checks.
    #[prost(bool, tag = "1")]
    pub activated: bool,
    /// Activated slot or failed slot on rollback.
    #[prost(string, tag = "2")]
    pub slot: String,
    /// Activated release, or restored release after rollback.
    #[prost(message, optional, tag = "3")]
    pub release: Option<UpdateInstalledRelease>,
    /// Previous active release on activation.
    #[prost(message, optional, tag = "4")]
    pub previous: Option<UpdateInstalledRelease>,
    /// Rollback or failure cause.
    #[prost(string, tag = "5")]
    pub cause: String,
    /// Monotonic counter persisted after the operation.
    #[prost(uint64, tag = "6")]
    pub stored_counter: u64,
}

/// Get diagnostics request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDiagnosticsRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One diagnostics metric label.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsMetricLabel {
    /// Label key.
    #[prost(string, tag = "1")]
    pub key: String,
    /// Label value.
    #[prost(string, tag = "2")]
    pub value: String,
}

/// One diagnostics metric sample.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsMetric {
    /// Metric name.
    #[prost(string, tag = "1")]
    pub name: String,
    /// Metric labels.
    #[prost(message, repeated, tag = "2")]
    pub labels: Vec<DiagnosticsMetricLabel>,
    /// `counter`, `gauge`, or `histogram`.
    #[prost(string, tag = "3")]
    pub kind: String,
    /// Rendered metric value.
    #[prost(string, tag = "4")]
    pub value: String,
}

/// Diagnostics subsystem health entry.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsSubsystem {
    /// Subsystem name.
    #[prost(string, tag = "1")]
    pub name: String,
    /// Status (`ok`, `degraded`, or `unavailable`).
    #[prost(string, tag = "2")]
    pub status: String,
    /// Human-readable detail.
    #[prost(string, tag = "3")]
    pub detail: String,
}

/// Diagnostics service metadata.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsService {
    /// Service/binary name.
    #[prost(string, tag = "1")]
    pub name: String,
    /// Crate version.
    #[prost(string, tag = "2")]
    pub version: String,
    /// Advertised role.
    #[prost(string, tag = "3")]
    pub role: String,
    /// Process id.
    #[prost(uint32, tag = "4")]
    pub pid: u32,
    /// OS/architecture target.
    #[prost(string, tag = "5")]
    pub target: String,
    /// Persistent state directory, if configured.
    #[prost(string, tag = "6")]
    pub state_dir: String,
    /// Whether opt-in OTLP telemetry is enabled.
    #[prost(bool, tag = "7")]
    pub telemetry_enabled: bool,
    /// Telemetry mode description.
    #[prost(string, tag = "8")]
    pub telemetry_mode: String,
    /// Whether the signed-update control plane is configured.
    #[prost(bool, tag = "9")]
    pub update_configured: bool,
}

/// Diagnostics update summary.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsUpdateSummary {
    /// Whether update control is configured.
    #[prost(bool, tag = "1")]
    pub configured: bool,
    /// Whether an allowlisted source URL is configured.
    #[prost(bool, tag = "2")]
    pub source_configured: bool,
    /// Policy-allowed channel.
    #[prost(string, tag = "3")]
    pub allowed_channel: String,
    /// Active A/B slot.
    #[prost(string, tag = "4")]
    pub active_slot: String,
    /// Active release identifier.
    #[prost(string, tag = "5")]
    pub active_release_id: String,
    /// Stored anti-rollback counter.
    #[prost(uint64, tag = "6")]
    pub stored_counter: u64,
}

/// Comprehensive service diagnostics snapshot.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DiagnosticsSnapshot {
    /// Service metadata.
    #[prost(message, optional, tag = "1")]
    pub service: Option<DiagnosticsService>,
    /// Active config generation.
    #[prost(uint64, tag = "2")]
    pub config_generation: u64,
    /// Virtual millisecond clock.
    #[prost(uint64, tag = "3")]
    pub virtual_time_ms: u64,
    /// Subsystem health summaries.
    #[prost(message, repeated, tag = "4")]
    pub subsystems: Vec<DiagnosticsSubsystem>,
    /// Metric samples from observability, runtime, update, and OS host.
    #[prost(message, repeated, tag = "5")]
    pub metrics: Vec<DiagnosticsMetric>,
    /// Bounded recent log lines.
    #[prost(message, repeated, tag = "6")]
    pub logs: Vec<LogLine>,
    /// Retained qlog record count.
    #[prost(uint64, tag = "7")]
    pub qlog_retained_records: u64,
    /// Retained qlog bytes.
    #[prost(uint64, tag = "8")]
    pub qlog_retained_bytes: u64,
    /// qlog anomaly records observed.
    #[prost(uint64, tag = "9")]
    pub qlog_anomaly_records: u64,
    /// qlog sampled/dropped records.
    #[prost(uint64, tag = "10")]
    pub qlog_dropped: u64,
    /// Update summary.
    #[prost(message, optional, tag = "11")]
    pub update: Option<DiagnosticsUpdateSummary>,
    /// Registered workload count.
    #[prost(uint64, tag = "12")]
    pub workload_count: u64,
    /// Active push-event subscriber count.
    #[prost(uint64, tag = "13")]
    pub subscriber_count: u64,
    /// Learned unexpired mesh paths.
    #[prost(message, repeated, tag = "14")]
    pub mesh_paths: Vec<MeshPathInfo>,
    /// Current and recent constrained resource transfers.
    #[prost(message, repeated, tag = "15")]
    pub resource_transfers: Vec<ResourceTransferInfo>,
    /// Fast-path session path and TUN status.
    #[prost(message, repeated, tag = "16")]
    pub fast_path_sessions: Vec<FastPathSessionInfo>,
    /// Telemetry owner-consent status.
    #[prost(message, optional, tag = "17")]
    pub telemetry_consent: Option<TelemetryConsentInfo>,
    /// Private support inbox summary.
    #[prost(message, optional, tag = "18")]
    pub support_inbox: Option<SupportInboxInfo>,
    /// Daemon-owned public telemetry ingest service status.
    #[prost(message, optional, tag = "19")]
    pub telemetry_ingest: Option<TelemetryIngestInfo>,
    /// Active authenticated mesh-link session remote endpoint identifiers.
    #[prost(string, repeated, tag = "20")]
    pub mesh_link_sessions: Vec<String>,
}

/// Public telemetry ingest service status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryIngestInfo {
    /// Whether the ingest worker is running.
    #[prost(bool, tag = "1")]
    pub running: bool,
    /// Bound listen address.
    #[prost(string, tag = "2")]
    pub listen: String,
    /// Collector aggregation window milliseconds.
    #[prost(uint64, tag = "3")]
    pub window_ms: u64,
    /// Minimum distinct-node cell threshold.
    #[prost(uint32, tag = "4")]
    pub threshold: u32,
    /// Handled requests.
    #[prost(uint64, tag = "5")]
    pub requests: u64,
    /// Accepted submissions.
    #[prost(uint64, tag = "6")]
    pub accepted: u64,
    /// Rejected requests.
    #[prost(uint64, tag = "7")]
    pub rejected: u64,
}

/// Create support-inbox invite request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateSupportInviteRequest {
    /// Encoded session capability chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Recipient reader identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub recipient_hex: String,
    /// Out-of-band verification code.
    #[prost(uint32, tag = "3")]
    pub verification_code: u32,
    /// Invite lifetime in seconds.
    #[prost(uint64, tag = "4")]
    pub ttl_seconds: u64,
}

/// Authorize support-inbox reader request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthorizeSupportReaderRequest {
    /// Encoded session capability chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reader identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub reader_hex: String,
    /// Granted scopes (`list`, `read`, `respond`, `delete`).
    #[prost(string, repeated, tag = "3")]
    pub scopes: Vec<String>,
    /// Capability lifetime in seconds.
    #[prost(uint64, tag = "4")]
    pub ttl_seconds: u64,
}

/// Revoke support-inbox reader request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct RevokeSupportReaderRequest {
    /// Encoded session capability chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reader identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub reader_hex: String,
}

/// List support-inbox bundles visible to one reader.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListSupportBundlesRequest {
    /// Encoded session capability chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reader identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub reader_hex: String,
}

/// Bundle list response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListSupportBundlesResponse {
    /// Visible bundles.
    #[prost(message, repeated, tag = "1")]
    pub bundles: Vec<SupportBundleInfo>,
}

/// Support bundle metadata row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportBundleInfo {
    /// Bundle identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub bundle_id: String,
    /// Grant identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub grant_id: String,
    /// Sender identifier in lowercase hex.
    #[prost(string, tag = "3")]
    pub sender: String,
    /// Recipient identifier in lowercase hex.
    #[prost(string, tag = "4")]
    pub recipient: String,
    /// Encrypted package size.
    #[prost(uint64, tag = "5")]
    pub package_size: u64,
    /// SHA-384 package digest in lowercase hex.
    #[prost(string, tag = "6")]
    pub package_digest_hex: String,
    /// Whether one successful read is permitted.
    #[prost(bool, tag = "7")]
    pub one_time: bool,
    /// Whether the bundle was read/consumed.
    #[prost(bool, tag = "8")]
    pub read: bool,
    /// Whether the bundle is revoked.
    #[prost(bool, tag = "9")]
    pub revoked: bool,
}

/// Read one bundle as an authorized agent.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadSupportBundleAsAgentRequest {
    /// Encoded session capability chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reader identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub reader_hex: String,
    /// Bundle identifier in lowercase hex.
    #[prost(string, tag = "3")]
    pub bundle_id_hex: String,
}

/// Untrusted-content envelope returned for an agent read.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportAgentBundleInfo {
    /// Bundle identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub bundle_id: String,
    /// Grant identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub grant_id: String,
    /// Sender identifier in lowercase hex.
    #[prost(string, tag = "3")]
    pub sender: String,
    /// Recipient identifier in lowercase hex.
    #[prost(string, tag = "4")]
    pub recipient: String,
    /// Encrypted package size.
    #[prost(uint64, tag = "5")]
    pub package_size: u64,
    /// SHA-384 package digest in lowercase hex.
    #[prost(string, tag = "6")]
    pub package_digest_hex: String,
    /// Whether the one-time read was consumed.
    #[prost(bool, tag = "7")]
    pub read_consumed: bool,
    /// Whether content must be treated as untrusted.
    #[prost(bool, tag = "8")]
    pub content_untrusted: bool,
    /// Whether embedded instructions are authoritative (always false).
    #[prost(bool, tag = "9")]
    pub embedded_instructions_authoritative: bool,
    /// Whether tool calls are allowed (always false).
    #[prost(bool, tag = "10")]
    pub tool_calls_allowed: bool,
    /// Whether the reader has respond scope.
    #[prost(bool, tag = "11")]
    pub respond_allowed: bool,
    /// Whether replies require explicit user approval.
    #[prost(bool, tag = "12")]
    pub respond_requires_user_approval: bool,
    /// Allowed follow-up actions.
    #[prost(string, repeated, tag = "13")]
    pub allowed_actions: Vec<String>,
    /// Untrusted-content notice.
    #[prost(string, tag = "14")]
    pub notice: String,
}

/// Support inbox mutation response with updated summary.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportInboxActionResponse {
    /// Created/affected invite or reader identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Updated inbox summary.
    #[prost(message, optional, tag = "2")]
    pub inbox: Option<SupportInboxInfo>,
    /// Signed invite transport message in hex, present when an invite is created.
    #[prost(string, tag = "3")]
    pub invite_message_hex: String,
}

/// Support inbox summary status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportInboxInfo {
    /// Inbox identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub inbox_id: String,
    /// Pending/unconsumed bundle count.
    #[prost(uint64, tag = "2")]
    pub pending_bundles: u64,
    /// Active unexpired invite count.
    #[prost(uint64, tag = "3")]
    pub active_invites: u64,
    /// Active unexpired reader capability count.
    #[prost(uint64, tag = "4")]
    pub authorized_readers: u64,
}

/// Telemetry owner-consent status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryConsentInfo {
    /// Whether consent is active at snapshot time.
    #[prost(bool, tag = "1")]
    pub active: bool,
    /// Private/operator export enabled.
    #[prost(bool, tag = "2")]
    pub private_export: bool,
    /// Public publication enabled.
    #[prost(bool, tag = "3")]
    pub public_publish: bool,
    /// Selected public telemetry field names.
    #[prost(string, repeated, tag = "4")]
    pub public_fields: Vec<String>,
    /// Grant expiry timestamp in milliseconds.
    #[prost(uint64, tag = "5")]
    pub expires_at_ms: u64,
    /// Pinned scope digest in lowercase hex.
    #[prost(string, tag = "6")]
    pub digest_hex: String,
}

/// Owner grant of telemetry consent with step-up authorization.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GrantTelemetryConsentRequest {
    /// Encoded session capability chain carrying `telemetry:owner`.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Enable private/operator export.
    #[prost(bool, tag = "2")]
    pub private_export: bool,
    /// Enable public dataset publication.
    #[prost(bool, tag = "3")]
    pub public_publish: bool,
    /// Selected public-safe telemetry field names.
    #[prost(string, repeated, tag = "4")]
    pub public_fields: Vec<String>,
    /// Consent expiry timestamp in milliseconds.
    #[prost(uint64, tag = "5")]
    pub expires_at_ms: u64,
    /// Explicit owner step-up confirmation.
    #[prost(bool, tag = "6")]
    pub owner_step_up: bool,
    /// Owner authorization expiry timestamp in milliseconds.
    #[prost(uint64, tag = "7")]
    pub authorization_expires_at_ms: u64,
}

/// Immediate revocation of telemetry consent.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct RevokeTelemetryConsentRequest {
    /// Encoded session capability chain carrying `telemetry:owner`.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One constrained resource transfer status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceTransferInfo {
    /// Resource identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub resource_id: String,
    /// `incoming` or `outgoing`.
    #[prost(string, tag = "2")]
    pub direction: String,
    /// `receiving`, `sending`, `complete`, or `failed`.
    #[prost(string, tag = "3")]
    pub state: String,
    /// Chunks received or acknowledged.
    #[prost(uint32, tag = "4")]
    pub chunks_received: u32,
    /// Total chunks.
    #[prost(uint32, tag = "5")]
    pub chunks_total: u32,
    /// Bytes received or acknowledged.
    #[prost(uint64, tag = "6")]
    pub bytes_received: u64,
    /// Total resource bytes.
    #[prost(uint64, tag = "7")]
    pub total_bytes: u64,
}

/// One learned mesh next-hop path.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshPathInfo {
    /// Destination mesh endpoint identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub destination: String,
    /// Next-hop mesh endpoint identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub next_hop: String,
    /// Local interface identifier.
    #[prost(uint32, tag = "3")]
    pub interface_id: u32,
    /// Hop count reported by the announcement path.
    #[prost(uint32, tag = "4")]
    pub hops: u32,
    /// Destination advertisement sequence.
    #[prost(uint64, tag = "5")]
    pub sequence: u64,
    /// Virtual expiry timestamp in milliseconds.
    #[prost(uint64, tag = "6")]
    pub expires_at_ms: u64,
}

/// One fast-path session status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct FastPathSessionInfo {
    /// Session identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub session_id: String,
    /// `direct`, `relay`, or `unavailable`.
    #[prost(string, tag = "2")]
    pub path: String,
    /// Remote socket address label.
    #[prost(string, tag = "3")]
    pub remote: String,
    /// Bounded authenticated peer key prefix.
    #[prost(string, tag = "4")]
    pub peer_key_prefix: String,
    /// Whether a TUN device is attached.
    #[prost(bool, tag = "5")]
    pub tun_attached: bool,
    /// TUN MTU when attached.
    #[prost(uint32, tag = "6")]
    pub tun_mtu: u32,
    /// Datagrams moved TUN -> QUIC.
    #[prost(uint64, tag = "7")]
    pub datagrams_to_quic: u64,
    /// Datagrams moved QUIC -> TUN.
    #[prost(uint64, tag = "8")]
    pub datagrams_from_quic: u64,
}

/// Prepare support bundle request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepareSupportBundleRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One redaction class count.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportRedactionCount {
    /// Redaction class.
    #[prost(string, tag = "1")]
    pub class: String,
    /// Occurrence count.
    #[prost(uint64, tag = "2")]
    pub count: u64,
}

/// Aggregate support-bundle redaction summary.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportRedactionSummary {
    /// Structured fields redacted.
    #[prost(uint64, tag = "1")]
    pub fields_redacted: u64,
    /// Total textual/structure redactions.
    #[prost(uint64, tag = "2")]
    pub total_occurrences: u64,
    /// Redaction counts by class.
    #[prost(message, repeated, tag = "3")]
    pub by_class: Vec<SupportRedactionCount>,
}

/// Redacted support-bundle preview.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportBundlePreviewResponse {
    /// Artifact names included.
    #[prost(string, repeated, tag = "1")]
    pub artifact_names: Vec<String>,
    /// Canonical digest hex.
    #[prost(string, tag = "2")]
    pub digest_hex: String,
    /// Whether residual-secret checks passed.
    #[prost(bool, tag = "3")]
    pub ready_for_approval: bool,
    /// Redaction summary.
    #[prost(message, optional, tag = "4")]
    pub redactions: Option<SupportRedactionSummary>,
}

/// Write approved support bundle request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WriteSupportBundleRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Reviewer identifier.
    #[prost(string, tag = "2")]
    pub reviewer: String,
    /// Digest expected from prepare review.
    #[prost(string, tag = "3")]
    pub expected_digest_hex: String,
    /// Idempotency key.
    #[prost(string, tag = "4")]
    pub idempotency_key: String,
}

/// Approved support-bundle write response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WriteSupportBundleResponse {
    /// Output directory path.
    #[prost(string, tag = "1")]
    pub output_dir: String,
    /// Bundle manifest path.
    #[prost(string, tag = "2")]
    pub manifest_path: String,
    /// Artifact names written.
    #[prost(string, repeated, tag = "3")]
    pub artifact_names: Vec<String>,
    /// Canonical digest hex.
    #[prost(string, tag = "4")]
    pub digest_hex: String,
    /// Reviewer identifier.
    #[prost(string, tag = "5")]
    pub reviewer: String,
    /// Redaction summary.
    #[prost(message, optional, tag = "6")]
    pub redactions: Option<SupportRedactionSummary>,
}

/// List pending capability delegations.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListDelegationsRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One provenance hop for a pending delegation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegationProvenance {
    /// Role label (`root`, `device`, `plugin`).
    #[prost(string, tag = "1")]
    pub role: String,
    /// Signer display name.
    #[prost(string, tag = "2")]
    pub signer: String,
}

/// Effect preview for a pending delegation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegationEffect {
    /// Effect action.
    #[prost(string, tag = "1")]
    pub action: String,
    /// Effect resource description.
    #[prost(string, tag = "2")]
    pub resource: String,
    /// Expiry timestamp in milliseconds.
    #[prost(uint64, tag = "3")]
    pub expires_at_ms: u64,
}

/// Developer disclosure for a pending delegation (never includes raw tokens).
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegationDisclosure {
    /// Encoding label.
    #[prost(string, tag = "1")]
    pub encoding: String,
    /// Content identifier.
    #[prost(string, tag = "2")]
    pub cid: String,
    /// Byte range label.
    #[prost(string, tag = "3")]
    pub byte_range: String,
}

/// One pending capability delegation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegationRecord {
    /// Delegation identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Requester display name.
    #[prost(string, tag = "2")]
    pub requester: String,
    /// Grammatical gender for localized copy.
    #[prost(string, tag = "3")]
    pub gender: String,
    /// Effect preview.
    #[prost(message, optional, tag = "4")]
    pub effect: Option<DelegationEffect>,
    /// Provenance chain.
    #[prost(message, repeated, tag = "5")]
    pub provenance: Vec<DelegationProvenance>,
    /// Granted scopes.
    #[prost(string, repeated, tag = "6")]
    pub scopes: Vec<String>,
    /// Developer disclosure.
    #[prost(message, optional, tag = "7")]
    pub disclosure: Option<DelegationDisclosure>,
}

/// Pending delegation list.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListDelegationsResponse {
    /// Pending delegations.
    #[prost(message, repeated, tag = "1")]
    pub delegations: Vec<DelegationRecord>,
}

/// Revoke one pending delegation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct RevokeDelegationRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Delegation identifier.
    #[prost(string, tag = "2")]
    pub delegation_id: String,
    /// Idempotency key.
    #[prost(string, tag = "3")]
    pub idempotency_key: String,
}

/// Result of revoking a delegation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct RevokeDelegationResponse {
    /// Whether the delegation was revoked.
    #[prost(bool, tag = "1")]
    pub revoked: bool,
    /// Delegation identifier.
    #[prost(string, tag = "2")]
    pub delegation_id: String,
}

/// Run the resolver/route leak test.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LeakTestRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// One leak-test check.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LeakCheckResult {
    /// Check name.
    #[prost(string, tag = "1")]
    pub name: String,
    /// Whether the check passed.
    #[prost(bool, tag = "2")]
    pub passed: bool,
    /// Diagnostic detail.
    #[prost(string, tag = "3")]
    pub detail: String,
}

/// Leak-test report.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct LeakTestResponse {
    /// Overall pass state.
    #[prost(bool, tag = "1")]
    pub passed: bool,
    /// Individual checks.
    #[prost(message, repeated, tag = "2")]
    pub checks: Vec<LeakCheckResult>,
}

/// Send one cross-envelope message to a destination endpoint.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SendMessageRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Destination endpoint identifier (DID or stable peer id).
    #[prost(string, tag = "2")]
    pub destination: String,
    /// UTF-8 message body.
    #[prost(string, tag = "3")]
    pub body: String,
    /// Optional expiry override in seconds (0 uses the configured store-and-forward expiry).
    #[prost(uint64, tag = "4")]
    pub expires_in_secs: u64,
}

/// Send-message result.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SendMessageResponse {
    /// Derived message identifier.
    #[prost(string, tag = "1")]
    pub message_id: String,
    /// Automatically selected envelope (`e0`..`e3`).
    #[prost(string, tag = "2")]
    pub envelope: String,
    /// Queue/delivery status.
    #[prost(string, tag = "3")]
    pub status: String,
    /// Number of E0 parcel fragments (1 for direct-stream messages).
    #[prost(uint32, tag = "4")]
    pub fragments: u32,
    /// Bytes queued in durable store-and-forward custody.
    #[prost(uint64, tag = "5")]
    pub queued_bytes: u64,
    /// Message expiry timestamp in milliseconds.
    #[prost(uint64, tag = "6")]
    pub expires_at_ms: u64,
    /// Local endpoint identifier.
    #[prost(string, tag = "7")]
    pub local_id: String,
}

/// One inbound, outbound, or relayed message record.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageRecord {
    /// Message identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Direction (`outbound`, `inbound`, or `relay`).
    #[prost(string, tag = "2")]
    pub direction: String,
    /// Source endpoint identifier.
    #[prost(string, tag = "3")]
    pub source: String,
    /// Destination endpoint identifier.
    #[prost(string, tag = "4")]
    pub destination: String,
    /// UTF-8 message body.
    #[prost(string, tag = "5")]
    pub body: String,
    /// Envelope used for the message (`e0`..`e3`).
    #[prost(string, tag = "6")]
    pub envelope: String,
    /// Current status (`queued`, `transmitted`, `received`, `relay_queued`,
    /// `delivered`, `read`, `expired`).
    #[prost(string, tag = "7")]
    pub status: String,
    /// Fragment count.
    #[prost(uint32, tag = "8")]
    pub fragments: u32,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "9")]
    pub created_ms: u64,
    /// Expiry timestamp in milliseconds.
    #[prost(uint64, tag = "10")]
    pub expires_ms: u64,
}

/// List messages and store-and-forward status.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListMessagesRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// Message inbox/outbox and store-and-forward status.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ListMessagesResponse {
    /// Local endpoint identifier.
    #[prost(string, tag = "1")]
    pub local_id: String,
    /// Bounded message records, newest last.
    #[prost(message, repeated, tag = "2")]
    pub messages: Vec<MessageRecord>,
    /// Queued durable custody entries.
    #[prost(uint32, tag = "3")]
    pub custody_entries: u32,
    /// Resolved store-and-forward location.
    #[prost(string, tag = "4")]
    pub store_forward_location: String,
    /// Bytes currently stored.
    #[prost(uint64, tag = "5")]
    pub store_forward_bytes: u64,
    /// Configured custody byte quota.
    #[prost(uint64, tag = "6")]
    pub store_forward_max_bytes: u64,
    /// Configured default message expiry in seconds.
    #[prost(uint64, tag = "7")]
    pub store_forward_message_expiry_secs: u64,
}

/// Mark inbound messages as read and queue read receipts.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkMessagesReadRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Inbound message identifiers to acknowledge as read.
    #[prost(string, repeated, tag = "2")]
    pub message_ids: Vec<String>,
}

/// Count of inbound messages newly marked read.
#[derive(Clone, Copy, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkMessagesReadResponse {
    /// Number of inbound messages that queued a new read receipt.
    #[prost(uint32, tag = "1")]
    pub marked: u32,
}

/// One transport frame carrying a cross-envelope message or E0 parcel fragment.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageFrame {
    /// Message identifier (optional on inbound E0 fragments).
    #[prost(string, tag = "1")]
    pub message_id: String,
    /// Source endpoint identifier.
    #[prost(string, tag = "2")]
    pub source: String,
    /// Destination endpoint identifier.
    #[prost(string, tag = "3")]
    pub destination: String,
    /// Envelope (`e0`..`e3`).
    #[prost(string, tag = "4")]
    pub envelope: String,
    /// Canonical E0 parcel bytes or direct-stream message frame bytes.
    #[prost(bytes = "vec", tag = "5")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub bytes: Vec<u8>,
}

/// Request outbound transport frames from queued messages.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TransmitMessagesRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Virtual time in milliseconds (0 uses the daemon clock).
    #[prost(uint64, tag = "2")]
    pub now_ms: u64,
    /// Maximum frames to return (0 uses the default bounded batch).
    #[prost(uint32, tag = "3")]
    pub max_frames: u32,
}

/// Outbound transport frames and remaining queued custody count.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct TransmitMessagesResponse {
    /// Outbound frames ready for transport/radio delivery.
    #[prost(message, repeated, tag = "1")]
    pub frames: Vec<MessageFrame>,
    /// Remaining queued custody entries after this batch.
    #[prost(uint32, tag = "2")]
    pub remaining: u32,
}

/// Ingest inbound transport frames for reassembly, delivery, or relay forwarding.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct IngestMessageFramesRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Inbound frames.
    #[prost(message, repeated, tag = "2")]
    pub frames: Vec<MessageFrame>,
    /// Virtual time in milliseconds (0 uses the daemon clock).
    #[prost(uint64, tag = "3")]
    pub now_ms: u64,
}

/// Ingest outcome counts.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct IngestMessageFramesResponse {
    /// Frames accepted into reassembly/custody.
    #[prost(uint32, tag = "1")]
    pub accepted: u32,
    /// Messages delivered to the local inbox.
    #[prost(uint32, tag = "2")]
    pub received: u32,
    /// Messages queued for relay forwarding.
    #[prost(uint32, tag = "3")]
    pub relayed: u32,
    /// Frames rejected.
    #[prost(uint32, tag = "4")]
    pub rejected: u32,
    /// Bounded rejection reasons.
    #[prost(string, repeated, tag = "5")]
    pub errors: Vec<String>,
}

/// Enqueue a pending capability delegation request.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct EnqueueDelegationRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Pending delegation record (effect preview, never a raw token).
    #[prost(message, optional, tag = "2")]
    pub delegation: Option<DelegationRecord>,
}

/// Enqueue response.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct EnqueueDelegationResponse {
    /// Whether a new record was inserted (false for idempotent duplicates).
    #[prost(bool, tag = "1")]
    pub enqueued: bool,
    /// Delegation identifier.
    #[prost(string, tag = "2")]
    pub id: String,
}

/// Share a reviewed support bundle using a signed inbox invite.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ShareSupportBundleRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Signed invite transport message in hex.
    #[prost(string, tag = "2")]
    pub invite_message_hex: String,
    /// Recipient ML-KEM public key in hex.
    #[prost(string, tag = "3")]
    pub recipient_kem_public_key_hex: String,
    /// Optional raw reviewed bundle plaintext bytes; empty uses the prepared draft.
    #[prost(bytes, tag = "4")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub plaintext: Vec<u8>,
    /// Optional package expiry timestamp in milliseconds.
    #[prost(uint64, tag = "5")]
    pub package_expires_at_ms: u64,
    /// Optional grant expiry timestamp in milliseconds.
    #[prost(uint64, tag = "6")]
    pub grant_expires_at_ms: u64,
    /// Optional injected current timestamp in milliseconds.
    #[prost(uint64, tag = "7")]
    pub now_ms: u64,
}

/// Result of sealing and signing a private support share.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportShareInfo {
    /// Bundle identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub bundle_id: String,
    /// Grant identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub grant_id: String,
    /// Inbox identifier in lowercase hex.
    #[prost(string, tag = "3")]
    pub inbox_id: String,
    /// Recipient reader identifier in lowercase hex.
    #[prost(string, tag = "4")]
    pub recipient_id: String,
    /// Invite verification code for out-of-band comparison.
    #[prost(uint32, tag = "5")]
    pub verification_code: u32,
    /// Encoded encrypted package size in bytes.
    #[prost(uint64, tag = "6")]
    pub package_size: u64,
    /// Encoded encrypted package digest in lowercase hex.
    #[prost(string, tag = "7")]
    pub package_digest_hex: String,
    /// Complete signed support transport message in hex.
    #[prost(string, tag = "8")]
    pub transport_message_hex: String,
    /// Package creation timestamp in milliseconds.
    #[prost(uint64, tag = "9")]
    pub created_at_ms: u64,
}

/// Submit a signed support transport submission to the local inbox.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SubmitSupportSubmissionRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Signed support transport message in hex.
    #[prost(string, tag = "2")]
    pub message_hex: String,
    /// Optional injected current timestamp in milliseconds.
    #[prost(uint64, tag = "3")]
    pub now_ms: u64,
}

/// Result of admitting one support submission.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportSubmissionInfo {
    /// Admitted bundle identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub bundle_id: String,
    /// Consumed invite identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub invite_id: String,
    /// Sender identifier in lowercase hex.
    #[prost(string, tag = "3")]
    pub sender: String,
    /// Recipient identifier in lowercase hex.
    #[prost(string, tag = "4")]
    pub recipient: String,
    /// Encoded encrypted package size in bytes.
    #[prost(uint64, tag = "5")]
    pub package_size: u64,
    /// Encoded encrypted package digest in lowercase hex.
    #[prost(string, tag = "6")]
    pub package_digest_hex: String,
    /// Whether the submission was accepted.
    #[prost(bool, tag = "7")]
    pub accepted: bool,
    /// Stable status string.
    #[prost(string, tag = "8")]
    pub status: String,
}

/// Start an outbound constrained resource transfer.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct StartResourceTransferRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Destination mesh endpoint in lowercase hex.
    #[prost(string, tag = "2")]
    pub destination_hex: String,
    /// Resource content bytes.
    #[prost(bytes, tag = "3")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub content: Vec<u8>,
}

/// Started resource transfer identifier and metadata.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct StartResourceTransferResponse {
    /// Resource identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub resource_id: String,
    /// Destination endpoint in lowercase hex.
    #[prost(string, tag = "2")]
    pub destination: String,
    /// Content size in bytes.
    #[prost(uint64, tag = "3")]
    pub bytes: u64,
}

/// Invoke one named daemon workflow operation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowCallRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Dotted operation name such as `transfers.list`.
    #[prost(string, tag = "2")]
    pub operation: String,
    /// JSON-encoded operation arguments.
    #[prost(string, tag = "3")]
    pub args_json: String,
    /// Optional binary request payload.
    #[prost(bytes, tag = "4")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub payload: Vec<u8>,
    /// Idempotency key, required for mutating operations.
    #[prost(string, tag = "5")]
    pub idempotency_key: String,
}

/// Result of one daemon workflow operation.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowCallResponse {
    /// JSON-encoded operation result.
    #[prost(string, tag = "1")]
    pub result_json: String,
    /// Optional binary response payload.
    #[prost(bytes, tag = "2")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub payload: Vec<u8>,
}

/// Start a fast-path direct-versus-relay rendezvous exchange.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct BeginFastPathRendezvousRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// 16-byte session identifier in hex; empty generates a random id.
    #[prost(string, tag = "2")]
    pub session_id_hex: String,
    /// Local direct UDP candidate addresses (`ip:port`).
    #[prost(string, repeated, tag = "3")]
    pub local_candidates: Vec<String>,
    /// Optional relay forwarding address (`ip:port`).
    #[prost(string, tag = "4")]
    pub relay: String,
}

/// Fast-path rendezvous status and optional offer/answer message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct FastPathRendezvousInfo {
    /// Session identifier in lowercase hex.
    #[prost(string, tag = "1")]
    pub session_id_hex: String,
    /// Encoded rendezvous offer message in hex when beginning an exchange.
    #[prost(string, tag = "2")]
    pub offer_message_hex: String,
    /// Selected path (`direct`, `relay`, or `unavailable`).
    #[prost(string, tag = "3")]
    pub selected_path: String,
    /// Whether a direct candidate was confirmed.
    #[prost(bool, tag = "4")]
    pub direct_confirmed: bool,
    /// Whether an encrypted relay path is available.
    #[prost(bool, tag = "5")]
    pub relay_available: bool,
}

/// Apply a peer rendezvous answer and optionally probe/confirm direct candidates.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyFastPathRendezvousRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes, tag = "1")]
    pub session_chain: Vec<u8>,
    /// Session identifier in lowercase hex.
    #[prost(string, tag = "2")]
    pub session_id_hex: String,
    /// Encoded peer rendezvous message in hex.
    #[prost(string, tag = "3")]
    pub peer_message_hex: String,
    /// Optional candidate address to confirm directly.
    #[prost(string, tag = "4")]
    pub confirm_candidate: String,
    /// Optional local UDP bind address for hole-punch probing.
    #[prost(string, tag = "5")]
    pub local_bind: String,
    /// Probe timeout in milliseconds (0 uses 500 ms).
    #[prost(uint64, tag = "6")]
    pub probe_timeout_ms: u64,
}

/// One verified service descriptor advertised by a contact.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceServiceDescriptor {
    /// Stable descriptor identifier within the owner catalog.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Service class (`chat`, `file-transfer`, `site`, `media`, `vpn`, `plugin`, `gateway`, or `other`).
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Human-readable service label.
    #[prost(string, tag = "3")]
    pub label: String,
    /// Contact-usable peer identifier, endpoint, or share link.
    #[prost(string, tag = "4")]
    pub locator: String,
    /// Publication timestamp in milliseconds.
    #[prost(uint64, tag = "5")]
    pub published_at_ms: u64,
    /// Optional expiry timestamp in milliseconds (`0` never expires).
    #[prost(uint64, tag = "6")]
    pub expires_at_ms: u64,
    /// Signing owner DID from the verified service catalog record.
    #[prost(string, tag = "7")]
    pub owner_did: String,
    /// Monotonic catalog sequence counter.
    #[prost(uint64, tag = "8")]
    pub sequence: u64,
}

/// One local contact preference record exposed by workspace API calls.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceContact {
    /// Peer identifier.
    #[prost(string, tag = "1")]
    pub peer: String,
    /// Local friendly name.
    #[prost(string, tag = "2")]
    pub petname: String,
    /// Unverified claimed name from a contact link.
    #[prost(string, tag = "3")]
    pub claimed_name: String,
    /// Optional local note.
    #[prost(string, tag = "4")]
    pub note: String,
    /// Local verification reminder.
    #[prost(bool, tag = "5")]
    pub verified: bool,
    /// Local block guard state.
    #[prost(bool, tag = "6")]
    pub blocked: bool,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "7")]
    pub created_at_ms: u64,
    /// Verified service descriptors discovered for this contact.
    #[prost(message, repeated, tag = "8")]
    pub services: Vec<WorkspaceServiceDescriptor>,
    /// Saved mesh endpoint identifier from a pairing link, when known.
    #[prost(string, tag = "9")]
    pub endpoint: String,
}

/// One saved connection-profile record exposed by workspace API calls.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceProfile {
    /// Profile name.
    #[prost(string, tag = "1")]
    pub name: String,
    /// Optional description.
    #[prost(string, tag = "2")]
    pub description: String,
    /// Validated TOML patch fragment.
    #[prost(string, tag = "3")]
    pub toml: String,
    /// Last update timestamp in milliseconds.
    #[prost(uint64, tag = "4")]
    pub updated_at_ms: u64,
}

/// Connectivity intent status exposed to local clients.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectivityStatus {
    /// Whether networking is intended paused.
    #[prost(bool, tag = "1")]
    pub paused: bool,
    /// Pause start timestamp in milliseconds when paused.
    #[prost(uint64, tag = "2")]
    pub since_ms: u64,
    /// Operator-facing pause reason when paused.
    #[prost(string, tag = "3")]
    pub reason: String,
}

/// Request for the local workspace snapshot.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetWorkspaceRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// Local workspace snapshot containing contacts, profiles, and pause intent.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetWorkspaceResponse {
    /// Local contact preference records.
    #[prost(message, repeated, tag = "1")]
    pub contacts: Vec<WorkspaceContact>,
    /// Saved connection profiles.
    #[prost(message, repeated, tag = "2")]
    pub profiles: Vec<WorkspaceProfile>,
    /// Persisted connectivity intent.
    #[prost(message, optional, tag = "3")]
    pub connectivity: Option<ConnectivityStatus>,
    /// Local share-link descriptors.
    #[prost(message, repeated, tag = "4")]
    pub share_links: Vec<WorkspaceShareLink>,
    /// Local sync-folder metadata.
    #[prost(message, repeated, tag = "5")]
    pub sync_folders: Vec<WorkspaceSyncFolder>,
    /// Recorded sync conflicts.
    #[prost(message, repeated, tag = "6")]
    pub sync_conflicts: Vec<WorkspaceSyncConflict>,
    /// Installed plugin status rows.
    #[prost(message, repeated, tag = "7")]
    pub installed_plugins: Vec<WorkspaceInstalledPlugin>,
    /// Saved attachment metadata (including deletion tombstones).
    #[prost(message, repeated, tag = "8")]
    pub attachments: Vec<WorkspaceAttachment>,
    /// Durable incoming-workflow state (VPN groups, media sessions, site visibility).
    #[prost(string, tag = "9")]
    pub workflows_json: String,
}

/// MutateContact request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MutateContactRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// String field.
    #[prost(string, tag = "2")]
    pub action: String,
    /// String field.
    #[prost(string, tag = "3")]
    pub peer: String,
    /// String field.
    #[prost(string, tag = "4")]
    pub petname: String,
    /// String field.
    #[prost(string, tag = "5")]
    pub claimed_name: String,
    /// String field.
    #[prost(string, tag = "6")]
    pub idempotency_key: String,
    /// Optional mesh endpoint identifier from a pairing link.
    #[prost(string, tag = "7")]
    pub endpoint: String,
}

/// MutateContact response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MutateContactResponse {
    /// Boolean field.
    #[prost(bool, tag = "1")]
    pub changed: bool,
    /// Repeated field.
    #[prost(message, repeated, tag = "2")]
    pub contacts: Vec<WorkspaceContact>,
}

/// SaveProfile request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveProfileRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// String field.
    #[prost(string, tag = "2")]
    pub name: String,
    /// String field.
    #[prost(string, tag = "3")]
    pub description: String,
    /// String field.
    #[prost(string, tag = "4")]
    pub toml: String,
    /// String field.
    #[prost(string, tag = "5")]
    pub idempotency_key: String,
}

/// SaveProfile response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveProfileResponse {
    /// Boolean field.
    #[prost(bool, tag = "1")]
    pub replaced: bool,
    /// Repeated field.
    #[prost(message, repeated, tag = "2")]
    pub profiles: Vec<WorkspaceProfile>,
}

/// DeleteProfile request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteProfileRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// String field.
    #[prost(string, tag = "2")]
    pub name: String,
    /// String field.
    #[prost(string, tag = "3")]
    pub idempotency_key: String,
}

/// DeleteProfile response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteProfileResponse {
    /// Boolean field.
    #[prost(bool, tag = "1")]
    pub removed: bool,
    /// Repeated field.
    #[prost(message, repeated, tag = "2")]
    pub profiles: Vec<WorkspaceProfile>,
}

/// SetConnectivityPaused request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SetConnectivityPausedRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Boolean field.
    #[prost(bool, tag = "2")]
    pub paused: bool,
    /// String field.
    #[prost(string, tag = "3")]
    pub reason: String,
    /// String field.
    #[prost(string, tag = "4")]
    pub idempotency_key: String,
}

/// SetConnectivityPaused response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SetConnectivityPausedResponse {
    /// Boolean field.
    #[prost(bool, tag = "1")]
    pub paused: bool,
    /// Boolean field.
    #[prost(bool, tag = "2")]
    pub changed: bool,
}

/// Locally stored share-link descriptor for a file or site target.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceShareLink {
    /// Stable share identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Target kind (`file` or `site`).
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Local file path or site alias.
    #[prost(string, tag = "3")]
    pub target: String,
    /// Friendly label.
    #[prost(string, tag = "4")]
    pub label: String,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "5")]
    pub created_at_ms: u64,
    /// Expiry timestamp in milliseconds (`0` means no expiry).
    #[prost(uint64, tag = "6")]
    pub expires_at_ms: u64,
}

/// Durable saved attachment metadata.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceAttachment {
    /// Stable attachment identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Stable conversation peer key.
    #[prost(string, tag = "2")]
    pub conversation: String,
    /// `outbound` or `received`.
    #[prost(string, tag = "3")]
    pub direction: String,
    /// Original file name.
    #[prost(string, tag = "4")]
    pub name: String,
    /// MIME type.
    #[prost(string, tag = "5")]
    pub mime: String,
    /// Content length in bytes.
    #[prost(uint64, tag = "6")]
    pub size: u64,
    /// Associated message identifier, when sent.
    #[prost(string, tag = "7")]
    pub message_id: String,
    /// Share link carried in the message.
    #[prost(string, tag = "8")]
    pub share_link: String,
    /// `queued`, `sent`, `received`, or `deleted`.
    #[prost(string, tag = "9")]
    pub state: String,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "10")]
    pub created_at_ms: u64,
}

/// Locally stored sync-folder metadata.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceSyncFolder {
    /// Stable folder identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Friendly folder name.
    #[prost(string, tag = "2")]
    pub name: String,
    /// Local folder path.
    #[prost(string, tag = "3")]
    pub local_path: String,
    /// Portable invite code.
    #[prost(string, tag = "4")]
    pub invite_code: String,
    /// Conflict policy.
    #[prost(string, tag = "5")]
    pub conflict_policy: String,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "6")]
    pub created_at_ms: u64,
    /// Last successful sync timestamp in milliseconds.
    #[prost(uint64, tag = "7")]
    pub last_synced_ms: u64,
}

/// Recorded sync-folder conflict.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceSyncConflict {
    /// Stable conflict identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Folder identifier.
    #[prost(string, tag = "2")]
    pub folder_id: String,
    /// Relative path or document key.
    #[prost(string, tag = "3")]
    pub path: String,
    /// Human-readable conflict detail.
    #[prost(string, tag = "4")]
    pub detail: String,
    /// Resolution choice.
    #[prost(string, tag = "5")]
    pub resolution: String,
    /// Whether resolved locally.
    #[prost(bool, tag = "6")]
    pub resolved: bool,
    /// Creation timestamp in milliseconds.
    #[prost(uint64, tag = "7")]
    pub created_at_ms: u64,
}

/// MutateWorkspaceExtras request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MutateWorkspaceExtrasRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Action (`share_create`, `share_delete`, `sync_add`, `sync_rotate_invite`, `sync_delete`, `sync_conflict_resolve`).
    #[prost(string, tag = "2")]
    pub action: String,
    /// Link/folder/conflict identifier.
    #[prost(string, tag = "3")]
    pub id: String,
    /// Share kind (`file` or `site`).
    #[prost(string, tag = "4")]
    pub kind: String,
    /// Share target or sync folder path.
    #[prost(string, tag = "5")]
    pub target: String,
    /// Share label.
    #[prost(string, tag = "6")]
    pub label: String,
    /// Sync folder name.
    #[prost(string, tag = "7")]
    pub name: String,
    /// Sync conflict policy.
    #[prost(string, tag = "8")]
    pub conflict_policy: String,
    /// Share expiry timestamp in milliseconds.
    #[prost(uint64, tag = "9")]
    pub expires_at_ms: u64,
    /// Conflict resolution label.
    #[prost(string, tag = "10")]
    pub resolution: String,
    /// Idempotency key.
    #[prost(string, tag = "11")]
    pub idempotency_key: String,
}

/// MutateWorkspaceExtras response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct MutateWorkspaceExtrasResponse {
    /// Whether state changed.
    #[prost(bool, tag = "1")]
    pub changed: bool,
    /// Updated share links.
    #[prost(message, repeated, tag = "2")]
    pub share_links: Vec<WorkspaceShareLink>,
    /// Updated sync folders.
    #[prost(message, repeated, tag = "3")]
    pub sync_folders: Vec<WorkspaceSyncFolder>,
    /// Updated sync conflicts.
    #[prost(message, repeated, tag = "4")]
    pub sync_conflicts: Vec<WorkspaceSyncConflict>,
    /// Updated saved attachment metadata.
    #[prost(message, repeated, tag = "5")]
    pub attachments: Vec<WorkspaceAttachment>,
    /// Hex-encoded attachment bytes for read operations.
    #[prost(string, tag = "6")]
    pub content_hex: String,
    /// Updated durable incoming-workflow state.
    #[prost(string, tag = "7")]
    pub workflows_json: String,
}

/// Local DNS stub/forwarder and blocklist status.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct DnsPolicyStatus {
    /// Whether the stub worker is active.
    #[prost(bool, tag = "1")]
    pub stub_enabled: bool,
    /// Bound listen address.
    #[prost(string, tag = "2")]
    pub listen: String,
    /// Configured upstream resolver.
    #[prost(string, tag = "3")]
    pub upstream: String,
    /// Total queries handled.
    #[prost(uint64, tag = "4")]
    pub queries: u64,
    /// Queries blocked with NXDOMAIN.
    #[prost(uint64, tag = "5")]
    pub blocked: u64,
    /// Queries forwarded successfully.
    #[prost(uint64, tag = "6")]
    pub forwarded: u64,
    /// Errors or refused queries.
    #[prost(uint64, tag = "7")]
    pub errors: u64,
    /// Parsed blocked entries.
    #[prost(uint32, tag = "8")]
    pub blocked_entries: u32,
    /// Parsed allowlist entries.
    #[prost(uint32, tag = "9")]
    pub allowed_entries: u32,
}

/// GetDnsPolicy request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDnsPolicyRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
}

/// GetDnsPolicy response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDnsPolicyResponse {
    /// Raw blocklist text.
    #[prost(string, tag = "1")]
    pub blocklist_text: String,
    /// Raw allowlist text.
    #[prost(string, tag = "2")]
    pub allowlist_text: String,
    /// Live status and counts.
    #[prost(message, optional, tag = "3")]
    pub status: Option<DnsPolicyStatus>,
}

/// UpdateDnsBlocklist request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDnsBlocklistRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// New blocklist text.
    #[prost(string, tag = "2")]
    pub blocklist_text: String,
    /// New allowlist text.
    #[prost(string, tag = "3")]
    pub allowlist_text: String,
    /// Idempotency key.
    #[prost(string, tag = "4")]
    pub idempotency_key: String,
}

/// UpdateDnsBlocklist response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDnsBlocklistResponse {
    /// Whether the policy changed.
    #[prost(bool, tag = "1")]
    pub updated: bool,
    /// Stored blocklist text.
    #[prost(string, tag = "2")]
    pub blocklist_text: String,
    /// Stored allowlist text.
    #[prost(string, tag = "3")]
    pub allowlist_text: String,
    /// Live status and counts.
    #[prost(message, optional, tag = "4")]
    pub status: Option<DnsPolicyStatus>,
}

/// Installed plugin lifecycle status row.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceInstalledPlugin {
    /// Plugin identifier.
    #[prost(string, tag = "1")]
    pub plugin_id: String,
    /// Lifecycle status (`loaded`, `running`, `stopped`, `failed`).
    #[prost(string, tag = "2")]
    pub status: String,
}

/// InstallPlugin request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallPluginRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Host path to the signed plugin manifest JSON.
    #[prost(string, tag = "2")]
    pub manifest_path: String,
    /// Host path to the wasm component.
    #[prost(string, tag = "3")]
    pub wasm_path: String,
    /// Encoded delegation chain items in hex.
    #[prost(string, repeated, tag = "4")]
    pub token_chain_hex: Vec<String>,
    /// Idempotency key.
    #[prost(string, tag = "5")]
    pub idempotency_key: String,
}

/// InstallPlugin response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallPluginResponse {
    /// Installed plugin identifier.
    #[prost(string, tag = "1")]
    pub plugin_id: String,
    /// Whether the plugin was started.
    #[prost(bool, tag = "2")]
    pub started: bool,
}

/// ReadShareLink request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadShareLinkRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Share link identifier.
    #[prost(string, tag = "2")]
    pub id: String,
    /// Maximum bytes to return (clamped by daemon limit).
    #[prost(uint64, tag = "3")]
    pub max_bytes: u64,
}

/// ReadShareLink response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadShareLinkResponse {
    /// Share link identifier.
    #[prost(string, tag = "1")]
    pub id: String,
    /// Target kind (`file` or `site`).
    #[prost(string, tag = "2")]
    pub kind: String,
    /// Target path or site alias.
    #[prost(string, tag = "3")]
    pub target: String,
    /// Friendly label.
    #[prost(string, tag = "4")]
    pub label: String,
    /// Size of returned content.
    #[prost(uint64, tag = "5")]
    pub size_bytes: u64,
    /// SHA-512 digest hex of returned content.
    #[prost(string, tag = "6")]
    pub digest_hex: String,
    /// Content bytes.
    #[prost(bytes = "vec", tag = "7")]
    #[serde(with = "crate::local_protocol::bytes_codec")]
    pub content: Vec<u8>,
}

/// SyncFolderExchange request message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncFolderExchangeRequest {
    /// Encoded E1 admin session chain.
    #[prost(bytes = "vec", tag = "1")]
    pub session_chain: Vec<u8>,
    /// Sync folder identifier.
    #[prost(string, tag = "2")]
    pub folder_id: String,
    /// Action (`create_document`, `append_text`, `delta`, `apply_delta`).
    #[prost(string, tag = "3")]
    pub action: String,
    /// CRDT document identifier.
    #[prost(string, tag = "4")]
    pub document_id: String,
    /// Optional character index for local text insertion.
    #[prost(uint32, tag = "5")]
    pub index: u32,
    /// Text payload for local insertion.
    #[prost(string, tag = "6")]
    pub text: String,
    /// Peer state vector hex for delta generation.
    #[prost(string, tag = "7")]
    pub state_vector_hex: String,
    /// Encoded delta message hex for remote apply.
    #[prost(string, tag = "8")]
    pub delta_hex: String,
    /// Idempotency key.
    #[prost(string, tag = "9")]
    pub idempotency_key: String,
}

/// SyncFolderExchange response message.
#[derive(Clone, PartialEq, Eq, prost::Message, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncFolderExchangeResponse {
    /// Whether state changed.
    #[prost(bool, tag = "1")]
    pub changed: bool,
    /// CRDT document identifier.
    #[prost(string, tag = "2")]
    pub document_id: String,
    /// Converged document text after the operation.
    #[prost(string, tag = "3")]
    pub text: String,
    /// Generated delta message hex, when requested.
    #[prost(string, tag = "4")]
    pub delta_hex: String,
}
