# quantlinks API reference

Generated from `crates/net-api/proto/quantlinks_api.proto`.

## Service `quantlinks.api.v1.NodeApi`

| RPC | Request | Response |
| --- | --- | --- |
| `GetNodeStatus` | `GetNodeStatusRequest` | `NodeStatus` |
| `Subscribe` | `SubscribeRequest` | `stream ApiEvent` |
| `PlanConfig` | `PlanConfigRequest` | `ConfigPlanResponse` |
| `ApplyConfig` | `ApplyConfigRequest` | `ApplyConfigResponse` |
| `ListWorkloads` | `ListWorkloadsRequest` | `ListWorkloadsResponse` |
| `WorkloadAction` | `WorkloadActionRequest` | `OperationHandle` |
| `GetOperation` | `GetOperationRequest` | `GetOperationResponse` |
| `EmergencyStop` | `EmergencyStopRequest` | `EmergencyStopResponse` |
| `LogTail` | `LogTailRequest` | `LogTailResponse` |
| `ExplainConfig` | `ExplainConfigRequest` | `ExplainConfigResponse` |
| `Doctor` | `DoctorRequest` | `DoctorResponse` |
| `PlanUpdate` | `PlanUpdateRequest` | `UpdatePlanResponse` |
| `ApplyUpdate` | `ApplyUpdateRequest` | `ApplyUpdateResponse` |
| `GetDiagnostics` | `GetDiagnosticsRequest` | `DiagnosticsSnapshot` |
| `PrepareSupportBundle` | `PrepareSupportBundleRequest` | `SupportBundlePreviewResponse` |
| `WriteSupportBundle` | `WriteSupportBundleRequest` | `WriteSupportBundleResponse` |
| `ListDelegations` | `ListDelegationsRequest` | `ListDelegationsResponse` |
| `RevokeDelegation` | `RevokeDelegationRequest` | `RevokeDelegationResponse` |
| `LeakTest` | `LeakTestRequest` | `LeakTestResponse` |

## Subscribe event classes

`Subscribe` is the single server-streaming push RPC. `ApiEvent.class` covers:

- `EVENT_CLASS_PEER_PATH` (`peer_path`)
- `EVENT_CLASS_WORKLOAD_TRANSITION` (`workload_transition`)
- `EVENT_CLASS_TRANSFER_PROGRESS` (`transfer_progress`)
- `EVENT_CLASS_MEDIA_STATE` (`media_state`)
- `EVENT_CLASS_PLUGIN_LIFECYCLE` (`plugin_lifecycle`)
- `EVENT_CLASS_LOG_TAIL` (`log_tail`)
- `EVENT_CLASS_AIRTIME_UTILIZATION` (`airtime_utilization`)
- `EVENT_CLASS_DUTY_CYCLE_COMPLIANCE` (`duty_cycle_compliance`)
- `EVENT_CLASS_QUEUE_DEPTH` (`queue_depth`)
- `EVENT_CLASS_PATH_CHURN` (`path_churn`)
- `EVENT_CLASS_TIME_TO_COMPLETE` (`time_to_complete`)
- `EVENT_CLASS_SUITE_STATUS` (`suite_status`)
- `EVENT_CLASS_CONTACT_WINDOW` (`contact_window`)
- `EVENT_CLASS_POLICY_PROVENANCE` (`policy_provenance`)
- `EVENT_CLASS_EMERGENCY_STOP` (`emergency_stop`)

## Messages

- `AirtimeEvent`
- `ApiEvent`
- `ApplyConfigResponse`
- `ApplyUpdateRequest`
- `ApplyUpdateResponse`
- `ConfigChange`
- `ConfigExplainEntry`
- `ConfigPlanResponse`
- `ContactWindowEvent`
- `DelegationDisclosure`
- `DelegationEffect`
- `DelegationProvenance`
- `DelegationRecord`
- `DiagnosticsMetric`
- `DiagnosticsMetricLabel`
- `DiagnosticsService`
- `DiagnosticsSnapshot`
- `DiagnosticsSubsystem`
- `DiagnosticsUpdateSummary`
- `DoctorResponse`
- `DutyCycleEvent`
- `EmergencyStopEvent`
- `EmergencyStopResponse`
- `GetDiagnosticsRequest`
- `GetNodeStatusRequest`
- `LeakCheckResult`
- `LeakTestRequest`
- `LeakTestResponse`
- `ListDelegationsRequest`
- `ListDelegationsResponse`
- `LogLine`
- `LogTailEvent`
- `MediaStateEvent`
- `NodeStatus`
- `OperationHandle`
- `PathChurnEvent`
- `PeerPathEvent`
- `PlanUpdateRequest`
- `PluginLifecycleEvent`
- `PolicyProvenanceEvent`
- `PrepareSupportBundleRequest`
- `QueueDepthEvent`
- `RevokeDelegationRequest`
- `RevokeDelegationResponse`
- `SubscribeRequest`
- `SuiteStatusEvent`
- `SupportBundlePreviewResponse`
- `SupportRedactionCount`
- `SupportRedactionSummary`
- `TimeToCompleteEvent`
- `TransferProgressEvent`
- `UpdateDiffEntry`
- `UpdateInstalledRelease`
- `UpdatePlanResponse`
- `WorkloadStatus`
- `WorkloadTransitionEvent`
- `WriteSupportBundleRequest`
- `WriteSupportBundleResponse`

## JSON transcoding

Webview clients use the same proto3 messages with serde JSON field names; `session_chain` bytes are represented as byte arrays.
