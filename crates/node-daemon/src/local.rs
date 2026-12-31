// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! JSON binding between the platform local IPC primitives and `net-api` via
//! the daemon's per-launch bearer token and admin session authority.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::pin::Pin;
use core::task::{Context, Poll};
use std::sync::{Mutex, mpsc};
use std::thread;

use net_api::{
    ApiEvent, ApiStateSource, ApplyConfigRequest, ApplyFastPathRendezvousRequest,
    ApplyUpdateRequest, AuthorizeSupportReaderRequest, BeginFastPathRendezvousRequest,
    CreateSupportInviteRequest, DeleteProfileRequest, DoctorRequest, EmergencyStopRequest,
    EnqueueDelegationRequest, EventStream, ExplainConfigRequest, GetDiagnosticsRequest,
    GetDnsPolicyRequest, GetNodeStatusRequest, GetOperationRequest, GetWorkspaceRequest,
    GrantTelemetryConsentRequest, IngestMessageFramesRequest, InstallPluginRequest,
    LeakTestRequest, ListDelegationsRequest, ListMessagesRequest, ListSupportBundlesRequest,
    ListWorkloadsRequest, LogTailRequest, MarkMessagesReadRequest, MutateContactRequest,
    MutateWorkspaceExtrasRequest, NodeApi, OperationHandle, PlanConfigRequest, PlanUpdateRequest,
    PrepareSupportBundleRequest, ReadShareLinkRequest, ReadSupportBundleAsAgentRequest,
    RevokeDelegationRequest, RevokeSupportReaderRequest, RevokeTelemetryConsentRequest,
    SaveProfileRequest, SendMessageRequest, SetConnectivityPausedRequest,
    ShareSupportBundleRequest, StartResourceTransferRequest, SubmitSupportSubmissionRequest,
    SubscribeRequest, SyncFolderExchangeRequest, TransmitMessagesRequest,
    UpdateDnsBlocklistRequest, WorkflowCallRequest, WorkloadActionRequest,
    WriteSupportBundleRequest, to_json,
};
use tokio_stream::Stream;

use crate::error::DaemonError;
use crate::local_auth::SessionToken;

pub use net_api::{LocalCall, LocalRequest, LocalResponse};
pub use net_local_ipc::{
    LOCAL_IPC_TIMEOUT, LocalConnection, LocalEndpoint, LocalListener, MAX_LOCAL_LINE_BYTES,
};

/// Local IPC listener service validating peer credentials and bearer tokens.
pub struct LocalServer<S: ApiStateSource + 'static> {
    /// Bound platform listener.
    listener: LocalListener,
    /// Expected peer credentials.
    validator: net_local_ipc::PeerValidator,
    /// Per-launch bearer token.
    token: SessionToken,
    /// Shared API implementation.
    api: Arc<NodeApi<S>>,
    /// Coordinated process shutdown signal, when serving a foreground daemon.
    shutdown: Option<Arc<crate::web::ShutdownController>>,
}

impl<S: ApiStateSource + 'static> fmt::Debug for LocalServer<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalServer")
            .field("endpoint", &self.listener.endpoint())
            .finish_non_exhaustive()
    }
}

impl<S: ApiStateSource + 'static> LocalServer<S> {
    /// Binds a local server over an existing API.
    ///
    /// # Errors
    ///
    /// Returns local bind errors.
    pub fn bind(
        endpoint: LocalEndpoint,
        validator: net_local_ipc::PeerValidator,
        token: SessionToken,
        api: Arc<NodeApi<S>>,
    ) -> Result<Self, DaemonError> {
        let listener = LocalListener::bind(endpoint)?;
        Ok(Self {
            listener,
            validator,
            token,
            api,
            shutdown: None,
        })
    }

    /// Attaches the coordinated process shutdown signal so a shutdown response
    /// is acknowledged once written to the socket.
    #[must_use]
    pub fn with_shutdown(mut self, shutdown: Arc<crate::web::ShutdownController>) -> Self {
        self.shutdown = Some(shutdown);
        self
    }

    /// Returns the bound endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        self.listener.endpoint()
    }

    /// Accepts and handles one connection, returning its outcome.
    ///
    /// # Errors
    ///
    /// Returns peer validation or I/O errors (an error response is still sent
    /// where possible).
    pub fn accept_one(&self) -> Result<(), DaemonError> {
        let connection = self.listener.accept()?;
        self.handle_connection(connection)
    }

    /// Serves local clients until an accept error occurs using bounded
    /// concurrent worker threads.
    ///
    /// # Errors
    ///
    /// Returns local IPC errors.
    pub fn serve_forever(&self) -> Result<(), DaemonError> {
        const WORKERS: usize = 4;
        const QUEUE: usize = 64;
        thread::scope(|scope| {
            let (sender, receiver) = mpsc::sync_channel::<LocalConnection>(QUEUE);
            let shared_receiver = Arc::new(Mutex::new(receiver));
            for index in 0..WORKERS {
                let worker_receiver = Arc::clone(&shared_receiver);
                thread::Builder::new()
                    .name(alloc::format!("ql-local-conn-{index}"))
                    .spawn_scoped(scope, move || {
                        loop {
                            let connection = {
                                let Ok(guard) = worker_receiver.lock() else {
                                    break;
                                };
                                match guard.recv() {
                                    Ok(connection) => connection,
                                    Err(_) => break,
                                }
                            };
                            let _outcome = self.handle_connection(connection);
                        }
                    })
                    .map_err(|error| {
                        DaemonError::Operation(alloc::format!(
                            "local IPC worker spawn failed: {error}"
                        ))
                    })?;
            }
            let result = loop {
                match self.listener.accept() {
                    Ok(connection) => {
                        if sender.send(connection).is_err() {
                            break Ok(());
                        }
                    }
                    Err(error) => break Err(DaemonError::from(error)),
                }
            };
            drop(sender);
            result
        })
    }

    /// Validates and dispatches one local connection.
    fn handle_connection(&self, mut connection: LocalConnection) -> Result<(), DaemonError> {
        connection.set_io_timeouts(LOCAL_IPC_TIMEOUT)?;
        let peer_check = connection
            .peer_credentials()
            .and_then(|credentials| self.validator.validate(&credentials));
        if let Err(ipc_error) = peer_check {
            let error = DaemonError::from(ipc_error);
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let request: LocalRequest = match connection.read_json_line() {
            Ok(request) => request,
            Err(ipc_error) => {
                let error = DaemonError::from(ipc_error);
                let response = LocalResponse::failure(error.to_string());
                drop(connection.write_json_line(&response));
                return Err(error);
            }
        };
        if let Err(error) = self.token.validate(&request.bearer_token) {
            let response = LocalResponse::failure(error.to_string());
            drop(connection.write_json_line(&response));
            return Err(error);
        }
        let response = dispatch_call(&self.api, request.call);
        connection.write_json_line(&response)?;
        if self
            .shutdown
            .as_ref()
            .is_some_and(|shutdown| shutdown.is_requested())
            && let Some(shutdown) = &self.shutdown
        {
            shutdown.mark_response_flushed();
        }
        Ok(())
    }
}

/// Dispatches a validated local call to the management API.
#[allow(
    clippy::too_many_lines,
    reason = "local dispatch enumerates every net-api method"
)]
fn dispatch_call<S: ApiStateSource>(api: &NodeApi<S>, call: LocalCall) -> LocalResponse {
    let outcome: Result<String, String> = match call {
        LocalCall::GetNodeStatus { session_chain } => api
            .get_node_status(GetNodeStatusRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|status| to_json(&status).map_err(|error| error.to_string())),
        LocalCall::PlanConfig {
            session_chain,
            expected_generation,
            desired_toml,
        } => api
            .plan_config(PlanConfigRequest {
                session_chain,
                expected_generation,
                desired_toml,
            })
            .map_err(|error| error.to_string())
            .and_then(|plan| to_json(&plan).map_err(|error| error.to_string())),
        LocalCall::ApplyConfig {
            session_chain,
            expected_generation,
            desired_toml,
            idempotency_key,
        } => api
            .apply_config(ApplyConfigRequest {
                session_chain,
                expected_generation,
                desired_toml,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ListWorkloads { session_chain } => api
            .list_workloads(ListWorkloadsRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|workloads| to_json(&workloads).map_err(|error| error.to_string())),
        LocalCall::WorkloadAction {
            session_chain,
            workload_id,
            action,
            idempotency_key,
        } => {
            api.workload_action(WorkloadActionRequest {
                session_chain,
                workload_id,
                action,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|handle: OperationHandle| to_json(&handle).map_err(|error| error.to_string()))
        }
        LocalCall::GetOperation {
            session_chain,
            operation_id,
        } => api
            .get_operation(GetOperationRequest {
                session_chain,
                operation_id,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ExplainConfig { session_chain } => api
            .explain_config(ExplainConfigRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::Doctor {
            session_chain,
            repair,
        } => api
            .doctor(DoctorRequest {
                session_chain,
                repair,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::Subscribe {
            session_chain,
            after_sequence,
        } => api
            .subscribe(SubscribeRequest {
                session_chain,
                after_sequence,
            })
            .map_err(|error| error.to_string())
            .and_then(|stream| {
                collect_events(stream)
                    .and_then(|events| to_json(&events).map_err(|error| error.to_string()))
            }),
        LocalCall::EmergencyStop {
            session_chain,
            reason,
            idempotency_key,
        } => api
            .emergency_stop(EmergencyStopRequest {
                session_chain,
                reason,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::LogTail {
            session_chain,
            max_lines,
        } => api
            .log_tail(LogTailRequest {
                session_chain,
                max_lines,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::PlanUpdate {
            session_chain,
            signed_manifest_json,
            manifest_url,
        } => api
            .plan_update(PlanUpdateRequest {
                session_chain,
                signed_manifest_json,
                manifest_url,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ApplyUpdate {
            session_chain,
            signed_manifest_json,
            artifact,
            artifact_path,
            artifact_url,
            manifest_url,
            idempotency_key,
        } => api
            .apply_update(ApplyUpdateRequest {
                session_chain,
                signed_manifest_json,
                artifact,
                artifact_path,
                idempotency_key,
                manifest_url,
                artifact_url,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::GetDiagnostics { session_chain } => api
            .get_diagnostics(GetDiagnosticsRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::GrantTelemetryConsent {
            session_chain,
            private_export,
            public_publish,
            public_fields,
            expires_at_ms,
            owner_step_up,
            authorization_expires_at_ms,
        } => api
            .grant_telemetry_consent(GrantTelemetryConsentRequest {
                session_chain,
                private_export,
                public_publish,
                public_fields,
                expires_at_ms,
                owner_step_up,
                authorization_expires_at_ms,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::RevokeTelemetryConsent { session_chain } => api
            .revoke_telemetry_consent(RevokeTelemetryConsentRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::PrepareSupportBundle { session_chain } => api
            .prepare_support_bundle(PrepareSupportBundleRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::WriteSupportBundle {
            session_chain,
            reviewer,
            expected_digest_hex,
            idempotency_key,
        } => api
            .write_support_bundle(WriteSupportBundleRequest {
                session_chain,
                reviewer,
                expected_digest_hex,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::CreateSupportInvite {
            session_chain,
            recipient_hex,
            verification_code,
            ttl_seconds,
        } => api
            .create_support_invite(CreateSupportInviteRequest {
                session_chain,
                recipient_hex,
                verification_code,
                ttl_seconds,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::AuthorizeSupportReader {
            session_chain,
            reader_hex,
            scopes,
            ttl_seconds,
        } => api
            .authorize_support_reader(AuthorizeSupportReaderRequest {
                session_chain,
                reader_hex,
                scopes,
                ttl_seconds,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::RevokeSupportReader {
            session_chain,
            reader_hex,
        } => api
            .revoke_support_reader(RevokeSupportReaderRequest {
                session_chain,
                reader_hex,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ListSupportBundles {
            session_chain,
            reader_hex,
        } => api
            .list_support_bundles(ListSupportBundlesRequest {
                session_chain,
                reader_hex,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ReadSupportBundleAsAgent {
            session_chain,
            reader_hex,
            bundle_id_hex,
        } => api
            .read_support_bundle_as_agent(ReadSupportBundleAsAgentRequest {
                session_chain,
                reader_hex,
                bundle_id_hex,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::MutateContact {
            session_chain,
            action,
            peer,
            petname,
            claimed_name,
            endpoint,
            idempotency_key,
        } => api
            .mutate_contact(MutateContactRequest {
                session_chain,
                action,
                peer,
                petname,
                claimed_name,
                idempotency_key,
                endpoint,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::SaveProfile {
            session_chain,
            name,
            description,
            toml,
            idempotency_key,
        } => api
            .save_profile(SaveProfileRequest {
                session_chain,
                name,
                description,
                toml,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::DeleteProfile {
            session_chain,
            name,
            idempotency_key,
        } => api
            .delete_profile(DeleteProfileRequest {
                session_chain,
                name,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::SetConnectivityPaused {
            session_chain,
            paused,
            reason,
            idempotency_key,
        } => api
            .set_connectivity_paused(SetConnectivityPausedRequest {
                session_chain,
                paused,
                reason,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::SyncFolderExchange {
            session_chain,
            folder_id,
            action,
            document_id,
            index,
            text,
            state_vector_hex,
            delta_hex,
            idempotency_key,
        } => api
            .sync_folder_exchange(SyncFolderExchangeRequest {
                session_chain,
                folder_id,
                action,
                document_id,
                index,
                text,
                state_vector_hex,
                delta_hex,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ReadShareLink {
            session_chain,
            id,
            max_bytes,
        } => api
            .read_share_link(ReadShareLinkRequest {
                session_chain,
                id,
                max_bytes,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::InstallPlugin {
            session_chain,
            manifest_path,
            wasm_path,
            token_chain_hex,
            idempotency_key,
        } => api
            .install_plugin(InstallPluginRequest {
                session_chain,
                manifest_path,
                wasm_path,
                token_chain_hex,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::GetDnsPolicy { session_chain } => api
            .get_dns_policy(GetDnsPolicyRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::UpdateDnsBlocklist {
            session_chain,
            blocklist_text,
            allowlist_text,
            idempotency_key,
        } => api
            .update_dns_blocklist(UpdateDnsBlocklistRequest {
                session_chain,
                blocklist_text,
                allowlist_text,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::MutateWorkspaceExtras {
            session_chain,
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
        } => api
            .mutate_workspace_extras(MutateWorkspaceExtrasRequest {
                session_chain,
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
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::GetWorkspace { session_chain } => api
            .get_workspace(GetWorkspaceRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ListDelegations { session_chain } => api
            .list_delegations(ListDelegationsRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::RevokeDelegation {
            session_chain,
            delegation_id,
            idempotency_key,
        } => api
            .revoke_delegation(RevokeDelegationRequest {
                session_chain,
                delegation_id,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::LeakTest { session_chain } => api
            .leak_test(LeakTestRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::SendMessage {
            session_chain,
            destination,
            body,
            expires_in_secs,
        } => api
            .send_message(SendMessageRequest {
                session_chain,
                destination,
                body,
                expires_in_secs,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ListMessages { session_chain } => api
            .list_messages(ListMessagesRequest { session_chain })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::MarkMessagesRead {
            session_chain,
            message_ids,
        } => api
            .mark_messages_read(MarkMessagesReadRequest {
                session_chain,
                message_ids,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::TransmitMessages {
            session_chain,
            now_ms,
            max_frames,
        } => api
            .transmit_messages(TransmitMessagesRequest {
                session_chain,
                now_ms,
                max_frames,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::IngestMessageFrames {
            session_chain,
            frames,
            now_ms,
        } => api
            .ingest_message_frames(IngestMessageFramesRequest {
                session_chain,
                frames,
                now_ms,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::EnqueueDelegation {
            session_chain,
            delegation,
        } => api
            .enqueue_delegation(EnqueueDelegationRequest {
                session_chain,
                delegation: Some(delegation),
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ShareSupportBundle {
            session_chain,
            invite_message_hex,
            recipient_kem_public_key_hex,
            plaintext,
            package_expires_at_ms,
            grant_expires_at_ms,
            now_ms,
        } => api
            .share_support_bundle(ShareSupportBundleRequest {
                session_chain,
                invite_message_hex,
                recipient_kem_public_key_hex,
                plaintext,
                package_expires_at_ms,
                grant_expires_at_ms,
                now_ms,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::SubmitSupportSubmission {
            session_chain,
            message_hex,
            now_ms,
        } => api
            .submit_support_submission(SubmitSupportSubmissionRequest {
                session_chain,
                message_hex,
                now_ms,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::StartResourceTransfer {
            session_chain,
            destination_hex,
            content,
        } => api
            .start_resource_transfer(StartResourceTransferRequest {
                session_chain,
                destination_hex,
                content,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::WorkflowCall {
            session_chain,
            operation,
            args_json,
            payload,
            idempotency_key,
        } => api
            .workflow_call(WorkflowCallRequest {
                session_chain,
                operation,
                args_json,
                payload,
                idempotency_key,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::BeginFastPathRendezvous {
            session_chain,
            session_id_hex,
            local_candidates,
            relay,
        } => api
            .begin_fast_path_rendezvous(BeginFastPathRendezvousRequest {
                session_chain,
                session_id_hex,
                local_candidates,
                relay,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        LocalCall::ApplyFastPathRendezvous {
            session_chain,
            session_id_hex,
            peer_message_hex,
            confirm_candidate,
            local_bind,
            probe_timeout_ms,
        } => api
            .apply_fast_path_rendezvous(ApplyFastPathRendezvousRequest {
                session_chain,
                session_id_hex,
                peer_message_hex,
                confirm_candidate,
                local_bind,
                probe_timeout_ms,
            })
            .map_err(|error| error.to_string())
            .and_then(|response| to_json(&response).map_err(|error| error.to_string())),
        _ => Err(String::from("unsupported local RPC call")),
    };
    match outcome {
        Ok(result_json) => LocalResponse::success(result_json),
        Err(error) => LocalResponse::failure(error),
    }
}

/// Collects currently ready events from the push stream.
pub(crate) fn collect_events(stream: EventStream) -> Result<Vec<ApiEvent>, String> {
    let mut pinned = Box::pin(stream);
    let waker = core::task::Waker::noop();
    let mut context = Context::from_waker(waker);
    let mut events = Vec::new();
    while events.len() < 4_096 {
        match Pin::new(&mut pinned).poll_next(&mut context) {
            Poll::Ready(Some(Ok(event))) => events.push(event),
            Poll::Ready(Some(Err(status))) => return Err(status.message().to_string()),
            Poll::Ready(None) | Poll::Pending => break,
        }
    }
    Ok(events)
}

/// Local IPC client used by smoke tests and thin CLI clients.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalClient;

impl LocalClient {
    /// Sends one request to a local daemon endpoint and returns its response.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::LocalIpc`] for connect/read/write/parse failures.
    pub fn call(
        endpoint: &LocalEndpoint,
        request: &LocalRequest,
    ) -> Result<LocalResponse, DaemonError> {
        let mut connection = LocalConnection::connect(endpoint)?;
        let peer = connection.peer_credentials()?;
        let validator = crate::local_auth::PeerValidator::current_user()?;
        validator.validate(&peer)?;
        connection.write_json_line(request)?;
        let response = connection.read_json_line()?;
        Ok(response)
    }
}
