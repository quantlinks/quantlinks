# quantlinks API reference

Generated from `crates/net-api/proto/quantlinks_api.proto`.

## Authentication and scopes

Every RPC carries an encoded E1 pq-UCAN `session_chain` scoped to `session:read`, `session:config`, `session:workload`, `session:emergency`, or the separate owner capability `telemetry:owner` (admin chain only; the read-only chain cannot change telemetry consent). The daemon mints a per-launch bearer token and scoped admin/read-only chains in its user-private session file; the loopback web bridge and desktop shell inject them server-side and never expose them to renderer code. Chain verification enforces attenuation, lease time confidence, and revocation; mutating RPCs require the matching scope and write idempotency keys.

## Service `quantlinks.api.v1.NodeApi`

| RPC | Scope | Request | Response | Description |
| --- | --- | --- | --- | --- |
| `GetNodeStatus` | `session:read` | `GetNodeStatusRequest` | `NodeStatus` | Read node role, envelope, preset, generation, peers, queue, airtime, suite, contact window, and policy provenance. |
| `GetWorkspace` | `session:read` | `GetWorkspaceRequest` | `GetWorkspaceResponse` | Read persisted local contacts, saved profiles, and pause intent. |
| `MutateContact` | `session:config` | `MutateContactRequest` | `MutateContactResponse` | Upsert, verify, block, remove, or refresh signed service descriptors for a local contact preference record. |
| `SaveProfile` | `session:config` | `SaveProfileRequest` | `SaveProfileResponse` | Save or replace a validated local connection profile. |
| `DeleteProfile` | `session:config` | `DeleteProfileRequest` | `DeleteProfileResponse` | Delete a saved local connection profile. |
| `SetConnectivityPaused` | `session:config` | `SetConnectivityPausedRequest` | `SetConnectivityPausedResponse` | Persist connectivity pause intent and reason for fail-safe startup behavior. |
| `MutateWorkspaceExtras` | `session:config` | `MutateWorkspaceExtrasRequest` | `MutateWorkspaceExtrasResponse` | Create or delete local file/site share-link descriptors and sync-folder metadata, rotate invites, or resolve recorded sync conflicts. |
| `GetDnsPolicy` | `session:read` | `GetDnsPolicyRequest` | `GetDnsPolicyResponse` | Read persisted DNS blocklist/allowlist policy plus live stub and forwarder counters. |
| `UpdateDnsBlocklist` | `session:config` | `UpdateDnsBlocklistRequest` | `UpdateDnsBlocklistResponse` | Validate and persist DNS blocklist/allowlist rules with immediate stub enforcement. |
| `InstallPlugin` | `session:config` | `InstallPluginRequest` | `InstallPluginResponse` | Install a signed plugin manifest and wasm component from host-local files, persist them, verify the bound pq-UCAN token chain, and start the sandboxed plugin. |
| `ReadShareLink` | `session:read` | `ReadShareLinkRequest` | `ReadShareLinkResponse` | Read bounded file or site content for a persisted share-link descriptor with size limit and content digest. |
| `SyncFolderExchange` | `session:config` | `SyncFolderExchangeRequest` | `SyncFolderExchangeResponse` | Create CRDT sync documents for persisted sync folders, append local text, generate delta payloads, and apply remote deltas. |
| `Subscribe` | `session:read` | `SubscribeRequest` | `stream ApiEvent` | Server-stream `ApiEvent` records after a sequence number (one push stream per client). |
| `PlanConfig` | `session:config` | `PlanConfigRequest` | `ConfigPlanResponse` | Plan a desired TOML patch against the expected generation and return typed diffs and implications without mutating state. |
| `ApplyConfig` | `session:config` | `ApplyConfigRequest` | `ApplyConfigResponse` | Apply a reviewed config plan using the expected generation and an idempotency key. |
| `ListWorkloads` | `session:read` | `ListWorkloadsRequest` | `ListWorkloadsResponse` | List role-scoped supervised workloads with lifecycle state, failure cause, and restart count. |
| `WorkloadAction` | `session:workload` | `WorkloadActionRequest` | `OperationHandle` | Start, stop, or restart one workload by idempotency key (requires explicit confirmation in netctl). |
| `GetOperation` | `session:read` | `GetOperationRequest` | `GetOperationResponse` | Fetch the bounded progress handle for a configuration, workload, or update operation. |
| `EmergencyStop` | `session:emergency` | `EmergencyStopRequest` | `EmergencyStopResponse` | Idempotently abort transfers, tear down tunnels, unannounce, restore host routing/resolver/firewall, and clear the transmit queue. |
| `LogTail` | `session:read` | `LogTailRequest` | `LogTailResponse` | Return a bounded log tail (clamped to 1000 response lines). |
| `ExplainConfig` | `session:read` | `ExplainConfigRequest` | `ExplainConfigResponse` | Explain effective configuration keys with their complete ordered provenance chain. |
| `Doctor` | `session:read / session:config` | `DoctorRequest` | `DoctorResponse` | Inspect or repair journaled host-network state (`session:read` for inspect, `session:config` for repair). |
| `PlanUpdate` | `session:config` | `PlanUpdateRequest` | `UpdatePlanResponse` | Verify a signed release manifest (inline or checked-in signed manifest JSON) and return the anti-rollback plan and diff without mutating slots. |
| `ApplyUpdate` | `session:config` | `ApplyUpdateRequest` | `ApplyUpdateResponse` | Apply a reviewed signed release update from inline bytes, a bounded local artifact path, or an allowlisted URL; activates only after health checks and rolls back on failure. |
| `GetDiagnostics` | `session:read` | `GetDiagnosticsRequest` | `DiagnosticsSnapshot` | Return service metadata, subsystems, collected metrics, qlog retention counters, logs, update state, and workload/subscriber counts. |
| `GrantTelemetryConsent` | `telemetry:owner` | `GrantTelemetryConsentRequest` | `TelemetryConsentInfo` | Grant opt-in telemetry consent for an explicit scope and expiry after owner-scoped step-up authorization. |
| `RevokeTelemetryConsent` | `telemetry:owner` | `RevokeTelemetryConsentRequest` | `TelemetryConsentInfo` | Revoke telemetry consent immediately and clear persisted owner grant state. |
| `PrepareSupportBundle` | `session:config` | `PrepareSupportBundleRequest` | `SupportBundlePreviewResponse` | Assemble and defensively redact support-bundle artifacts and return digest/redaction preview for review. |
| `WriteSupportBundle` | `session:config` | `WriteSupportBundleRequest` | `WriteSupportBundleResponse` | Write a reviewed support bundle after matching its expected digest, naming the reviewer, and using an idempotency key. |
| `CreateSupportInvite` | `session:config` | `CreateSupportInviteRequest` | `SupportInboxActionResponse` | Create a one-use expiring support-inbox invite for a named recipient reader. |
| `AuthorizeSupportReader` | `session:config` | `AuthorizeSupportReaderRequest` | `SupportInboxActionResponse` | Authorize or replace an expiring scoped support-inbox reader capability. |
| `RevokeSupportReader` | `session:config` | `RevokeSupportReaderRequest` | `SupportInboxActionResponse` | Revoke one support-inbox reader capability immediately. |
| `ListSupportBundles` | `session:read` | `ListSupportBundlesRequest` | `ListSupportBundlesResponse` | List support-inbox bundle metadata visible to one authorized reader. |
| `ReadSupportBundleAsAgent` | `support:consume` | `ReadSupportBundleAsAgentRequest` | `SupportAgentBundleInfo` | Consume one authorized one-time bundle read and return an untrusted-content agent envelope with tool calls disabled. |
| `ListDelegations` | `session:read` | `ListDelegationsRequest` | `ListDelegationsResponse` | List pending capability delegations as effect previews with provenance, scopes, and disclosure metadata (never raw tokens). |
| `RevokeDelegation` | `session:config` | `RevokeDelegationRequest` | `RevokeDelegationResponse` | Revoke one pending delegation by idempotency key; future use is rejected immediately. |
| `LeakTest` | `session:read` | `LeakTestRequest` | `LeakTestResponse` | Run resolver/route/kill-switch leak checks and return per-check results. |
| `SendMessage` | `session:config` | `SendMessageRequest` | `SendMessageResponse` | Send a cross-envelope message; the daemon automatically selects E0 store-and-forward parcels, an E3+ direct stream, or a learned E0 peer route. |
| `ListMessages` | `session:read` | `ListMessagesRequest` | `ListMessagesResponse` | List inbound, outbound, and relayed messages with envelope, status, and store-and-forward location/quota/expiry state. |
| `MarkMessagesRead` | `session:read` | `MarkMessagesReadRequest` | `MarkMessagesReadResponse` | Mark listed inbound messages as read and queue one read receipt per newly acknowledged message. |
| `TransmitMessages` | `session:config` | `TransmitMessagesRequest` | `TransmitMessagesResponse` | Drain due queued messages into canonical E0 parcel frames or direct-stream frames for transport/radio delivery. |
| `IngestMessageFrames` | `session:config` | `IngestMessageFramesRequest` | `IngestMessageFramesResponse` | Ingest inbound frames, reassemble E0 parcels, deliver local messages to the inbox, and automatically relay messages addressed to other peers across envelopes. |
| `EnqueueDelegation` | `session:config` | `EnqueueDelegationRequest` | `EnqueueDelegationResponse` | Enqueue one pending capability delegation effect preview for operator review, persisted under the state directory. |
| `ShareSupportBundle` | `session:config` | `ShareSupportBundleRequest` | `SupportShareInfo` | Verify a signed support inbox invite, seal and sign a reviewed bundle for private sharing, and return the signed transport message and verification code. |
| `SubmitSupportSubmission` | `session:config` | `SubmitSupportSubmissionRequest` | `SupportSubmissionInfo` | Verify a signed support transport submission and admit its one-time encrypted bundle into the local support inbox. |
| `StartResourceTransfer` | `session:config` | `StartResourceTransferRequest` | `StartResourceTransferResponse` | Start an outbound constrained resumable resource transfer to a mesh endpoint. |
| `BeginFastPathRendezvous` | `session:config` | `BeginFastPathRendezvousRequest` | `FastPathRendezvousInfo` | Begin a direct-versus-relay fast-path rendezvous exchange and return the encoded offer message. |
| `ApplyFastPathRendezvous` | `session:config` | `ApplyFastPathRendezvousRequest` | `FastPathRendezvousInfo` | Apply a peer rendezvous answer, attempt optional direct UDP hole-punch confirmation, and select direct or relay path. |
| `WorkflowCall` | `session:read / session:config` | `WorkflowCallRequest` | `WorkflowCallResponse` | Invoke a named daemon workflow operation with JSON arguments and an optional binary payload (`session:read` for read-only operations, `session:config` and an idempotency key otherwise). |

## Control actions

| Action | Surface | Mutating | Confirm | Idempotency | Audit | Scope |
| --- | --- | --- | --- | --- | --- | --- |
| `GetNodeStatus` | `overview` | false | false | false | false | `session:read` |
| `GetWorkspace` | `overview` | false | false | false | false | `session:read` |
| `MutateContact` | `workspace` | true | false | true | true | `session:config` |
| `SaveProfile` | `workspace` | true | false | true | true | `session:config` |
| `DeleteProfile` | `workspace` | true | false | true | true | `session:config` |
| `SetConnectivityPaused` | `workspace` | true | false | true | true | `session:config` |
| `MutateWorkspaceExtras` | `workspace` | true | false | true | true | `session:config` |
| `GetDnsPolicy` | `network` | false | false | false | false | `session:read` |
| `UpdateDnsBlocklist` | `network` | true | false | true | true | `session:config` |
| `InstallPlugin` | `plugins` | true | true | true | true | `session:config` |
| `ReadShareLink` | `workspace` | false | false | false | true | `session:read` |
| `SyncFolderExchange` | `workspace` | true | false | true | true | `session:config` |
| `Subscribe` | `overview` | false | false | false | false | `session:read` |
| `PlanConfig` | `settings` | false | false | false | true | `session:config` |
| `ApplyConfig` | `settings` | true | true | true | true | `session:config` |
| `ListWorkloads` | `overview` | false | false | false | false | `session:read` |
| `WorkloadAction` | `overview` | true | true | true | true | `session:workload` |
| `GetOperation` | `diagnostics` | false | false | false | false | `session:read` |
| `EmergencyStop` | `overview` | true | true | true | true | `session:emergency` |
| `LogTail` | `diagnostics` | false | false | false | false | `session:read` |
| `ExplainConfig` | `settings` | false | false | false | false | `session:read` |
| `Doctor` | `diagnostics` | true | true | false | true | `session:read / session:config` |
| `PlanUpdate` | `overview` | false | false | false | true | `session:config` |
| `ApplyUpdate` | `overview` | true | true | true | true | `session:config` |
| `GetDiagnostics` | `diagnostics` | false | false | false | false | `session:read` |
| `GrantTelemetryConsent` | `diagnostics` | true | true | false | true | `telemetry:owner` |
| `RevokeTelemetryConsent` | `diagnostics` | true | false | false | true | `telemetry:owner` |
| `PrepareSupportBundle` | `diagnostics` | false | false | false | true | `session:config` |
| `WriteSupportBundle` | `diagnostics` | true | true | true | true | `session:config` |
| `CreateSupportInvite` | `support` | true | false | false | true | `session:config` |
| `AuthorizeSupportReader` | `support` | true | false | false | true | `session:config` |
| `RevokeSupportReader` | `support` | true | false | false | true | `session:config` |
| `ListSupportBundles` | `support` | false | false | false | false | `session:read` |
| `ReadSupportBundleAsAgent` | `support` | true | false | false | false | `support:consume` |
| `ListDelegations` | `security` | false | false | false | false | `session:read` |
| `RevokeDelegation` | `security` | true | true | true | true | `session:config` |
| `LeakTest` | `diagnostics` | false | false | false | false | `session:read` |
| `SendMessage` | `messages` | true | false | false | false | `session:config` |
| `ListMessages` | `messages` | false | false | false | false | `session:read` |
| `MarkMessagesRead` | `messages` | true | false | false | false | `session:read` |
| `TransmitMessages` | `messages` | true | false | false | false | `session:config` |
| `IngestMessageFrames` | `messages` | true | false | false | false | `session:config` |
| `EnqueueDelegation` | `security` | true | false | false | true | `session:config` |
| `ShareSupportBundle` | `support` | false | false | false | true | `session:config` |
| `SubmitSupportSubmission` | `support` | true | false | false | true | `session:config` |
| `StartResourceTransfer` | `diagnostics` | true | false | false | false | `session:config` |
| `BeginFastPathRendezvous` | `diagnostics` | true | false | false | false | `session:config` |
| `ApplyFastPathRendezvous` | `diagnostics` | true | false | false | false | `session:config` |
| `WorkflowCall` | `workspace` | true | false | true | false | `session:read / session:config` |

## Limits and mutation safety

- `LogTail.max_lines` is clamped to `1000` response lines.
- Signed update manifests are limited to 1048576 bytes; inline artifacts to 67108864 bytes; artifact paths to 4096 bytes; allowlisted source URLs to 2048 bytes.
- `ApplyConfig` requires the expected generation and an idempotent request key; stale plans fail instead of overwriting newer state.
- `WorkflowCall.operation` is 1 to 96 bytes of `[a-z0-9_.-]`; `args_json` is limited to 1048576 bytes and `payload` to 16777216 bytes. Operations whose final dot-separated segment is `list`, `get`, `status`, `snapshot`, `read`, `poll`, or `preview` are read-only and bypass the idempotency cache.
- `Subscribe` events carry monotonically increasing `sequence` values; clients resubscribe from the last seen sequence.
- Raw bearer tokens, session chains, keys, and plaintext payloads are never returned by status, explain, diagnostics, or support-bundle preview RPCs.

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

Each message lists its proto3 fields; `bytes session_chain` carries an encoded E1 admin session chain.

### `AirtimeEvent`

Fields: `interface`: `string`, `utilization_permille`: `uint32`, `duty_cycle_permille`: `uint32`, `compliant`: `bool`.

### `ApiEvent`

Fields: `sequence`: `uint64`, `timestamp_ms`: `uint64`, `class`: `EventClass`, `peer_path`: `PeerPathEvent`, `workload`: `WorkloadTransitionEvent`, `transfer`: `TransferProgressEvent`, `media`: `MediaStateEvent`, `plugin`: `PluginLifecycleEvent`, `log_tail`: `LogTailEvent`, `airtime`: `AirtimeEvent`, `duty_cycle`: `DutyCycleEvent`, `queue_depth`: `QueueDepthEvent`, `path_churn`: `PathChurnEvent`, `time_to_complete`: `TimeToCompleteEvent`, `suite`: `SuiteStatusEvent`, `contact_window`: `ContactWindowEvent`, `policy`: `PolicyProvenanceEvent`, `emergency_stop`: `EmergencyStopEvent`.

### `ApplyConfigRequest`

Fields: `session_chain`: `bytes`, `expected_generation`: `uint64`, `desired_toml`: `string`, `idempotency_key`: `string`.

### `ApplyConfigResponse`

Fields: `operation`: `OperationHandle`, `generation`: `uint64`, `changed_keys`: `repeated string`.

### `ApplyFastPathRendezvousRequest`

Fields: `session_chain`: `bytes`, `session_id_hex`: `string`, `peer_message_hex`: `string`, `confirm_candidate`: `string`, `local_bind`: `string`, `probe_timeout_ms`: `uint64`.

### `ApplyUpdateRequest`

Fields: `session_chain`: `bytes`, `signed_manifest_json`: `string`, `artifact`: `bytes`, `artifact_path`: `string`, `idempotency_key`: `string`, `manifest_url`: `string`, `artifact_url`: `string`.

### `ApplyUpdateResponse`

Fields: `activated`: `bool`, `slot`: `string`, `release`: `UpdateInstalledRelease`, `previous`: `UpdateInstalledRelease`, `cause`: `string`, `stored_counter`: `uint64`.

### `AuthorizeSupportReaderRequest`

Fields: `session_chain`: `bytes`, `reader_hex`: `string`, `scopes`: `repeated string`, `ttl_seconds`: `uint64`.

### `BeginFastPathRendezvousRequest`

Fields: `session_chain`: `bytes`, `session_id_hex`: `string`, `local_candidates`: `repeated string`, `relay`: `string`.

### `ConfigChange`

Fields: `key`: `string`, `class`: `string`, `kind`: `string`, `old_value`: `string`, `new_value`: `string`.

### `ConfigExplainEntry`

Fields: `key`: `string`, `value`: `string`, `layers`: `repeated string`.

### `ConfigPlanResponse`

Fields: `expected_generation`: `uint64`, `next_generation`: `uint64`, `changes`: `repeated ConfigChange`, `torn_down_sessions`: `repeated string`, `torn_down_tunnels`: `repeated string`, `predicted_airtime_ms_per_day`: `uint64`, `envelopes_affected`: `repeated string`, `suite_policy_implications`: `repeated string`, `contact_plan_implications`: `repeated string`.

### `ConnectivityStatus`

Fields: `paused`: `bool`, `since_ms`: `uint64`, `reason`: `string`.

### `ContactWindowEvent`

Fields: `peer_id`: `string`, `start_ms`: `uint64`, `end_ms`: `uint64`, `active`: `bool`.

### `CreateSupportInviteRequest`

Fields: `session_chain`: `bytes`, `recipient_hex`: `string`, `verification_code`: `uint32`, `ttl_seconds`: `uint64`.

### `DelegationDisclosure`

Fields: `encoding`: `string`, `cid`: `string`, `byte_range`: `string`.

### `DelegationEffect`

Fields: `action`: `string`, `resource`: `string`, `expires_at_ms`: `uint64`.

### `DelegationProvenance`

Fields: `role`: `string`, `signer`: `string`.

### `DelegationRecord`

Fields: `id`: `string`, `requester`: `string`, `gender`: `string`, `effect`: `DelegationEffect`, `provenance`: `repeated DelegationProvenance`, `scopes`: `repeated string`, `disclosure`: `DelegationDisclosure`.

### `DeleteProfileRequest`

Fields: `session_chain`: `bytes`, `name`: `string`, `idempotency_key`: `string`.

### `DeleteProfileResponse`

Fields: `removed`: `bool`, `profiles`: `repeated WorkspaceProfile`.

### `DiagnosticsMetric`

Fields: `name`: `string`, `labels`: `repeated DiagnosticsMetricLabel`, `kind`: `string`, `value`: `string`.

### `DiagnosticsMetricLabel`

Fields: `key`: `string`, `value`: `string`.

### `DiagnosticsService`

Fields: `name`: `string`, `version`: `string`, `role`: `string`, `pid`: `uint32`, `target`: `string`, `state_dir`: `string`, `telemetry_enabled`: `bool`, `telemetry_mode`: `string`, `update_configured`: `bool`.

### `DiagnosticsSnapshot`

Fields: `service`: `DiagnosticsService`, `config_generation`: `uint64`, `virtual_time_ms`: `uint64`, `subsystems`: `repeated DiagnosticsSubsystem`, `metrics`: `repeated DiagnosticsMetric`, `logs`: `repeated LogLine`, `qlog_retained_records`: `uint64`, `qlog_retained_bytes`: `uint64`, `qlog_anomaly_records`: `uint64`, `qlog_dropped`: `uint64`, `update`: `DiagnosticsUpdateSummary`, `workload_count`: `uint64`, `subscriber_count`: `uint64`, `mesh_paths`: `repeated MeshPathInfo`, `resource_transfers`: `repeated ResourceTransferInfo`, `fast_path_sessions`: `repeated FastPathSessionInfo`, `telemetry_consent`: `TelemetryConsentInfo`, `support_inbox`: `SupportInboxInfo`, `telemetry_ingest`: `TelemetryIngestInfo`, `mesh_link_sessions`: `repeated string`.

### `DiagnosticsSubsystem`

Fields: `name`: `string`, `status`: `string`, `detail`: `string`.

### `DiagnosticsUpdateSummary`

Fields: `configured`: `bool`, `source_configured`: `bool`, `allowed_channel`: `string`, `active_slot`: `string`, `active_release_id`: `string`, `stored_counter`: `uint64`.

### `DnsPolicyStatus`

Fields: `stub_enabled`: `bool`, `listen`: `string`, `upstream`: `string`, `queries`: `uint64`, `blocked`: `uint64`, `forwarded`: `uint64`, `errors`: `uint64`, `blocked_entries`: `uint32`, `allowed_entries`: `uint32`.

### `DoctorRequest`

Fields: `session_chain`: `bytes`, `repair`: `bool`.

### `DoctorResponse`

Fields: `healthy`: `bool`, `restored_from_journal`: `bool`, `restored_generation`: `uint64`, `orphan_routes_removed`: `repeated string`, `resolver_repaired`: `bool`, `firewall_repaired`: `bool`.

### `DutyCycleEvent`

Fields: `interface`: `string`, `used_permille`: `uint32`, `limit_permille`: `uint32`, `compliant`: `bool`.

### `EmergencyStopEvent`

Fields: `reason`: `string`, `completed`: `bool`, `steps`: `repeated string`.

### `EmergencyStopRequest`

Fields: `session_chain`: `bytes`, `reason`: `string`, `idempotency_key`: `string`.

### `EmergencyStopResponse`

Fields: `completed`: `bool`, `steps`: `repeated string`, `identity_preserved`: `bool`, `ledger_preserved`: `bool`.

### `EnqueueDelegationRequest`

Fields: `session_chain`: `bytes`, `delegation`: `DelegationRecord`.

### `EnqueueDelegationResponse`

Fields: `enqueued`: `bool`, `id`: `string`.

### `ExplainConfigRequest`

Fields: `session_chain`: `bytes`.

### `ExplainConfigResponse`

Fields: `entries`: `repeated ConfigExplainEntry`.

### `FastPathRendezvousInfo`

Fields: `session_id_hex`: `string`, `offer_message_hex`: `string`, `selected_path`: `string`, `direct_confirmed`: `bool`, `relay_available`: `bool`.

### `FastPathSessionInfo`

Fields: `session_id`: `string`, `path`: `string`, `remote`: `string`, `peer_key_prefix`: `string`, `tun_attached`: `bool`, `tun_mtu`: `uint32`, `datagrams_to_quic`: `uint64`, `datagrams_from_quic`: `uint64`.

### `GetDiagnosticsRequest`

Fields: `session_chain`: `bytes`.

### `GetDnsPolicyRequest`

Fields: `session_chain`: `bytes`.

### `GetDnsPolicyResponse`

Fields: `blocklist_text`: `string`, `allowlist_text`: `string`, `status`: `DnsPolicyStatus`.

### `GetNodeStatusRequest`

Fields: `session_chain`: `bytes`.

### `GetOperationRequest`

Fields: `session_chain`: `bytes`, `operation_id`: `string`.

### `GetOperationResponse`

Fields: `operation`: `OperationHandle`.

### `GetWorkspaceRequest`

Fields: `session_chain`: `bytes`.

### `GetWorkspaceResponse`

Fields: `contacts`: `repeated WorkspaceContact`, `profiles`: `repeated WorkspaceProfile`, `connectivity`: `ConnectivityStatus`, `share_links`: `repeated WorkspaceShareLink`, `sync_folders`: `repeated WorkspaceSyncFolder`, `sync_conflicts`: `repeated WorkspaceSyncConflict`, `installed_plugins`: `repeated WorkspaceInstalledPlugin`, `attachments`: `repeated WorkspaceAttachment`, `workflows_json`: `string`.

### `GrantTelemetryConsentRequest`

Fields: `session_chain`: `bytes`, `private_export`: `bool`, `public_publish`: `bool`, `public_fields`: `repeated string`, `expires_at_ms`: `uint64`, `owner_step_up`: `bool`, `authorization_expires_at_ms`: `uint64`.

### `IngestMessageFramesRequest`

Fields: `session_chain`: `bytes`, `frames`: `repeated MessageFrame`, `now_ms`: `uint64`.

### `IngestMessageFramesResponse`

Fields: `accepted`: `uint32`, `received`: `uint32`, `relayed`: `uint32`, `rejected`: `uint32`, `errors`: `repeated string`.

### `InstallPluginRequest`

Fields: `session_chain`: `bytes`, `manifest_path`: `string`, `wasm_path`: `string`, `token_chain_hex`: `repeated string`, `idempotency_key`: `string`.

### `InstallPluginResponse`

Fields: `plugin_id`: `string`, `started`: `bool`.

### `LeakCheckResult`

Fields: `name`: `string`, `passed`: `bool`, `detail`: `string`.

### `LeakTestRequest`

Fields: `session_chain`: `bytes`.

### `LeakTestResponse`

Fields: `passed`: `bool`, `checks`: `repeated LeakCheckResult`.

### `ListDelegationsRequest`

Fields: `session_chain`: `bytes`.

### `ListDelegationsResponse`

Fields: `delegations`: `repeated DelegationRecord`.

### `ListMessagesRequest`

Fields: `session_chain`: `bytes`.

### `ListMessagesResponse`

Fields: `local_id`: `string`, `messages`: `repeated MessageRecord`, `custody_entries`: `uint32`, `store_forward_location`: `string`, `store_forward_bytes`: `uint64`, `store_forward_max_bytes`: `uint64`, `store_forward_message_expiry_secs`: `uint64`.

### `ListSupportBundlesRequest`

Fields: `session_chain`: `bytes`, `reader_hex`: `string`.

### `ListSupportBundlesResponse`

Fields: `bundles`: `repeated SupportBundleInfo`.

### `ListWorkloadsRequest`

Fields: `session_chain`: `bytes`.

### `ListWorkloadsResponse`

Fields: `workloads`: `repeated WorkloadStatus`.

### `LogLine`

Fields: `sequence`: `uint64`, `timestamp_ms`: `uint64`, `level`: `string`, `message`: `string`.

### `LogTailEvent`

Fields: `lines`: `repeated LogLine`, `dropped_lines`: `uint32`.

### `LogTailRequest`

Fields: `session_chain`: `bytes`, `max_lines`: `uint32`.

### `LogTailResponse`

Fields: `lines`: `repeated LogLine`, `dropped_lines`: `uint32`.

### `MarkMessagesReadRequest`

Fields: `session_chain`: `bytes`, `message_ids`: `repeated string`.

### `MarkMessagesReadResponse`

Fields: `marked`: `uint32`.

### `MediaStateEvent`

Fields: `session_id`: `string`, `kind`: `string`, `state`: `string`, `bitrate_bps`: `uint32`, `fps`: `uint32`.

### `MeshPathInfo`

Fields: `destination`: `string`, `next_hop`: `string`, `interface_id`: `uint32`, `hops`: `uint32`, `sequence`: `uint64`, `expires_at_ms`: `uint64`.

### `MessageFrame`

Fields: `message_id`: `string`, `source`: `string`, `destination`: `string`, `envelope`: `string`, `bytes`: `bytes`.

### `MessageRecord`

Fields: `id`: `string`, `direction`: `string`, `source`: `string`, `destination`: `string`, `body`: `string`, `envelope`: `string`, `status`: `string`, `fragments`: `uint32`, `created_ms`: `uint64`, `expires_ms`: `uint64`.

### `MutateContactRequest`

Fields: `session_chain`: `bytes`, `action`: `string`, `peer`: `string`, `petname`: `string`, `claimed_name`: `string`, `idempotency_key`: `string`, `endpoint`: `string`.

### `MutateContactResponse`

Fields: `changed`: `bool`, `contacts`: `repeated WorkspaceContact`.

### `MutateWorkspaceExtrasRequest`

Fields: `session_chain`: `bytes`, `action`: `string`, `id`: `string`, `kind`: `string`, `target`: `string`, `label`: `string`, `name`: `string`, `conflict_policy`: `string`, `expires_at_ms`: `uint64`, `resolution`: `string`, `idempotency_key`: `string`.

### `MutateWorkspaceExtrasResponse`

Fields: `changed`: `bool`, `share_links`: `repeated WorkspaceShareLink`, `sync_folders`: `repeated WorkspaceSyncFolder`, `sync_conflicts`: `repeated WorkspaceSyncConflict`, `attachments`: `repeated WorkspaceAttachment`, `content_hex`: `string`, `workflows_json`: `string`.

### `NodeStatus`

Fields: `role`: `string`, `envelope`: `string`, `preset`: `string`, `generation`: `uint64`, `active_peers`: `uint32`, `queue_depth`: `uint32`, `airtime_utilization_permille`: `uint32`, `duty_cycle_compliant`: `bool`, `suite_id`: `uint32`, `suite_state`: `string`, `contact_window_active`: `bool`, `policy_provenance`: `repeated PolicyProvenanceEvent`, `local_endpoint_hex`: `string`, `event_epoch`: `uint64`.

### `OperationHandle`

Fields: `operation_id`: `string`, `kind`: `string`, `state`: `string`, `progress_permille`: `uint32`, `terminal_cause`: `string`.

### `PathChurnEvent`

Fields: `window_ms`: `uint64`, `added`: `uint32`, `removed`: `uint32`, `migrations`: `uint32`.

### `PeerPathEvent`

Fields: `peer_id`: `string`, `path_id`: `string`, `kind`: `string`, `rtt_ms`: `uint64`.

### `PlanConfigRequest`

Fields: `session_chain`: `bytes`, `expected_generation`: `uint64`, `desired_toml`: `string`.

### `PlanUpdateRequest`

Fields: `session_chain`: `bytes`, `signed_manifest_json`: `string`, `manifest_url`: `string`.

### `PluginLifecycleEvent`

Fields: `plugin_id`: `string`, `status`: `string`, `fuel_used`: `uint64`, `memory_bytes`: `uint64`, `disk_bytes`: `uint64`, `cause`: `string`.

### `PolicyProvenanceEvent`

Fields: `key`: `string`, `value`: `string`, `layers`: `repeated string`.

### `PrepareSupportBundleRequest`

Fields: `session_chain`: `bytes`.

### `QueueDepthEvent`

Fields: `queue`: `string`, `depth`: `uint32`, `capacity`: `uint32`.

### `ReadShareLinkRequest`

Fields: `session_chain`: `bytes`, `id`: `string`, `max_bytes`: `uint64`.

### `ReadShareLinkResponse`

Fields: `id`: `string`, `kind`: `string`, `target`: `string`, `label`: `string`, `size_bytes`: `uint64`, `digest_hex`: `string`, `content`: `bytes`.

### `ReadSupportBundleAsAgentRequest`

Fields: `session_chain`: `bytes`, `reader_hex`: `string`, `bundle_id_hex`: `string`.

### `ResourceTransferInfo`

Fields: `resource_id`: `string`, `direction`: `string`, `state`: `string`, `chunks_received`: `uint32`, `chunks_total`: `uint32`, `bytes_received`: `uint64`, `total_bytes`: `uint64`.

### `RevokeDelegationRequest`

Fields: `session_chain`: `bytes`, `delegation_id`: `string`, `idempotency_key`: `string`.

### `RevokeDelegationResponse`

Fields: `revoked`: `bool`, `delegation_id`: `string`.

### `RevokeSupportReaderRequest`

Fields: `session_chain`: `bytes`, `reader_hex`: `string`.

### `RevokeTelemetryConsentRequest`

Fields: `session_chain`: `bytes`.

### `SaveProfileRequest`

Fields: `session_chain`: `bytes`, `name`: `string`, `description`: `string`, `toml`: `string`, `idempotency_key`: `string`.

### `SaveProfileResponse`

Fields: `replaced`: `bool`, `profiles`: `repeated WorkspaceProfile`.

### `SendMessageRequest`

Fields: `session_chain`: `bytes`, `destination`: `string`, `body`: `string`, `expires_in_secs`: `uint64`.

### `SendMessageResponse`

Fields: `message_id`: `string`, `envelope`: `string`, `status`: `string`, `fragments`: `uint32`, `queued_bytes`: `uint64`, `expires_at_ms`: `uint64`, `local_id`: `string`.

### `SetConnectivityPausedRequest`

Fields: `session_chain`: `bytes`, `paused`: `bool`, `reason`: `string`, `idempotency_key`: `string`.

### `SetConnectivityPausedResponse`

Fields: `paused`: `bool`, `changed`: `bool`.

### `ShareSupportBundleRequest`

Fields: `session_chain`: `bytes`, `invite_message_hex`: `string`, `recipient_kem_public_key_hex`: `string`, `plaintext`: `bytes`, `package_expires_at_ms`: `uint64`, `grant_expires_at_ms`: `uint64`, `now_ms`: `uint64`.

### `StartResourceTransferRequest`

Fields: `session_chain`: `bytes`, `destination_hex`: `string`, `content`: `bytes`.

### `StartResourceTransferResponse`

Fields: `resource_id`: `string`, `destination`: `string`, `bytes`: `uint64`.

### `SubmitSupportSubmissionRequest`

Fields: `session_chain`: `bytes`, `message_hex`: `string`, `now_ms`: `uint64`.

### `SubscribeRequest`

Fields: `session_chain`: `bytes`, `after_sequence`: `uint64`.

### `SuiteStatusEvent`

Fields: `suite_id`: `uint32`, `state`: `string`, `overlap_until_month`: `uint64`.

### `SupportAgentBundleInfo`

Fields: `bundle_id`: `string`, `grant_id`: `string`, `sender`: `string`, `recipient`: `string`, `package_size`: `uint64`, `package_digest_hex`: `string`, `read_consumed`: `bool`, `content_untrusted`: `bool`, `embedded_instructions_authoritative`: `bool`, `tool_calls_allowed`: `bool`, `respond_allowed`: `bool`, `respond_requires_user_approval`: `bool`, `allowed_actions`: `repeated string`, `notice`: `string`.

### `SupportBundleInfo`

Fields: `bundle_id`: `string`, `grant_id`: `string`, `sender`: `string`, `recipient`: `string`, `package_size`: `uint64`, `package_digest_hex`: `string`, `one_time`: `bool`, `read`: `bool`, `revoked`: `bool`.

### `SupportBundlePreviewResponse`

Fields: `artifact_names`: `repeated string`, `digest_hex`: `string`, `ready_for_approval`: `bool`, `redactions`: `SupportRedactionSummary`.

### `SupportInboxActionResponse`

Fields: `id`: `string`, `inbox`: `SupportInboxInfo`, `invite_message_hex`: `string`.

### `SupportInboxInfo`

Fields: `inbox_id`: `string`, `pending_bundles`: `uint64`, `active_invites`: `uint64`, `authorized_readers`: `uint64`.

### `SupportRedactionCount`

Fields: `class`: `string`, `count`: `uint64`.

### `SupportRedactionSummary`

Fields: `fields_redacted`: `uint64`, `total_occurrences`: `uint64`, `by_class`: `repeated SupportRedactionCount`.

### `SupportShareInfo`

Fields: `bundle_id`: `string`, `grant_id`: `string`, `inbox_id`: `string`, `recipient_id`: `string`, `verification_code`: `uint32`, `package_size`: `uint64`, `package_digest_hex`: `string`, `transport_message_hex`: `string`, `created_at_ms`: `uint64`.

### `SupportSubmissionInfo`

Fields: `bundle_id`: `string`, `invite_id`: `string`, `sender`: `string`, `recipient`: `string`, `package_size`: `uint64`, `package_digest_hex`: `string`, `accepted`: `bool`, `status`: `string`.

### `SyncFolderExchangeRequest`

Fields: `session_chain`: `bytes`, `folder_id`: `string`, `action`: `string`, `document_id`: `string`, `index`: `uint32`, `text`: `string`, `state_vector_hex`: `string`, `delta_hex`: `string`, `idempotency_key`: `string`.

### `SyncFolderExchangeResponse`

Fields: `changed`: `bool`, `document_id`: `string`, `text`: `string`, `delta_hex`: `string`.

### `TelemetryConsentInfo`

Fields: `active`: `bool`, `private_export`: `bool`, `public_publish`: `bool`, `public_fields`: `repeated string`, `expires_at_ms`: `uint64`, `digest_hex`: `string`.

### `TelemetryIngestInfo`

Fields: `running`: `bool`, `listen`: `string`, `window_ms`: `uint64`, `threshold`: `uint32`, `requests`: `uint64`, `accepted`: `uint64`, `rejected`: `uint64`.

### `TimeToCompleteEvent`

Fields: `transfer_id`: `string`, `remaining_bytes`: `uint64`, `eta_ms`: `uint64`.

### `TransferProgressEvent`

Fields: `transfer_id`: `string`, `bytes_done`: `uint64`, `total_bytes`: `uint64`, `state`: `string`, `time_to_complete_ms`: `uint64`.

### `TransmitMessagesRequest`

Fields: `session_chain`: `bytes`, `now_ms`: `uint64`, `max_frames`: `uint32`.

### `TransmitMessagesResponse`

Fields: `frames`: `repeated MessageFrame`, `remaining`: `uint32`.

### `UpdateDiffEntry`

Fields: `field`: `string`, `previous`: `string`, `next`: `string`.

### `UpdateDnsBlocklistRequest`

Fields: `session_chain`: `bytes`, `blocklist_text`: `string`, `allowlist_text`: `string`, `idempotency_key`: `string`.

### `UpdateDnsBlocklistResponse`

Fields: `updated`: `bool`, `blocklist_text`: `string`, `allowlist_text`: `string`, `status`: `DnsPolicyStatus`.

### `UpdateInstalledRelease`

Fields: `slot`: `string`, `release_id`: `string`, `counter`: `uint64`, `full_release_hash_hex`: `string`, `artifact_sha384_hex`: `string`.

### `UpdatePlanResponse`

Fields: `release_id`: `string`, `channel`: `string`, `proposed_counter`: `uint64`, `stored_counter`: `uint64`, `action`: `string`, `current_release`: `UpdateInstalledRelease`, `diff`: `repeated UpdateDiffEntry`, `health_check_required`: `bool`.

### `WorkflowCallRequest`

Fields: `session_chain`: `bytes`, `operation`: `string`, `args_json`: `string`, `payload`: `bytes`, `idempotency_key`: `string`.

### `WorkflowCallResponse`

Fields: `result_json`: `string`, `payload`: `bytes`.

### `WorkloadActionRequest`

Fields: `session_chain`: `bytes`, `workload_id`: `string`, `action`: `string`, `idempotency_key`: `string`.

### `WorkloadStatus`

Fields: `id`: `string`, `kind`: `string`, `state`: `string`, `cause`: `string`, `restart_count`: `uint32`.

### `WorkloadTransitionEvent`

Fields: `workload_id`: `string`, `kind`: `string`, `from_state`: `string`, `to_state`: `string`, `cause`: `string`.

### `WorkspaceAttachment`

Fields: `id`: `string`, `conversation`: `string`, `direction`: `string`, `name`: `string`, `mime`: `string`, `size`: `uint64`, `message_id`: `string`, `share_link`: `string`, `state`: `string`, `created_at_ms`: `uint64`.

### `WorkspaceContact`

Fields: `peer`: `string`, `petname`: `string`, `claimed_name`: `string`, `note`: `string`, `verified`: `bool`, `blocked`: `bool`, `created_at_ms`: `uint64`, `services`: `repeated WorkspaceServiceDescriptor`, `endpoint`: `string`.

### `WorkspaceInstalledPlugin`

Fields: `plugin_id`: `string`, `status`: `string`.

### `WorkspaceProfile`

Fields: `name`: `string`, `description`: `string`, `toml`: `string`, `updated_at_ms`: `uint64`.

### `WorkspaceServiceDescriptor`

Fields: `id`: `string`, `kind`: `string`, `label`: `string`, `locator`: `string`, `published_at_ms`: `uint64`, `expires_at_ms`: `uint64`, `owner_did`: `string`, `sequence`: `uint64`.

### `WorkspaceShareLink`

Fields: `id`: `string`, `kind`: `string`, `target`: `string`, `label`: `string`, `created_at_ms`: `uint64`, `expires_at_ms`: `uint64`.

### `WorkspaceSyncConflict`

Fields: `id`: `string`, `folder_id`: `string`, `path`: `string`, `detail`: `string`, `resolution`: `string`, `resolved`: `bool`, `created_at_ms`: `uint64`.

### `WorkspaceSyncFolder`

Fields: `id`: `string`, `name`: `string`, `local_path`: `string`, `invite_code`: `string`, `conflict_policy`: `string`, `created_at_ms`: `uint64`, `last_synced_ms`: `uint64`.

### `WriteSupportBundleRequest`

Fields: `session_chain`: `bytes`, `reviewer`: `string`, `expected_digest_hex`: `string`, `idempotency_key`: `string`.

### `WriteSupportBundleResponse`

Fields: `output_dir`: `string`, `manifest_path`: `string`, `artifact_names`: `repeated string`, `digest_hex`: `string`, `reviewer`: `string`, `redactions`: `SupportRedactionSummary`.

## JSON transcoding

Webview clients use the same proto3 messages with serde JSON field names; `session_chain` bytes are represented as byte arrays.
