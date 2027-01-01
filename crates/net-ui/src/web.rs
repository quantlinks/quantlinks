// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Loopback web bridge for the shared frontend bundle: strict static asset
//! serving, authenticated JSON API dispatch, request parsing, and response
//! serialization with security headers.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::str;
use std::io::{Read, Write};
use std::net::TcpStream;

use alloc::sync::Arc;
use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigPlanResponse, DeleteProfileResponse,
    DiagnosticsSnapshot, DoctorResponse, EmergencyStopResponse, ExplainConfigResponse,
    GetDnsPolicyResponse, GetWorkspaceResponse, IngestMessageFramesResponse, InstallPluginResponse,
    LeakTestResponse, ListDelegationsResponse, ListMessagesResponse, ListSupportBundlesResponse,
    ListWorkloadsResponse, LogTailResponse, MarkMessagesReadResponse, MessageFrame,
    MutateContactResponse, MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle,
    ReadShareLinkResponse, RevokeDelegationResponse, SaveProfileResponse, SendMessageResponse,
    SetConnectivityPausedResponse, StartResourceTransferResponse, SupportAgentBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, TelemetryConsentInfo,
    TransmitMessagesResponse, UpdateDnsBlocklistResponse, UpdatePlanResponse, WorkflowCallResponse,
    WriteSupportBundleResponse,
};
use serde_json::{Value, json};

use crate::bundle::{find_asset, security_headers_static};

/// Maximum accepted HTTP request size, large enough for a hex-encoded
/// 16 MiB workflow payload plus its JSON arguments.
pub const MAX_HTTP_REQUEST_BYTES: usize = 36 * 1024 * 1024;

/// Parsed HTTP request.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// HTTP method.
    pub method: String,
    /// Request target including any query string.
    pub path: String,
    /// Lower-cased header map.
    pub headers: BTreeMap<String, String>,
    /// Request body bytes.
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// Creates a request from parsed parts.
    #[must_use]
    pub fn new(method: &str, path: &str, headers: BTreeMap<String, String>, body: Vec<u8>) -> Self {
        Self {
            method: String::from(method),
            path: String::from(path),
            headers,
            body,
        }
    }

    /// Returns a header value by case-insensitive name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return self
                .headers
                .get(&name.to_ascii_lowercase())
                .map(String::as_str);
        }
        self.headers.get(name).map(String::as_str)
    }
}

/// HTTP response ready to serialize on the loopback socket.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Response headers.
    pub headers: Vec<(String, String)>,
    /// Response body.
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Builds an empty response with a status code.
    #[must_use]
    pub const fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Builds a text response.
    #[must_use]
    pub fn text(status: u16, content_type: &str, body: &str) -> Self {
        let mut response = Self {
            status,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        };
        let _header = response.add_header("Content-Type", content_type);
        response
    }

    /// Builds a JSON response.
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Self {
        let body = serde_json::to_vec(value)
            .unwrap_or_else(|_error| b"{\"ok\":false}".as_slice().to_vec());
        Self::json_bytes(status, body)
    }

    fn json_bytes(status: u16, body: Vec<u8>) -> Self {
        let mut response = Self {
            status,
            headers: Vec::with_capacity(8),
            body,
        };
        let _header = response.add_header("Content-Type", "application/json; charset=utf-8");
        response
    }

    fn api_result(result: &Value) -> Self {
        let mut body = Vec::with_capacity(32);
        body.extend_from_slice(b"{\"ok\":true,\"result\":");
        match serde_json::to_vec(result) {
            Ok(encoded) => body.extend_from_slice(&encoded),
            Err(_error) => return Self::json_bytes(200, b"{\"ok\":false}".as_slice().to_vec()),
        }
        body.extend_from_slice(b"}");
        Self::json_bytes(200, body)
    }

    fn api_error(message: &str) -> Self {
        let mut body = Vec::with_capacity(32 + message.len());
        body.extend_from_slice(b"{\"ok\":false,\"error\":");
        match serde_json::to_vec(message) {
            Ok(encoded) => body.extend_from_slice(&encoded),
            Err(_error) => body.extend_from_slice(b"\"internal error\""),
        }
        body.extend_from_slice(b"}");
        Self::json_bytes(200, body)
    }

    /// Appends a header.
    pub fn add_header(&mut self, name: &str, value: &str) -> &mut Self {
        self.headers.push((String::from(name), String::from(value)));
        self
    }

    /// Returns the first header value by case-insensitive name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _value)| header.eq_ignore_ascii_case(name))
            .map(|(_header, value)| value.as_str())
    }

    /// Adds the strict security headers used by web mode.
    #[must_use]
    pub fn secured(mut self) -> Self {
        self.headers.reserve(security_headers_static().len());
        for (name, value) in security_headers_static() {
            self.headers
                .push((String::from(*name), String::from(*value)));
        }
        self
    }
}

/// Result of a coordinated shutdown request.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ShutdownResponse {
    /// Whether all requested shutdown steps completed.
    pub completed: bool,
    /// Ordered shutdown step descriptions.
    pub steps: Vec<String>,
}

/// External service diagnostics probe result.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DiagnosticProbe {
    /// Operator label for the probed service.
    pub name: String,
    /// Probed URL.
    pub url: String,
    /// Whether the probe returned a 2xx response.
    pub ok: bool,
    /// HTTP status code, when a response was received.
    pub status: u16,
    /// Parsed JSON body or bounded text payload.
    pub payload: String,
    /// Connection or parsing error.
    pub error: String,
}

impl DiagnosticProbe {
    /// Creates a probe result.
    #[must_use]
    pub fn new(name: &str, url: &str, ok: bool, status: u16, payload: &str, error: &str) -> Self {
        Self {
            name: String::from(name),
            url: String::from(url),
            ok,
            status,
            payload: String::from(payload),
            error: String::from(error),
        }
    }
}

/// Request metadata checked by the local web policy.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRequestMeta {
    /// HTTP method.
    pub method: String,
    /// `Host` header.
    pub host: Option<String>,
    /// `Origin` header.
    pub origin: Option<String>,
    /// `Cookie` header (always rejected by policy).
    pub cookie: Option<String>,
    /// `Authorization` header.
    pub authorization: Option<String>,
}

/// Authorizer applied to static asset and API requests.
pub trait WebAuthorizer: Send + Sync {
    /// Authorizes a static asset request (Host/Origin/cookie/method checks).
    ///
    /// # Errors
    ///
    /// Returns a policy reason when the request is rejected.
    fn authorize_static(&self, meta: &WebRequestMeta) -> Result<(), String>;

    /// Authorizes an API request including the per-launch bearer token.
    ///
    /// # Errors
    ///
    /// Returns a policy reason when the request is rejected.
    fn authorize_api(&self, meta: &WebRequestMeta) -> Result<(), String>;
}

/// Management API backend used by the loopback web bridge.
///
/// Mutating calls receive server-held admin chains from the implementing
/// daemon; the renderer never sees token or chain material.
pub trait WebApiBackend: Send + Sync {
    /// Fetches node status.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn get_node_status(&self) -> Result<NodeStatus, String>;
    /// Explains effective configuration with provenance.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn explain_config(&self) -> Result<ExplainConfigResponse, String>;
    /// Plans a configuration change.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, String>;
    /// Applies a configuration change.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, String>;
    /// Plans a signed release update.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, String>;
    /// Applies a signed release update from a daemon-local path or URL.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: &str,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, String>;
    /// Returns comprehensive service diagnostics.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, String>;
    /// Prepares a redacted support-bundle preview.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, String>;
    /// Writes an approved support bundle.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, String>;
    /// Grants opt-in telemetry consent.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn grant_telemetry_consent(
        &self,
        _private_export: bool,
        _public_publish: bool,
        _public_fields: &[String],
        _expires_at_ms: u64,
        _owner_step_up: bool,
        _authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, String> {
        Err(String::from(
            "telemetry consent is not supported by this backend",
        ))
    }
    /// Revokes telemetry consent immediately.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, String> {
        Err(String::from(
            "telemetry consent is not supported by this backend",
        ))
    }
    /// Lists support-inbox bundles for a reader.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn list_support_bundles(
        &self,
        _reader_hex: &str,
    ) -> Result<ListSupportBundlesResponse, String> {
        Err(String::from(
            "support bundles are not supported by this backend",
        ))
    }
    /// Reads one support bundle as an authorized agent.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn read_support_bundle_as_agent(
        &self,
        _reader_hex: &str,
        _bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, String> {
        Err(String::from(
            "support bundles are not supported by this backend",
        ))
    }
    /// Creates a one-use support-inbox invite.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn create_support_invite(
        &self,
        _recipient_hex: &str,
        _verification_code: u32,
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        Err(String::from(
            "support inbox is not supported by this backend",
        ))
    }
    /// Authorizes a scoped support-inbox reader capability.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn authorize_support_reader(
        &self,
        _reader_hex: &str,
        _scopes: &[String],
        _ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        Err(String::from(
            "support inbox is not supported by this backend",
        ))
    }
    /// Revokes a support-inbox reader capability.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn revoke_support_reader(
        &self,
        _reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, String> {
        Err(String::from(
            "support inbox is not supported by this backend",
        ))
    }
    /// Returns optional external diagnostics probe results.
    ///
    /// # Errors
    ///
    /// Returns a probe error description.
    fn diagnostic_probes(&self) -> Result<Vec<DiagnosticProbe>, String> {
        Ok(Vec::new())
    }
    /// Lists workloads.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    /// Reads persisted workspace contacts, profiles, and pause intent.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn get_workspace(&self) -> Result<GetWorkspaceResponse, String>;
    /// Mutates one local contact preference.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        idempotency_key: &str,
    ) -> Result<MutateContactResponse, String>;
    /// Saves or replaces one connection profile.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        idempotency_key: &str,
    ) -> Result<SaveProfileResponse, String>;
    /// Deletes one connection profile.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn delete_profile(
        &self,
        name: &str,
        idempotency_key: &str,
    ) -> Result<DeleteProfileResponse, String>;
    /// Persists connectivity pause intent.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<SetConnectivityPausedResponse, String>;
    /// Reads bounded content for a share link.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn read_share_link(&self, id: &str, max_bytes: u64) -> Result<ReadShareLinkResponse, String>;
    /// Starts an outbound constrained resource transfer.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn start_resource_transfer(
        &self,
        _destination_hex: &str,
        _content: &[u8],
    ) -> Result<StartResourceTransferResponse, String> {
        Err(String::from(
            "resource transfers are not supported by this backend",
        ))
    }
    /// Invokes one named daemon workflow operation.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn workflow_call(
        &self,
        _operation: &str,
        _args_json: &str,
        _payload: &[u8],
        _idempotency_key: &str,
    ) -> Result<WorkflowCallResponse, String> {
        Err(String::from(
            "workflow calls are not supported by this backend",
        ))
    }
    /// Installs and starts a signed plugin from host-local files.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
        idempotency_key: &str,
    ) -> Result<InstallPluginResponse, String>;
    /// Reads persisted DNS blocklist policy and stub status.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, String>;
    /// Updates persisted DNS blocklist/allowlist policy.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        idempotency_key: &str,
    ) -> Result<UpdateDnsBlocklistResponse, String>;
    /// Mutates local share-link and sync-folder metadata.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    #[allow(
        clippy::too_many_arguments,
        reason = "bridge method mirrors request fields for workspace extras"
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
    ) -> Result<MutateWorkspaceExtrasResponse, String>;
    /// Lists workloads.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn list_workloads(&self) -> Result<ListWorkloadsResponse, String>;
    /// Performs a workload action.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<OperationHandle, String>;
    /// Fetches an operation handle.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, String>;
    /// Triggers emergency stop.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, String>;
    /// Stops running Quantlinks apps and requests process exit.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn shutdown(&self) -> Result<ShutdownResponse, String> {
        Err(String::from("shutdown is not supported by this backend"))
    }
    /// Returns a bounded log tail.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, String>;
    /// Returns buffered push events after a sequence number.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, String>;
    /// Runs doctor inspection or repair.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn doctor(&self, repair: bool) -> Result<DoctorResponse, String>;
    /// Lists pending capability delegations.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn list_delegations(&self) -> Result<ListDelegationsResponse, String>;
    /// Revokes one pending capability delegation.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, String>;
    /// Runs the leak test.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn leak_test(&self) -> Result<LeakTestResponse, String>;
    /// Sends one cross-envelope message.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn send_message(
        &self,
        _destination: &str,
        _body: &str,
        _expires_in_secs: u64,
    ) -> Result<SendMessageResponse, String> {
        Err(String::from("messaging is not supported by this backend"))
    }
    /// Lists messages and store-and-forward status.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn list_messages(&self) -> Result<ListMessagesResponse, String> {
        Ok(ListMessagesResponse::default())
    }
    /// Marks inbound messages as read.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn mark_messages_read(
        &self,
        _message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, String> {
        Ok(MarkMessagesReadResponse { marked: 0 })
    }
    /// Drains queued messages into transport frames.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn transmit_messages(
        &self,
        _now_ms: u64,
        _max_frames: u32,
    ) -> Result<TransmitMessagesResponse, String> {
        Err(String::from(
            "message transmission is not supported by this backend",
        ))
    }
    /// Ingests inbound transport frames.
    ///
    /// # Errors
    ///
    /// Returns an API error description.
    fn ingest_message_frames(
        &self,
        _frames: &[MessageFrame],
        _now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, String> {
        Err(String::from(
            "message ingestion is not supported by this backend",
        ))
    }
}

/// HTTP bridge pairing an authorizer with a management backend.
pub struct WebHandler<A: WebAuthorizer, B: WebApiBackend> {
    /// Web policy authorizer.
    authorizer: A,
    /// Management backend.
    backend: Arc<B>,
}

impl<A: WebAuthorizer, B: WebApiBackend> fmt::Debug for WebHandler<A, B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebHandler").finish_non_exhaustive()
    }
}

impl<A: WebAuthorizer, B: WebApiBackend> WebHandler<A, B> {
    /// Creates a web handler over an authorizer and backend.
    #[must_use]
    pub const fn new(authorizer: A, backend: Arc<B>) -> Self {
        Self {
            authorizer,
            backend,
        }
    }

    /// Handles one parsed HTTP request.
    #[must_use]
    pub fn handle(&self, request: &HttpRequest) -> HttpResponse {
        let meta = request_meta(request);
        let path = request
            .path
            .split('?')
            .next()
            .unwrap_or(request.path.as_str());
        if let Some(method) = path.strip_prefix("/api/") {
            return self.handle_api(method, request, &meta);
        }
        self.handle_static(path, request, &meta)
    }

    fn handle_api(
        &self,
        method: &str,
        request: &HttpRequest,
        meta: &WebRequestMeta,
    ) -> HttpResponse {
        if let Err(error) = self.authorizer.authorize_api(meta) {
            return HttpResponse::json(403, &json!({"ok": false, "error": error})).secured();
        }
        if !request.method.eq_ignore_ascii_case("POST") {
            return HttpResponse::json(
                405,
                &json!({"ok": false, "error": "API calls require POST"}),
            )
            .secured();
        }
        let outcome = self.dispatch_api(method, &request.body);
        match outcome {
            Ok(result) => HttpResponse::api_result(&result).secured(),
            Err(error) => HttpResponse::api_error(&error).secured(),
        }
    }

    fn handle_static(
        &self,
        path: &str,
        request: &HttpRequest,
        meta: &WebRequestMeta,
    ) -> HttpResponse {
        if let Err(error) = self.authorizer.authorize_static(meta) {
            return HttpResponse::json(403, &json!({"ok": false, "error": error})).secured();
        }
        if !request.method.eq_ignore_ascii_case("GET")
            && !request.method.eq_ignore_ascii_case("HEAD")
        {
            return HttpResponse::text(405, "text/plain; charset=utf-8", "method not allowed\n")
                .secured();
        }
        let Some(asset) = find_asset(path) else {
            return HttpResponse::text(404, "text/plain; charset=utf-8", "not found\n").secured();
        };
        let head = request.method.eq_ignore_ascii_case("HEAD");
        let mut response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: if head {
                Vec::new()
            } else {
                asset.bytes.to_vec()
            },
        };
        let _header = response.add_header("Content-Type", asset.content_type);
        if head {
            let _length = response.add_header("Content-Length", &asset.bytes.len().to_string());
        }
        response.secured()
    }

    fn dispatch_api(&self, method: &str, body: &[u8]) -> Result<Value, String> {
        let params: Value = if body.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(body).map_err(|error| format!("invalid JSON body: {error}"))?
        };
        if !params.is_object() {
            return Err(String::from("API parameters must be a JSON object"));
        }
        dispatch_backend_call(self.backend.as_ref(), method, &params)
    }
}

/// Decodes a bounded hex-encoded resource payload from a JSON request.
///
/// # Errors
///
/// Returns a validation error for odd-length or non-hex input.
fn decode_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    let trimmed = text.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err(String::from("content_hex must have even length"));
    }
    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for &pair in bytes.as_chunks::<2>().0 {
        let [high_byte, low_byte] = pair;
        let high = hex_nibble(high_byte)?;
        let low = hex_nibble(low_byte)?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

/// Converts one ASCII hex digit into its nibble value.
fn hex_nibble(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(String::from("content_hex contains a non-hex character")),
    }
}

/// Dispatches a validated JSON API method call to a backend. Shared by the
/// loopback web bridge and the Tauri shell's narrow `net_api_call` command.
///
/// # Errors
///
/// Returns parameter, backend API, or serialization errors.
pub fn dispatch_backend_call<B: WebApiBackend>(
    backend: &B,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    if !params.is_object() {
        return Err(String::from("API parameters must be a JSON object"));
    }
    let value = match method {
        "status" => to_value(&backend.get_node_status()?)?,
        "explain_config" => to_value(&backend.explain_config()?)?,
        "plan_config" => {
            let expected = required_u64(params, "expected_generation")?;
            let desired = required_str(params, "desired_toml")?;
            to_value(&backend.plan_config(expected, &desired)?)?
        }
        "apply_config" => {
            let expected = required_u64(params, "expected_generation")?;
            let desired = required_str(params, "desired_toml")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.apply_config(expected, &desired, &key)?)?
        }
        "plan_update" => {
            let manifest = optional_str(params, "signed_manifest_json")?;
            let manifest_url = optional_str(params, "manifest_url")?;
            to_value(&backend.plan_update(&manifest, &manifest_url)?)?
        }
        "apply_update" => {
            let manifest = optional_str(params, "signed_manifest_json")?;
            let manifest_url = optional_str(params, "manifest_url")?;
            let artifact_path = optional_str(params, "artifact_path")?;
            let artifact_url = optional_str(params, "artifact_url")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.apply_update(
                &manifest,
                &manifest_url,
                &artifact_path,
                &artifact_url,
                &key,
            )?)?
        }
        "get_workspace" => to_value(&backend.get_workspace()?)?,
        "mutate_contact" => {
            let action = required_str(params, "action")?;
            let peer = required_str(params, "peer")?;
            let petname = optional_str(params, "petname")?;
            let claimed_name = optional_str(params, "claimed_name")?;
            let endpoint = optional_str(params, "endpoint")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.mutate_contact(
                &action,
                &peer,
                &petname,
                &claimed_name,
                &endpoint,
                &key,
            )?)?
        }
        "save_profile" => {
            let name = required_str(params, "name")?;
            let description = optional_str(params, "description")?;
            let toml = required_str(params, "toml")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.save_profile(&name, &description, &toml, &key)?)?
        }
        "delete_profile" => {
            let name = required_str(params, "name")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.delete_profile(&name, &key)?)?
        }
        "set_connectivity_paused" => {
            let paused = required_bool(params, "paused")?;
            let reason = optional_str(params, "reason")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.set_connectivity_paused(paused, &reason, &key)?)?
        }
        "read_share_link" => {
            let id = required_str(params, "id")?;
            let max_bytes = params.get("max_bytes").and_then(Value::as_u64).unwrap_or(0);
            to_value(&backend.read_share_link(&id, max_bytes)?)?
        }
        "start_resource_transfer" => {
            let destination_hex = required_str(params, "destination_hex")?;
            let content_hex = required_str(params, "content_hex")?;
            let content = decode_hex_bytes(&content_hex)?;
            to_value(&backend.start_resource_transfer(&destination_hex, &content)?)?
        }
        "workflow_call" => dispatch_workflow_call(backend, params)?,
        "install_plugin" => {
            let manifest_path = required_str(params, "manifest_path")?;
            let wasm_path = required_str(params, "wasm_path")?;
            let token_chain = required_str_list(params, "token_chain_hex")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.install_plugin(&manifest_path, &wasm_path, &token_chain, &key)?)?
        }
        "get_dns_policy" => to_value(&backend.get_dns_policy()?)?,
        "update_dns_blocklist" => {
            let blocklist = optional_str(params, "blocklist_text")?;
            let allowlist = optional_str(params, "allowlist_text")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.update_dns_blocklist(&blocklist, &allowlist, &key)?)?
        }
        "mutate_workspace_extras" => {
            let action = required_str(params, "action")?;
            let id = optional_str(params, "id")?;
            let kind = optional_str(params, "kind")?;
            let target = optional_str(params, "target")?;
            let label = optional_str(params, "label")?;
            let name = optional_str(params, "name")?;
            let conflict_policy = optional_str(params, "conflict_policy")?;
            let expires_at_ms = params
                .get("expires_at_ms")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let resolution = optional_str(params, "resolution")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.mutate_workspace_extras(
                &action,
                &id,
                &kind,
                &target,
                &label,
                &name,
                &conflict_policy,
                expires_at_ms,
                &resolution,
                &key,
            )?)?
        }
        "diagnostics" => to_value(&backend.diagnostics()?)?,
        "support_bundle_prepare" => to_value(&backend.prepare_support_bundle()?)?,
        "support_bundle_write" => {
            let reviewer = required_str(params, "reviewer")?;
            let digest = required_str(params, "expected_digest_hex")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.write_support_bundle(&reviewer, &digest, &key)?)?
        }
        "support_invite_create" => {
            let recipient = required_str(params, "recipient_hex")?;
            let verification_code = required_u32(params, "verification_code")?;
            let ttl_seconds = required_u64(params, "ttl_seconds")?;
            to_value(&backend.create_support_invite(&recipient, verification_code, ttl_seconds)?)?
        }
        "support_reader_authorize" => {
            let reader = required_str(params, "reader_hex")?;
            let scopes = required_str_list(params, "scopes")?;
            let ttl_seconds = required_u64(params, "ttl_seconds")?;
            to_value(&backend.authorize_support_reader(&reader, &scopes, ttl_seconds)?)?
        }
        "support_reader_revoke" => {
            let reader = required_str(params, "reader_hex")?;
            to_value(&backend.revoke_support_reader(&reader)?)?
        }
        "telemetry_consent_grant" => {
            let private_export = required_bool(params, "private_export")?;
            let public_publish = required_bool(params, "public_publish")?;
            let public_fields = required_str_list(params, "public_fields")?;
            let expires_at_ms = required_u64(params, "expires_at_ms")?;
            let owner_step_up = required_bool(params, "owner_step_up")?;
            let authorization_expires_at_ms = required_u64(params, "authorization_expires_at_ms")?;
            to_value(&backend.grant_telemetry_consent(
                private_export,
                public_publish,
                &public_fields,
                expires_at_ms,
                owner_step_up,
                authorization_expires_at_ms,
            )?)?
        }
        "telemetry_consent_revoke" => to_value(&backend.revoke_telemetry_consent()?)?,
        "support_bundle_list" => {
            let reader = required_str(params, "reader_hex")?;
            to_value(&backend.list_support_bundles(&reader)?)?
        }
        "support_bundle_read_agent" => {
            let reader = required_str(params, "reader_hex")?;
            let bundle = required_str(params, "bundle_id_hex")?;
            to_value(&backend.read_support_bundle_as_agent(&reader, &bundle)?)?
        }
        "diagnostic_probes" => to_value(&backend.diagnostic_probes()?)?,
        "list_workloads" => to_value(&backend.list_workloads()?)?,
        "workload_action" => {
            let workload = required_str(params, "workload_id")?;
            let action = required_str(params, "action")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.workload_action(&workload, &action, &key)?)?
        }
        "get_operation" => {
            let operation = required_str(params, "operation_id")?;
            to_value(&backend.get_operation(&operation)?)?
        }
        "emergency_stop" => {
            let reason = required_str(params, "reason")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.emergency_stop(&reason, &key)?)?
        }
        "shutdown" => to_value(&backend.shutdown()?)?,
        "log_tail" => {
            let max_lines = required_u32(params, "max_lines")?;
            to_value(&backend.log_tail(max_lines)?)?
        }
        "subscribe" => {
            let after = required_u64(params, "after_sequence")?;
            to_value(&backend.subscribe(after)?)?
        }
        "doctor" => {
            let repair = required_bool(params, "repair")?;
            to_value(&backend.doctor(repair)?)?
        }
        "list_delegations" => to_value(&backend.list_delegations()?)?,
        "revoke_delegation" => {
            let delegation_id = required_str(params, "delegation_id")?;
            let key = required_str(params, "idempotency_key")?;
            to_value(&backend.revoke_delegation(&delegation_id, &key)?)?
        }
        "leak_test" => to_value(&backend.leak_test()?)?,
        "send_message" => {
            let destination = required_str(params, "destination")?;
            let body = required_str(params, "body")?;
            let expires_in_secs = params
                .get("expires_in_secs")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            to_value(&backend.send_message(&destination, &body, expires_in_secs)?)?
        }
        "list_messages" => to_value(&backend.list_messages()?)?,
        "mark_messages_read" => {
            let ids_value = params
                .get("message_ids")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()));
            let message_ids: Vec<String> = serde_json::from_value(ids_value)
                .map_err(|error| format!("invalid message_ids parameter: {error}"))?;
            to_value(&backend.mark_messages_read(&message_ids)?)?
        }
        "transmit_messages" => {
            let now_ms = params.get("now_ms").and_then(Value::as_u64).unwrap_or(0);
            let max_frames = params
                .get("max_frames")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            to_value(&backend.transmit_messages(now_ms, max_frames)?)?
        }
        "ingest_message_frames" => {
            let frames_value = params
                .get("frames")
                .cloned()
                .ok_or_else(|| String::from("missing frames parameter"))?;
            let frames: Vec<MessageFrame> = serde_json::from_value(frames_value)
                .map_err(|error| format!("invalid frames parameter: {error}"))?;
            let now_ms = params.get("now_ms").and_then(Value::as_u64).unwrap_or(0);
            to_value(&backend.ingest_message_frames(&frames, now_ms)?)?
        }
        other => return Err(format!("unknown local API method {other}")),
    };
    Ok(value)
}

/// Transcodes and dispatches one `workflow_call` request.
fn dispatch_workflow_call<B: WebApiBackend>(backend: &B, params: &Value) -> Result<Value, String> {
    let operation = required_str(params, "operation")?;
    let args_json = match params.get("args") {
        None | Some(Value::Null) => String::from("{}"),
        Some(args @ Value::Object(_)) => args.to_string(),
        Some(_) => return Err(String::from("parameter args must be a JSON object")),
    };
    let payload = decode_hex_bytes(&optional_str(params, "payload_hex")?)
        .map_err(|error| error.replace("content_hex", "payload_hex"))?;
    let key = optional_str(params, "idempotency_key")?;
    let response = backend.workflow_call(&operation, &args_json, &payload, &key)?;
    let result = if response.result_json.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&response.result_json)
            .map_err(|error| format!("invalid workflow result JSON: {error}"))?
    };
    let mut out = serde_json::Map::new();
    let _result = out.insert(String::from("result"), result);
    let _payload = out.insert(
        String::from("payload_hex"),
        Value::String(encode_hex_bytes(&response.payload)),
    );
    Ok(Value::Object(out))
}

/// Encodes bytes as lowercase hex.
fn encode_hex_bytes(bytes: &[u8]) -> String {
    let digit = |nibble: u8| char::from_digit(u32::from(nibble), 16).unwrap_or('0');
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(digit(byte >> 4));
        out.push(digit(byte & 0x0f));
    }
    out
}

fn request_meta(request: &HttpRequest) -> WebRequestMeta {
    WebRequestMeta {
        method: request.method.clone(),
        host: request.header("host").map(String::from),
        origin: request.header("origin").map(String::from),
        cookie: request.header("cookie").map(String::from),
        authorization: request.header("authorization").map(String::from),
    }
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| format!("serialization failed: {error}"))
}

fn required_str(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| format!("missing or invalid string parameter {key}"))
}

fn optional_str(params: &Value, key: &str) -> Result<String, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(format!("invalid string parameter {key}")),
    }
}

fn required_u64(params: &Value, key: &str) -> Result<u64, String> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or invalid integer parameter {key}"))
}

fn required_u32(params: &Value, key: &str) -> Result<u32, String> {
    let value = required_u64(params, key)?;
    u32::try_from(value).map_err(|_error| format!("parameter {key} is out of range"))
}

fn required_str_list(params: &Value, key: &str) -> Result<Vec<String>, String> {
    let array = params
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing array parameter {key}"))?;
    let mut out = Vec::with_capacity(array.len());
    for item in array {
        let value = item
            .as_str()
            .ok_or_else(|| format!("parameter {key} must contain strings"))?;
        out.push(String::from(value));
    }
    Ok(out)
}

fn required_bool(params: &Value, key: &str) -> Result<bool, String> {
    params
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("missing or invalid boolean parameter {key}"))
}

/// HTTP parsing or transport error.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// Peer closed the connection without sending another request.
    Closed,
    /// Request exceeded the configured size limit.
    TooLarge,
    /// Request was malformed.
    Malformed(String),
    /// Underlying socket I/O failed.
    Io(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("HTTP connection closed"),
            Self::TooLarge => f.write_str("HTTP request exceeds maximum size"),
            Self::Malformed(reason) => write!(f, "malformed HTTP request: {reason}"),
            Self::Io(reason) => write!(f, "HTTP I/O error: {reason}"),
        }
    }
}

impl core::error::Error for HttpError {}

/// Parses one HTTP/1.x request from raw bytes.
///
/// # Errors
///
/// Returns [`HttpError`] for oversized, malformed, or incomplete requests.
#[allow(
    clippy::indexing_slicing,
    reason = "bounds are checked by the explicit length/offset guard below"
)]
pub fn parse_http_request(raw: &[u8]) -> Result<HttpRequest, HttpError> {
    if raw.len() > MAX_HTTP_REQUEST_BYTES {
        return Err(HttpError::TooLarge);
    }
    let Some(header_end) = find_header_end(raw) else {
        return Err(HttpError::Malformed(String::from(
            "missing header terminator",
        )));
    };
    let head = str::from_utf8(&raw[..header_end])
        .map_err(|error| HttpError::Malformed(format!("headers are not UTF-8: {error}")))?;
    let mut lines = head.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| HttpError::Malformed(String::from("missing request line")))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| HttpError::Malformed(String::from("missing method")))?;
    let path = parts
        .next()
        .ok_or_else(|| HttpError::Malformed(String::from("missing request target")))?;
    let version = parts
        .next()
        .ok_or_else(|| HttpError::Malformed(String::from("missing HTTP version")))?;
    if parts.next().is_some() {
        return Err(HttpError::Malformed(String::from(
            "extra data on request line",
        )));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpError::Malformed(format!(
            "unsupported HTTP version {version}"
        )));
    }
    let mut headers = BTreeMap::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(HttpError::Malformed(format!(
                "invalid header line {line:?}"
            )));
        };
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err(HttpError::Malformed(String::from("empty header name")));
        }
        let value = value.trim();
        if headers.insert(name.clone(), String::from(value)).is_some() {
            return Err(HttpError::Malformed(format!("duplicate header {name}")));
        }
    }
    let content_length = match headers.get("content-length") {
        Some(text) => text
            .parse::<usize>()
            .map_err(|error| HttpError::Malformed(format!("invalid Content-Length: {error}")))?,
        None => 0,
    };
    let body_start = header_end.saturating_add(4);
    let body_end = body_start.saturating_add(content_length);
    if raw.len() < body_end {
        return Err(HttpError::Malformed(String::from(
            "request body shorter than Content-Length",
        )));
    }
    Ok(HttpRequest {
        method: String::from(method),
        path: String::from(path),
        headers,
        body: raw[body_start..body_end].to_vec(),
    })
}

fn find_header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Reads one complete HTTP request from a stream.
///
/// # Errors
///
/// Returns [`HttpError`] for I/O, size, or malformed-request failures.
#[allow(
    clippy::indexing_slicing,
    reason = "chunk reads are bounded by Read::read and header_end is found inside raw"
)]
pub fn read_http_request(stream: &mut impl Read) -> Result<HttpRequest, HttpError> {
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    let mut search_from = 0_usize;
    let mut needed: Option<usize> = None;
    loop {
        let read = match stream.read(&mut chunk) {
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err(HttpError::Closed);
                }
                return Err(HttpError::Io(error.to_string()));
            }
            Err(error) => return Err(HttpError::Io(error.to_string())),
        };
        if read == 0 {
            if raw.is_empty() {
                return Err(HttpError::Closed);
            }
            break;
        }
        if raw.len().saturating_add(read) > MAX_HTTP_REQUEST_BYTES {
            return Err(HttpError::TooLarge);
        }
        raw.extend_from_slice(&chunk[..read]);
        if needed.is_none() {
            if let Some(relative) = find_header_end(&raw[search_from..]) {
                let header_end = search_from.saturating_add(relative);
                let head = str::from_utf8(&raw[..header_end]).map_err(|error| {
                    HttpError::Malformed(format!("headers are not UTF-8: {error}"))
                })?;
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.trim().eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                needed = Some(header_end.saturating_add(4).saturating_add(content_length));
            } else {
                search_from = raw.len().saturating_sub(3);
            }
        }
        if let Some(required) = needed
            && raw.len() >= required
        {
            break;
        }
    }
    parse_http_request(&raw)
}

/// Serializes one HTTP response to a stream.
///
/// # Errors
///
/// Returns socket write errors.
pub fn write_http_response(
    stream: &mut impl Write,
    response: &HttpResponse,
) -> std::io::Result<()> {
    let reason = status_reason(response.status);
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", response.status);
    for (name, value) in &response.headers {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    if response.header("Content-Length").is_none() {
        head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    }
    if response.header("Connection").is_none() {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

const fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    }
}

/// Serves one HTTP connection with the given handler.
///
/// # Errors
///
/// Returns socket read/write errors.
pub fn serve_connection<A: WebAuthorizer, B: WebApiBackend>(
    handler: &WebHandler<A, B>,
    mut stream: TcpStream,
) -> std::io::Result<()> {
    let _nodelay = stream.set_nodelay(true);
    loop {
        let (response, keep_alive) = match read_http_request(&mut stream) {
            Ok(request) => {
                let keep_alive = request
                    .header("connection")
                    .is_some_and(|value| value.eq_ignore_ascii_case("keep-alive"));
                let mut response = handler.handle(&request);
                if keep_alive {
                    let _header = response.add_header("Connection", "keep-alive");
                }
                (response, keep_alive)
            }
            Err(HttpError::Closed) => return Ok(()),
            Err(HttpError::TooLarge) => (
                HttpResponse::json(413, &json!({"ok": false, "error": "request too large"}))
                    .secured(),
                false,
            ),
            Err(error) => (
                HttpResponse::json(400, &json!({"ok": false, "error": error.to_string()}))
                    .secured(),
                false,
            ),
        };
        write_http_response(&mut stream, &response)?;
        if !keep_alive {
            return Ok(());
        }
    }
}
