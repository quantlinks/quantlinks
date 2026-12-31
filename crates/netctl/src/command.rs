// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CLI command model, schema-linked API coverage table, parsing, and
//! destructive-confirmation policy.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::path::PathBuf;

use net_local_ipc::LocalEndpoint;

use crate::error::CliError;

/// Maximum desired TOML payload accepted by the CLI.
pub const MAX_DESIRED_TOML_BYTES: usize = 1_048_576;

/// Shell supported by the `netctl` completion command.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// Bash completion script.
    Bash,
    /// Zsh completion script.
    Zsh,
    /// Fish completion script.
    Fish,
    /// `PowerShell` completion script.
    PowerShell,
}

impl Shell {
    /// Parses a shell name.
    ///
    /// # Errors
    ///
    /// Returns a usage error for unsupported shells.
    pub fn parse(value: &str) -> Result<Self, CliError> {
        match value {
            "bash" => Ok(Self::Bash),
            "zsh" => Ok(Self::Zsh),
            "fish" => Ok(Self::Fish),
            "powershell" | "pwsh" => Ok(Self::PowerShell),
            other => Err(CliError::usage(format!(
                "unsupported completion shell {other}; expected bash|zsh|fish|powershell"
            ))),
        }
    }
}

/// Command coverage metadata linking CLI commands to `net-api` IDL methods.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// Human command name.
    pub command: &'static str,
    /// `net-api` RPCs invoked by this command.
    pub api_methods: &'static [&'static str],
    /// Short help summary.
    pub summary: &'static str,
}

/// Every management command exposed by `netctl`, linked to the API IDL.
pub const COMMAND_SPECS: &[CommandSpec] = &[
    CommandSpec {
        command: "status",
        api_methods: &["GetNodeStatus"],
        summary: "Show node status and suite summary",
    },
    CommandSpec {
        command: "config explain",
        api_methods: &["ExplainConfig"],
        summary: "Explain effective configuration with complete provenance",
    },
    CommandSpec {
        command: "config plan",
        api_methods: &["PlanConfig"],
        summary: "Plan a config patch against an expected generation",
    },
    CommandSpec {
        command: "config apply",
        api_methods: &["ApplyConfig"],
        summary: "Apply a config patch (requires --confirm)",
    },
    CommandSpec {
        command: "update plan",
        api_methods: &["PlanUpdate"],
        summary: "Plan a signed release update from a signed manifest file",
    },
    CommandSpec {
        command: "update apply",
        api_methods: &["ApplyUpdate"],
        summary: "Apply a signed release update (requires --confirm)",
    },
    CommandSpec {
        command: "diagnostics",
        api_methods: &["GetDiagnostics"],
        summary: "Show comprehensive service metrics and diagnostics snapshot",
    },
    CommandSpec {
        command: "telemetry grant",
        api_methods: &["GrantTelemetryConsent"],
        summary: "Grant opt-in telemetry consent (requires --confirm and --step-up)",
    },
    CommandSpec {
        command: "telemetry revoke",
        api_methods: &["RevokeTelemetryConsent"],
        summary: "Revoke telemetry consent immediately",
    },
    CommandSpec {
        command: "telemetry ingest-status",
        api_methods: &["GetDiagnostics"],
        summary: "Show embedded authenticated telemetry ingest status",
    },
    CommandSpec {
        command: "support-bundle prepare",
        api_methods: &["PrepareSupportBundle"],
        summary: "Prepare a redacted support-bundle preview for review",
    },
    CommandSpec {
        command: "support-bundle write",
        api_methods: &["WriteSupportBundle"],
        summary: "Write a reviewed support bundle (requires --confirm)",
    },
    CommandSpec {
        command: "support-inbox list-bundles",
        api_methods: &["ListSupportBundles"],
        summary: "List support-inbox bundles visible to a reader",
    },
    CommandSpec {
        command: "support-inbox read-bundle",
        api_methods: &["ReadSupportBundleAsAgent"],
        summary: "Read one support bundle as an authorized agent",
    },
    CommandSpec {
        command: "support-inbox invite",
        api_methods: &["CreateSupportInvite"],
        summary: "Create a one-use support-inbox invite",
    },
    CommandSpec {
        command: "support-inbox authorize-reader",
        api_methods: &["AuthorizeSupportReader"],
        summary: "Authorize a scoped support-inbox reader",
    },
    CommandSpec {
        command: "support-inbox revoke-reader",
        api_methods: &["RevokeSupportReader"],
        summary: "Revoke a support-inbox reader",
    },
    CommandSpec {
        command: "support-inbox share",
        api_methods: &["ShareSupportBundle"],
        summary: "Seal and sign a reviewed bundle for private support sharing",
    },
    CommandSpec {
        command: "support-inbox submit",
        api_methods: &["SubmitSupportSubmission"],
        summary: "Verify and admit a signed support submission into the local inbox",
    },
    CommandSpec {
        command: "policy explain",
        api_methods: &["GetNodeStatus"],
        summary: "Show policy provenance chain",
    },
    CommandSpec {
        command: "crypto status",
        api_methods: &["GetNodeStatus", "ExplainConfig"],
        summary: "Show suite/status and crypto config provenance",
    },
    CommandSpec {
        command: "resilience explain",
        api_methods: &["ExplainConfig"],
        summary: "Explain resilience/contact-plan settings",
    },
    CommandSpec {
        command: "radio status",
        api_methods: &["GetDiagnostics"],
        summary: "Show external RNode/KISS radio modem status",
    },
    CommandSpec {
        command: "resource-transfer",
        api_methods: &["StartResourceTransfer"],
        summary: "Start an outbound constrained resource transfer to a mesh endpoint",
    },
    CommandSpec {
        command: "workflow",
        api_methods: &["WorkflowCall"],
        summary: "Invoke a daemon workflow: <operation> [--args JSON | --args-file PATH] [--payload-file PATH] [--out PATH] [--idempotency-key KEY]",
    },
    CommandSpec {
        command: "fastpath-rendezvous",
        api_methods: &["BeginFastPathRendezvous", "ApplyFastPathRendezvous"],
        summary: "Begin or apply a fast-path direct-versus-relay rendezvous exchange",
    },
    CommandSpec {
        command: "doctor",
        api_methods: &["Doctor"],
        summary: "Inspect or repair daemon network state (--repair requires --confirm)",
    },
    CommandSpec {
        command: "peers",
        api_methods: &["GetNodeStatus"],
        summary: "Show peer summary",
    },
    CommandSpec {
        command: "workspace",
        api_methods: &["GetWorkspace"],
        summary: "Show stored contacts, saved profiles, and pause intent",
    },
    CommandSpec {
        command: "workspace contact",
        api_methods: &["MutateContact"],
        summary: "Upsert, verify, block, or remove a stored contact preference",
    },
    CommandSpec {
        command: "workspace profile save",
        api_methods: &["SaveProfile"],
        summary: "Save or replace a validated connection profile",
    },
    CommandSpec {
        command: "workspace profile delete",
        api_methods: &["DeleteProfile"],
        summary: "Delete a saved connection profile",
    },
    CommandSpec {
        command: "workspace pause",
        api_methods: &["SetConnectivityPaused"],
        summary: "Persist a connectivity pause reason",
    },
    CommandSpec {
        command: "workspace resume",
        api_methods: &["SetConnectivityPaused"],
        summary: "Clear persisted connectivity pause intent",
    },
    CommandSpec {
        command: "plugins install",
        api_methods: &["InstallPlugin"],
        summary: "Install and start a signed plugin from manifest, wasm, and token chain files (requires --confirm)",
    },
    CommandSpec {
        command: "dns status",
        api_methods: &["GetDnsPolicy"],
        summary: "Show DNS stub status and blocklist sizes",
    },
    CommandSpec {
        command: "dns update",
        api_methods: &["UpdateDnsBlocklist"],
        summary: "Validate and persist DNS blocklist/allowlist rules",
    },
    CommandSpec {
        command: "workspace sync-exchange",
        api_methods: &["SyncFolderExchange"],
        summary: "Create CRDT documents, append text, and exchange sync deltas for a sync folder",
    },
    CommandSpec {
        command: "workspace read-link",
        api_methods: &["ReadShareLink"],
        summary: "Read bounded content for a persisted share link",
    },
    CommandSpec {
        command: "workspace extras",
        api_methods: &["MutateWorkspaceExtras"],
        summary: "Manage local share links, sync folders, invites, and conflicts",
    },
    CommandSpec {
        command: "requests",
        api_methods: &["ListDelegations"],
        summary: "List pending capability delegations",
    },
    CommandSpec {
        command: "revoke-delegation",
        api_methods: &["RevokeDelegation"],
        summary: "Revoke one pending capability delegation (requires --confirm)",
    },
    CommandSpec {
        command: "enqueue-delegation",
        api_methods: &["EnqueueDelegation"],
        summary: "Enqueue one pending capability delegation effect preview",
    },
    CommandSpec {
        command: "leak-test",
        api_methods: &["LeakTest"],
        summary: "Run the resolver/route leak test",
    },
    CommandSpec {
        command: "messages",
        api_methods: &["ListMessages"],
        summary: "List inbound, outbound, and relayed messages with envelope and store-forward status",
    },
    CommandSpec {
        command: "mark-messages-read",
        api_methods: &["MarkMessagesRead"],
        summary: "Mark listed inbound messages as read and queue read receipts",
    },
    CommandSpec {
        command: "send-message",
        api_methods: &["SendMessage"],
        summary: "Send a message automatically over E0 parcels or a direct stream",
    },
    CommandSpec {
        command: "transmit-messages",
        api_methods: &["TransmitMessages"],
        summary: "Drain queued messages into transport frames for radio/transport delivery",
    },
    CommandSpec {
        command: "ingest-message-frames",
        api_methods: &["IngestMessageFrames"],
        summary: "Ingest inbound transport frames for reassembly, delivery, and relay",
    },
    CommandSpec {
        command: "transfers",
        api_methods: &["ListWorkloads"],
        summary: "List transfer workloads",
    },
    CommandSpec {
        command: "sites",
        api_methods: &["ListWorkloads"],
        summary: "List site workloads",
    },
    CommandSpec {
        command: "media",
        api_methods: &["ListWorkloads"],
        summary: "List media workloads",
    },
    CommandSpec {
        command: "plugins",
        api_methods: &["ListWorkloads"],
        summary: "List plugin workloads",
    },
    CommandSpec {
        command: "network",
        api_methods: &["GetNodeStatus", "ExplainConfig"],
        summary: "Show network/routing/VPN config and peer summary",
    },
    CommandSpec {
        command: "workloads",
        api_methods: &["ListWorkloads"],
        summary: "List all supervised workloads",
    },
    CommandSpec {
        command: "workload-action",
        api_methods: &["WorkloadAction"],
        summary: "Perform workload start/stop/restart (requires --confirm)",
    },
    CommandSpec {
        command: "operation",
        api_methods: &["GetOperation"],
        summary: "Fetch an operation handle",
    },
    CommandSpec {
        command: "emergency-stop",
        api_methods: &["EmergencyStop"],
        summary: "Trigger emergency stop (requires --confirm)",
    },
    CommandSpec {
        command: "logs",
        api_methods: &["LogTail"],
        summary: "Show bounded log tail (optional --follow polling)",
    },
    CommandSpec {
        command: "events",
        api_methods: &["Subscribe"],
        summary: "Fetch buffered push events after a sequence",
    },
    CommandSpec {
        command: "completion",
        api_methods: &[],
        summary: "Generate shell completion script",
    },
    CommandSpec {
        command: "help",
        api_methods: &[],
        summary: "Show CLI help",
    },
];

/// Parsed global CLI options accepted anywhere on the command line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalOptions {
    /// Explicit local socket/Named Pipe endpoint.
    pub socket: Option<LocalEndpoint>,
    /// Explicit session credential file.
    pub session_file: Option<PathBuf>,
    /// State directory used to derive defaults.
    pub state_dir: PathBuf,
    /// Node role used for default endpoint/file names.
    pub role: String,
    /// Emit JSON output.
    pub json: bool,
    /// Explicit confirmation flag for destructive actions.
    pub confirm: bool,
    /// Help requested.
    pub help: bool,
}

impl Default for GlobalOptions {
    fn default() -> Self {
        Self {
            socket: None,
            session_file: None,
            state_dir: PathBuf::from("quantlinks-state"),
            role: String::from("headless-relay"),
            json: false,
            confirm: false,
            help: false,
        }
    }
}

impl GlobalOptions {
    /// Returns the resolved local endpoint.
    #[must_use]
    pub fn endpoint(&self) -> LocalEndpoint {
        self.socket
            .clone()
            .unwrap_or_else(|| LocalEndpoint::for_state_dir(&self.state_dir, &self.role))
    }

    /// Returns the resolved session credential file path.
    #[must_use]
    pub fn credentials_path(&self) -> PathBuf {
        self.session_file
            .clone()
            .unwrap_or_else(|| self.state_dir.join("netd-session.json"))
    }
}

/// Parsed command and global options.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCli {
    /// Global options.
    pub globals: GlobalOptions,
    /// Parsed command.
    pub command: Command,
}

/// Management commands exposed by `netctl`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Show node status.
    Status,
    /// Explain effective configuration with provenance.
    ConfigExplain,
    /// Plan a config patch.
    ConfigPlan {
        /// Expected current generation.
        expected_generation: u64,
        /// Desired TOML patch.
        desired_toml: String,
    },
    /// Apply a config patch.
    ConfigApply {
        /// Expected current generation.
        expected_generation: u64,
        /// Desired TOML patch.
        desired_toml: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Plan a signed release update.
    UpdatePlan {
        /// Signed release manifest JSON.
        signed_manifest_json: String,
        /// Allowlisted manifest URL.
        manifest_url: String,
    },
    /// Apply a signed release update.
    UpdateApply {
        /// Signed release manifest JSON.
        signed_manifest_json: String,
        /// Allowlisted manifest URL.
        manifest_url: String,
        /// Local daemon-side artifact path, when not using a URL.
        artifact_path: Option<PathBuf>,
        /// Allowlisted artifact URL, when not using a local path.
        artifact_url: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch comprehensive diagnostics/metrics.
    Diagnostics,
    /// Grant opt-in telemetry consent.
    TelemetryGrant {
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
    TelemetryRevoke,
    /// Show embedded telemetry ingest status.
    TelemetryIngestStatus,
    /// Prepare a redacted support-bundle preview.
    SupportBundlePrepare,
    /// Create a support-inbox invite.
    SupportInboxInvite {
        /// Recipient reader id.
        recipient_hex: String,
        /// Verification code.
        verification_code: u32,
        /// Lifetime seconds.
        ttl_seconds: u64,
    },
    /// Authorize a support-inbox reader.
    SupportInboxAuthorizeReader {
        /// Reader id.
        reader_hex: String,
        /// Granted scopes.
        scopes: Vec<String>,
        /// Lifetime seconds.
        ttl_seconds: u64,
    },
    /// Revoke a support-inbox reader.
    SupportInboxRevokeReader {
        /// Reader id.
        reader_hex: String,
    },
    /// List support-inbox bundles for a reader.
    SupportInboxListBundles {
        /// Reader id.
        reader_hex: String,
    },
    /// Read one support bundle as an authorized agent.
    SupportInboxReadBundle {
        /// Reader id.
        reader_hex: String,
        /// Bundle id.
        bundle_id_hex: String,
    },
    /// Share a reviewed support bundle with a signed inbox invite.
    SupportInboxShare {
        /// Signed invite transport message in hex.
        invite_message_hex: String,
        /// Recipient ML-KEM public key in hex.
        recipient_kem_public_key_hex: String,
        /// Optional reviewed plaintext bytes.
        plaintext: Vec<u8>,
        /// Optional package expiry timestamp in ms.
        package_expires_at_ms: u64,
        /// Optional grant expiry timestamp in ms.
        grant_expires_at_ms: u64,
        /// Optional injected current timestamp in ms.
        now_ms: u64,
    },
    /// Submit a signed support transport message to the local inbox.
    SupportInboxSubmit {
        /// Signed support transport message in hex.
        message_hex: String,
        /// Optional injected current timestamp in ms.
        now_ms: u64,
    },
    /// Write an approved support bundle.
    SupportBundleWrite {
        /// Reviewer identifier.
        reviewer: String,
        /// Digest expected from prepare review.
        expected_digest_hex: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Show policy provenance.
    PolicyExplain,
    /// Show crypto/suite status.
    CryptoStatus,
    /// Explain resilience settings.
    ResilienceExplain,
    /// Show external radio modem status.
    RadioStatus,
    /// Run doctor inspect/repair.
    Doctor {
        /// Whether to repair.
        repair: bool,
    },
    /// Show peer summary.
    Peers,
    /// Show DNS stub status and blocklist sizes.
    DnsStatus,
    /// Update persisted DNS blocklist/allowlist rules.
    DnsUpdate {
        /// Blocklist text.
        blocklist_text: String,
        /// Allowlist text.
        allowlist_text: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Show persisted local workspace state.
    Workspace,
    /// Mutate a stored contact preference.
    WorkspaceContact {
        /// Action (`upsert`, `verify`, `unverify`, `block`, `unblock`, `remove`).
        action: String,
        /// Peer identifier.
        peer: String,
        /// Friendly name.
        petname: String,
        /// Claimed name from a contact link.
        claimed_name: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Save or replace a stored connection profile.
    WorkspaceProfileSave {
        /// Profile name.
        name: String,
        /// Profile description.
        description: String,
        /// TOML patch.
        toml: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Delete a stored connection profile.
    WorkspaceProfileDelete {
        /// Profile name.
        name: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Persist a connectivity pause reason.
    WorkspacePause {
        /// Operator-facing pause reason.
        reason: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Clear persisted connectivity pause intent.
    WorkspaceResume {
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Exchange CRDT sync data for a sync folder.
    WorkspaceSyncExchange {
        /// Folder identifier.
        folder_id: String,
        /// Action.
        action: String,
        /// Document identifier.
        document_id: String,
        /// Character index.
        index: u32,
        /// Text payload.
        text: String,
        /// Peer state vector hex.
        state_vector_hex: String,
        /// Delta message hex.
        delta_hex: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Read bounded content for a persisted share link.
    WorkspaceReadLink {
        /// Share link identifier.
        id: String,
        /// Maximum bytes to read (0 uses daemon default).
        max_bytes: u64,
    },
    /// Manage local share links and sync folders.
    WorkspaceExtras {
        /// Extras action (`share_create`, `share_delete`, `sync_add`, `sync_rotate_invite`, `sync_delete`, `sync_conflict_resolve`).
        action: String,
        /// Identifier.
        id: String,
        /// Share kind (`file` or `site`).
        kind: String,
        /// Share target or sync folder path.
        target: String,
        /// Share label.
        label: String,
        /// Sync folder name.
        name: String,
        /// Sync conflict policy.
        conflict_policy: String,
        /// Share expiry timestamp in milliseconds.
        expires_at_ms: u64,
        /// Conflict resolution label.
        resolution: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// List pending request workloads.
    Requests,
    /// List transfer workloads.
    Transfers,
    /// List site workloads.
    Sites,
    /// List media workloads.
    Media,
    /// List plugin workloads.
    Plugins,
    /// Install and start a signed plugin.
    PluginInstall {
        /// Host path to signed manifest JSON.
        manifest_path: String,
        /// Host path to wasm component.
        wasm_path: String,
        /// Encoded delegation chain items in hex.
        token_chain_hex: Vec<String>,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Show network status/explain.
    Network,
    /// List workloads.
    Workloads,
    /// Perform workload action.
    WorkloadAction {
        /// Workload identifier.
        workload_id: String,
        /// Workload action.
        action: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch operation handle.
    Operation {
        /// Operation identifier.
        operation_id: String,
    },
    /// Trigger emergency stop.
    EmergencyStop {
        /// Reason text.
        reason: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Return log tail and optionally poll.
    LogTail {
        /// Maximum lines per poll.
        max_lines: u32,
        /// Whether to poll repeatedly.
        follow: bool,
        /// Optional bounded poll count (tests/automation).
        follow_polls: Option<u32>,
    },
    /// Fetch buffered push events.
    Subscribe {
        /// Last seen sequence.
        after_sequence: u64,
    },
    /// Generate shell completion.
    Completion {
        /// Target shell.
        shell: Shell,
    },
    /// Show usage help.
    Help,
    /// Revoke one pending capability delegation.
    RevokeDelegation {
        /// Delegation identifier.
        delegation_id: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Enqueue one pending capability delegation.
    EnqueueDelegation {
        /// Pending delegation record.
        record: net_api::DelegationRecord,
    },
    /// Start an outbound constrained resource transfer.
    ResourceTransfer {
        /// Destination mesh endpoint hex.
        destination_hex: String,
        /// Content bytes.
        content: Vec<u8>,
    },
    /// Invoke one named daemon workflow operation.
    Workflow {
        /// Dotted operation name.
        operation: String,
        /// JSON-encoded operation arguments.
        args_json: String,
        /// Optional binary request payload.
        payload: Vec<u8>,
        /// Optional destination file for the response payload.
        out: Option<PathBuf>,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Begin a fast-path rendezvous exchange.
    FastPathRendezvousBegin {
        /// Session identifier in hex (empty generates one).
        session_id_hex: String,
        /// Local direct candidate addresses.
        local_candidates: Vec<String>,
        /// Optional relay address.
        relay: String,
    },
    /// Apply a peer fast-path rendezvous message.
    FastPathRendezvousApply {
        /// Session identifier in hex.
        session_id_hex: String,
        /// Peer rendezvous message in hex.
        peer_message_hex: String,
        /// Optional candidate to confirm directly.
        confirm_candidate: String,
        /// Optional local bind address for probing.
        local_bind: String,
        /// Probe timeout in ms.
        probe_timeout_ms: u64,
    },
    /// Run the leak test.
    LeakTest,
    /// List messages and store-and-forward status.
    Messages,
    /// Mark inbound messages as read.
    MarkMessagesRead {
        /// Inbound message identifiers to acknowledge.
        message_ids: Vec<String>,
    },
    /// Send one cross-envelope message.
    SendMessage {
        /// Destination endpoint identifier.
        destination: String,
        /// UTF-8 message body.
        body: String,
        /// Optional expiry override in seconds (0 uses configured expiry).
        expires_in_secs: u64,
    },
    /// Drain queued messages into outbound transport frames.
    TransmitMessages {
        /// Virtual time in milliseconds (0 uses daemon clock).
        now_ms: u64,
        /// Maximum frames to drain (0 uses default batch).
        max_frames: u32,
    },
    /// Ingest inbound transport frames.
    IngestMessageFrames {
        /// Inbound frames.
        frames: Vec<net_api::MessageFrame>,
        /// Virtual time in milliseconds (0 uses daemon clock).
        now_ms: u64,
    },
}

impl Command {
    /// Returns the stable command name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::ConfigExplain => "config explain",
            Self::ConfigPlan { .. } => "config plan",
            Self::ConfigApply { .. } => "config apply",
            Self::UpdatePlan { .. } => "update plan",
            Self::UpdateApply { .. } => "update apply",
            Self::Diagnostics => "diagnostics",
            Self::TelemetryGrant { .. } => "telemetry grant",
            Self::TelemetryRevoke => "telemetry revoke",
            Self::TelemetryIngestStatus => "telemetry ingest-status",
            Self::SupportBundlePrepare => "support-bundle prepare",
            Self::SupportBundleWrite { .. } => "support-bundle write",
            Self::SupportInboxListBundles { .. } => "support-inbox list-bundles",
            Self::SupportInboxReadBundle { .. } => "support-inbox read-bundle",
            Self::SupportInboxShare { .. } => "support-inbox share",
            Self::SupportInboxSubmit { .. } => "support-inbox submit",
            Self::SupportInboxInvite { .. } => "support-inbox invite",
            Self::SupportInboxAuthorizeReader { .. } => "support-inbox authorize-reader",
            Self::SupportInboxRevokeReader { .. } => "support-inbox revoke-reader",
            Self::PolicyExplain => "policy explain",
            Self::CryptoStatus => "crypto status",
            Self::ResilienceExplain => "resilience explain",
            Self::RadioStatus => "radio status",
            Self::Doctor { .. } => "doctor",
            Self::Peers => "peers",
            Self::DnsStatus => "dns status",
            Self::DnsUpdate { .. } => "dns update",
            Self::Workspace => "workspace",
            Self::WorkspaceContact { .. } => "workspace contact",
            Self::WorkspaceProfileSave { .. } => "workspace profile save",
            Self::WorkspaceProfileDelete { .. } => "workspace profile delete",
            Self::WorkspacePause { .. } => "workspace pause",
            Self::WorkspaceResume { .. } => "workspace resume",
            Self::WorkspaceSyncExchange { .. } => "workspace sync-exchange",
            Self::WorkspaceReadLink { .. } => "workspace read-link",
            Self::WorkspaceExtras { .. } => "workspace extras",
            Self::Requests => "requests",
            Self::Transfers => "transfers",
            Self::Sites => "sites",
            Self::Media => "media",
            Self::Plugins => "plugins",
            Self::PluginInstall { .. } => "plugins install",
            Self::Network => "network",
            Self::Workloads => "workloads",
            Self::WorkloadAction { .. } => "workload-action",
            Self::Operation { .. } => "operation",
            Self::EmergencyStop { .. } => "emergency-stop",
            Self::LogTail { .. } => "logs",
            Self::Subscribe { .. } => "events",
            Self::Completion { .. } => "completion",
            Self::Help => "help",
            Self::RevokeDelegation { .. } => "revoke-delegation",
            Self::EnqueueDelegation { .. } => "enqueue-delegation",
            Self::ResourceTransfer { .. } => "resource-transfer",
            Self::Workflow { .. } => "workflow",
            Self::FastPathRendezvousBegin { .. } | Self::FastPathRendezvousApply { .. } => {
                "fastpath-rendezvous"
            }
            Self::LeakTest => "leak-test",
            Self::Messages => "messages",
            Self::MarkMessagesRead { .. } => "mark-messages-read",
            Self::SendMessage { .. } => "send-message",
            Self::TransmitMessages { .. } => "transmit-messages",
            Self::IngestMessageFrames { .. } => "ingest-message-frames",
        }
    }

    /// Returns whether this command requires explicit `--confirm`.
    #[must_use]
    pub const fn requires_confirmation(&self) -> bool {
        matches!(
            self,
            Self::ConfigApply { .. }
                | Self::UpdateApply { .. }
                | Self::SupportBundleWrite { .. }
                | Self::TelemetryGrant { .. }
                | Self::WorkloadAction { .. }
                | Self::EmergencyStop { .. }
                | Self::Doctor { repair: true }
                | Self::RevokeDelegation { .. }
                | Self::PluginInstall { .. }
        )
    }
}

struct ArgCursor {
    args: Vec<String>,
    index: usize,
}

impl ArgCursor {
    fn new(args: Vec<String>) -> Self {
        Self { args, index: 0 }
    }

    fn peek(&self) -> Option<&str> {
        self.args.get(self.index).map(String::as_str)
    }

    fn take(&mut self) -> Option<String> {
        let value = self.args.get(self.index).cloned();
        if value.is_some() {
            self.index = self.index.saturating_add(1);
        }
        value
    }

    fn value(&mut self, flag: &str) -> Result<String, CliError> {
        self.take()
            .ok_or_else(|| CliError::usage(format!("{flag} requires a value")))
    }

    fn try_global(&mut self, globals: &mut GlobalOptions) -> Result<bool, CliError> {
        let Some(token) = self.peek().map(String::from) else {
            return Ok(false);
        };
        match token.as_str() {
            "--json" => {
                let _consumed = self.take();
                globals.json = true;
            }
            "--confirm" | "--yes" => {
                let _consumed = self.take();
                globals.confirm = true;
            }
            "--help" | "-h" => {
                let _consumed = self.take();
                globals.help = true;
            }
            "--socket" => {
                let _consumed = self.take();
                let value = self.value("--socket")?;
                globals.socket = Some(LocalEndpoint::new(value));
            }
            "--session-file" => {
                let _consumed = self.take();
                let value = self.value("--session-file")?;
                globals.session_file = Some(PathBuf::from(value));
            }
            "--state-dir" => {
                let _consumed = self.take();
                let value = self.value("--state-dir")?;
                globals.state_dir = PathBuf::from(value);
            }
            "--role" => {
                let _consumed = self.take();
                let value = self.value("--role")?;
                globals.role = value;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// Parses CLI arguments (excluding `argv[0]`).
///
/// # Errors
///
/// Returns structured usage errors.
pub fn parse_args(args: Vec<String>) -> Result<ParsedCli, CliError> {
    let mut cursor = ArgCursor::new(args);
    let mut globals = GlobalOptions::default();
    while cursor.try_global(&mut globals)? {
        if globals.help {
            return Ok(ParsedCli {
                globals,
                command: Command::Help,
            });
        }
    }
    let Some(command_token) = cursor.take() else {
        return Ok(ParsedCli {
            globals,
            command: Command::Help,
        });
    };
    let command = parse_command(&command_token, &mut cursor, &mut globals)?;
    if globals.help {
        return Ok(ParsedCli {
            globals,
            command: Command::Help,
        });
    }
    Ok(ParsedCli { globals, command })
}

fn parse_command(
    token: &str,
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    match token {
        "status" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Status)
        }
        "config" => parse_config(cursor, globals),
        "update" => parse_update(cursor, globals),
        "diagnostics" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Diagnostics)
        }
        "telemetry" => parse_telemetry(cursor, globals),
        "support-bundle" => parse_support_bundle(cursor, globals),
        "support-inbox" => parse_support_inbox(cursor, globals),
        "policy" => {
            expect_subcommand(cursor, globals, "explain", "policy")?;
            Ok(Command::PolicyExplain)
        }
        "crypto" => {
            expect_subcommand(cursor, globals, "status", "crypto")?;
            Ok(Command::CryptoStatus)
        }
        "resilience" => {
            expect_subcommand(cursor, globals, "explain", "resilience")?;
            Ok(Command::ResilienceExplain)
        }
        "radio" => {
            expect_subcommand(cursor, globals, "status", "radio")?;
            Ok(Command::RadioStatus)
        }
        "doctor" => parse_doctor(cursor, globals),
        "peers" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Peers)
        }
        "dns" => parse_dns(cursor, globals),
        "workspace" => parse_workspace(cursor, globals),
        "requests" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Requests)
        }
        "transfers" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Transfers)
        }
        "sites" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Sites)
        }
        "media" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Media)
        }
        "plugins" => parse_plugins(cursor, globals),
        "network" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Network)
        }
        "workloads" => {
            if cursor.peek() == Some("action") {
                let _action = cursor.take();
                parse_workload_action(cursor, globals)
            } else {
                drain_only_globals(cursor, globals)?;
                Ok(Command::Workloads)
            }
        }
        "workload-action" => parse_workload_action(cursor, globals),
        "operation" => parse_operation(cursor, globals),
        "emergency-stop" => parse_emergency_stop(cursor, globals),
        "logs" | "log-tail" => parse_logs(cursor, globals),
        "events" | "subscribe" => parse_events(cursor, globals),
        "completion" => parse_completion(cursor, globals),
        "help" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Help)
        }
        "revoke-delegation" => parse_revoke_delegation(cursor, globals),
        "enqueue-delegation" => parse_enqueue_delegation(cursor, globals),
        "resource-transfer" => parse_resource_transfer(cursor, globals),
        "workflow" => parse_workflow(cursor, globals),
        "fastpath-rendezvous" => parse_fastpath_rendezvous(cursor, globals),
        "leak-test" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::LeakTest)
        }
        "messages" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::Messages)
        }
        "mark-messages-read" => parse_mark_messages_read(cursor, globals),
        "send-message" => parse_send_message(cursor, globals),
        "transmit-messages" => parse_transmit_messages(cursor, globals),
        "ingest-message-frames" => parse_ingest_message_frames(cursor, globals),
        other => Err(CliError::usage(format!("unknown command {other}"))),
    }
}

fn expect_subcommand(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
    expected: &str,
    group: &str,
) -> Result<(), CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(());
        }
    }
    if globals.help {
        return Ok(());
    }
    let Some(next) = cursor.peek().map(String::from) else {
        return Err(CliError::usage(format!("{group} requires `{expected}`")));
    };
    if next != expected {
        return Err(CliError::usage(format!(
            "unknown {group} subcommand {next}; expected {expected}"
        )));
    }
    let _consumed = cursor.take();
    drain_only_globals(cursor, globals)
}

fn drain_only_globals(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<(), CliError> {
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            continue;
        }
        return Err(CliError::usage(format!("unexpected argument {token}")));
    }
    Ok(())
}

fn parse_mark_messages_read(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut message_ids = Vec::new();
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--id" => {
                let _consumed = cursor.take();
                message_ids.push(cursor.value("--id")?);
            }
            other if !other.starts_with('-') => {
                let _consumed = cursor.take();
                message_ids.push(other.to_string());
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    Ok(Command::MarkMessagesRead { message_ids })
}

fn parse_send_message(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut destination: Option<String> = None;
    let mut body: Option<String> = None;
    let mut expires_in_secs = 0_u64;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--to" => {
                let _consumed = cursor.take();
                destination = Some(cursor.value("--to")?);
            }
            "--body" => {
                let _consumed = cursor.take();
                body = Some(cursor.value("--body")?);
            }
            "--expires-in" => {
                let _consumed = cursor.take();
                let value = cursor.value("--expires-in")?;
                expires_in_secs = value.parse::<u64>().map_err(|error| {
                    CliError::usage(format!("invalid --expires-in seconds: {error}"))
                })?;
            }
            other => {
                if destination.is_none() && !other.starts_with('-') {
                    let _consumed = cursor.take();
                    destination = Some(other.to_string());
                } else if body.is_none() && !other.starts_with('-') {
                    let _consumed = cursor.take();
                    body = Some(other.to_string());
                } else {
                    return Err(CliError::usage(format!("unexpected argument {other}")));
                }
            }
        }
    }
    Ok(Command::SendMessage {
        destination: destination.unwrap_or_default(),
        body: body.unwrap_or_default(),
        expires_in_secs,
    })
}

fn parse_transmit_messages(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut now_ms = 0_u64;
    let mut max_frames = 0_u32;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--now-ms" => {
                let _consumed = cursor.take();
                let value = cursor.value("--now-ms")?;
                now_ms = value
                    .parse::<u64>()
                    .map_err(|error| CliError::usage(format!("invalid --now-ms: {error}")))?;
            }
            "--max-frames" => {
                let _consumed = cursor.take();
                let value = cursor.value("--max-frames")?;
                max_frames = value
                    .parse::<u32>()
                    .map_err(|error| CliError::usage(format!("invalid --max-frames: {error}")))?;
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    Ok(Command::TransmitMessages { now_ms, max_frames })
}

fn parse_ingest_message_frames(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut now_ms = 0_u64;
    let mut frames_json = String::from("[]");
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--now-ms" => {
                let _consumed = cursor.take();
                let value = cursor.value("--now-ms")?;
                now_ms = value
                    .parse::<u64>()
                    .map_err(|error| CliError::usage(format!("invalid --now-ms: {error}")))?;
            }
            "--frames-json" => {
                let _consumed = cursor.take();
                frames_json = cursor.value("--frames-json")?;
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let frames: Vec<net_api::MessageFrame> = serde_json::from_str(&frames_json)
        .map_err(|error| CliError::usage(format!("invalid --frames-json: {error}")))?;
    Ok(Command::IngestMessageFrames { frames, now_ms })
}

fn parse_config(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage("config requires explain, plan, or apply"));
    };
    match sub.as_str() {
        "explain" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::ConfigExplain)
        }
        "plan" | "apply" => {
            let mut expected_generation: Option<u64> = None;
            let mut desired: Option<String> = None;
            let mut file: Option<PathBuf> = None;
            let mut idempotency_key: Option<String> = None;
            while let Some(token) = cursor.peek().map(String::from) {
                if cursor.try_global(globals)? {
                    if globals.help {
                        return Ok(Command::Help);
                    }
                    continue;
                }
                match token.as_str() {
                    "--expected-generation" => {
                        let _consumed = cursor.take();
                        let value = cursor.value("--expected-generation")?;
                        expected_generation = Some(value.parse::<u64>().map_err(|error| {
                            CliError::usage(format!("invalid expected generation: {error}"))
                        })?);
                    }
                    "--desired" => {
                        let _consumed = cursor.take();
                        desired = Some(cursor.value("--desired")?);
                    }
                    "--file" | "--patch" => {
                        let flag = token.clone();
                        let _consumed = cursor.take();
                        let path = cursor.value(&flag)?;
                        file = Some(PathBuf::from(path));
                    }
                    "--idempotency-key" => {
                        let _consumed = cursor.take();
                        let value = cursor.value("--idempotency-key")?;
                        if value.is_empty() {
                            return Err(CliError::usage("--idempotency-key must be non-empty"));
                        }
                        idempotency_key = Some(value);
                    }
                    other => {
                        return Err(CliError::usage(format!("unexpected argument {other}")));
                    }
                }
            }
            let expected_generation = expected_generation.ok_or_else(|| {
                CliError::usage("config plan/apply requires --expected-generation N")
            })?;
            let desired_toml = match (desired, file) {
                (Some(text), None) => text,
                (None, Some(path)) => read_desired_file(&path)?,
                (None, None) => {
                    return Err(CliError::usage(
                        "config plan/apply requires --desired TOML or --file PATH",
                    ));
                }
                (Some(_), Some(_)) => {
                    return Err(CliError::usage("use either --desired or --file, not both"));
                }
            };
            if desired_toml.is_empty() {
                return Err(CliError::usage("desired TOML must be non-empty"));
            }
            if sub == "plan" {
                if idempotency_key.is_some() {
                    return Err(CliError::usage(
                        "--idempotency-key is only valid for config apply",
                    ));
                }
                Ok(Command::ConfigPlan {
                    expected_generation,
                    desired_toml,
                })
            } else {
                let idempotency_key = idempotency_key
                    .unwrap_or_else(|| format!("netctl-apply-{expected_generation}"));
                Ok(Command::ConfigApply {
                    expected_generation,
                    desired_toml,
                    idempotency_key,
                })
            }
        }
        other => Err(CliError::usage(format!(
            "unknown config subcommand {other}; expected explain|plan|apply"
        ))),
    }
}

fn read_desired_file(path: &PathBuf) -> Result<String, CliError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        CliError::usage(format!(
            "cannot read desired TOML {}: {error}",
            path.display()
        ))
    })?;
    if metadata.len() > u64::try_from(MAX_DESIRED_TOML_BYTES).unwrap_or(u64::MAX) {
        return Err(CliError::usage("desired TOML file exceeds size limit"));
    }
    std::fs::read_to_string(path).map_err(|error| {
        CliError::usage(format!(
            "cannot read desired TOML {}: {error}",
            path.display()
        ))
    })
}

fn parse_update(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage("update requires plan or apply"));
    };
    let mut manifest: Option<PathBuf> = None;
    let mut manifest_url: Option<String> = None;
    let mut artifact: Option<PathBuf> = None;
    let mut artifact_url: Option<String> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--manifest" => {
                let _consumed = cursor.take();
                manifest = Some(PathBuf::from(cursor.value("--manifest")?));
            }
            "--manifest-url" => {
                let _consumed = cursor.take();
                manifest_url = Some(cursor.value("--manifest-url")?);
            }
            "--artifact" => {
                let _consumed = cursor.take();
                artifact = Some(PathBuf::from(cursor.value("--artifact")?));
            }
            "--artifact-url" => {
                let _consumed = cursor.take();
                artifact_url = Some(cursor.value("--artifact-url")?);
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other => {
                return Err(CliError::usage(format!("unexpected argument {other}")));
            }
        }
    }
    let (signed_manifest_json, manifest_url) = match (manifest, manifest_url) {
        (Some(path), None) => (
            read_bounded_text(&path, net_api::MAX_UPDATE_MANIFEST_BYTES, "signed manifest")?,
            String::new(),
        ),
        (None, Some(url)) => {
            validate_update_url(&url, "--manifest-url")?;
            (String::new(), url)
        }
        (None, None) => {
            return Err(CliError::usage(
                "update plan/apply requires --manifest PATH or --manifest-url URL",
            ));
        }
        (Some(_), Some(_)) => {
            return Err(CliError::usage(
                "use either --manifest or --manifest-url, not both",
            ));
        }
    };
    if !manifest_url.is_empty() && manifest_url.trim().is_empty() {
        return Err(CliError::usage("--manifest-url must be non-empty"));
    }
    if signed_manifest_json.trim().is_empty() && manifest_url.is_empty() {
        return Err(CliError::usage("signed manifest must be non-empty"));
    }
    match sub.as_str() {
        "plan" => {
            if artifact.is_some() || artifact_url.is_some() {
                return Err(CliError::usage(
                    "--artifact/--artifact-url are only valid for update apply",
                ));
            }
            if idempotency_key.is_some() {
                return Err(CliError::usage(
                    "--idempotency-key is only valid for update apply",
                ));
            }
            Ok(Command::UpdatePlan {
                signed_manifest_json,
                manifest_url,
            })
        }
        "apply" => {
            let (artifact_path, artifact_url) = match (artifact, artifact_url) {
                (Some(path), None) => {
                    let resolved = std::path::absolute(&path).map_err(|error| {
                        CliError::usage(format!(
                            "cannot resolve artifact path {}: {error}",
                            path.display()
                        ))
                    })?;
                    (Some(resolved), String::new())
                }
                (None, Some(url)) => {
                    validate_update_url(&url, "--artifact-url")?;
                    (None, url)
                }
                (None, None) => {
                    return Err(CliError::usage(
                        "update apply requires --artifact PATH or --artifact-url URL",
                    ));
                }
                (Some(_), Some(_)) => {
                    return Err(CliError::usage(
                        "use either --artifact or --artifact-url, not both",
                    ));
                }
            };
            let source_for_hash = if manifest_url.is_empty() {
                signed_manifest_json.as_bytes()
            } else {
                manifest_url.as_bytes()
            };
            let idempotency_key = idempotency_key.unwrap_or_else(|| {
                format!("netctl-update-apply-{:016x}", fnv1a64(source_for_hash))
            });
            Ok(Command::UpdateApply {
                signed_manifest_json,
                manifest_url,
                artifact_path,
                artifact_url,
                idempotency_key,
            })
        }
        other => Err(CliError::usage(format!(
            "unknown update subcommand {other}; expected plan|apply"
        ))),
    }
}

fn parse_support_bundle(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage("support-bundle requires prepare or write"));
    };
    match sub.as_str() {
        "prepare" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::SupportBundlePrepare)
        }
        "write" => {
            let mut reviewer: Option<String> = None;
            let mut expected_digest_hex: Option<String> = None;
            let mut idempotency_key: Option<String> = None;
            while let Some(token) = cursor.peek().map(String::from) {
                if cursor.try_global(globals)? {
                    if globals.help {
                        return Ok(Command::Help);
                    }
                    continue;
                }
                match token.as_str() {
                    "--reviewer" => {
                        let _consumed = cursor.take();
                        reviewer = Some(cursor.value("--reviewer")?);
                    }
                    "--expected-digest" => {
                        let _consumed = cursor.take();
                        expected_digest_hex = Some(cursor.value("--expected-digest")?);
                    }
                    "--idempotency-key" => {
                        let _consumed = cursor.take();
                        let value = cursor.value("--idempotency-key")?;
                        if value.is_empty() {
                            return Err(CliError::usage("--idempotency-key must be non-empty"));
                        }
                        idempotency_key = Some(value);
                    }
                    other => {
                        return Err(CliError::usage(format!("unexpected argument {other}")));
                    }
                }
            }
            let reviewer = reviewer
                .ok_or_else(|| CliError::usage("support-bundle write requires --reviewer NAME"))?;
            if reviewer.trim().is_empty() {
                return Err(CliError::usage("--reviewer must be non-empty"));
            }
            let expected_digest_hex = expected_digest_hex.ok_or_else(|| {
                CliError::usage("support-bundle write requires --expected-digest HEX")
            })?;
            if expected_digest_hex.trim().is_empty() {
                return Err(CliError::usage("--expected-digest must be non-empty"));
            }
            let idempotency_key = idempotency_key
                .unwrap_or_else(|| format!("netctl-support-bundle-{}", expected_digest_hex.trim()));
            Ok(Command::SupportBundleWrite {
                reviewer,
                expected_digest_hex,
                idempotency_key,
            })
        }
        other => Err(CliError::usage(format!(
            "unknown support-bundle subcommand {other}; expected prepare|write"
        ))),
    }
}

fn parse_support_inbox(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage(
            "support-inbox requires invite, authorize-reader, revoke-reader, list-bundles, or read-bundle",
        ));
    };
    let mut recipient_hex: Option<String> = None;
    let mut reader_hex: Option<String> = None;
    let mut bundle_id_hex: Option<String> = None;
    let mut scopes: Option<String> = None;
    let mut verification_code: Option<u32> = None;
    let mut ttl_seconds: Option<u64> = None;
    let mut invite_message_hex: Option<String> = None;
    let mut recipient_kem_public_key_hex: Option<String> = None;
    let mut plaintext: Option<Vec<u8>> = None;
    let mut message_hex: Option<String> = None;
    let mut package_expires_at_ms: u64 = 0;
    let mut grant_expires_at_ms: u64 = 0;
    let mut now_ms: u64 = 0;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--recipient" => {
                let _consumed = cursor.take();
                recipient_hex = Some(cursor.value("--recipient")?);
            }
            "--reader" => {
                let _consumed = cursor.take();
                reader_hex = Some(cursor.value("--reader")?);
            }
            "--bundle" => {
                let _consumed = cursor.take();
                bundle_id_hex = Some(cursor.value("--bundle")?);
            }
            "--scopes" => {
                let _consumed = cursor.take();
                scopes = Some(cursor.value("--scopes")?);
            }
            "--code" => {
                let _consumed = cursor.take();
                let value = cursor.value("--code")?;
                verification_code = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| CliError::usage("--code must be an unsigned integer"))?,
                );
            }
            "--ttl-seconds" => {
                let _consumed = cursor.take();
                let value = cursor.value("--ttl-seconds")?;
                ttl_seconds =
                    Some(value.parse::<u64>().map_err(|_| {
                        CliError::usage("--ttl-seconds must be an unsigned integer")
                    })?);
            }
            "--invite-file" => {
                let _consumed = cursor.take();
                let path = PathBuf::from(cursor.value("--invite-file")?);
                invite_message_hex = Some(
                    read_bounded_text(&path, 2 * 1024 * 1024, "invite file")?
                        .trim()
                        .to_string(),
                );
            }
            "--recipient-kem" => {
                let _consumed = cursor.take();
                recipient_kem_public_key_hex = Some(cursor.value("--recipient-kem")?);
            }
            "--bundle-file" => {
                let _consumed = cursor.take();
                let path = PathBuf::from(cursor.value("--bundle-file")?);
                let metadata = std::fs::metadata(&path).map_err(|error| {
                    CliError::usage(format!(
                        "cannot read bundle file {}: {error}",
                        path.display()
                    ))
                })?;
                if metadata.len() > 16 * 1024 * 1024 {
                    return Err(CliError::usage("bundle file exceeds 16 MiB limit"));
                }
                plaintext = Some(std::fs::read(&path).map_err(|error| {
                    CliError::usage(format!(
                        "cannot read bundle file {}: {error}",
                        path.display()
                    ))
                })?);
            }
            "--message-file" => {
                let _consumed = cursor.take();
                let path = PathBuf::from(cursor.value("--message-file")?);
                message_hex = Some(
                    read_bounded_text(&path, 2 * 1024 * 1024, "message file")?
                        .trim()
                        .to_string(),
                );
            }
            "--package-expires-at-ms" => {
                let _consumed = cursor.take();
                package_expires_at_ms = cursor
                    .value("--package-expires-at-ms")?
                    .parse::<u64>()
                    .map_err(|_| {
                        CliError::usage("--package-expires-at-ms must be an unsigned integer")
                    })?;
            }
            "--grant-expires-at-ms" => {
                let _consumed = cursor.take();
                grant_expires_at_ms = cursor
                    .value("--grant-expires-at-ms")?
                    .parse::<u64>()
                    .map_err(|_| {
                        CliError::usage("--grant-expires-at-ms must be an unsigned integer")
                    })?;
            }
            "--now-ms" => {
                let _consumed = cursor.take();
                now_ms = cursor
                    .value("--now-ms")?
                    .parse::<u64>()
                    .map_err(|_| CliError::usage("--now-ms must be an unsigned integer"))?;
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    match sub.as_str() {
        "list-bundles" => Ok(Command::SupportInboxListBundles {
            reader_hex: reader_hex.ok_or_else(|| {
                CliError::usage("support-inbox list-bundles requires --reader HEX")
            })?,
        }),
        "read-bundle" => Ok(Command::SupportInboxReadBundle {
            reader_hex: reader_hex.ok_or_else(|| {
                CliError::usage("support-inbox read-bundle requires --reader HEX")
            })?,
            bundle_id_hex: bundle_id_hex.ok_or_else(|| {
                CliError::usage("support-inbox read-bundle requires --bundle HEX")
            })?,
        }),
        "invite" => Ok(Command::SupportInboxInvite {
            recipient_hex: recipient_hex
                .ok_or_else(|| CliError::usage("support-inbox invite requires --recipient HEX"))?,
            verification_code: verification_code
                .ok_or_else(|| CliError::usage("support-inbox invite requires --code N"))?,
            ttl_seconds: ttl_seconds
                .ok_or_else(|| CliError::usage("support-inbox invite requires --ttl-seconds N"))?,
        }),
        "authorize-reader" => {
            let raw_scopes = scopes.ok_or_else(|| {
                CliError::usage("support-inbox authorize-reader requires --scopes list,read")
            })?;
            let parsed_scopes = raw_scopes
                .split(',')
                .map(|scope| scope.trim().to_string())
                .filter(|scope| !scope.is_empty())
                .collect::<Vec<_>>();
            if parsed_scopes.is_empty() {
                return Err(CliError::usage("--scopes must name at least one scope"));
            }
            Ok(Command::SupportInboxAuthorizeReader {
                reader_hex: reader_hex.ok_or_else(|| {
                    CliError::usage("support-inbox authorize-reader requires --reader HEX")
                })?,
                scopes: parsed_scopes,
                ttl_seconds: ttl_seconds.ok_or_else(|| {
                    CliError::usage("support-inbox authorize-reader requires --ttl-seconds N")
                })?,
            })
        }
        "revoke-reader" => Ok(Command::SupportInboxRevokeReader {
            reader_hex: reader_hex.ok_or_else(|| {
                CliError::usage("support-inbox revoke-reader requires --reader HEX")
            })?,
        }),
        "share" => Ok(Command::SupportInboxShare {
            invite_message_hex: invite_message_hex.ok_or_else(|| {
                CliError::usage("support-inbox share requires --invite-file PATH")
            })?,
            recipient_kem_public_key_hex: recipient_kem_public_key_hex.ok_or_else(|| {
                CliError::usage("support-inbox share requires --recipient-kem HEX")
            })?,
            plaintext: plaintext.unwrap_or_default(),
            package_expires_at_ms,
            grant_expires_at_ms,
            now_ms,
        }),
        "submit" => Ok(Command::SupportInboxSubmit {
            message_hex: message_hex.ok_or_else(|| {
                CliError::usage("support-inbox submit requires --message-file PATH")
            })?,
            now_ms,
        }),
        other => Err(CliError::usage(format!(
            "unknown support-inbox subcommand {other}; expected invite|authorize-reader|revoke-reader|list-bundles|read-bundle|share|submit"
        ))),
    }
}

fn parse_telemetry(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage("telemetry requires grant or revoke"));
    };
    let mut private_export = false;
    let mut public_publish = false;
    let mut public_fields: Vec<String> = Vec::new();
    let mut expires_at_ms: Option<u64> = None;
    let mut owner_step_up = false;
    let mut authorization_expires_at_ms: Option<u64> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--private-export" => {
                let _consumed = cursor.take();
                private_export = true;
            }
            "--public-publish" => {
                let _consumed = cursor.take();
                public_publish = true;
            }
            "--step-up" => {
                let _consumed = cursor.take();
                owner_step_up = true;
            }
            "--fields" => {
                let _consumed = cursor.take();
                let value = cursor.value("--fields")?;
                public_fields = value
                    .split(',')
                    .map(|field| field.trim().to_string())
                    .filter(|field| !field.is_empty())
                    .collect();
            }
            "--expires-at-ms" => {
                let _consumed = cursor.take();
                let value = cursor.value("--expires-at-ms")?;
                expires_at_ms =
                    Some(value.parse::<u64>().map_err(|_| {
                        CliError::usage("--expires-at-ms must be an unsigned integer")
                    })?);
            }
            "--authorization-expires-at-ms" => {
                let _consumed = cursor.take();
                let value = cursor.value("--authorization-expires-at-ms")?;
                authorization_expires_at_ms = Some(value.parse::<u64>().map_err(|_| {
                    CliError::usage("--authorization-expires-at-ms must be an unsigned integer")
                })?);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    match sub.as_str() {
        "grant" => Ok(Command::TelemetryGrant {
            private_export,
            public_publish,
            public_fields,
            expires_at_ms: expires_at_ms
                .ok_or_else(|| CliError::usage("telemetry grant requires --expires-at-ms N"))?,
            owner_step_up,
            authorization_expires_at_ms: authorization_expires_at_ms.ok_or_else(|| {
                CliError::usage("telemetry grant requires --authorization-expires-at-ms N")
            })?,
        }),
        "revoke" => Ok(Command::TelemetryRevoke),
        "ingest-status" => Ok(Command::TelemetryIngestStatus),
        other => Err(CliError::usage(format!(
            "unknown telemetry subcommand {other}; expected grant, revoke, or ingest-status"
        ))),
    }
}

fn validate_update_url(url: &str, flag: &str) -> Result<(), CliError> {
    if url.is_empty() {
        return Err(CliError::usage(format!("{flag} must be non-empty")));
    }
    if url.len() > net_api::MAX_UPDATE_SOURCE_URL_BYTES {
        return Err(CliError::usage(format!("{flag} exceeds length limit")));
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(CliError::usage(format!(
            "{flag} contains invalid characters"
        )));
    }
    if !url.starts_with("http://") {
        return Err(CliError::usage(format!("{flag} must use http://")));
    }
    Ok(())
}

fn read_bounded_text(path: &PathBuf, max_bytes: usize, label: &str) -> Result<String, CliError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        CliError::usage(format!("cannot read {label} {}: {error}", path.display()))
    })?;
    if metadata.len() > u64::try_from(max_bytes).unwrap_or(u64::MAX) {
        return Err(CliError::usage(format!("{label} file exceeds size limit")));
    }
    std::fs::read_to_string(path).map_err(|error| {
        CliError::usage(format!("cannot read {label} {}: {error}", path.display()))
    })
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn parse_enqueue_delegation(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut record_file: Option<PathBuf> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--record-file" => {
                let _consumed = cursor.take();
                record_file = Some(PathBuf::from(cursor.value("--record-file")?));
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let path = record_file
        .ok_or_else(|| CliError::usage("enqueue-delegation requires --record-file JSON"))?;
    let text = read_bounded_text(&path, 256 * 1024, "delegation record")?;
    let record: net_api::DelegationRecord = serde_json::from_str(&text)
        .map_err(|error| CliError::usage(format!("invalid delegation record JSON: {error}")))?;
    Ok(Command::EnqueueDelegation { record })
}

fn parse_resource_transfer(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut destination_hex: Option<String> = None;
    let mut content: Option<Vec<u8>> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--to" => {
                let _consumed = cursor.take();
                destination_hex = Some(cursor.value("--to")?);
            }
            "--data" => {
                let _consumed = cursor.take();
                content = Some(cursor.value("--data")?.into_bytes());
            }
            "--data-file" => {
                let _consumed = cursor.take();
                let path = PathBuf::from(cursor.value("--data-file")?);
                let metadata = std::fs::metadata(&path).map_err(|error| {
                    CliError::usage(format!("cannot read data file {}: {error}", path.display()))
                })?;
                if metadata.len() > 64 * 1024 * 1024 {
                    return Err(CliError::usage("data file exceeds 64 MiB limit"));
                }
                content = Some(std::fs::read(&path).map_err(|error| {
                    CliError::usage(format!("cannot read data file {}: {error}", path.display()))
                })?);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    Ok(Command::ResourceTransfer {
        destination_hex: destination_hex
            .ok_or_else(|| CliError::usage("resource-transfer requires --to HEX"))?,
        content: content.unwrap_or_default(),
    })
}

fn parse_workflow(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut operation: Option<String> = None;
    let mut args_json: Option<String> = None;
    let mut payload = Vec::new();
    let mut out: Option<PathBuf> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        let _consumed = cursor.take();
        match token.as_str() {
            "--args" | "--args-file" => {
                if args_json.is_some() {
                    return Err(CliError::usage(
                        "workflow accepts only one of --args JSON or --args-file PATH",
                    ));
                }
                let value = cursor.value(&token)?;
                args_json = Some(if token == "--args" {
                    value
                } else {
                    read_bounded_text(
                        &PathBuf::from(value),
                        net_api::MAX_WORKFLOW_ARGS_BYTES,
                        "workflow args",
                    )?
                });
            }
            "--payload-file" => {
                let path = PathBuf::from(cursor.value("--payload-file")?);
                let metadata = std::fs::metadata(&path).map_err(|error| {
                    CliError::usage(format!(
                        "cannot read payload file {}: {error}",
                        path.display()
                    ))
                })?;
                let limit = u64::try_from(net_api::MAX_WORKFLOW_PAYLOAD_BYTES).unwrap_or(u64::MAX);
                if metadata.len() > limit {
                    return Err(CliError::usage("payload file exceeds 16 MiB limit"));
                }
                payload = std::fs::read(&path).map_err(|error| {
                    CliError::usage(format!(
                        "cannot read payload file {}: {error}",
                        path.display()
                    ))
                })?;
            }
            "--out" => out = Some(PathBuf::from(cursor.value("--out")?)),
            "--idempotency-key" => {
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other if operation.is_none() && !other.starts_with('-') => {
                operation = Some(String::from(other));
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let operation = operation.ok_or_else(|| CliError::usage("workflow requires an <operation>"))?;
    let args_json = args_json.unwrap_or_else(|| String::from("{}"));
    if args_json.len() > net_api::MAX_WORKFLOW_ARGS_BYTES {
        return Err(CliError::usage("workflow args exceed 1 MiB limit"));
    }
    let _parsed: serde_json::Value = serde_json::from_str(&args_json)
        .map_err(|error| CliError::usage(format!("invalid workflow args JSON: {error}")))?;
    Ok(Command::Workflow {
        operation,
        args_json,
        payload,
        out,
        idempotency_key: idempotency_key.unwrap_or_else(generate_workflow_key),
    })
}

/// Generates a unique idempotency key for one workflow invocation.
fn generate_workflow_key() -> String {
    use core::hash::BuildHasher;
    use core::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    // `RandomState` is seeded from OS randomness once per thread.
    let state = std::hash::RandomState::new();
    let high = state.hash_one((std::process::id(), sequence, 0_u8));
    let low = state.hash_one((std::process::id(), sequence, 1_u8));
    format!("netctl-workflow-{high:016x}{low:016x}")
}

fn parse_fastpath_rendezvous(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    while cursor.try_global(globals)? {
        if globals.help {
            return Ok(Command::Help);
        }
    }
    let Some(sub) = cursor.take() else {
        return Err(CliError::usage(
            "fastpath-rendezvous requires begin or apply",
        ));
    };
    let mut session_id_hex = String::new();
    let mut local_candidates: Vec<String> = Vec::new();
    let mut relay = String::new();
    let mut peer_message_hex = String::new();
    let mut confirm_candidate = String::new();
    let mut local_bind = String::new();
    let mut probe_timeout_ms = 0_u64;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--session" => {
                let _consumed = cursor.take();
                session_id_hex = cursor.value("--session")?;
            }
            "--candidate" => {
                let _consumed = cursor.take();
                local_candidates.push(cursor.value("--candidate")?);
            }
            "--relay" => {
                let _consumed = cursor.take();
                relay = cursor.value("--relay")?;
            }
            "--message-file" => {
                let _consumed = cursor.take();
                let path = PathBuf::from(cursor.value("--message-file")?);
                peer_message_hex = read_bounded_text(&path, 1024 * 1024, "rendezvous message")?
                    .trim()
                    .to_string();
            }
            "--confirm-candidate" => {
                let _consumed = cursor.take();
                confirm_candidate = cursor.value("--confirm-candidate")?;
            }
            "--local-bind" => {
                let _consumed = cursor.take();
                local_bind = cursor.value("--local-bind")?;
            }
            "--probe-timeout-ms" => {
                let _consumed = cursor.take();
                probe_timeout_ms =
                    cursor
                        .value("--probe-timeout-ms")?
                        .parse::<u64>()
                        .map_err(|_| {
                            CliError::usage("--probe-timeout-ms must be an unsigned integer")
                        })?;
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    match sub.as_str() {
        "begin" => Ok(Command::FastPathRendezvousBegin {
            session_id_hex,
            local_candidates,
            relay,
        }),
        "apply" => Ok(Command::FastPathRendezvousApply {
            session_id_hex,
            peer_message_hex,
            confirm_candidate,
            local_bind,
            probe_timeout_ms,
        }),
        other => Err(CliError::usage(format!(
            "unknown fastpath-rendezvous subcommand {other}; expected begin or apply"
        ))),
    }
}

fn parse_plugins(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    if cursor.peek() == Some("install") {
        let _install = cursor.take();
        let mut manifest_path: Option<String> = None;
        let mut wasm_path: Option<String> = None;
        let mut token_chain_hex: Vec<String> = Vec::new();
        let mut idempotency_key: Option<String> = None;
        while let Some(token) = cursor.peek().map(String::from) {
            if cursor.try_global(globals)? {
                if globals.help {
                    return Ok(Command::Help);
                }
                continue;
            }
            match token.as_str() {
                "--manifest" => {
                    let _consumed = cursor.take();
                    manifest_path = Some(cursor.value("--manifest")?);
                }
                "--wasm" => {
                    let _consumed = cursor.take();
                    wasm_path = Some(cursor.value("--wasm")?);
                }
                "--token-chain" => {
                    let _consumed = cursor.take();
                    token_chain_hex.push(cursor.value("--token-chain")?);
                }
                "--idempotency-key" => {
                    let _consumed = cursor.take();
                    let value = cursor.value("--idempotency-key")?;
                    if value.is_empty() {
                        return Err(CliError::usage("--idempotency-key must be non-empty"));
                    }
                    idempotency_key = Some(value);
                }
                other => return Err(CliError::usage(format!("unexpected argument {other}"))),
            }
        }
        let manifest_path = manifest_path
            .ok_or_else(|| CliError::usage("plugins install requires --manifest FILE"))?;
        let wasm_path =
            wasm_path.ok_or_else(|| CliError::usage("plugins install requires --wasm FILE"))?;
        if token_chain_hex.is_empty() {
            return Err(CliError::usage(
                "plugins install requires at least one --token-chain HEX",
            ));
        }
        let idempotency_key =
            idempotency_key.unwrap_or_else(|| format!("netctl-plugin-install-{wasm_path}"));
        Ok(Command::PluginInstall {
            manifest_path,
            wasm_path,
            token_chain_hex,
            idempotency_key,
        })
    } else {
        drain_only_globals(cursor, globals)?;
        Ok(Command::Plugins)
    }
}

fn parse_dns(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    let Some(subcommand) = cursor.take() else {
        return Err(CliError::usage("dns requires status or update"));
    };
    match subcommand.as_str() {
        "status" => {
            drain_only_globals(cursor, globals)?;
            Ok(Command::DnsStatus)
        }
        "update" => {
            let mut blocklist: Option<String> = None;
            let mut allowlist: Option<String> = None;
            let mut idempotency_key: Option<String> = None;
            while let Some(token) = cursor.peek().map(String::from) {
                if cursor.try_global(globals)? {
                    if globals.help {
                        return Ok(Command::Help);
                    }
                    continue;
                }
                match token.as_str() {
                    "--blocklist" => {
                        let _consumed = cursor.take();
                        blocklist = Some(cursor.value("--blocklist")?);
                    }
                    "--allowlist" => {
                        let _consumed = cursor.take();
                        allowlist = Some(cursor.value("--allowlist")?);
                    }
                    "--idempotency-key" => {
                        let _consumed = cursor.take();
                        let value = cursor.value("--idempotency-key")?;
                        if value.is_empty() {
                            return Err(CliError::usage("--idempotency-key must be non-empty"));
                        }
                        idempotency_key = Some(value);
                    }
                    other => return Err(CliError::usage(format!("unexpected argument {other}"))),
                }
            }
            let blocklist_text =
                blocklist.ok_or_else(|| CliError::usage("dns update requires --blocklist TEXT"))?;
            let allowlist_text =
                allowlist.ok_or_else(|| CliError::usage("dns update requires --allowlist TEXT"))?;
            let idempotency_key =
                idempotency_key.unwrap_or_else(|| String::from("netctl-dns-update"));
            Ok(Command::DnsUpdate {
                blocklist_text,
                allowlist_text,
                idempotency_key,
            })
        }
        other => Err(CliError::usage(format!(
            "unexpected dns subcommand {other}; expected status|update"
        ))),
    }
}

fn parse_workspace(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let Some(subcommand) = cursor.peek().map(String::from) else {
        return Ok(Command::Workspace);
    };
    if subcommand != "contact"
        && subcommand != "profile"
        && subcommand != "pause"
        && subcommand != "resume"
        && subcommand != "extras"
        && subcommand != "read-link"
        && subcommand != "sync-exchange"
    {
        drain_only_globals(cursor, globals)?;
        return Ok(Command::Workspace);
    }
    let _sub = cursor.take();
    match subcommand.as_str() {
        "contact" => parse_workspace_contact(cursor, globals),
        "profile" => parse_workspace_profile(cursor, globals),
        "pause" => parse_workspace_pause(cursor, globals, true),
        "resume" => parse_workspace_pause(cursor, globals, false),
        "extras" => parse_workspace_extras(cursor, globals),
        "read-link" => parse_workspace_read_link(cursor, globals),
        "sync-exchange" => parse_workspace_sync_exchange(cursor, globals),
        _ => Ok(Command::Workspace),
    }
}

fn parse_workspace_contact(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut action: Option<String> = None;
    let mut peer: Option<String> = None;
    let mut petname = String::new();
    let mut claimed_name = String::new();
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--petname" => {
                let _consumed = cursor.take();
                petname = cursor.value("--petname")?;
            }
            "--claimed-name" => {
                let _consumed = cursor.take();
                claimed_name = cursor.value("--claimed-name")?;
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!("unexpected argument {other}")));
            }
            _ => {
                let value = cursor.take().unwrap_or_default();
                if action.is_none() {
                    action = Some(value);
                } else if peer.is_none() {
                    peer = Some(value);
                } else {
                    return Err(CliError::usage(
                        "workspace contact accepts ACTION PEER at most",
                    ));
                }
            }
        }
    }
    let action =
        action.ok_or_else(|| CliError::usage("workspace contact requires ACTION and PEER"))?;
    let peer = peer.ok_or_else(|| CliError::usage("workspace contact requires ACTION and PEER"))?;
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-workspace-{action}-{peer}"));
    Ok(Command::WorkspaceContact {
        action,
        peer,
        petname,
        claimed_name,
        idempotency_key,
    })
}

fn parse_workspace_profile(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let Some(action) = cursor.take() else {
        return Err(CliError::usage("workspace profile requires save or delete"));
    };
    match action.as_str() {
        "save" => {}
        "delete" => {
            let mut name: Option<String> = None;
            let mut idempotency_key: Option<String> = None;
            while let Some(token) = cursor.peek().map(String::from) {
                if cursor.try_global(globals)? {
                    if globals.help {
                        return Ok(Command::Help);
                    }
                    continue;
                }
                match token.as_str() {
                    "--idempotency-key" => {
                        let _consumed = cursor.take();
                        let value = cursor.value("--idempotency-key")?;
                        if value.is_empty() {
                            return Err(CliError::usage("--idempotency-key must be non-empty"));
                        }
                        idempotency_key = Some(value);
                    }
                    other if other.starts_with('-') => {
                        return Err(CliError::usage(format!("unexpected argument {other}")));
                    }
                    _ => {
                        let value = cursor.take().unwrap_or_default();
                        if name.is_some() {
                            return Err(CliError::usage(
                                "workspace profile delete accepts one NAME",
                            ));
                        }
                        name = Some(value);
                    }
                }
            }
            let name =
                name.ok_or_else(|| CliError::usage("workspace profile delete requires NAME"))?;
            let idempotency_key = idempotency_key
                .unwrap_or_else(|| format!("netctl-workspace-profile-delete-{name}"));
            return Ok(Command::WorkspaceProfileDelete {
                name,
                idempotency_key,
            });
        }
        other => {
            return Err(CliError::usage(format!(
                "unexpected workspace profile action {other}; expected save|delete"
            )));
        }
    }
    let mut name: Option<String> = None;
    let mut description = String::new();
    let mut toml: Option<String> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--description" => {
                let _consumed = cursor.take();
                description = cursor.value("--description")?;
            }
            "--toml" => {
                let _consumed = cursor.take();
                toml = Some(cursor.value("--toml")?);
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!("unexpected argument {other}")));
            }
            _ => {
                let value = cursor.take().unwrap_or_default();
                if name.is_some() {
                    return Err(CliError::usage("workspace profile save accepts one NAME"));
                }
                name = Some(value);
            }
        }
    }
    let name = name.ok_or_else(|| CliError::usage("workspace profile save requires NAME"))?;
    let toml =
        toml.ok_or_else(|| CliError::usage("workspace profile save requires --toml TEXT"))?;
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-workspace-profile-save-{name}"));
    Ok(Command::WorkspaceProfileSave {
        name,
        description,
        toml,
        idempotency_key,
    })
}

fn parse_workspace_pause(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
    paused: bool,
) -> Result<Command, CliError> {
    let mut reason: Option<String> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--reason" => {
                let _consumed = cursor.take();
                reason = Some(cursor.value("--reason")?);
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    if paused {
        let reason =
            reason.ok_or_else(|| CliError::usage("workspace pause requires --reason TEXT"))?;
        if reason.trim().is_empty() {
            return Err(CliError::usage("--reason must be non-empty"));
        }
        let idempotency_key =
            idempotency_key.unwrap_or_else(|| String::from("netctl-workspace-pause"));
        Ok(Command::WorkspacePause {
            reason,
            idempotency_key,
        })
    } else {
        if reason.is_some() {
            return Err(CliError::usage(
                "--reason is only valid with workspace pause",
            ));
        }
        let idempotency_key =
            idempotency_key.unwrap_or_else(|| String::from("netctl-workspace-resume"));
        Ok(Command::WorkspaceResume { idempotency_key })
    }
}

fn parse_workspace_sync_exchange(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut folder_id: Option<String> = None;
    let mut action: Option<String> = None;
    let mut document_id = String::new();
    let mut index = 0_u32;
    let mut text = String::new();
    let mut state_vector_hex = String::new();
    let mut delta_hex = String::new();
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--folder" => {
                let _consumed = cursor.take();
                folder_id = Some(cursor.value("--folder")?);
            }
            "--action" => {
                let _consumed = cursor.take();
                action = Some(cursor.value("--action")?);
            }
            "--document" => {
                let _consumed = cursor.take();
                document_id = cursor.value("--document")?;
            }
            "--index" => {
                let _consumed = cursor.take();
                let value = cursor.value("--index")?;
                index = value
                    .parse::<u32>()
                    .map_err(|error| CliError::usage(format!("invalid --index: {error}")))?;
            }
            "--text" => {
                let _consumed = cursor.take();
                text = cursor.value("--text")?;
            }
            "--state-vector" => {
                let _consumed = cursor.take();
                state_vector_hex = cursor.value("--state-vector")?;
            }
            "--delta" => {
                let _consumed = cursor.take();
                delta_hex = cursor.value("--delta")?;
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let folder_id =
        folder_id.ok_or_else(|| CliError::usage("workspace sync-exchange requires --folder ID"))?;
    let action = action
        .ok_or_else(|| CliError::usage("workspace sync-exchange requires --action ACTION"))?;
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-sync-exchange-{folder_id}-{action}"));
    Ok(Command::WorkspaceSyncExchange {
        folder_id,
        action,
        document_id,
        index,
        text,
        state_vector_hex,
        delta_hex,
        idempotency_key,
    })
}

fn parse_workspace_read_link(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut id: Option<String> = None;
    let mut max_bytes = 0_u64;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--id" => {
                let _consumed = cursor.take();
                id = Some(cursor.value("--id")?);
            }
            "--max-bytes" => {
                let _consumed = cursor.take();
                let value = cursor.value("--max-bytes")?;
                max_bytes = value
                    .parse::<u64>()
                    .map_err(|error| CliError::usage(format!("invalid --max-bytes: {error}")))?;
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let id = id.ok_or_else(|| CliError::usage("workspace read-link requires --id ID"))?;
    Ok(Command::WorkspaceReadLink { id, max_bytes })
}

fn parse_workspace_extras(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut action: Option<String> = None;
    let mut id = String::new();
    let mut kind = String::new();
    let mut target = String::new();
    let mut label = String::new();
    let mut name = String::new();
    let mut conflict_policy = String::new();
    let mut expires_at_ms = 0_u64;
    let mut resolution = String::new();
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--action" => {
                let _consumed = cursor.take();
                action = Some(cursor.value("--action")?);
            }
            "--id" => {
                let _consumed = cursor.take();
                id = cursor.value("--id")?;
            }
            "--kind" => {
                let _consumed = cursor.take();
                kind = cursor.value("--kind")?;
            }
            "--target" => {
                let _consumed = cursor.take();
                target = cursor.value("--target")?;
            }
            "--label" => {
                let _consumed = cursor.take();
                label = cursor.value("--label")?;
            }
            "--name" => {
                let _consumed = cursor.take();
                name = cursor.value("--name")?;
            }
            "--conflict-policy" => {
                let _consumed = cursor.take();
                conflict_policy = cursor.value("--conflict-policy")?;
            }
            "--expires-at-ms" => {
                let _consumed = cursor.take();
                let value = cursor.value("--expires-at-ms")?;
                expires_at_ms = value.parse::<u64>().map_err(|error| {
                    CliError::usage(format!("invalid --expires-at-ms: {error}"))
                })?;
            }
            "--resolution" => {
                let _consumed = cursor.take();
                resolution = cursor.value("--resolution")?;
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                let value = cursor.value("--idempotency-key")?;
                if value.is_empty() {
                    return Err(CliError::usage("--idempotency-key must be non-empty"));
                }
                idempotency_key = Some(value);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let action =
        action.ok_or_else(|| CliError::usage("workspace extras requires --action ACTION"))?;
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-workspace-extras-{action}-{id}"));
    Ok(Command::WorkspaceExtras {
        action,
        id,
        kind,
        target,
        label,
        name,
        conflict_policy,
        expires_at_ms,
        resolution,
        idempotency_key,
    })
}

fn parse_doctor(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    let mut repair = false;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token == "--repair" {
            let _consumed = cursor.take();
            repair = true;
        } else {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        }
    }
    Ok(Command::Doctor { repair })
}

fn parse_workload_action(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut positionals = Vec::new();
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token == "--idempotency-key" {
            let _consumed = cursor.take();
            let value = cursor.value("--idempotency-key")?;
            if value.is_empty() {
                return Err(CliError::usage("--idempotency-key must be non-empty"));
            }
            idempotency_key = Some(value);
        } else if token.starts_with('-') {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        } else if let Some(value) = cursor.take() {
            positionals.push(value);
        }
    }
    if positionals.len() != 2 {
        return Err(CliError::usage(
            "workload-action requires WORKLOAD_ID ACTION",
        ));
    }
    let workload_id = positionals.remove(0);
    let action = positionals.remove(0);
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-workload-{action}-{workload_id}"));
    Ok(Command::WorkloadAction {
        workload_id,
        action,
        idempotency_key,
    })
}

fn parse_revoke_delegation(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut delegation_id: Option<String> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token == "--idempotency-key" {
            let _flag = cursor.take();
            idempotency_key = Some(
                cursor
                    .take()
                    .ok_or_else(|| CliError::usage("--idempotency-key requires a value"))?,
            );
            continue;
        }
        if token.starts_with('-') {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        }
        if delegation_id.is_some() {
            return Err(CliError::usage(
                "revoke-delegation requires exactly one delegation id",
            ));
        }
        delegation_id = cursor.take();
    }
    let delegation_id =
        delegation_id.ok_or_else(|| CliError::usage("revoke-delegation requires DELEGATION_ID"))?;
    let idempotency_key =
        idempotency_key.unwrap_or_else(|| format!("netctl-revoke-{delegation_id}"));
    Ok(Command::RevokeDelegation {
        delegation_id,
        idempotency_key,
    })
}

fn parse_operation(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut operation_id: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token.starts_with('-') {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        }
        if operation_id.is_some() {
            return Err(CliError::usage("operation requires exactly one id"));
        }
        operation_id = cursor.take();
    }
    let operation_id =
        operation_id.ok_or_else(|| CliError::usage("operation requires OPERATION_ID"))?;
    Ok(Command::Operation { operation_id })
}

fn parse_emergency_stop(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut reason: Option<String> = None;
    let mut idempotency_key: Option<String> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--reason" => {
                let _consumed = cursor.take();
                reason = Some(cursor.value("--reason")?);
            }
            "--idempotency-key" => {
                let _consumed = cursor.take();
                idempotency_key = Some(cursor.value("--idempotency-key")?);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    let reason = reason.ok_or_else(|| CliError::usage("emergency-stop requires --reason TEXT"))?;
    if reason.trim().is_empty() {
        return Err(CliError::usage("--reason must be non-empty"));
    }
    let idempotency_key = idempotency_key.unwrap_or_else(|| String::from("netctl-emergency-stop"));
    Ok(Command::EmergencyStop {
        reason,
        idempotency_key,
    })
}

fn parse_logs(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    let mut max_lines = 100_u32;
    let mut follow = false;
    let mut follow_polls: Option<u32> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        match token.as_str() {
            "--max-lines" => {
                let _consumed = cursor.take();
                let value = cursor.value("--max-lines")?;
                max_lines = value
                    .parse::<u32>()
                    .map_err(|error| CliError::usage(format!("invalid --max-lines: {error}")))?;
                if max_lines == 0 {
                    return Err(CliError::usage("--max-lines must be non-zero"));
                }
            }
            "--follow" => {
                let _consumed = cursor.take();
                follow = true;
            }
            "--follow-polls" => {
                let _consumed = cursor.take();
                let value = cursor.value("--follow-polls")?;
                let polls = value
                    .parse::<u32>()
                    .map_err(|error| CliError::usage(format!("invalid --follow-polls: {error}")))?;
                if polls == 0 {
                    return Err(CliError::usage("--follow-polls must be non-zero"));
                }
                follow = true;
                follow_polls = Some(polls);
            }
            other => return Err(CliError::usage(format!("unexpected argument {other}"))),
        }
    }
    Ok(Command::LogTail {
        max_lines,
        follow,
        follow_polls,
    })
}

fn parse_events(cursor: &mut ArgCursor, globals: &mut GlobalOptions) -> Result<Command, CliError> {
    let mut after_sequence = 0_u64;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token == "--after-sequence" {
            let _consumed = cursor.take();
            let value = cursor.value("--after-sequence")?;
            after_sequence = value
                .parse::<u64>()
                .map_err(|error| CliError::usage(format!("invalid --after-sequence: {error}")))?;
        } else {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        }
    }
    Ok(Command::Subscribe { after_sequence })
}

fn parse_completion(
    cursor: &mut ArgCursor,
    globals: &mut GlobalOptions,
) -> Result<Command, CliError> {
    let mut shell: Option<Shell> = None;
    while let Some(token) = cursor.peek().map(String::from) {
        if cursor.try_global(globals)? {
            if globals.help {
                return Ok(Command::Help);
            }
            continue;
        }
        if token.starts_with('-') {
            return Err(CliError::usage(format!("unexpected argument {token}")));
        }
        if shell.is_some() {
            return Err(CliError::usage("completion requires exactly one shell"));
        }
        if let Some(value) = cursor.take() {
            shell = Some(Shell::parse(&value)?);
        }
    }
    let shell =
        shell.ok_or_else(|| CliError::usage("completion requires bash|zsh|fish|powershell"))?;
    Ok(Command::Completion { shell })
}

/// Returns usage/help text for the CLI.
#[must_use]
pub fn usage_text() -> String {
    let mut out = String::from(
        "netctl — thin unprivileged client over netd's local net-api surface\n\n\
         Usage: netctl [GLOBAL OPTIONS] <COMMAND> [OPTIONS]\n\n\
         Global options:\n  \
         --socket NAME            local socket/Named Pipe endpoint\n  \
         --session-file PATH      user-only netd session credential file\n  \
         --state-dir DIR          state directory for defaults\n  \
         --role ROLE              default role for socket/session defaults\n  \
         --json                   emit JSON output\n  \
         --confirm | --yes        explicitly confirm destructive actions\n  \
         -h, --help               show help\n\n\
         Commands:\n",
    );
    for spec in COMMAND_SPECS {
        out.push_str(&format!("  {:<20} {}\n", spec.command, spec.summary));
    }
    out.push_str(
        "\nMutation safety: config apply, update apply, support-bundle write, workload-action, emergency-stop, and doctor --repair \
         require --confirm after review. Use --help anywhere to show usage.\n",
    );
    out
}
