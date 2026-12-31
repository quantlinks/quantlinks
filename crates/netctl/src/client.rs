// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Thin `net-api` local client: OS peer check, bearer token envelope, and
//! read-only vs admin session-chain selection.

use alloc::string::String;
use alloc::vec::Vec;

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigPlanResponse, DeleteProfileResponse,
    DiagnosticsSnapshot, DoctorResponse, EmergencyStopResponse, ExplainConfigResponse,
    FastPathRendezvousInfo, GetDnsPolicyResponse, GetWorkspaceResponse,
    IngestMessageFramesResponse, InstallPluginResponse, LeakTestResponse, ListDelegationsResponse,
    ListMessagesResponse, ListSupportBundlesResponse, ListWorkloadsResponse, LocalCall,
    LocalRequest, LocalResponse, LogTailResponse, MarkMessagesReadResponse, MessageFrame,
    MutateContactResponse, MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle,
    ReadShareLinkResponse, RevokeDelegationResponse, SaveProfileResponse, SendMessageResponse,
    SetConnectivityPausedResponse, StartResourceTransferResponse, SupportAgentBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, SupportShareInfo,
    SupportSubmissionInfo, SyncFolderExchangeResponse, TelemetryConsentInfo,
    TransmitMessagesResponse, UpdateDnsBlocklistResponse, UpdatePlanResponse, WorkflowCallResponse,
    WriteSupportBundleResponse, workflow_operation_is_read_only,
};
use net_local_ipc::{LocalConnection, LocalEndpoint, PeerValidator};

use crate::credentials::SessionCredentials;
use crate::error::{CliError, CliErrorKind};

/// Abstract client interface used by command execution and tests.
pub trait DaemonClient {
    /// Fetches node status.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn get_node_status(&self) -> Result<NodeStatus, CliError>;
    /// Explains effective configuration with provenance.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn explain_config(&self) -> Result<ExplainConfigResponse, CliError>;
    /// Plans a config patch.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, CliError>;
    /// Applies a config patch.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, CliError>;
    /// Plans a signed release update.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, CliError>;
    /// Applies a signed release update from a local artifact path or URL.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: Option<&str>,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, CliError>;
    /// Fetches comprehensive diagnostics/metrics.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, CliError>;
    /// Prepares a redacted support-bundle preview.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, CliError>;
    /// Writes an approved support bundle.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, CliError>;
    /// Grants opt-in telemetry consent.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn grant_telemetry_consent(
        &self,
        _private_export: bool,
        _public_publish: bool,
        _public_fields: &[String],
        _expires_at_ms: u64,
        _owner_step_up: bool,
        _authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, CliError> {
        Err(CliError::usage(
            "telemetry grant is not supported by this client",
        ))
    }
    /// Revokes telemetry consent immediately.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, CliError> {
        Err(CliError::usage(
            "telemetry revoke is not supported by this client",
        ))
    }
    /// Lists support-inbox bundles for a reader.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn list_support_bundles(
        &self,
        _reader_hex: &str,
    ) -> Result<ListSupportBundlesResponse, CliError> {
        Err(CliError::usage(
            "support-inbox list-bundles is not supported by this client",
        ))
    }
    /// Reads one support bundle as an authorized agent.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn read_support_bundle_as_agent(
        &self,
        _reader_hex: &str,
        _bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, CliError> {
        Err(CliError::usage(
            "support-inbox read-bundle is not supported by this client",
        ))
    }
    /// Creates a support-inbox invite.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn create_support_invite(
        &self,
        _recipient_hex: &str,
        _verification_code: u32,
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, CliError> {
        Err(CliError::usage(
            "support-inbox invite is not supported by this client",
        ))
    }
    /// Authorizes a support-inbox reader.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn authorize_support_reader(
        &self,
        _reader_hex: &str,
        _scopes: &[String],
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, CliError> {
        Err(CliError::usage(
            "support-inbox authorize-reader is not supported by this client",
        ))
    }
    /// Revokes a support-inbox reader.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn revoke_support_reader(
        &self,
        _reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, CliError> {
        Err(CliError::usage(
            "support-inbox revoke-reader is not supported by this client",
        ))
    }
    /// Lists workloads.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn list_workloads(&self) -> Result<ListWorkloadsResponse, CliError>;
    /// Performs a workload action.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<OperationHandle, CliError>;
    /// Fetches an operation.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, CliError>;
    /// Triggers emergency stop.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, CliError>;
    /// Returns a bounded log tail.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, CliError>;
    /// Runs doctor inspection or repair.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn doctor(&self, repair: bool) -> Result<DoctorResponse, CliError>;
    /// Fetches push events after a sequence.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, CliError>;
    /// Exchanges CRDT sync data for a sync folder.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "CLI client mirrors request fields for sync exchange"
    )]
    fn sync_folder_exchange(
        &self,
        folder_id: &str,
        action: &str,
        document_id: &str,
        index: u32,
        text: &str,
        state_vector_hex: &str,
        delta_hex: &str,
        idempotency_key: &str,
    ) -> Result<SyncFolderExchangeResponse, CliError>;
    /// Reads bounded content for a persisted share link.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn read_share_link(&self, id: &str, max_bytes: u64) -> Result<ReadShareLinkResponse, CliError>;
    /// Installs and starts a signed plugin from host-local files.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
        idempotency_key: &str,
    ) -> Result<InstallPluginResponse, CliError>;
    /// Returns persisted DNS blocklist policy and live stub status.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, CliError>;
    /// Validates and persists DNS blocklist/allowlist policy.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        idempotency_key: &str,
    ) -> Result<UpdateDnsBlocklistResponse, CliError>;
    /// Returns the persisted local workspace snapshot.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn get_workspace(&self) -> Result<GetWorkspaceResponse, CliError>;
    /// Mutates a local contact preference record.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        idempotency_key: &str,
    ) -> Result<MutateContactResponse, CliError>;
    /// Saves or replaces a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        idempotency_key: &str,
    ) -> Result<SaveProfileResponse, CliError>;
    /// Deletes a local connection profile.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn delete_profile(
        &self,
        name: &str,
        idempotency_key: &str,
    ) -> Result<DeleteProfileResponse, CliError>;
    /// Persists connectivity pause intent.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<SetConnectivityPausedResponse, CliError>;
    /// Mutates local share-link and sync-folder metadata.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "CLI client mirrors request fields for workspace extras"
    )]
    fn mutate_workspace_extras(
        &self,
        action: &str,
        id: &str,
        kind: &str,
        target: &str,
        label: &str,
        name: &str,
        conflict_policy: &str,
        expires_at_ms: u64,
        resolution: &str,
        idempotency_key: &str,
    ) -> Result<MutateWorkspaceExtrasResponse, CliError>;
    /// Lists pending capability delegations.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn list_delegations(&self) -> Result<ListDelegationsResponse, CliError>;
    /// Revokes one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, CliError>;
    /// Runs the leak test.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn leak_test(&self) -> Result<LeakTestResponse, CliError>;
    /// Sends one cross-envelope message.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn send_message(
        &self,
        _destination: &str,
        _body: &str,
        _expires_in_secs: u64,
    ) -> Result<SendMessageResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "send-message is not supported by this client",
        ))
    }
    /// Lists messages and store-and-forward status.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn list_messages(&self) -> Result<ListMessagesResponse, CliError> {
        Ok(ListMessagesResponse::default())
    }
    /// Marks inbound messages as read.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn mark_messages_read(
        &self,
        _message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, CliError> {
        Ok(MarkMessagesReadResponse { marked: 0 })
    }
    /// Drains queued outbound messages into transport frames.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn transmit_messages(
        &self,
        _now_ms: u64,
        _max_frames: u32,
    ) -> Result<TransmitMessagesResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "message transmission is not supported by this client",
        ))
    }
    /// Ingests inbound transport frames for reassembly/delivery/relay.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn ingest_message_frames(
        &self,
        _frames: &[MessageFrame],
        _now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "message ingestion is not supported by this client",
        ))
    }
    /// Enqueues one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn enqueue_delegation(
        &self,
        _record: &net_api::DelegationRecord,
    ) -> Result<net_api::EnqueueDelegationResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "enqueue-delegation is not supported by this client",
        ))
    }
    /// Shares a reviewed support bundle with a signed invite.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn share_support_bundle(
        &self,
        _invite_message_hex: &str,
        _recipient_kem_public_key_hex: &str,
        _plaintext: &[u8],
        _package_expires_at_ms: u64,
        _grant_expires_at_ms: u64,
        _now_ms: u64,
    ) -> Result<SupportShareInfo, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "support-inbox share is not supported by this client",
        ))
    }
    /// Submits a signed support transport message to the local inbox.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn submit_support_submission(
        &self,
        _message_hex: &str,
        _now_ms: u64,
    ) -> Result<SupportSubmissionInfo, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "support-inbox submit is not supported by this client",
        ))
    }
    /// Starts a constrained resource transfer.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn start_resource_transfer(
        &self,
        _destination_hex: &str,
        _content: &[u8],
    ) -> Result<StartResourceTransferResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "resource-transfer is not supported by this client",
        ))
    }
    /// Invokes one named daemon workflow operation.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn workflow_call(
        &self,
        _operation: &str,
        _args_json: &str,
        _payload: &[u8],
        _idempotency_key: &str,
    ) -> Result<WorkflowCallResponse, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "workflow is not supported by this client",
        ))
    }
    /// Begins a fast-path rendezvous exchange.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn begin_fast_path_rendezvous(
        &self,
        _session_id_hex: &str,
        _local_candidates: &[String],
        _relay: &str,
    ) -> Result<FastPathRendezvousInfo, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "fastpath-rendezvous begin is not supported by this client",
        ))
    }
    /// Applies a peer fast-path rendezvous message.
    ///
    /// # Errors
    ///
    /// Returns transport or API errors.
    fn apply_fast_path_rendezvous(
        &self,
        _session_id_hex: &str,
        _peer_message_hex: &str,
        _confirm_candidate: &str,
        _local_bind: &str,
        _probe_timeout_ms: u64,
    ) -> Result<FastPathRendezvousInfo, CliError> {
        Err(CliError::new(
            CliErrorKind::Internal,
            "fastpath-rendezvous apply is not supported by this client",
        ))
    }
}

/// Local socket / Named Pipe implementation of [`DaemonClient`].
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct LocalApiClient {
    /// Local endpoint bound by `netd`.
    endpoint: LocalEndpoint,
    /// Per-launch credentials loaded from the session file.
    credentials: SessionCredentials,
}

impl LocalApiClient {
    /// Creates a local API client.
    #[must_use]
    pub const fn new(endpoint: LocalEndpoint, credentials: SessionCredentials) -> Self {
        Self {
            endpoint,
            credentials,
        }
    }

    /// Returns the local endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        &self.endpoint
    }

    /// Executes one local call, enforcing peer credentials and token auth.
    fn call<T: serde::de::DeserializeOwned>(&self, call: LocalCall) -> Result<T, CliError> {
        let mut connection = LocalConnection::connect(&self.endpoint).map_err(|error| {
            CliError::new(
                CliErrorKind::Connection,
                alloc::format!("cannot connect to local daemon: {error}"),
            )
        })?;
        let peer = connection.peer_credentials().map_err(|error| {
            CliError::new(
                CliErrorKind::PeerAuthentication,
                alloc::format!("cannot read daemon peer credentials: {error}"),
            )
        })?;
        let validator = PeerValidator::current_user().map_err(|error| {
            CliError::new(
                CliErrorKind::PeerAuthentication,
                alloc::format!("cannot determine local user: {error}"),
            )
        })?;
        validator.validate(&peer).map_err(|error| {
            CliError::new(
                CliErrorKind::PeerAuthentication,
                alloc::format!("local daemon peer rejected: {error}"),
            )
        })?;
        let request = LocalRequest::new(self.credentials.bearer_token(), call);
        connection.write_json_line(&request).map_err(|error| {
            CliError::new(
                CliErrorKind::Connection,
                alloc::format!("failed to send local request: {error}"),
            )
        })?;
        let response: LocalResponse = connection.read_json_line().map_err(|error| {
            CliError::new(
                CliErrorKind::Connection,
                alloc::format!("failed to read local response: {error}"),
            )
        })?;
        if !response.ok {
            return Err(CliError::from_api_message(response.error.unwrap_or_else(
                || String::from("daemon returned an unspecified error"),
            )));
        }
        serde_json::from_str(&response.result_json).map_err(|error| {
            CliError::new(
                CliErrorKind::Internal,
                alloc::format!("invalid JSON payload from daemon: {error}"),
            )
        })
    }

    /// Returns the read-only chain for read RPCs.
    fn read_chain(&self) -> Vec<u8> {
        self.credentials.read_only_chain().to_vec()
    }

    /// Returns the admin chain for mutating/planning RPCs.
    fn admin_chain(&self) -> Vec<u8> {
        self.credentials.admin_chain().to_vec()
    }
}

impl DaemonClient for LocalApiClient {
    fn get_node_status(&self) -> Result<NodeStatus, CliError> {
        self.call(LocalCall::GetNodeStatus {
            session_chain: self.read_chain(),
        })
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, CliError> {
        self.call(LocalCall::ExplainConfig {
            session_chain: self.read_chain(),
        })
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, CliError> {
        self.call(LocalCall::PlanConfig {
            session_chain: self.admin_chain(),
            expected_generation,
            desired_toml: String::from(desired_toml),
        })
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, CliError> {
        self.call(LocalCall::ApplyConfig {
            session_chain: self.admin_chain(),
            expected_generation,
            desired_toml: String::from(desired_toml),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, CliError> {
        self.call(LocalCall::PlanUpdate {
            session_chain: self.admin_chain(),
            signed_manifest_json: String::from(signed_manifest_json),
            manifest_url: String::from(manifest_url),
        })
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: Option<&str>,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, CliError> {
        self.call(LocalCall::ApplyUpdate {
            session_chain: self.admin_chain(),
            signed_manifest_json: String::from(signed_manifest_json),
            artifact: Vec::new(),
            artifact_path: String::from(artifact_path.unwrap_or("")),
            artifact_url: String::from(artifact_url),
            manifest_url: String::from(manifest_url),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, CliError> {
        self.call(LocalCall::GetDiagnostics {
            session_chain: self.read_chain(),
        })
    }

    fn grant_telemetry_consent(
        &self,
        private_export: bool,
        public_publish: bool,
        public_fields: &[String],
        expires_at_ms: u64,
        owner_step_up: bool,
        authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, CliError> {
        self.call(LocalCall::GrantTelemetryConsent {
            session_chain: self.admin_chain(),
            private_export,
            public_publish,
            public_fields: public_fields.to_vec(),
            expires_at_ms,
            owner_step_up,
            authorization_expires_at_ms,
        })
    }

    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, CliError> {
        self.call(LocalCall::RevokeTelemetryConsent {
            session_chain: self.admin_chain(),
        })
    }

    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, CliError> {
        self.call(LocalCall::PrepareSupportBundle {
            session_chain: self.admin_chain(),
        })
    }

    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, CliError> {
        self.call(LocalCall::WriteSupportBundle {
            session_chain: self.admin_chain(),
            reviewer: String::from(reviewer),
            expected_digest_hex: String::from(expected_digest_hex),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn list_support_bundles(
        &self,
        reader_hex: &str,
    ) -> Result<ListSupportBundlesResponse, CliError> {
        self.call(LocalCall::ListSupportBundles {
            session_chain: self.read_chain(),
            reader_hex: String::from(reader_hex),
        })
    }

    fn read_support_bundle_as_agent(
        &self,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, CliError> {
        self.call(LocalCall::ReadSupportBundleAsAgent {
            session_chain: self.admin_chain(),
            reader_hex: String::from(reader_hex),
            bundle_id_hex: String::from(bundle_id_hex),
        })
    }

    fn create_support_invite(
        &self,
        recipient_hex: &str,
        verification_code: u32,
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, CliError> {
        self.call(LocalCall::CreateSupportInvite {
            session_chain: self.admin_chain(),
            recipient_hex: String::from(recipient_hex),
            verification_code,
            ttl_seconds,
        })
    }

    fn authorize_support_reader(
        &self,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, CliError> {
        self.call(LocalCall::AuthorizeSupportReader {
            session_chain: self.admin_chain(),
            reader_hex: String::from(reader_hex),
            scopes: scopes.to_vec(),
            ttl_seconds,
        })
    }

    fn revoke_support_reader(
        &self,
        reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, CliError> {
        self.call(LocalCall::RevokeSupportReader {
            session_chain: self.admin_chain(),
            reader_hex: String::from(reader_hex),
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, CliError> {
        self.call(LocalCall::ListWorkloads {
            session_chain: self.read_chain(),
        })
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<OperationHandle, CliError> {
        self.call(LocalCall::WorkloadAction {
            session_chain: self.admin_chain(),
            workload_id: String::from(workload_id),
            action: String::from(action),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, CliError> {
        let response: net_api::GetOperationResponse = self.call(LocalCall::GetOperation {
            session_chain: self.read_chain(),
            operation_id: String::from(operation_id),
        })?;
        response.operation.ok_or_else(|| {
            CliError::new(
                CliErrorKind::Api,
                alloc::format!("operation not found: {operation_id}"),
            )
        })
    }

    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, CliError> {
        self.call(LocalCall::EmergencyStop {
            session_chain: self.admin_chain(),
            reason: String::from(reason),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, CliError> {
        self.call(LocalCall::LogTail {
            session_chain: self.read_chain(),
            max_lines,
        })
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, CliError> {
        let chain = if repair {
            self.admin_chain()
        } else {
            self.read_chain()
        };
        self.call(LocalCall::Doctor {
            session_chain: chain,
            repair,
        })
    }

    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, CliError> {
        self.call(LocalCall::Subscribe {
            session_chain: self.read_chain(),
            after_sequence,
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "CLI client mirrors request fields for sync exchange"
    )]
    fn sync_folder_exchange(
        &self,
        folder_id: &str,
        action: &str,
        document_id: &str,
        index: u32,
        text: &str,
        state_vector_hex: &str,
        delta_hex: &str,
        idempotency_key: &str,
    ) -> Result<SyncFolderExchangeResponse, CliError> {
        self.call(LocalCall::SyncFolderExchange {
            session_chain: self.admin_chain(),
            folder_id: String::from(folder_id),
            action: String::from(action),
            document_id: String::from(document_id),
            index,
            text: String::from(text),
            state_vector_hex: String::from(state_vector_hex),
            delta_hex: String::from(delta_hex),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn read_share_link(&self, id: &str, max_bytes: u64) -> Result<ReadShareLinkResponse, CliError> {
        self.call(LocalCall::ReadShareLink {
            session_chain: self.read_chain(),
            id: String::from(id),
            max_bytes,
        })
    }

    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
        idempotency_key: &str,
    ) -> Result<InstallPluginResponse, CliError> {
        self.call(LocalCall::InstallPlugin {
            session_chain: self.admin_chain(),
            manifest_path: String::from(manifest_path),
            wasm_path: String::from(wasm_path),
            token_chain_hex: token_chain_hex.to_vec(),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, CliError> {
        self.call(LocalCall::GetDnsPolicy {
            session_chain: self.read_chain(),
        })
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        idempotency_key: &str,
    ) -> Result<UpdateDnsBlocklistResponse, CliError> {
        self.call(LocalCall::UpdateDnsBlocklist {
            session_chain: self.admin_chain(),
            blocklist_text: String::from(blocklist_text),
            allowlist_text: String::from(allowlist_text),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn get_workspace(&self) -> Result<GetWorkspaceResponse, CliError> {
        self.call(LocalCall::GetWorkspace {
            session_chain: self.read_chain(),
        })
    }
    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        idempotency_key: &str,
    ) -> Result<MutateContactResponse, CliError> {
        self.call(LocalCall::MutateContact {
            session_chain: self.admin_chain(),
            action: String::from(action),
            peer: String::from(peer),
            petname: String::from(petname),
            claimed_name: String::from(claimed_name),
            endpoint: String::from(endpoint),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        idempotency_key: &str,
    ) -> Result<SaveProfileResponse, CliError> {
        self.call(LocalCall::SaveProfile {
            session_chain: self.admin_chain(),
            name: String::from(name),
            description: String::from(description),
            toml: String::from(toml),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn delete_profile(
        &self,
        name: &str,
        idempotency_key: &str,
    ) -> Result<DeleteProfileResponse, CliError> {
        self.call(LocalCall::DeleteProfile {
            session_chain: self.admin_chain(),
            name: String::from(name),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<SetConnectivityPausedResponse, CliError> {
        self.call(LocalCall::SetConnectivityPaused {
            session_chain: self.admin_chain(),
            paused,
            reason: String::from(reason),
            idempotency_key: String::from(idempotency_key),
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "CLI client mirrors request fields for workspace extras"
    )]
    fn mutate_workspace_extras(
        &self,
        action: &str,
        id: &str,
        kind: &str,
        target: &str,
        label: &str,
        name: &str,
        conflict_policy: &str,
        expires_at_ms: u64,
        resolution: &str,
        idempotency_key: &str,
    ) -> Result<MutateWorkspaceExtrasResponse, CliError> {
        self.call(LocalCall::MutateWorkspaceExtras {
            session_chain: self.admin_chain(),
            action: String::from(action),
            id: String::from(id),
            kind: String::from(kind),
            target: String::from(target),
            label: String::from(label),
            name: String::from(name),
            conflict_policy: String::from(conflict_policy),
            expires_at_ms,
            resolution: String::from(resolution),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn list_delegations(&self) -> Result<ListDelegationsResponse, CliError> {
        self.call(LocalCall::ListDelegations {
            session_chain: self.read_chain(),
        })
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, CliError> {
        self.call(LocalCall::RevokeDelegation {
            session_chain: self.admin_chain(),
            delegation_id: String::from(delegation_id),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn leak_test(&self) -> Result<LeakTestResponse, CliError> {
        self.call(LocalCall::LeakTest {
            session_chain: self.read_chain(),
        })
    }

    fn send_message(
        &self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
    ) -> Result<SendMessageResponse, CliError> {
        self.call(LocalCall::SendMessage {
            session_chain: self.admin_chain(),
            destination: String::from(destination),
            body: String::from(body),
            expires_in_secs,
        })
    }

    fn list_messages(&self) -> Result<ListMessagesResponse, CliError> {
        self.call(LocalCall::ListMessages {
            session_chain: self.read_chain(),
        })
    }

    fn mark_messages_read(
        &self,
        message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, CliError> {
        self.call(LocalCall::MarkMessagesRead {
            session_chain: self.read_chain(),
            message_ids: message_ids.to_vec(),
        })
    }

    fn transmit_messages(
        &self,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<TransmitMessagesResponse, CliError> {
        self.call(LocalCall::TransmitMessages {
            session_chain: self.admin_chain(),
            now_ms,
            max_frames,
        })
    }

    fn ingest_message_frames(
        &self,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, CliError> {
        self.call(LocalCall::IngestMessageFrames {
            session_chain: self.admin_chain(),
            frames: frames.to_vec(),
            now_ms,
        })
    }

    fn enqueue_delegation(
        &self,
        record: &net_api::DelegationRecord,
    ) -> Result<net_api::EnqueueDelegationResponse, CliError> {
        self.call(LocalCall::EnqueueDelegation {
            session_chain: self.admin_chain(),
            delegation: record.clone(),
        })
    }

    fn share_support_bundle(
        &self,
        invite_message_hex: &str,
        recipient_kem_public_key_hex: &str,
        plaintext: &[u8],
        package_expires_at_ms: u64,
        grant_expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<SupportShareInfo, CliError> {
        self.call(LocalCall::ShareSupportBundle {
            session_chain: self.admin_chain(),
            invite_message_hex: String::from(invite_message_hex),
            recipient_kem_public_key_hex: String::from(recipient_kem_public_key_hex),
            plaintext: plaintext.to_vec(),
            package_expires_at_ms,
            grant_expires_at_ms,
            now_ms,
        })
    }

    fn submit_support_submission(
        &self,
        message_hex: &str,
        now_ms: u64,
    ) -> Result<SupportSubmissionInfo, CliError> {
        self.call(LocalCall::SubmitSupportSubmission {
            session_chain: self.admin_chain(),
            message_hex: String::from(message_hex),
            now_ms,
        })
    }

    fn start_resource_transfer(
        &self,
        destination_hex: &str,
        content: &[u8],
    ) -> Result<StartResourceTransferResponse, CliError> {
        self.call(LocalCall::StartResourceTransfer {
            session_chain: self.admin_chain(),
            destination_hex: String::from(destination_hex),
            content: content.to_vec(),
        })
    }

    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
        idempotency_key: &str,
    ) -> Result<WorkflowCallResponse, CliError> {
        let chain = if workflow_operation_is_read_only(operation) {
            self.read_chain()
        } else {
            self.admin_chain()
        };
        self.call(LocalCall::WorkflowCall {
            session_chain: chain,
            operation: String::from(operation),
            args_json: String::from(args_json),
            payload: payload.to_vec(),
            idempotency_key: String::from(idempotency_key),
        })
    }

    fn begin_fast_path_rendezvous(
        &self,
        session_id_hex: &str,
        local_candidates: &[String],
        relay: &str,
    ) -> Result<FastPathRendezvousInfo, CliError> {
        self.call(LocalCall::BeginFastPathRendezvous {
            session_chain: self.admin_chain(),
            session_id_hex: String::from(session_id_hex),
            local_candidates: local_candidates.to_vec(),
            relay: String::from(relay),
        })
    }

    fn apply_fast_path_rendezvous(
        &self,
        session_id_hex: &str,
        peer_message_hex: &str,
        confirm_candidate: &str,
        local_bind: &str,
        probe_timeout_ms: u64,
    ) -> Result<FastPathRendezvousInfo, CliError> {
        self.call(LocalCall::ApplyFastPathRendezvous {
            session_chain: self.admin_chain(),
            session_id_hex: String::from(session_id_hex),
            peer_message_hex: String::from(peer_message_hex),
            confirm_candidate: String::from(confirm_candidate),
            local_bind: String::from(local_bind),
            probe_timeout_ms,
        })
    }
}
