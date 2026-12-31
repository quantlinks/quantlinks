// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Loopback web-mode hardening: disabled by default, per-launch bearer token,
//! strict Host/Origin checks, DNS-rebinding protection, and no cookie sessions.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::net::Ipv4Addr;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::net::TcpListener;

/// Maximum concurrent loopback web connections accepted by netd.
const MAX_WEB_CONNECTIONS: usize = 64;

/// Coordinated shutdown flag shared by the web bridge and daemon entrypoint.
#[derive(Debug, Default)]
pub struct ShutdownController {
    /// Whether a shutdown has been requested.
    requested: AtomicBool,
    /// Whether the web response requesting shutdown has finished writing.
    response_flushed: AtomicBool,
}

impl ShutdownController {
    /// Creates an idle shutdown controller.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            requested: AtomicBool::new(false),
            response_flushed: AtomicBool::new(false),
        }
    }

    /// Records that shutdown was requested.
    pub fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }

    /// Returns whether shutdown was requested.
    #[must_use]
    pub fn is_requested(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }

    /// Records that the shutdown response completed on the socket.
    pub fn mark_response_flushed(&self) {
        self.response_flushed.store(true, Ordering::Release);
    }

    /// Returns whether the shutdown response was flushed.
    #[must_use]
    pub fn response_flushed(&self) -> bool {
        self.response_flushed.load(Ordering::Acquire)
    }
}

use net_api::{
    ApplyConfigRequest, ApplyUpdateRequest, AuthorizeSupportReaderRequest,
    CreateSupportInviteRequest, DeleteProfileRequest, DoctorRequest, EmergencyStopRequest,
    ExplainConfigRequest, GetDiagnosticsRequest, GetDnsPolicyRequest, GetNodeStatusRequest,
    GetOperationRequest, GetWorkspaceRequest, GrantTelemetryConsentRequest,
    IngestMessageFramesRequest, InstallPluginRequest, LeakTestRequest, ListDelegationsRequest,
    ListMessagesRequest, ListSupportBundlesRequest, ListWorkloadsRequest, LogTailRequest,
    MarkMessagesReadRequest, MessageFrame, MutateContactRequest, MutateWorkspaceExtrasRequest,
    NodeApi, PlanConfigRequest, PlanUpdateRequest, PrepareSupportBundleRequest,
    ReadShareLinkRequest, ReadSupportBundleAsAgentRequest, RevokeDelegationRequest,
    RevokeSupportReaderRequest, RevokeTelemetryConsentRequest, SaveProfileRequest,
    SendMessageRequest, SetConnectivityPausedRequest, StartResourceTransferRequest,
    SubscribeRequest, TransmitMessagesRequest, UpdateDnsBlocklistRequest, WorkloadActionRequest,
    WriteSupportBundleRequest,
};
use net_ui::{ShutdownResponse, WebApiBackend, WebAuthorizer, WebHandler, WebRequestMeta};

use crate::error::DaemonError;
use crate::local::collect_events;
use crate::local_auth::SessionToken;
use crate::service::DaemonState;

/// Web request metadata checked before dispatch.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRequest {
    /// HTTP method.
    pub method: String,
    /// `Host` header.
    pub host: Option<String>,
    /// `Origin` header.
    pub origin: Option<String>,
    /// `Cookie` header, if any (always rejected).
    pub cookie: Option<String>,
    /// `Authorization` header.
    pub authorization: Option<String>,
}

impl WebRequest {
    /// Builds a request for hardening tests or an HTTP adapter.
    #[must_use]
    pub fn new(
        method: &str,
        host: Option<&str>,
        origin: Option<&str>,
        cookie: Option<&str>,
        authorization: Option<&str>,
    ) -> Self {
        Self {
            method: String::from(method),
            host: host.map(String::from),
            origin: origin.map(String::from),
            cookie: cookie.map(String::from),
            authorization: authorization.map(String::from),
        }
    }
}

/// Loopback web administration policy.
#[derive(Clone)]
pub struct WebPolicy {
    /// Whether `netd --web` was explicitly enabled.
    enabled: bool,
    /// Loopback bind address.
    bind: Ipv4Addr,
    /// Loopback bind port.
    port: u16,
    /// Per-launch bearer token.
    token: SessionToken,
}

impl fmt::Debug for WebPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebPolicy")
            .field("enabled", &self.enabled)
            .field("bind", &self.bind)
            .field("port", &self.port)
            .field("token", &self.token)
            .finish()
    }
}

impl WebPolicy {
    /// Returns the default disabled policy (loopback HTTP is off by default).
    #[must_use]
    pub const fn disabled(token: SessionToken) -> Self {
        Self {
            enabled: false,
            bind: Ipv4Addr::LOCALHOST,
            port: 0,
            token,
        }
    }

    /// Enables loopback web mode on `127.0.0.1:<port>`.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebHardening`] for port zero.
    pub fn for_loopback(port: u16, token: SessionToken) -> Result<Self, DaemonError> {
        if port == 0 {
            return Err(DaemonError::WebHardening(String::from(
                "web mode requires a non-zero loopback port",
            )));
        }
        Ok(Self {
            enabled: true,
            bind: Ipv4Addr::LOCALHOST,
            port,
            token,
        })
    }

    /// Creates a policy from an explicit bind address, rejecting non-loopback
    /// binds.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebHardening`] for non-loopback addresses or
    /// port zero.
    pub fn bind(bind: Ipv4Addr, port: u16, token: SessionToken) -> Result<Self, DaemonError> {
        if !bind.is_loopback() {
            return Err(DaemonError::WebHardening(alloc::format!(
                "web mode must bind to loopback, not {bind}"
            )));
        }
        if port == 0 {
            return Err(DaemonError::WebHardening(String::from(
                "web mode requires a non-zero port",
            )));
        }
        Ok(Self {
            enabled: true,
            bind,
            port,
            token,
        })
    }

    /// Returns whether web mode is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the bind address.
    #[must_use]
    pub const fn bind_addr(&self) -> Ipv4Addr {
        self.bind
    }

    /// Returns the bind port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Returns the single allowed Origin/Host authority.
    #[must_use]
    pub fn expected_host(&self) -> String {
        alloc::format!("{}:{}", self.bind, self.port)
    }

    /// Returns the single allowed browser Origin.
    #[must_use]
    pub fn expected_origin(&self) -> String {
        alloc::format!("http://{}:{}", self.bind, self.port)
    }

    /// Authorizes a static frontend asset request (GET/HEAD only, Host/Origin
    /// checks, no cookie, no bearer token required because the bundle contains
    /// no secrets and API calls remain token-protected).
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebDisabled`] or [`DaemonError::WebHardening`].
    pub fn authorize_static(&self, request: &WebRequest) -> Result<(), DaemonError> {
        if !self.enabled {
            return Err(DaemonError::WebDisabled);
        }
        self.check_cookie_and_host(request)?;
        let safe_method = request.method.eq_ignore_ascii_case("GET")
            || request.method.eq_ignore_ascii_case("HEAD");
        if !safe_method {
            return Err(DaemonError::WebHardening(String::from(
                "static assets only support GET and HEAD",
            )));
        }
        if let Some(origin) = request.origin.as_deref()
            && !self.origin_allowed(origin)
        {
            return Err(DaemonError::WebHardening(String::from(
                "Origin header does not match the loopback origin (CSRF blocked)",
            )));
        }
        Ok(())
    }

    /// Checks the cookie prohibition and Host/DNS-rebinding binding.
    fn check_cookie_and_host(&self, request: &WebRequest) -> Result<(), DaemonError> {
        if request.cookie.is_some() {
            return Err(DaemonError::WebHardening(String::from(
                "cookie-based sessions are not accepted",
            )));
        }
        let host_matches = request
            .host
            .as_deref()
            .is_some_and(|host| self.host_allowed(host));
        if !host_matches {
            return Err(DaemonError::WebHardening(String::from(
                "Host header must match the loopback authority (DNS rebinding blocked)",
            )));
        }
        Ok(())
    }

    /// Returns whether `host` is a loopback authority for this policy port.
    fn host_allowed(&self, host: &str) -> bool {
        let bind_host = self.expected_host();
        host.eq_ignore_ascii_case(&bind_host)
            || host.eq_ignore_ascii_case(&alloc::format!("localhost:{}", self.port))
            || host.eq_ignore_ascii_case(&alloc::format!("[::1]:{}", self.port))
    }

    /// Returns whether `origin` is a loopback origin for this policy port.
    fn origin_allowed(&self, origin: &str) -> bool {
        origin == self.expected_origin()
            || origin == alloc::format!("http://localhost:{}", self.port)
            || origin == alloc::format!("http://[::1]:{}", self.port)
    }

    /// Authorizes a loopback web request.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebDisabled`] when web mode is off, or
    /// [`DaemonError::WebHardening`] for Host, Origin, cookie, or token
    /// violations.
    pub fn authorize(&self, request: &WebRequest) -> Result<(), DaemonError> {
        if !self.enabled {
            return Err(DaemonError::WebDisabled);
        }
        self.check_cookie_and_host(request)?;
        match request.origin.as_deref() {
            Some(origin) if self.origin_allowed(origin) => {}
            Some(_origin) => {
                return Err(DaemonError::WebHardening(String::from(
                    "Origin header does not match the loopback origin (CSRF blocked)",
                )));
            }
            None => {
                let safe_method = request.method.eq_ignore_ascii_case("GET")
                    || request.method.eq_ignore_ascii_case("HEAD");
                if !safe_method {
                    return Err(DaemonError::WebHardening(String::from(
                        "state-changing requests require a matching Origin header",
                    )));
                }
            }
        }
        let Some(authorization) = request.authorization.as_deref() else {
            return Err(DaemonError::WebHardening(String::from(
                "missing per-launch bearer token",
            )));
        };
        let Some(token) = authorization.strip_prefix("Bearer ") else {
            return Err(DaemonError::WebHardening(String::from(
                "authorization must use the Bearer scheme",
            )));
        };
        self.token.validate(token).map_err(|_error| {
            DaemonError::WebHardening(String::from("invalid launch bearer token"))
        })
    }
}

/// Adapts [`WebPolicy`] to the shared UI web bridge authorizer.
pub struct NodeWebAuthorizer {
    /// Underlying loopback web hardening policy.
    policy: WebPolicy,
}

impl fmt::Debug for NodeWebAuthorizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeWebAuthorizer")
            .field("policy", &self.policy)
            .finish()
    }
}

impl NodeWebAuthorizer {
    /// Wraps a loopback web policy.
    #[must_use]
    pub const fn new(policy: WebPolicy) -> Self {
        Self { policy }
    }
}

/// Converts shared request metadata into a daemon web-policy request.
fn policy_meta(meta: &WebRequestMeta) -> WebRequest {
    WebRequest::new(
        &meta.method,
        meta.host.as_deref(),
        meta.origin.as_deref(),
        meta.cookie.as_deref(),
        meta.authorization.as_deref(),
    )
}

impl WebAuthorizer for NodeWebAuthorizer {
    /// Authorizes static bundle requests through the loopback policy.
    fn authorize_static(&self, meta: &WebRequestMeta) -> Result<(), String> {
        let request = policy_meta(meta);
        self.policy
            .authorize_static(&request)
            .map_err(|error| error.to_string())
    }

    /// Authorizes authenticated API requests through the loopback policy.
    fn authorize_api(&self, meta: &WebRequestMeta) -> Result<(), String> {
        let request = policy_meta(meta);
        self.policy
            .authorize(&request)
            .map_err(|error| error.to_string())
    }
}

/// Daemon-backed management API bridge for `netd --web` and Tauri IPC.
pub struct NodeWebBackend {
    /// Shared management API service.
    api: Arc<NodeApi<DaemonState>>,
    /// Attenuated read-only session chain held server-side.
    read_only_chain: Vec<u8>,
    /// Admin session chain for mutations held server-side.
    admin_chain: Vec<u8>,
    /// Shared shutdown signal for the daemon entrypoint.
    shutdown: Arc<ShutdownController>,
}

impl fmt::Debug for NodeWebBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeWebBackend")
            .field("read_only_chain_len", &self.read_only_chain.len())
            .field("admin_chain_len", &self.admin_chain.len())
            .finish_non_exhaustive()
    }
}

impl NodeWebBackend {
    /// Builds a bridge over the live daemon API and server-held chains.
    #[must_use]
    pub const fn new(
        api: Arc<NodeApi<DaemonState>>,
        read_only_chain: Vec<u8>,
        admin_chain: Vec<u8>,
        shutdown: Arc<ShutdownController>,
    ) -> Self {
        Self {
            api,
            read_only_chain,
            admin_chain,
            shutdown,
        }
    }

    /// Clones the attenuated read-only chain for a read call.
    fn read_chain(&self) -> Vec<u8> {
        self.read_only_chain.clone()
    }

    /// Clones the admin chain for a mutating call.
    fn admin_chain(&self) -> Vec<u8> {
        self.admin_chain.clone()
    }
}

impl WebApiBackend for NodeWebBackend {
    fn get_node_status(&self) -> Result<net_api::NodeStatus, String> {
        self.api
            .get_node_status(GetNodeStatusRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn explain_config(&self) -> Result<net_api::ExplainConfigResponse, String> {
        self.api
            .explain_config(ExplainConfigRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<net_api::ConfigPlanResponse, String> {
        self.api
            .plan_config(PlanConfigRequest {
                session_chain: self.admin_chain(),
                expected_generation,
                desired_toml: String::from(desired_toml),
            })
            .map_err(|error| error.to_string())
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<net_api::ApplyConfigResponse, String> {
        self.api
            .apply_config(ApplyConfigRequest {
                session_chain: self.admin_chain(),
                expected_generation,
                desired_toml: String::from(desired_toml),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<net_api::UpdatePlanResponse, String> {
        self.api
            .plan_update(PlanUpdateRequest {
                session_chain: self.admin_chain(),
                signed_manifest_json: String::from(signed_manifest_json),
                manifest_url: String::from(manifest_url),
            })
            .map_err(|error| error.to_string())
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: &str,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<net_api::ApplyUpdateResponse, String> {
        self.api
            .apply_update(ApplyUpdateRequest {
                session_chain: self.admin_chain(),
                signed_manifest_json: String::from(signed_manifest_json),
                artifact: Vec::new(),
                artifact_path: String::from(artifact_path),
                artifact_url: String::from(artifact_url),
                idempotency_key: String::from(idempotency_key),
                manifest_url: String::from(manifest_url),
            })
            .map_err(|error| error.to_string())
    }

    fn diagnostics(&self) -> Result<net_api::DiagnosticsSnapshot, String> {
        self.api
            .get_diagnostics(GetDiagnosticsRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn grant_telemetry_consent(
        &self,
        private_export: bool,
        public_publish: bool,
        public_fields: &[String],
        expires_at_ms: u64,
        owner_step_up: bool,
        authorization_expires_at_ms: u64,
    ) -> Result<net_api::TelemetryConsentInfo, String> {
        self.api
            .grant_telemetry_consent(GrantTelemetryConsentRequest {
                session_chain: self.admin_chain(),
                private_export,
                public_publish,
                public_fields: public_fields.to_vec(),
                expires_at_ms,
                owner_step_up,
                authorization_expires_at_ms,
            })
            .map_err(|error| error.to_string())
    }

    fn revoke_telemetry_consent(&self) -> Result<net_api::TelemetryConsentInfo, String> {
        self.api
            .revoke_telemetry_consent(RevokeTelemetryConsentRequest {
                session_chain: self.admin_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn prepare_support_bundle(&self) -> Result<net_api::SupportBundlePreviewResponse, String> {
        self.api
            .prepare_support_bundle(PrepareSupportBundleRequest {
                session_chain: self.admin_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        idempotency_key: &str,
    ) -> Result<net_api::WriteSupportBundleResponse, String> {
        self.api
            .write_support_bundle(WriteSupportBundleRequest {
                session_chain: self.admin_chain(),
                reviewer: String::from(reviewer),
                expected_digest_hex: String::from(expected_digest_hex),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn list_support_bundles(
        &self,
        reader_hex: &str,
    ) -> Result<net_api::ListSupportBundlesResponse, String> {
        self.api
            .list_support_bundles(ListSupportBundlesRequest {
                session_chain: self.read_chain(),
                reader_hex: String::from(reader_hex),
            })
            .map_err(|error| error.to_string())
    }

    fn read_support_bundle_as_agent(
        &self,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<net_api::SupportAgentBundleInfo, String> {
        self.api
            .read_support_bundle_as_agent(ReadSupportBundleAsAgentRequest {
                session_chain: self.admin_chain(),
                reader_hex: String::from(reader_hex),
                bundle_id_hex: String::from(bundle_id_hex),
            })
            .map_err(|error| error.to_string())
    }

    fn create_support_invite(
        &self,
        recipient_hex: &str,
        verification_code: u32,
        ttl_seconds: u64,
    ) -> Result<net_api::SupportInboxActionResponse, String> {
        self.api
            .create_support_invite(CreateSupportInviteRequest {
                session_chain: self.admin_chain(),
                recipient_hex: String::from(recipient_hex),
                verification_code,
                ttl_seconds,
            })
            .map_err(|error| error.to_string())
    }

    fn authorize_support_reader(
        &self,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<net_api::SupportInboxActionResponse, String> {
        self.api
            .authorize_support_reader(AuthorizeSupportReaderRequest {
                session_chain: self.admin_chain(),
                reader_hex: String::from(reader_hex),
                scopes: scopes.to_vec(),
                ttl_seconds,
            })
            .map_err(|error| error.to_string())
    }

    fn revoke_support_reader(
        &self,
        reader_hex: &str,
    ) -> Result<net_api::SupportInboxActionResponse, String> {
        self.api
            .revoke_support_reader(RevokeSupportReaderRequest {
                session_chain: self.admin_chain(),
                reader_hex: String::from(reader_hex),
            })
            .map_err(|error| error.to_string())
    }

    fn get_workspace(&self) -> Result<net_api::GetWorkspaceResponse, String> {
        self.api
            .get_workspace(GetWorkspaceRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        idempotency_key: &str,
    ) -> Result<net_api::MutateContactResponse, String> {
        self.api
            .mutate_contact(MutateContactRequest {
                session_chain: self.admin_chain(),
                action: String::from(action),
                peer: String::from(peer),
                petname: String::from(petname),
                claimed_name: String::from(claimed_name),
                idempotency_key: String::from(idempotency_key),
                endpoint: String::from(endpoint),
            })
            .map_err(|error| error.to_string())
    }

    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        idempotency_key: &str,
    ) -> Result<net_api::SaveProfileResponse, String> {
        self.api
            .save_profile(SaveProfileRequest {
                session_chain: self.admin_chain(),
                name: String::from(name),
                description: String::from(description),
                toml: String::from(toml),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn delete_profile(
        &self,
        name: &str,
        idempotency_key: &str,
    ) -> Result<net_api::DeleteProfileResponse, String> {
        self.api
            .delete_profile(DeleteProfileRequest {
                session_chain: self.admin_chain(),
                name: String::from(name),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<net_api::SetConnectivityPausedResponse, String> {
        self.api
            .set_connectivity_paused(SetConnectivityPausedRequest {
                session_chain: self.admin_chain(),
                paused,
                reason: String::from(reason),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "bridge method mirrors request fields for workspace extras"
    )]
    fn read_share_link(
        &self,
        id: &str,
        max_bytes: u64,
    ) -> Result<net_api::ReadShareLinkResponse, String> {
        self.api
            .read_share_link(ReadShareLinkRequest {
                session_chain: self.read_chain(),
                id: String::from(id),
                max_bytes,
            })
            .map_err(|error| error.to_string())
    }

    fn start_resource_transfer(
        &self,
        destination_hex: &str,
        content: &[u8],
    ) -> Result<net_api::StartResourceTransferResponse, String> {
        self.api
            .start_resource_transfer(StartResourceTransferRequest {
                session_chain: self.admin_chain(),
                destination_hex: String::from(destination_hex),
                content: content.to_vec(),
            })
            .map_err(|error| error.to_string())
    }

    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
        idempotency_key: &str,
    ) -> Result<net_api::WorkflowCallResponse, String> {
        let chain = if net_api::workflow_operation_is_read_only(operation) {
            self.read_chain()
        } else {
            self.admin_chain()
        };
        self.api
            .workflow_call(net_api::WorkflowCallRequest {
                session_chain: chain,
                operation: String::from(operation),
                args_json: String::from(args_json),
                payload: payload.to_vec(),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
        idempotency_key: &str,
    ) -> Result<net_api::InstallPluginResponse, String> {
        self.api
            .install_plugin(InstallPluginRequest {
                session_chain: self.admin_chain(),
                manifest_path: String::from(manifest_path),
                wasm_path: String::from(wasm_path),
                token_chain_hex: token_chain_hex.to_vec(),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn get_dns_policy(&self) -> Result<net_api::GetDnsPolicyResponse, String> {
        self.api
            .get_dns_policy(GetDnsPolicyRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        idempotency_key: &str,
    ) -> Result<net_api::UpdateDnsBlocklistResponse, String> {
        self.api
            .update_dns_blocklist(UpdateDnsBlocklistRequest {
                session_chain: self.admin_chain(),
                blocklist_text: String::from(blocklist_text),
                allowlist_text: String::from(allowlist_text),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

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
    ) -> Result<net_api::MutateWorkspaceExtrasResponse, String> {
        self.api
            .mutate_workspace_extras(MutateWorkspaceExtrasRequest {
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
            .map_err(|error| error.to_string())
    }

    fn list_workloads(&self) -> Result<net_api::ListWorkloadsResponse, String> {
        self.api
            .list_workloads(ListWorkloadsRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn shutdown(&self) -> Result<ShutdownResponse, String> {
        if self.shutdown.is_requested() {
            return Ok(ShutdownResponse {
                completed: true,
                steps: vec![String::from("shutdown_already_requested")],
            });
        }
        let steps = self
            .api
            .state()
            .shutdown_all()
            .map_err(|error| error.to_string())?;
        self.shutdown.request();
        Ok(ShutdownResponse {
            completed: true,
            steps,
        })
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<net_api::OperationHandle, String> {
        self.api
            .workload_action(WorkloadActionRequest {
                session_chain: self.admin_chain(),
                workload_id: String::from(workload_id),
                action: String::from(action),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn get_operation(&self, operation_id: &str) -> Result<net_api::OperationHandle, String> {
        let response = self
            .api
            .get_operation(GetOperationRequest {
                session_chain: self.read_chain(),
                operation_id: String::from(operation_id),
            })
            .map_err(|error| error.to_string())?;
        response
            .operation
            .ok_or_else(|| format!("operation not found: {operation_id}"))
    }

    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<net_api::EmergencyStopResponse, String> {
        self.api
            .emergency_stop(EmergencyStopRequest {
                session_chain: self.admin_chain(),
                reason: String::from(reason),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn log_tail(&self, max_lines: u32) -> Result<net_api::LogTailResponse, String> {
        self.api
            .log_tail(LogTailRequest {
                session_chain: self.read_chain(),
                max_lines,
            })
            .map_err(|error| error.to_string())
    }

    fn subscribe(&self, after_sequence: u64) -> Result<Vec<net_api::ApiEvent>, String> {
        let stream = self
            .api
            .subscribe(SubscribeRequest {
                session_chain: self.read_chain(),
                after_sequence,
            })
            .map_err(|error| error.to_string())?;
        collect_events(stream)
    }

    fn doctor(&self, repair: bool) -> Result<net_api::DoctorResponse, String> {
        let chain = if repair {
            self.admin_chain()
        } else {
            self.read_chain()
        };
        self.api
            .doctor(DoctorRequest {
                session_chain: chain,
                repair,
            })
            .map_err(|error| error.to_string())
    }

    fn list_delegations(&self) -> Result<net_api::ListDelegationsResponse, String> {
        self.api
            .list_delegations(ListDelegationsRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<net_api::RevokeDelegationResponse, String> {
        self.api
            .revoke_delegation(RevokeDelegationRequest {
                session_chain: self.admin_chain(),
                delegation_id: String::from(delegation_id),
                idempotency_key: String::from(idempotency_key),
            })
            .map_err(|error| error.to_string())
    }

    fn leak_test(&self) -> Result<net_api::LeakTestResponse, String> {
        self.api
            .leak_test(LeakTestRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn send_message(
        &self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
    ) -> Result<net_api::SendMessageResponse, String> {
        self.api
            .send_message(SendMessageRequest {
                session_chain: self.admin_chain(),
                destination: String::from(destination),
                body: String::from(body),
                expires_in_secs,
            })
            .map_err(|error| error.to_string())
    }

    fn list_messages(&self) -> Result<net_api::ListMessagesResponse, String> {
        self.api
            .list_messages(ListMessagesRequest {
                session_chain: self.read_chain(),
            })
            .map_err(|error| error.to_string())
    }

    fn mark_messages_read(
        &self,
        message_ids: &[String],
    ) -> Result<net_api::MarkMessagesReadResponse, String> {
        self.api
            .mark_messages_read(MarkMessagesReadRequest {
                session_chain: self.read_chain(),
                message_ids: message_ids.to_vec(),
            })
            .map_err(|error| error.to_string())
    }

    fn transmit_messages(
        &self,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<net_api::TransmitMessagesResponse, String> {
        self.api
            .transmit_messages(TransmitMessagesRequest {
                session_chain: self.admin_chain(),
                now_ms,
                max_frames,
            })
            .map_err(|error| error.to_string())
    }

    fn ingest_message_frames(
        &self,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<net_api::IngestMessageFramesResponse, String> {
        self.api
            .ingest_message_frames(IngestMessageFramesRequest {
                session_chain: self.admin_chain(),
                frames: frames.to_vec(),
                now_ms,
            })
            .map_err(|error| error.to_string())
    }
}

/// Loopback HTTP server serving the shared UI bundle and authenticated local
/// API bridge for `netd --web`.
pub struct WebServer {
    /// Bound loopback TCP listener.
    listener: TcpListener,
    /// Shared HTTP handler.
    handler: Arc<WebHandler<NodeWebAuthorizer, NodeWebBackend>>,
    /// Active connection counter enforcing a bounded worker budget.
    active_connections: Arc<AtomicUsize>,
    /// Shared shutdown signal observed after a shutdown response is written.
    shutdown: Arc<ShutdownController>,
}

impl fmt::Debug for WebServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebServer")
            .field("listener", &self.listener)
            .finish_non_exhaustive()
    }
}

impl WebServer {
    /// Binds the loopback web server for an enabled [`WebPolicy`].
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebDisabled`] when web mode is off, or
    /// [`DaemonError::Io`] when the loopback port cannot be bound.
    pub fn bind(
        policy: WebPolicy,
        api: Arc<NodeApi<DaemonState>>,
        read_only_chain: Vec<u8>,
        admin_chain: Vec<u8>,
        shutdown: Arc<ShutdownController>,
    ) -> Result<Self, DaemonError> {
        if !policy.is_enabled() {
            return Err(DaemonError::WebDisabled);
        }
        let addr = SocketAddr::from((policy.bind_addr(), policy.port()));
        let listener = TcpListener::bind(addr)
            .map_err(|error| DaemonError::Io(format!("web bind {addr} failed: {error}")))?;
        let authorizer = NodeWebAuthorizer::new(policy);
        let backend = Arc::new(NodeWebBackend::new(
            api,
            read_only_chain,
            admin_chain,
            Arc::clone(&shutdown),
        ));
        let handler = Arc::new(WebHandler::new(authorizer, backend));
        Ok(Self {
            listener,
            handler,
            active_connections: Arc::new(AtomicUsize::new(0)),
            shutdown,
        })
    }

    /// Returns the bound socket address.
    ///
    /// # Errors
    ///
    /// Returns socket metadata I/O errors.
    pub fn local_addr(&self) -> Result<SocketAddr, DaemonError> {
        self.listener
            .local_addr()
            .map_err(|error| DaemonError::Io(error.to_string()))
    }

    /// Accepts and serves loopback HTTP connections until the listener fails.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Io`] on accept failures.
    pub fn serve_forever(&self) -> Result<(), DaemonError> {
        for incoming in self.listener.incoming() {
            let stream = incoming.map_err(|error| DaemonError::Io(error.to_string()))?;
            if stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .is_err()
            {
                continue;
            }
            if stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .is_err()
            {
                continue;
            }
            let previous = self.active_connections.fetch_add(1, Ordering::Relaxed);
            if previous >= MAX_WEB_CONNECTIONS {
                let _rejected = self.active_connections.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let handler = Arc::clone(&self.handler);
            let active = Arc::clone(&self.active_connections);
            let shutdown = Arc::clone(&self.shutdown);
            let _worker = std::thread::spawn(move || {
                let _outcome = net_ui::serve_connection(&handler, stream);
                if shutdown.is_requested() {
                    shutdown.mark_response_flushed();
                }
                let _finished = active.fetch_sub(1, Ordering::Relaxed);
            });
        }
        Ok(())
    }
}
