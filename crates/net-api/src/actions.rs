// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Schema metadata for control-plane API actions.
//!
//! Every RPC in the versioned management API has one descriptor covering its
//! required scope, mutation/confirmation/idempotency/audit behavior, UI surface
//! ownership, and summary. The proto completeness gate verifies that this table,
//! the RPC metadata table, and the checked-in proto schema stay in sync.

use crate::auth::{SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_TELEMETRY, SCOPE_WORKLOAD};
use crate::docs::REQUIRED_RPCS;
use crate::error::ApiError;

/// Metadata for one control-plane action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionDescriptor {
    /// RPC name matching the proto service.
    pub rpc: &'static str,
    /// Required API scope string (may name read/config alternatives).
    pub scope: &'static str,
    /// Whether the action can mutate daemon state.
    pub mutating: bool,
    /// Whether CLI/UI confirmation is required before execution.
    pub requires_confirmation: bool,
    /// Whether the request carries an idempotency key.
    pub idempotency_key: bool,
    /// Whether the mutation is recorded in the control audit log.
    pub audit: bool,
    /// Primary UI surface owning this action.
    pub ui_surface: &'static str,
    /// Human-readable action summary.
    pub summary: &'static str,
}

/// Descriptors for every API RPC in schema order.
pub const ACTION_DESCRIPTORS: &[ActionDescriptor] = &[
    ActionDescriptor {
        rpc: "GetNodeStatus",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "overview",
        summary: "Read node role, envelope, preset, generation, peers, queue, airtime, suite, contact window, and policy provenance.",
    },
    ActionDescriptor {
        rpc: "GetWorkspace",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "overview",
        summary: "Read persisted local contacts, saved profiles, and pause intent.",
    },
    ActionDescriptor {
        rpc: "MutateContact",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Upsert, verify, block, remove, or refresh signed service descriptors for a local contact preference record.",
    },
    ActionDescriptor {
        rpc: "SaveProfile",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Save or replace a validated local connection profile.",
    },
    ActionDescriptor {
        rpc: "DeleteProfile",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Delete a saved local connection profile.",
    },
    ActionDescriptor {
        rpc: "SetConnectivityPaused",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Persist connectivity pause intent and reason for fail-safe startup behavior.",
    },
    ActionDescriptor {
        rpc: "MutateWorkspaceExtras",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Create or delete local file/site share-link descriptors and sync-folder metadata, rotate invites, or resolve recorded sync conflicts.",
    },
    ActionDescriptor {
        rpc: "GetDnsPolicy",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "network",
        summary: "Read persisted DNS blocklist/allowlist policy plus live stub and forwarder counters.",
    },
    ActionDescriptor {
        rpc: "UpdateDnsBlocklist",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "network",
        summary: "Validate and persist DNS blocklist/allowlist rules with immediate stub enforcement.",
    },
    ActionDescriptor {
        rpc: "InstallPlugin",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "plugins",
        summary: "Install a signed plugin manifest and wasm component from host-local files, persist them, verify the bound pq-UCAN token chain, and start the sandboxed plugin.",
    },
    ActionDescriptor {
        rpc: "ReadShareLink",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "workspace",
        summary: "Read bounded file or site content for a persisted share-link descriptor with size limit and content digest.",
    },
    ActionDescriptor {
        rpc: "SyncFolderExchange",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: true,
        ui_surface: "workspace",
        summary: "Create CRDT sync documents for persisted sync folders, append local text, generate delta payloads, and apply remote deltas.",
    },
    ActionDescriptor {
        rpc: "Subscribe",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "overview",
        summary: "Server-stream `ApiEvent` records after a sequence number (one push stream per client).",
    },
    ActionDescriptor {
        rpc: "PlanConfig",
        scope: SCOPE_CONFIG,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "settings",
        summary: "Plan a desired TOML patch against the expected generation and return typed diffs and implications without mutating state.",
    },
    ActionDescriptor {
        rpc: "ApplyConfig",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "settings",
        summary: "Apply a reviewed config plan using the expected generation and an idempotency key.",
    },
    ActionDescriptor {
        rpc: "ListWorkloads",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "overview",
        summary: "List role-scoped supervised workloads with lifecycle state, failure cause, and restart count.",
    },
    ActionDescriptor {
        rpc: "WorkloadAction",
        scope: SCOPE_WORKLOAD,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "overview",
        summary: "Start, stop, or restart one workload by idempotency key (requires explicit confirmation in netctl).",
    },
    ActionDescriptor {
        rpc: "GetOperation",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Fetch the bounded progress handle for a configuration, workload, or update operation.",
    },
    ActionDescriptor {
        rpc: "EmergencyStop",
        scope: SCOPE_EMERGENCY,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "overview",
        summary: "Idempotently abort transfers, tear down tunnels, unannounce, restore host routing/resolver/firewall, and clear the transmit queue.",
    },
    ActionDescriptor {
        rpc: "LogTail",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Return a bounded log tail (clamped to 1000 response lines).",
    },
    ActionDescriptor {
        rpc: "ExplainConfig",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "settings",
        summary: "Explain effective configuration keys with their complete ordered provenance chain.",
    },
    ActionDescriptor {
        rpc: "Doctor",
        scope: "session:read / session:config",
        mutating: true,
        requires_confirmation: true,
        idempotency_key: false,
        audit: true,
        ui_surface: "diagnostics",
        summary: "Inspect or repair journaled host-network state (`session:read` for inspect, `session:config` for repair).",
    },
    ActionDescriptor {
        rpc: "PlanUpdate",
        scope: SCOPE_CONFIG,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "overview",
        summary: "Verify a signed release manifest (inline or checked-in signed manifest JSON) and return the anti-rollback plan and diff without mutating slots.",
    },
    ActionDescriptor {
        rpc: "ApplyUpdate",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "overview",
        summary: "Apply a reviewed signed release update from inline bytes, a bounded local artifact path, or an allowlisted URL; activates only after health checks and rolls back on failure.",
    },
    ActionDescriptor {
        rpc: "GetDiagnostics",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Return service metadata, subsystems, collected metrics, qlog retention counters, logs, update state, and workload/subscriber counts.",
    },
    ActionDescriptor {
        rpc: "GrantTelemetryConsent",
        scope: SCOPE_TELEMETRY,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: false,
        audit: true,
        ui_surface: "diagnostics",
        summary: "Grant opt-in telemetry consent for an explicit scope and expiry after owner-scoped step-up authorization.",
    },
    ActionDescriptor {
        rpc: "RevokeTelemetryConsent",
        scope: SCOPE_TELEMETRY,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "diagnostics",
        summary: "Revoke telemetry consent immediately and clear persisted owner grant state.",
    },
    ActionDescriptor {
        rpc: "PrepareSupportBundle",
        scope: SCOPE_CONFIG,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "diagnostics",
        summary: "Assemble and defensively redact support-bundle artifacts and return digest/redaction preview for review.",
    },
    ActionDescriptor {
        rpc: "WriteSupportBundle",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "diagnostics",
        summary: "Write a reviewed support bundle after matching its expected digest, naming the reviewer, and using an idempotency key.",
    },
    ActionDescriptor {
        rpc: "CreateSupportInvite",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "support",
        summary: "Create a one-use expiring support-inbox invite for a named recipient reader.",
    },
    ActionDescriptor {
        rpc: "AuthorizeSupportReader",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "support",
        summary: "Authorize or replace an expiring scoped support-inbox reader capability.",
    },
    ActionDescriptor {
        rpc: "RevokeSupportReader",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "support",
        summary: "Revoke one support-inbox reader capability immediately.",
    },
    ActionDescriptor {
        rpc: "ListSupportBundles",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "support",
        summary: "List support-inbox bundle metadata visible to one authorized reader.",
    },
    ActionDescriptor {
        rpc: "ReadSupportBundleAsAgent",
        scope: crate::scoped::SCOPE_SUPPORT_CONSUME,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "support",
        summary: "Consume one authorized one-time bundle read and return an untrusted-content agent envelope with tool calls disabled.",
    },
    ActionDescriptor {
        rpc: "ListDelegations",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "security",
        summary: "List pending capability delegations as effect previews with provenance, scopes, and disclosure metadata (never raw tokens).",
    },
    ActionDescriptor {
        rpc: "RevokeDelegation",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: true,
        idempotency_key: true,
        audit: true,
        ui_surface: "security",
        summary: "Revoke one pending delegation by idempotency key; future use is rejected immediately.",
    },
    ActionDescriptor {
        rpc: "LeakTest",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Run resolver/route/kill-switch leak checks and return per-check results.",
    },
    ActionDescriptor {
        rpc: "SendMessage",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "messages",
        summary: "Send a cross-envelope message; the daemon automatically selects E0 store-and-forward parcels, an E3+ direct stream, or a learned E0 peer route.",
    },
    ActionDescriptor {
        rpc: "ListMessages",
        scope: SCOPE_READ,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "messages",
        summary: "List inbound, outbound, and relayed messages with envelope, status, and store-and-forward location/quota/expiry state.",
    },
    ActionDescriptor {
        rpc: "MarkMessagesRead",
        scope: SCOPE_READ,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "messages",
        summary: "Mark listed inbound messages as read and queue one read receipt per newly acknowledged message.",
    },
    ActionDescriptor {
        rpc: "TransmitMessages",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "messages",
        summary: "Drain due queued messages into canonical E0 parcel frames or direct-stream frames for transport/radio delivery.",
    },
    ActionDescriptor {
        rpc: "IngestMessageFrames",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "messages",
        summary: "Ingest inbound frames, reassemble E0 parcels, deliver local messages to the inbox, and automatically relay messages addressed to other peers across envelopes.",
    },
    ActionDescriptor {
        rpc: "EnqueueDelegation",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "security",
        summary: "Enqueue one pending capability delegation effect preview for operator review, persisted under the state directory.",
    },
    ActionDescriptor {
        rpc: "ShareSupportBundle",
        scope: SCOPE_CONFIG,
        mutating: false,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "support",
        summary: "Verify a signed support inbox invite, seal and sign a reviewed bundle for private sharing, and return the signed transport message and verification code.",
    },
    ActionDescriptor {
        rpc: "SubmitSupportSubmission",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: true,
        ui_surface: "support",
        summary: "Verify a signed support transport submission and admit its one-time encrypted bundle into the local support inbox.",
    },
    ActionDescriptor {
        rpc: "StartResourceTransfer",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Start an outbound constrained resumable resource transfer to a mesh endpoint.",
    },
    ActionDescriptor {
        rpc: "BeginFastPathRendezvous",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Begin a direct-versus-relay fast-path rendezvous exchange and return the encoded offer message.",
    },
    ActionDescriptor {
        rpc: "ApplyFastPathRendezvous",
        scope: SCOPE_CONFIG,
        mutating: true,
        requires_confirmation: false,
        idempotency_key: false,
        audit: false,
        ui_surface: "diagnostics",
        summary: "Apply a peer rendezvous answer, attempt optional direct UDP hole-punch confirmation, and select direct or relay path.",
    },
    ActionDescriptor {
        rpc: "WorkflowCall",
        scope: "session:read / session:config",
        mutating: true,
        requires_confirmation: false,
        idempotency_key: true,
        audit: false,
        ui_surface: "workspace",
        summary: "Invoke a named daemon workflow operation with JSON arguments and an optional binary payload (`session:read` for read-only operations, `session:config` and an idempotency key otherwise).",
    },
];

/// Looks up one action descriptor by RPC name.
#[must_use]
pub fn action_for_rpc(rpc: &str) -> Option<&'static ActionDescriptor> {
    ACTION_DESCRIPTORS
        .iter()
        .find(|descriptor| descriptor.rpc == rpc)
}

/// Checks that action descriptors and RPC metadata cover the same RPC set,
/// match scopes/summaries, and enforce confirmation on mutating actions.
///
/// # Errors
///
/// Returns [`ApiError::InvalidRequest`] describing the first mismatch.
pub fn check_action_schema() -> Result<(), ApiError> {
    for (rpc, _request, _response) in REQUIRED_RPCS {
        if action_for_rpc(rpc).is_none() {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "RPC {rpc} is missing from ACTION_DESCRIPTORS"
            )));
        }
    }
    for descriptor in ACTION_DESCRIPTORS {
        if !REQUIRED_RPCS
            .iter()
            .any(|(rpc, _request, _response)| *rpc == descriptor.rpc)
        {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "action descriptor {} is not in REQUIRED_RPCS",
                descriptor.rpc
            )));
        }
        let (scope, summary) = crate::docs::rpc_metadata_public(descriptor.rpc);
        if scope != descriptor.scope || summary != descriptor.summary {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "action descriptor {} disagrees with RPC_METADATA",
                descriptor.rpc
            )));
        }
        if descriptor.requires_confirmation && !descriptor.mutating {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "non-mutating action {} cannot require confirmation",
                descriptor.rpc
            )));
        }
        if descriptor.idempotency_key && !descriptor.mutating {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "non-mutating action {} cannot require an idempotency key",
                descriptor.rpc
            )));
        }
        if descriptor.ui_surface.is_empty() {
            return Err(ApiError::InvalidRequest(alloc::format!(
                "action {} is missing a UI surface",
                descriptor.rpc
            )));
        }
    }
    Ok(())
}
