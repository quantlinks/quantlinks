// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Tonic server wrapper for `NodeApi`.

use alloc::boxed::Box;
use alloc::format;
use alloc::sync::Arc;
use core::future::Future;
use core::marker::PhantomData;
use core::pin::Pin;
use core::task::{Context, Poll};

use tonic::server::{Grpc, NamedService, ServerStreamingService, UnaryService};
use tonic::{Request, Response, Status};
use tonic_prost::ProstCodec;
use tower_service::Service;

use crate::error::ApiError;
use crate::messages::{
    ApiEvent, ApplyConfigRequest, ApplyConfigResponse, ApplyUpdateRequest, ApplyUpdateResponse,
    AuthorizeSupportReaderRequest, ConfigPlanResponse, CreateSupportInviteRequest,
    DeleteProfileRequest, DeleteProfileResponse, DiagnosticsSnapshot, DoctorRequest,
    DoctorResponse, EmergencyStopRequest, EmergencyStopResponse, ExplainConfigRequest,
    ExplainConfigResponse, GetDiagnosticsRequest, GetDnsPolicyRequest, GetDnsPolicyResponse,
    GetNodeStatusRequest, GetOperationRequest, GetOperationResponse, GetWorkspaceRequest,
    GetWorkspaceResponse, GrantTelemetryConsentRequest, IngestMessageFramesRequest,
    IngestMessageFramesResponse, InstallPluginRequest, InstallPluginResponse, LeakTestRequest,
    LeakTestResponse, ListDelegationsRequest, ListDelegationsResponse, ListMessagesRequest,
    ListMessagesResponse, ListSupportBundlesRequest, ListSupportBundlesResponse,
    ListWorkloadsRequest, ListWorkloadsResponse, LogTailRequest, LogTailResponse,
    MarkMessagesReadRequest, MarkMessagesReadResponse, MutateContactRequest, MutateContactResponse,
    MutateWorkspaceExtrasRequest, MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle,
    PlanConfigRequest, PlanUpdateRequest, PrepareSupportBundleRequest, ReadShareLinkRequest,
    ReadShareLinkResponse, ReadSupportBundleAsAgentRequest, RevokeDelegationRequest,
    RevokeDelegationResponse, RevokeSupportReaderRequest, RevokeTelemetryConsentRequest,
    SaveProfileRequest, SaveProfileResponse, SendMessageRequest, SendMessageResponse,
    SetConnectivityPausedRequest, SetConnectivityPausedResponse, SubscribeRequest,
    SupportAgentBundleInfo, SupportBundlePreviewResponse, SupportInboxActionResponse,
    SyncFolderExchangeRequest, SyncFolderExchangeResponse, TelemetryConsentInfo,
    TransmitMessagesRequest, TransmitMessagesResponse, UpdateDnsBlocklistRequest,
    UpdateDnsBlocklistResponse, UpdatePlanResponse, WorkflowCallRequest, WorkflowCallResponse,
    WorkloadActionRequest, WriteSupportBundleRequest, WriteSupportBundleResponse,
};
use crate::service::{
    ApiStateSource, EventStream, MAX_WORKFLOW_ARGS_BYTES, MAX_WORKFLOW_PAYLOAD_BYTES, NodeApi,
};

/// gRPC decode limit for `WorkflowCall`, leaving room for the session chain.
const MAX_WORKFLOW_MESSAGE_BYTES: usize =
    MAX_WORKFLOW_PAYLOAD_BYTES + MAX_WORKFLOW_ARGS_BYTES + 1_048_576;

/// Service name for tonic routing.
pub const NODE_API_SERVICE_NAME: &str = "quantlinks.api.v1.NodeApi";

/// Unary adapter around a synchronous API method.
struct UnaryAdapter<Req, Resp, F> {
    /// Handler closure.
    handler: F,
    /// Marker for request/response types.
    marker: PhantomData<(Req, Resp)>,
}

impl<Req, Resp, F> UnaryAdapter<Req, Resp, F> {
    /// Creates a unary adapter.
    const fn new(handler: F) -> Self {
        Self {
            handler,
            marker: PhantomData,
        }
    }
}

impl<Req, Resp, F> UnaryService<Req> for UnaryAdapter<Req, Resp, F>
where
    Req: Send + 'static,
    Resp: Send + 'static,
    F: FnMut(Req) -> Result<Resp, ApiError> + Send + 'static,
{
    type Response = Resp;
    type Future = Pin<Box<dyn Future<Output = Result<Response<Resp>, Status>> + Send>>;

    fn call(&mut self, request: Request<Req>) -> Self::Future {
        let result = (self.handler)(request.into_inner());
        Box::pin(async move { result.map(Response::new).map_err(|error| error.to_status()) })
    }
}

/// Server-streaming adapter around the synchronous subscribe method.
struct StreamAdapter<Req, F> {
    /// Handler closure.
    handler: F,
    /// Marker for request type.
    marker: PhantomData<Req>,
}

impl<Req, F> StreamAdapter<Req, F> {
    /// Creates a stream adapter.
    const fn new(handler: F) -> Self {
        Self {
            handler,
            marker: PhantomData,
        }
    }
}

impl<Req, F> ServerStreamingService<Req> for StreamAdapter<Req, F>
where
    Req: Send + 'static,
    F: FnMut(Req) -> Result<EventStream, ApiError> + Send + 'static,
{
    type Response = ApiEvent;
    type ResponseStream = EventStream;
    type Future = Pin<Box<dyn Future<Output = Result<Response<EventStream>, Status>> + Send>>;

    fn call(&mut self, request: Request<Req>) -> Self::Future {
        let result = (self.handler)(request.into_inner());
        Box::pin(async move { result.map(Response::new).map_err(|error| error.to_status()) })
    }
}

/// Tonic server service wrapping `NodeApi`.
pub struct NodeApiServer<S: ApiStateSource> {
    /// Shared API implementation.
    api: Arc<NodeApi<S>>,
}

impl<S: ApiStateSource> Clone for NodeApiServer<S> {
    fn clone(&self) -> Self {
        Self {
            api: Arc::clone(&self.api),
        }
    }
}

impl<S: ApiStateSource> core::fmt::Debug for NodeApiServer<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NodeApiServer")
            .field("service", &NODE_API_SERVICE_NAME)
            .finish()
    }
}

impl<S: ApiStateSource> NodeApiServer<S> {
    /// Creates a tonic server wrapper.
    #[must_use]
    pub fn new(api: NodeApi<S>) -> Self {
        Self { api: Arc::new(api) }
    }
}

impl<S: ApiStateSource> NamedService for NodeApiServer<S> {
    const NAME: &'static str = NODE_API_SERVICE_NAME;
}

impl<S, B> Service<http::Request<B>> for NodeApiServer<S>
where
    S: ApiStateSource + 'static,
    B: http_body::Body + Send + 'static,
    B::Error: Into<tonic::codegen::StdError> + Send,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = core::convert::Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "tonic dispatch lists every NodeApi RPC route"
    )]
    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        let path = request.uri().path().to_string();
        let api = Arc::clone(&self.api);
        Box::pin(async move {
            let response = match path.as_str() {
                "/quantlinks.api.v1.NodeApi/MutateContact" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        MutateContactResponse,
                        MutateContactRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.mutate_contact(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/SaveProfile" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<SaveProfileResponse, SaveProfileRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.save_profile(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/DeleteProfile" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        DeleteProfileResponse,
                        DeleteProfileRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.delete_profile(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/SetConnectivityPaused" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SetConnectivityPausedResponse,
                        SetConnectivityPausedRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.set_connectivity_paused(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/SyncFolderExchange" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SyncFolderExchangeResponse,
                        SyncFolderExchangeRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.sync_folder_exchange(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/ReadShareLink" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        ReadShareLinkResponse,
                        ReadShareLinkRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.read_share_link(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/InstallPlugin" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        InstallPluginResponse,
                        InstallPluginRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.install_plugin(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/GetDnsPolicy" => {
                    let mut grpc = Grpc::new(
                        ProstCodec::<GetDnsPolicyResponse, GetDnsPolicyRequest>::default(),
                    );
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.get_dns_policy(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/UpdateDnsBlocklist" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        UpdateDnsBlocklistResponse,
                        UpdateDnsBlocklistRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.update_dns_blocklist(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/MutateWorkspaceExtras" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        MutateWorkspaceExtrasResponse,
                        MutateWorkspaceExtrasRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.mutate_workspace_extras(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/GetWorkspace" => {
                    let mut grpc = Grpc::new(
                        ProstCodec::<GetWorkspaceResponse, GetWorkspaceRequest>::default(),
                    );
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.get_workspace(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/GetNodeStatus" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<NodeStatus, GetNodeStatusRequest>::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.get_node_status(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/Subscribe" => {
                    let mut grpc = Grpc::new(ProstCodec::<ApiEvent, SubscribeRequest>::default());
                    grpc.server_streaming(
                        StreamAdapter::new(move |req| api.subscribe(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/PlanConfig" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<ConfigPlanResponse, PlanConfigRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.plan_config(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/ApplyConfig" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<ApplyConfigResponse, ApplyConfigRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.apply_config(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/ListWorkloads" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        ListWorkloadsResponse,
                        ListWorkloadsRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.list_workloads(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/WorkloadAction" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<OperationHandle, WorkloadActionRequest>::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.workload_action(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/GetOperation" => {
                    let mut grpc = Grpc::new(
                        ProstCodec::<GetOperationResponse, GetOperationRequest>::default(),
                    );
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.get_operation(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/EmergencyStop" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        EmergencyStopResponse,
                        EmergencyStopRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.emergency_stop(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/LogTail" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<LogTailResponse, LogTailRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.log_tail(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/ExplainConfig" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        ExplainConfigResponse,
                        ExplainConfigRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.explain_config(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/Doctor" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<DoctorResponse, DoctorRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.doctor(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/PlanUpdate" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<UpdatePlanResponse, PlanUpdateRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.plan_update(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/ApplyUpdate" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<ApplyUpdateResponse, ApplyUpdateRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.apply_update(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/GetDiagnostics" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        DiagnosticsSnapshot,
                        GetDiagnosticsRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.get_diagnostics(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/GrantTelemetryConsent" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        TelemetryConsentInfo,
                        GrantTelemetryConsentRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.grant_telemetry_consent(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/RevokeTelemetryConsent" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        TelemetryConsentInfo,
                        RevokeTelemetryConsentRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.revoke_telemetry_consent(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/PrepareSupportBundle" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SupportBundlePreviewResponse,
                        PrepareSupportBundleRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.prepare_support_bundle(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/WriteSupportBundle" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        WriteSupportBundleResponse,
                        WriteSupportBundleRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.write_support_bundle(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/CreateSupportInvite" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SupportInboxActionResponse,
                        CreateSupportInviteRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.create_support_invite(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/AuthorizeSupportReader" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SupportInboxActionResponse,
                        AuthorizeSupportReaderRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.authorize_support_reader(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/RevokeSupportReader" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SupportInboxActionResponse,
                        RevokeSupportReaderRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.revoke_support_reader(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/ListSupportBundles" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        ListSupportBundlesResponse,
                        ListSupportBundlesRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.list_support_bundles(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/ReadSupportBundleAsAgent" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        SupportAgentBundleInfo,
                        ReadSupportBundleAsAgentRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.read_support_bundle_as_agent(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/ListDelegations" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        ListDelegationsResponse,
                        ListDelegationsRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.list_delegations(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/RevokeDelegation" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        RevokeDelegationResponse,
                        RevokeDelegationRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.revoke_delegation(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/LeakTest" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<LeakTestResponse, LeakTestRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.leak_test(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/SendMessage" => {
                    let mut grpc =
                        Grpc::new(ProstCodec::<SendMessageResponse, SendMessageRequest>::default());
                    grpc.unary(UnaryAdapter::new(move |req| api.send_message(req)), request)
                        .await
                }
                "/quantlinks.api.v1.NodeApi/ListMessages" => {
                    let mut grpc = Grpc::new(
                        ProstCodec::<ListMessagesResponse, ListMessagesRequest>::default(),
                    );
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.list_messages(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/MarkMessagesRead" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        MarkMessagesReadResponse,
                        MarkMessagesReadRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.mark_messages_read(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/TransmitMessages" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        TransmitMessagesResponse,
                        TransmitMessagesRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.transmit_messages(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/IngestMessageFrames" => {
                    let mut grpc = Grpc::new(ProstCodec::<
                        IngestMessageFramesResponse,
                        IngestMessageFramesRequest,
                    >::default());
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.ingest_message_frames(req)),
                        request,
                    )
                    .await
                }
                "/quantlinks.api.v1.NodeApi/WorkflowCall" => {
                    let mut grpc = Grpc::new(
                        ProstCodec::<WorkflowCallResponse, WorkflowCallRequest>::default(),
                    )
                    .max_decoding_message_size(MAX_WORKFLOW_MESSAGE_BYTES);
                    grpc.unary(
                        UnaryAdapter::new(move |req| api.workflow_call(req)),
                        request,
                    )
                    .await
                }
                _ => Status::unimplemented(format!("unknown NodeApi method {path}")).into_http(),
            };
            Ok(response)
        })
    }
}
