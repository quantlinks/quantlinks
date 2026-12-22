//! Shared local IPC request/response protocol for `netd`, `netctl`, and web
//! bridge clients. The schema mirrors `quantlinks_api.proto` methods and is
//! defined once here to prevent client/server drift.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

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
    /// Plan a signed release update.
    PlanUpdate {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Signed release manifest JSON.
        signed_manifest_json: String,
        /// Optional allowlisted manifest URL.
        #[serde(default)]
        manifest_url: String,
    },
    /// Apply a signed release update.
    ApplyUpdate {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Signed release manifest JSON.
        signed_manifest_json: String,
        /// Inline artifact bytes (empty when `artifact_path` or `artifact_url` is used).
        #[serde(default)]
        artifact: Vec<u8>,
        /// Local daemon-side regular artifact file path.
        #[serde(default)]
        artifact_path: String,
        /// Optional allowlisted artifact URL.
        #[serde(default)]
        artifact_url: String,
        /// Optional allowlisted manifest URL.
        #[serde(default)]
        manifest_url: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch comprehensive service diagnostics.
    GetDiagnostics {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Grant opt-in telemetry consent.
    GrantTelemetryConsent {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Enable private/operator export.
        private_export: bool,
        /// Enable public dataset publication.
        public_publish: bool,
        /// Selected public-safe telemetry field names.
        public_fields: Vec<String>,
        /// Consent expiry timestamp in milliseconds.
        expires_at_ms: u64,
        /// Explicit owner step-up confirmation.
        owner_step_up: bool,
        /// Owner authorization expiry timestamp in milliseconds.
        authorization_expires_at_ms: u64,
    },
    /// Revoke telemetry consent immediately.
    RevokeTelemetryConsent {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Prepare a redacted support-bundle preview.
    PrepareSupportBundle {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Write an approved support bundle.
    WriteSupportBundle {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Reviewer identifier.
        reviewer: String,
        /// Digest expected from prepare review.
        expected_digest_hex: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Create a one-use support-inbox invite.
    CreateSupportInvite {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Recipient reader identifier in lowercase hex.
        recipient_hex: String,
        /// Verification code.
        verification_code: u32,
        /// Invite lifetime in seconds.
        ttl_seconds: u64,
    },
    /// Authorize a scoped support-inbox reader capability.
    AuthorizeSupportReader {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
        /// Granted scopes.
        scopes: Vec<String>,
        /// Capability lifetime in seconds.
        ttl_seconds: u64,
    },
    /// Revoke a support-inbox reader capability.
    RevokeSupportReader {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
    },
    /// List support-inbox bundle metadata for a reader.
    ListSupportBundles {
        /// Encoded E1 session chain.
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
    },
    /// Read one support bundle as an authorized agent.
    ReadSupportBundleAsAgent {
        /// Encoded E1 session chain.
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
        /// Bundle identifier in lowercase hex.
        bundle_id_hex: String,
    },
    /// List pending capability delegations.
    ListDelegations {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Revoke one pending capability delegation.
    RevokeDelegation {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Delegation identifier.
        delegation_id: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Run the leak test.
    LeakTest {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Send one cross-envelope message.
    SendMessage {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Destination endpoint identifier.
        destination: String,
        /// UTF-8 message body.
        body: String,
        /// Optional expiry override seconds.
        expires_in_secs: u64,
    },
    /// List messages and store-and-forward status.
    ListMessages {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Drain queued outbound messages into transport frames.
    TransmitMessages {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Virtual time in milliseconds.
        now_ms: u64,
        /// Maximum frame batch size.
        max_frames: u32,
    },
    /// Ingest inbound frames for reassembly/delivery/relay.
    IngestMessageFrames {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Inbound frames.
        frames: Vec<crate::messages::MessageFrame>,
        /// Virtual time in milliseconds.
        now_ms: u64,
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
