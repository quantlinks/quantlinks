// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared local IPC request/response protocol for `netd`, `netctl`, and web
//! bridge clients. The schema mirrors `quantlinks_api.proto` methods and is
//! defined once here to prevent client/server drift.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

/// Compact base64/legacy-array binary field codec for local IPC JSON.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::redundant_pub_crate,
    reason = "base64 quartet packing uses fixed 6-bit shifts on bounded alphabet indices and the codec is crate-internal"
)]
pub(crate) mod bytes_codec {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::fmt;
    use serde::de::{self, SeqAccess, Visitor};
    use serde::ser::Serializer;

    /// Standard base64 alphabet.
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    /// Maximum legacy array element accepted.
    const MAX_BYTE_VALUE: u16 = 255;

    /// Encodes bytes as padded base64 text in JSON.
    ///
    /// # Errors
    ///
    /// Returns serializer errors.
    pub(crate) fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&encode_base64(bytes))
    }

    /// Decodes base64 text or a legacy JSON byte array.
    ///
    /// # Errors
    ///
    /// Returns a deserialization error for malformed base64 or byte values.
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        deserializer.deserialize_any(BytesVisitor)
    }

    /// Appends one base64 alphabet character for a 6-bit value.
    fn push_base64(out: &mut String, value: u8) {
        let index = usize::from(value);
        if let Some(ch) = ALPHABET.get(index).copied() {
            out.push(char::from(ch));
        }
    }

    /// Encodes bytes as standard padded base64.
    fn encode_base64(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(
            bytes
                .len()
                .saturating_mul(4)
                .saturating_div(3)
                .saturating_add(4),
        );
        let (chunks, remainder) = bytes.as_chunks::<3>();
        for chunk in chunks {
            let [a, b, c] = *chunk;
            push_base64(&mut out, a >> 2);
            push_base64(&mut out, ((a & 0x03) << 4) | (b >> 4));
            push_base64(&mut out, ((b & 0x0f) << 2) | (c >> 6));
            push_base64(&mut out, c & 0x3f);
        }
        match remainder {
            [a] => {
                push_base64(&mut out, a >> 2);
                push_base64(&mut out, (a & 0x03) << 4);
                out.push('=');
                out.push('=');
            }
            [a, b] => {
                push_base64(&mut out, a >> 2);
                push_base64(&mut out, ((a & 0x03) << 4) | (b >> 4));
                push_base64(&mut out, (b & 0x0f) << 2);
                out.push('=');
            }
            _ => {}
        }
        out
    }

    /// Maps one base64 alphabet byte to its 6-bit value.
    fn base64_value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => byte.checked_sub(b'A'),
            b'a'..=b'z' => byte.checked_sub(b'a')?.checked_add(26),
            b'0'..=b'9' => byte.checked_sub(b'0')?.checked_add(52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    /// Decodes standard base64 text, accepting omitted trailing padding.
    fn decode_base64(text: &str) -> Option<Vec<u8>> {
        let raw = text.as_bytes();
        let mut end = raw.len();
        let mut padding = 0_usize;
        while end > 0 {
            let last = raw.get(end.saturating_sub(1)).copied()?;
            if last == b'=' {
                padding = padding.saturating_add(1);
                if padding > 2 {
                    return None;
                }
                end = end.saturating_sub(1);
            } else {
                break;
            }
        }
        let payload = raw.get(..end)?;
        if payload.contains(&b'=') {
            return None;
        }
        let remainder = payload.len() & 3;
        if remainder == 1 {
            return None;
        }
        match padding {
            0 => {}
            1 if remainder == 3 => {}
            2 if remainder == 2 => {}
            _ => return None,
        }
        let mut out = Vec::with_capacity(payload.len().saturating_mul(3).saturating_div(4));
        let (chunks, tail) = payload.as_chunks::<4>();
        for chunk in chunks {
            let [first, second, third, fourth] = *chunk;
            let a = base64_value(first)?;
            let b = base64_value(second)?;
            let c = base64_value(third)?;
            let d = base64_value(fourth)?;
            out.push((a << 2) | (b >> 4));
            out.push(((b & 0x0f) << 4) | (c >> 2));
            out.push(((c & 0x03) << 6) | d);
        }
        match tail {
            [first, second] => {
                let a = base64_value(*first)?;
                let b = base64_value(*second)?;
                out.push((a << 2) | (b >> 4));
            }
            [first, second, third] => {
                let a = base64_value(*first)?;
                let b = base64_value(*second)?;
                let c = base64_value(*third)?;
                out.push((a << 2) | (b >> 4));
                out.push(((b & 0x0f) << 4) | (c >> 2));
            }
            _ => {}
        }
        Some(out)
    }

    /// Visitor accepting either a base64 string or a legacy byte array.
    struct BytesVisitor;

    impl<'de> Visitor<'de> for BytesVisitor {
        type Value = Vec<u8>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("base64 string or byte array")
        }

        fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            decode_base64(value).ok_or_else(|| de::Error::custom("invalid base64 byte field"))
        }

        fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            self.visit_str(&value)
        }

        fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
        where
            A: SeqAccess<'de>,
        {
            let mut out = Vec::new();
            while let Some(value) = sequence.next_element::<u16>()? {
                if value > MAX_BYTE_VALUE {
                    return Err(de::Error::invalid_value(
                        de::Unexpected::Unsigned(u64::from(value)),
                        &"a byte value between 0 and 255",
                    ));
                }
                let byte = u8::try_from(value).map_err(|_| {
                    de::Error::invalid_value(
                        de::Unexpected::Unsigned(u64::from(value)),
                        &"a byte value between 0 and 255",
                    )
                })?;
                out.push(byte);
            }
            Ok(out)
        }
    }
}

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
    /// Fetch persisted workspace contacts, profiles, and connectivity intent.
    GetWorkspace {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Mutate a local contact preference.
    MutateContact {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Action (`upsert`, `verify`, `unverify`, `block`, `unblock`, `remove`).
        action: String,
        /// Peer identifier.
        peer: String,
        /// Friendly name.
        petname: String,
        /// Claimed name from a contact link.
        claimed_name: String,
        /// Optional mesh endpoint identifier from a pairing link.
        #[serde(default)]
        endpoint: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Save or replace a local connection profile.
    SaveProfile {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Profile name.
        name: String,
        /// Profile description.
        description: String,
        /// TOML patch.
        toml: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Delete a local connection profile.
    DeleteProfile {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Profile name.
        name: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Set persisted connectivity pause intent.
    SetConnectivityPaused {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Whether networking should be paused.
        paused: bool,
        /// Operator-facing pause reason.
        reason: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Mutate local workspace share-link and sync metadata.
    MutateWorkspaceExtras {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Action name.
        action: String,
        /// Identifier.
        id: String,
        /// Share kind.
        kind: String,
        /// Share target or sync path.
        target: String,
        /// Share label.
        label: String,
        /// Sync folder name.
        name: String,
        /// Sync conflict policy.
        conflict_policy: String,
        /// Share expiry timestamp.
        expires_at_ms: u64,
        /// Conflict resolution label.
        resolution: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch persisted DNS policy and live stub status.
    GetDnsPolicy {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Update DNS blocklist/allowlist policy.
    UpdateDnsBlocklist {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Blocklist text.
        blocklist_text: String,
        /// Allowlist text.
        allowlist_text: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Exchange CRDT sync data for a sync folder.
    SyncFolderExchange {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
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
    /// Read bounded share-link content.
    ReadShareLink {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Share link identifier.
        id: String,
        /// Maximum bytes to return.
        max_bytes: u64,
    },
    /// Install and start a signed plugin from host-local files.
    InstallPlugin {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Host path to signed manifest.
        manifest_path: String,
        /// Host path to wasm component.
        wasm_path: String,
        /// Encoded delegation chain items in hex.
        token_chain_hex: Vec<String>,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Fetch node status.
    GetNodeStatus {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Plan a config change.
    PlanConfig {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Expected generation.
        expected_generation: u64,
        /// Desired TOML patch.
        desired_toml: String,
    },
    /// Apply a config change.
    ApplyConfig {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Perform a workload action.
    WorkloadAction {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Operation identifier.
        operation_id: String,
    },
    /// Explain effective configuration with provenance.
    ExplainConfig {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Run doctor inspect/repair.
    Doctor {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Whether to apply repairs.
        repair: bool,
    },
    /// Fetch currently buffered push events after a sequence.
    Subscribe {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Last seen sequence.
        after_sequence: u64,
    },
    /// Trigger emergency stop (destructive; scope required by `net-api`).
    EmergencyStop {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Reason.
        reason: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Return a bounded log tail.
    LogTail {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Maximum lines.
        max_lines: u32,
    },
    /// Plan a signed release update.
    PlanUpdate {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Signed release manifest JSON.
        signed_manifest_json: String,
        /// Inline artifact bytes (empty when `artifact_path` or `artifact_url` is used).
        #[serde(default)]
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Grant opt-in telemetry consent.
    GrantTelemetryConsent {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Prepare a redacted support-bundle preview.
    PrepareSupportBundle {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Write an approved support bundle.
    WriteSupportBundle {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
    },
    /// List support-inbox bundle metadata for a reader.
    ListSupportBundles {
        /// Encoded E1 session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
    },
    /// Read one support bundle as an authorized agent.
    ReadSupportBundleAsAgent {
        /// Encoded E1 session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Reader identifier in lowercase hex.
        reader_hex: String,
        /// Bundle identifier in lowercase hex.
        bundle_id_hex: String,
    },
    /// List pending capability delegations.
    ListDelegations {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Revoke one pending capability delegation.
    RevokeDelegation {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Delegation identifier.
        delegation_id: String,
        /// Idempotency key.
        idempotency_key: String,
    },
    /// Run the leak test.
    LeakTest {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Send one cross-envelope message.
    SendMessage {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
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
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
    },
    /// Mark inbound messages as read and queue read receipts.
    MarkMessagesRead {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Inbound message identifiers to acknowledge as read.
        message_ids: Vec<String>,
    },
    /// Drain queued outbound messages into transport frames.
    TransmitMessages {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Virtual time in milliseconds.
        now_ms: u64,
        /// Maximum frame batch size.
        max_frames: u32,
    },
    /// Ingest inbound frames for reassembly/delivery/relay.
    IngestMessageFrames {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Inbound frames.
        frames: Vec<crate::messages::MessageFrame>,
        /// Virtual time in milliseconds.
        now_ms: u64,
    },
    /// Enqueue a pending capability delegation.
    EnqueueDelegation {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Pending delegation record.
        delegation: crate::messages::DelegationRecord,
    },
    /// Seal and sign a reviewed support bundle for private sharing.
    ShareSupportBundle {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Signed invite transport message in hex.
        invite_message_hex: String,
        /// Recipient ML-KEM public key in hex.
        recipient_kem_public_key_hex: String,
        /// Optional raw reviewed bundle bytes.
        #[serde(default)]
        #[serde(with = "bytes_codec")]
        plaintext: Vec<u8>,
        /// Optional package expiry timestamp in milliseconds.
        package_expires_at_ms: u64,
        /// Optional grant expiry timestamp in milliseconds.
        grant_expires_at_ms: u64,
        /// Optional injected current timestamp in milliseconds.
        now_ms: u64,
    },
    /// Submit a signed support transport submission to the local inbox.
    SubmitSupportSubmission {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Signed support transport message in hex.
        message_hex: String,
        /// Optional injected current timestamp in milliseconds.
        now_ms: u64,
    },
    /// Start an outbound constrained resource transfer.
    StartResourceTransfer {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Destination mesh endpoint in lowercase hex.
        destination_hex: String,
        /// Resource content bytes.
        #[serde(with = "bytes_codec")]
        content: Vec<u8>,
    },
    /// Invoke one named daemon workflow operation.
    WorkflowCall {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Dotted operation name such as `transfers.list`.
        operation: String,
        /// JSON-encoded operation arguments.
        #[serde(default)]
        args_json: String,
        /// Optional binary request payload.
        #[serde(default)]
        #[serde(with = "bytes_codec")]
        payload: Vec<u8>,
        /// Idempotency key, required for mutating operations.
        #[serde(default)]
        idempotency_key: String,
    },
    /// Begin a fast-path rendezvous exchange.
    BeginFastPathRendezvous {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Session identifier in hex; empty generates one.
        session_id_hex: String,
        /// Local direct candidate addresses.
        local_candidates: Vec<String>,
        /// Optional relay address.
        relay: String,
    },
    /// Apply a peer fast-path rendezvous message.
    ApplyFastPathRendezvous {
        /// Encoded E1 admin session chain.
        #[serde(with = "bytes_codec")]
        session_chain: Vec<u8>,
        /// Session identifier in hex.
        session_id_hex: String,
        /// Peer rendezvous message in hex.
        peer_message_hex: String,
        /// Optional candidate to confirm directly.
        confirm_candidate: String,
        /// Optional local UDP bind for hole-punch probing.
        local_bind: String,
        /// Probe timeout in milliseconds.
        probe_timeout_ms: u64,
    },
}

/// Local IPC response envelope.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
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

impl Serialize for LocalResponse {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("ok", &self.ok)?;
        let embedded = if self.result_json.is_empty() {
            None
        } else {
            serde_json::from_str::<serde_json::Value>(&self.result_json).ok()
        };
        if let Some(value) = embedded {
            map.serialize_entry("result", &value)?;
        } else {
            map.serialize_entry("result_json", &self.result_json)?;
        }
        map.serialize_entry("error", &self.error)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for LocalResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        /// Field names accepted in both legacy and embedded response envelopes.
        const FIELDS: &[&str] = &["ok", "result_json", "result", "error"];

        struct LocalResponseVisitor;

        impl<'de> serde::de::Visitor<'de> for LocalResponseVisitor {
            type Value = LocalResponse;

            fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("a local IPC response envelope")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                use serde::de::Error as DeError;
                let mut parsed_ok: Option<bool> = None;
                let mut raw_result_json: Option<String> = None;
                let mut result_value: Option<serde_json::Value> = None;
                let mut parsed_error: Option<Option<String>> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "ok" => {
                            if parsed_ok.is_some() {
                                return Err(DeError::duplicate_field("ok"));
                            }
                            parsed_ok = Some(map.next_value()?);
                        }
                        "result_json" => {
                            if raw_result_json.is_some() {
                                return Err(DeError::duplicate_field("result_json"));
                            }
                            raw_result_json = Some(map.next_value()?);
                        }
                        "result" => {
                            if result_value.is_some() {
                                return Err(DeError::duplicate_field("result"));
                            }
                            result_value = Some(map.next_value()?);
                        }
                        "error" => {
                            if parsed_error.is_some() {
                                return Err(DeError::duplicate_field("error"));
                            }
                            parsed_error = Some(map.next_value()?);
                        }
                        other => return Err(DeError::unknown_field(other, FIELDS)),
                    }
                }
                let resolved_ok = parsed_ok.ok_or_else(|| DeError::missing_field("ok"))?;
                let resolved_result = match (raw_result_json, result_value) {
                    (Some(text), _) => text,
                    (None, Some(value)) => {
                        serde_json::to_string(&value).map_err(DeError::custom)?
                    }
                    (None, None) => String::new(),
                };
                Ok(LocalResponse {
                    ok: resolved_ok,
                    result_json: resolved_result,
                    error: parsed_error.unwrap_or(None),
                })
            }
        }

        deserializer.deserialize_struct("LocalResponse", FIELDS, LocalResponseVisitor)
    }
}
