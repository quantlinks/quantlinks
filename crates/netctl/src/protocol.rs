//! Local IPC request/response protocol matching `netd`'s JSON-lines binding
//! over `net-api` messages.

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

/// Local RPC calls corresponding to `net-api` methods.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocalCall {
    /// Fetch node status.
    GetNodeStatus {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
    },
    /// Explain effective configuration with provenance.
    ExplainConfig {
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
    /// Run doctor inspection or repair.
    Doctor {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Whether to apply repairs.
        repair: bool,
    },
    /// Trigger emergency stop.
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
    /// Fetch currently buffered push events after a sequence.
    Subscribe {
        /// Encoded E1 admin session chain.
        session_chain: Vec<u8>,
        /// Last seen sequence.
        after_sequence: u64,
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
