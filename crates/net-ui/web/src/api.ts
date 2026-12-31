// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
export interface NodeStatus {
  role: string;
  envelope: string;
  preset: string;
  generation: number;
  active_peers: number;
  queue_depth: number;
  airtime_utilization_permille: number;
  duty_cycle_compliant: boolean;
  suite_id: number;
  suite_state: string;
  contact_window_active: boolean;
  policy_provenance: PolicyProvenanceEvent[];
  local_endpoint_hex: string;
  event_epoch?: number;
}

export interface StartResourceTransferResponse {
  resource_id: string;
  destination: string;
  bytes: number;
}

export interface PolicyProvenanceEvent {
  key: string;
  value: string;
  layers: string[];
}

export interface ConfigExplainEntry {
  key: string;
  value: string;
  layers: string[];
}

export interface ExplainConfigResponse {
  entries: ConfigExplainEntry[];
}

export interface ConfigChange {
  key: string;
  class: string;
  kind: string;
  old_value: string;
  new_value: string;
}

export interface ConfigPlanResponse {
  expected_generation: number;
  next_generation: number;
  changes: ConfigChange[];
  torn_down_sessions: string[];
  torn_down_tunnels: string[];
  predicted_airtime_ms_per_day: number;
  envelopes_affected: string[];
  suite_policy_implications: string[];
  contact_plan_implications: string[];
}

export interface OperationHandle {
  operation_id: string;
  kind: string;
  state: string;
  progress_permille: number;
  terminal_cause: string;
}

export interface ApplyConfigResponse {
  operation: OperationHandle | null;
  generation: number;
  changed_keys: string[];
}

export interface WorkloadStatus {
  id: string;
  kind: string;
  state: string;
  cause: string;
  restart_count: number;
}

export interface ListWorkloadsResponse {
  workloads: WorkloadStatus[];
}

export interface DoctorResponse {
  healthy: boolean;
  restored_from_journal: boolean;
  restored_generation: number;
  orphan_routes_removed: string[];
  resolver_repaired: boolean;
  firewall_repaired: boolean;
}

export interface UpdateInstalledRelease {
  slot: string;
  release_id: string;
  counter: number;
  full_release_hash_hex: string;
  artifact_sha384_hex: string;
}

export interface UpdateDiffEntry {
  field: string;
  previous: string;
  next: string;
}

export interface UpdatePlanResponse {
  release_id: string;
  channel: string;
  proposed_counter: number;
  stored_counter: number;
  action: string;
  current_release: UpdateInstalledRelease | null;
  diff: UpdateDiffEntry[];
  health_check_required: boolean;
}

export interface ApplyUpdateResponse {
  activated: boolean;
  slot: string;
  release: UpdateInstalledRelease | null;
  previous: UpdateInstalledRelease | null;
  cause: string;
  stored_counter: number;
}

export interface DiagnosticsMetricLabel {
  key: string;
  value: string;
}

export interface DiagnosticsMetric {
  name: string;
  labels: DiagnosticsMetricLabel[];
  kind: string;
  value: string;
}

export interface DiagnosticsSubsystem {
  name: string;
  status: string;
  detail: string;
}

export interface DiagnosticsService {
  name: string;
  version: string;
  role: string;
  pid: number;
  target: string;
  state_dir: string;
  telemetry_enabled: boolean;
  telemetry_mode: string;
  update_configured: boolean;
}

export interface DiagnosticsUpdateSummary {
  configured: boolean;
  source_configured: boolean;
  allowed_channel: string;
  active_slot: string;
  active_release_id: string;
  stored_counter: number;
}

export interface DiagnosticsSnapshot {
  service: DiagnosticsService | null;
  config_generation: number;
  virtual_time_ms: number;
  subsystems: DiagnosticsSubsystem[];
  metrics: DiagnosticsMetric[];
  logs: LogLine[];
  qlog_retained_records: number;
  qlog_retained_bytes: number;
  qlog_anomaly_records: number;
  qlog_dropped: number;
  update: DiagnosticsUpdateSummary | null;
  workload_count: number;
  subscriber_count: number;
  mesh_paths?: MeshPathInfo[];
  resource_transfers?: ResourceTransferInfo[];
  fast_path_sessions?: FastPathSessionInfo[];
  telemetry_consent?: TelemetryConsentInfo | null;
  support_inbox?: SupportInboxInfo | null;
  telemetry_ingest?: TelemetryIngestInfo | null;
  mesh_link_sessions?: string[];
}

export interface TelemetryIngestInfo {
  running: boolean;
  listen: string;
  window_ms: number;
  threshold: number;
  requests: number;
  accepted: number;
  rejected: number;
}

export interface SupportInboxInfo {
  inbox_id: string;
  pending_bundles: number;
  active_invites: number;
  authorized_readers: number;
}

export interface SupportInboxActionResponse {
  id: string;
  inbox?: SupportInboxInfo | null;
  invite_message_hex?: string | null;
}

export interface SupportBundleInfo {
  bundle_id: string;
  grant_id: string;
  sender: string;
  recipient: string;
  package_size: number;
  package_digest_hex: string;
  one_time: boolean;
  read: boolean;
  revoked: boolean;
}

export interface ListSupportBundlesResponse {
  bundles: SupportBundleInfo[];
}

export interface SupportAgentBundleInfo {
  bundle_id: string;
  grant_id: string;
  sender: string;
  recipient: string;
  package_size: number;
  package_digest_hex: string;
  read_consumed: boolean;
  content_untrusted: boolean;
  embedded_instructions_authoritative: boolean;
  tool_calls_allowed: boolean;
  respond_allowed: boolean;
  respond_requires_user_approval: boolean;
  allowed_actions: string[];
  notice: string;
}

export interface TelemetryConsentInfo {
  active: boolean;
  private_export: boolean;
  public_publish: boolean;
  public_fields: string[];
  expires_at_ms: number;
  digest_hex: string;
}

export interface ResourceTransferInfo {
  resource_id: string;
  direction: string;
  state: string;
  chunks_received: number;
  chunks_total: number;
  bytes_received: number;
  total_bytes: number;
}

export interface MeshPathInfo {
  destination: string;
  next_hop: string;
  interface_id: number;
  hops: number;
  sequence: number;
  expires_at_ms: number;
}

export interface FastPathSessionInfo {
  session_id: string;
  path: string;
  remote: string;
  peer_key_prefix: string;
  tun_attached: boolean;
  tun_mtu: number;
  datagrams_to_quic: number;
  datagrams_from_quic: number;
}

export interface SupportRedactionCount {
  class: string;
  count: number;
}

export interface SupportRedactionSummary {
  fields_redacted: number;
  total_occurrences: number;
  by_class: SupportRedactionCount[];
}

export interface SupportBundlePreviewResponse {
  artifact_names: string[];
  digest_hex: string;
  ready_for_approval: boolean;
  redactions: SupportRedactionSummary | null;
}

export interface WriteSupportBundleResponse {
  output_dir: string;
  manifest_path: string;
  artifact_names: string[];
  digest_hex: string;
  reviewer: string;
  redactions: SupportRedactionSummary | null;
}

export interface DiagnosticProbe {
  name: string;
  url: string;
  ok: boolean;
  status: number;
  payload: string;
  error: string;
}

export interface ShellDiagnostics {
  name: string;
  version: string;
  target: string;
  state_dir: string;
  role: string;
  session_file: string;
  diagnostic_probe_count: number;
}

export interface LogLine {
  sequence: number;
  timestamp_ms: number;
  level: string;
  message: string;
}

export interface LogTailResponse {
  lines: LogLine[];
  dropped_lines: number;
}

export interface ShutdownResponse {
  completed: boolean;
  steps: string[];
}

export interface EmergencyStopResponse {
  completed: boolean;
  steps: string[];
  identity_preserved: boolean;
  ledger_preserved: boolean;
}

export interface DelegationRecord {
  id: string;
  requester: string;
  gender: string;
  effect?: {
    action: string;
    resource: string;
    expires_at_ms: number;
  } | null;
  provenance: Array<{ role: string; signer: string }>;
  scopes: string[];
  disclosure?: {
    encoding: string;
    cid: string;
    byte_range: string;
  } | null;
}

export interface ListDelegationsResponse {
  delegations: DelegationRecord[];
}

export interface RevokeDelegationResponse {
  revoked: boolean;
  delegation_id: string;
}

export interface LeakTestResponse {
  passed: boolean;
  checks: Array<{ name: string; passed: boolean; detail: string }>;
}


export interface MessageRecord {
  id: string;
  direction: string;
  source: string;
  destination: string;
  body: string;
  envelope: string;
  status: string;
  fragments: number;
  created_ms: number;
  expires_ms: number;
}

export interface MessageFrame {
  message_id: string;
  source: string;
  destination: string;
  envelope: string;
  bytes: number[];
}

export interface TransmitMessagesResponse {
  frames: MessageFrame[];
  remaining: number;
}

export interface IngestMessageFramesResponse {
  accepted: number;
  received: number;
  relayed: number;
  rejected: number;
  errors: string[];
}

export interface ListMessagesResponse {
  local_id: string;
  messages: MessageRecord[];
  custody_entries: number;
  store_forward_location: string;
  store_forward_bytes: number;
  store_forward_max_bytes: number;
  store_forward_message_expiry_secs: number;
}

export interface MarkMessagesReadResponse {
  marked: number;
}

export interface SendMessageResponse {
  message_id: string;
  envelope: string;
  status: string;
  fragments: number;
  queued_bytes: number;
  expires_at_ms: number;
  local_id: string;
}

export interface ApiEvent {
  sequence: number;
  timestamp_ms: number;
  class: number;
  peer_path?: {
    peer_id: string;
    path_id: string;
    kind: string;
    rtt_ms: number;
  } | null;
  workload?: {
    workload_id: string;
    kind: string;
    from_state: string;
    to_state: string;
    cause: string;
  } | null;
  transfer?: {
    transfer_id: string;
    bytes_done: number;
    total_bytes: number;
    state: string;
    time_to_complete_ms: number;
  } | null;
  media?: {
    session_id: string;
    kind: string;
    state: string;
    bitrate_bps: number;
    fps: number;
  } | null;
  plugin?: {
    plugin_id: string;
    status: string;
    fuel_used: number;
    memory_bytes: number;
    disk_bytes: number;
    cause: string;
  } | null;
  airtime?: {
    interface: string;
    utilization_permille: number;
    duty_cycle_permille: number;
    compliant: boolean;
  } | null;
  suite?: {
    suite_id: number;
    state: string;
    overlap_until_month: number;
  } | null;
  log_tail?: LogTailResponse | null;
  [key: string]: unknown;
}

export interface WorkspaceServiceDescriptorRecord {
  id: string;
  kind: string;
  label: string;
  locator: string;
  published_at_ms: number;
  expires_at_ms: number;
  owner_did: string;
  sequence: number;
}

export interface WorkspaceContactRecord {
  peer: string;
  petname: string;
  claimed_name: string;
  note: string;
  verified: boolean;
  blocked: boolean;
  created_at_ms: number;
  services?: WorkspaceServiceDescriptorRecord[];
  endpoint?: string;
}

export interface WorkspaceProfileRecord {
  name: string;
  description: string;
  toml: string;
  updated_at_ms: number;
}

export interface ConnectivityStatus {
  paused: boolean;
  since_ms: number;
  reason: string;
}

export interface WorkspaceShareLinkRecord {
  id: string;
  kind: string;
  target: string;
  label: string;
  created_at_ms: number;
  expires_at_ms: number;
}

export interface WorkspaceAttachmentRecord {
  id: string;
  conversation: string;
  direction: string;
  name: string;
  mime: string;
  size: number;
  message_id: string;
  share_link: string;
  state: string;
  created_at_ms: number;
}

export interface WorkspaceSyncFolderRecord {
  id: string;
  name: string;
  local_path: string;
  invite_code: string;
  conflict_policy: string;
  created_at_ms: number;
  last_synced_ms: number;
}

export interface WorkspaceSyncConflictRecord {
  id: string;
  folder_id: string;
  path: string;
  detail: string;
  resolution: string;
  resolved: boolean;
  created_at_ms: number;
}

export interface WorkspaceInstalledPluginRecord {
  plugin_id: string;
  status: string;
}

export interface ReadShareLinkResponse {
  id: string;
  kind: string;
  target: string;
  label: string;
  size_bytes: number;
  digest_hex: string;
  content: string;
}

export interface InstallPluginResponse {
  plugin_id: string;
  started: boolean;
}

export interface GetWorkspaceResponse {
  contacts: WorkspaceContactRecord[];
  profiles: WorkspaceProfileRecord[];
  connectivity: ConnectivityStatus | null;
  share_links: WorkspaceShareLinkRecord[];
  sync_folders: WorkspaceSyncFolderRecord[];
  sync_conflicts: WorkspaceSyncConflictRecord[];
  installed_plugins: WorkspaceInstalledPluginRecord[];
  attachments: WorkspaceAttachmentRecord[];
  workflows_json?: string;
}

export interface MutateWorkspaceExtrasRequest {
  action: string;
  id?: string;
  kind?: string;
  target?: string;
  label?: string;
  name?: string;
  conflict_policy?: string;
  expires_at_ms?: number;
  resolution?: string;
  idempotency_key: string;
}

export interface MutateWorkspaceExtrasResponse {
  changed: boolean;
  share_links: WorkspaceShareLinkRecord[];
  sync_folders: WorkspaceSyncFolderRecord[];
  sync_conflicts: WorkspaceSyncConflictRecord[];
  attachments: WorkspaceAttachmentRecord[];
  content_hex: string;
  workflows_json?: string;
}

export interface MutateContactResponse {
  changed: boolean;
  contacts: WorkspaceContactRecord[];
}

export interface SaveProfileResponse {
  replaced: boolean;
  profiles: WorkspaceProfileRecord[];
}

export interface DeleteProfileResponse {
  removed: boolean;
  profiles: WorkspaceProfileRecord[];
}

export interface SetConnectivityPausedResponse {
  paused: boolean;
  changed: boolean;
}

export interface DnsPolicyStatus {
  stub_enabled: boolean;
  listen: string;
  upstream: string;
  queries: number;
  blocked: number;
  forwarded: number;
  errors: number;
  blocked_entries: number;
  allowed_entries: number;
}

export interface GetDnsPolicyResponse {
  blocklist_text: string;
  allowlist_text: string;
  status: DnsPolicyStatus | null;
}

export interface UpdateDnsBlocklistResponse {
  updated: boolean;
  blocklist_text: string;
  allowlist_text: string;
  status: DnsPolicyStatus | null;
}

export interface NetApiClient {
  readShareLink(id: string, maxBytes?: number): Promise<ReadShareLinkResponse>;
  startResourceTransfer(
    destinationHex: string,
    contentHex: string,
  ): Promise<StartResourceTransferResponse>;
  // Workflow results are untyped JSON and callers supply the expected schema type.
  // oxlint-disable-next-line typescript/no-unnecessary-type-parameters
  workflowCall<T = unknown>(
    operation: string,
    args?: Record<string, unknown>,
    payloadHex?: string,
  ): Promise<{ result: T; payloadHex: string }>;
  installPlugin(
    manifestPath: string,
    wasmPath: string,
    tokenChainHex: string[],
    idempotencyKey: string,
  ): Promise<InstallPluginResponse>;
  getDnsPolicy(): Promise<GetDnsPolicyResponse>;
  updateDnsBlocklist(
    blocklistText: string,
    allowlistText: string,
    idempotencyKey: string,
  ): Promise<UpdateDnsBlocklistResponse>;
  getWorkspace(): Promise<GetWorkspaceResponse>;
  mutateContact(
    action: string,
    peer: string,
    petname: string,
    claimedName: string,
    idempotencyKey: string,
    endpoint?: string,
  ): Promise<MutateContactResponse>;
  saveProfile(
    name: string,
    description: string,
    toml: string,
    idempotencyKey: string,
  ): Promise<SaveProfileResponse>;
  deleteProfile(name: string, idempotencyKey: string): Promise<DeleteProfileResponse>;
  setConnectivityPaused(
    paused: boolean,
    reason: string,
    idempotencyKey: string,
  ): Promise<SetConnectivityPausedResponse>;
  mutateWorkspaceExtras(
    request: MutateWorkspaceExtrasRequest,
  ): Promise<MutateWorkspaceExtrasResponse>;
  getNodeStatus(): Promise<NodeStatus>;
  explainConfig(): Promise<ExplainConfigResponse>;
  planConfig(expectedGeneration: number, desiredToml: string): Promise<ConfigPlanResponse>;
  applyConfig(
    expectedGeneration: number,
    desiredToml: string,
    idempotencyKey: string,
  ): Promise<ApplyConfigResponse>;
  listWorkloads(): Promise<ListWorkloadsResponse>;
  workloadAction(
    workloadId: string,
    action: string,
    idempotencyKey: string,
  ): Promise<OperationHandle>;
  getOperation(operationId: string): Promise<OperationHandle>;
  emergencyStop(reason: string, idempotencyKey: string): Promise<EmergencyStopResponse>;
  shutdown(): Promise<ShutdownResponse>;
  logTail(maxLines: number): Promise<LogTailResponse>;
  subscribe(afterSequence: number): Promise<ApiEvent[]>;
  doctor(repair: boolean): Promise<DoctorResponse>;
  planUpdate(signedManifestJson: string, manifestUrl?: string): Promise<UpdatePlanResponse>;
  applyUpdate(
    signedManifestJson: string,
    artifactPath: string,
    idempotencyKey: string,
    manifestUrl?: string,
    artifactUrl?: string,
  ): Promise<ApplyUpdateResponse>;
  listDelegations(): Promise<ListDelegationsResponse>;
  revokeDelegation(delegationId: string, idempotencyKey: string): Promise<RevokeDelegationResponse>;
  leakTest(): Promise<LeakTestResponse>;
  sendMessage(destination: string, body: string, expiresInSecs?: number): Promise<SendMessageResponse>;
  listMessages(): Promise<ListMessagesResponse>;
  transmitMessages(nowMs: number, maxFrames: number): Promise<TransmitMessagesResponse>;
  ingestMessageFrames(frames: MessageFrame[], nowMs: number): Promise<IngestMessageFramesResponse>;
  markMessagesRead(messageIds: string[]): Promise<MarkMessagesReadResponse>;
  diagnostics(): Promise<DiagnosticsSnapshot>;
  grantTelemetryConsent(
    privateExport: boolean,
    publicPublish: boolean,
    publicFields: string[],
    expiresAtMs: number,
    ownerStepUp: boolean,
    authorizationExpiresAtMs: number,
  ): Promise<TelemetryConsentInfo>;
  revokeTelemetryConsent(): Promise<TelemetryConsentInfo>;
  prepareSupportBundle(): Promise<SupportBundlePreviewResponse>;
  writeSupportBundle(
    reviewer: string,
    expectedDigestHex: string,
    idempotencyKey: string,
  ): Promise<WriteSupportBundleResponse>;
  createSupportInvite(
    recipientHex: string,
    verificationCode: number,
    ttlSeconds: number,
  ): Promise<SupportInboxActionResponse>;
  authorizeSupportReader(
    readerHex: string,
    scopes: string[],
    ttlSeconds: number,
  ): Promise<SupportInboxActionResponse>;
  revokeSupportReader(readerHex: string): Promise<SupportInboxActionResponse>;
  listSupportBundles(readerHex: string): Promise<ListSupportBundlesResponse>;
  readSupportBundleAsAgent(
    readerHex: string,
    bundleIdHex: string,
  ): Promise<SupportAgentBundleInfo>;
  diagnosticProbes(): Promise<DiagnosticProbe[]>;
  shellDiagnostics(): Promise<ShellDiagnostics | null>;
  ownerAccess(method: string, params?: Record<string, unknown>): Promise<unknown>;
}

interface BridgeEnvelope {
  ok: boolean;
  result?: unknown;
  error?: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isBridgeEnvelope(value: unknown): value is BridgeEnvelope {
  if (!isRecord(value) || typeof value["ok"] !== "boolean") return false;
  return value["error"] === undefined || typeof value["error"] === "string";
}

function isShellDiagnostics(value: unknown): value is ShellDiagnostics {
  return (
    isRecord(value) &&
    typeof value["name"] === "string" &&
    typeof value["version"] === "string" &&
    typeof value["target"] === "string" &&
    typeof value["state_dir"] === "string" &&
    typeof value["role"] === "string" &&
    typeof value["session_file"] === "string" &&
    typeof value["diagnostic_probe_count"] === "number"
  );
}

// The API boundary returns an untyped JSON result and callers supply the expected schema type.
// oxlint-disable-next-line typescript/no-unnecessary-type-parameters
function parseResult<T>(value: unknown): T {
  // The Rust daemon and Tauri command enforce the serialized API schema.
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion
  return value as T;
}

function parseJsonUnknown(text: string): unknown {
  // oxlint-disable-next-line typescript/no-unsafe-assignment
  const parsed: unknown = JSON.parse(text);
  return parsed;
}

interface TauriInternals {
  invoke(command: string, args?: Record<string, unknown>): Promise<unknown>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
  }
}

type ApiCall = <T>(method: string, params?: Record<string, unknown>) => Promise<T>;

let launchToken: string | null = null;
let explicitLaunchRoute = false;

function readHistoryLaunchToken(): string | null {
  try {
    const state: unknown = window.history.state;
    if (isRecord(state)) {
      const token = state["quantlinksLaunchToken"];
      if (typeof token === "string" && token.length > 0) return token;
    }
  } catch {
    // History state can be unavailable in hardened or sandboxed contexts.
  }
  return null;
}

export function persistLaunchToken(): void {
  if (!launchToken || window.__TAURI_INTERNALS__) return;
  if (readHistoryLaunchToken() === launchToken) return;
  try {
    const current: unknown = window.history.state;
    const state: Record<string, unknown> = isRecord(current) ? { ...current } : {};
    state["quantlinksLaunchToken"] = launchToken;
    window.history.replaceState(state, "", window.location.href);
  } catch {
    // History state is unavailable; the in-memory token still works until reload.
  }
}

export function consumeLaunchToken(): void {
  const hash = window.location.hash;
  if (hash.startsWith("#token=")) {
    const params = new URLSearchParams(hash.slice(1));
    launchToken = params.get("token");
    const route = params.get("route");
    explicitLaunchRoute = route !== null;
    const next = route ?? "/overview";
    const nextUrl = `${window.location.pathname}${window.location.search}#/${next.replace(/^\/+/, "")}`;
    try {
      window.history.replaceState(null, "", nextUrl);
    } catch {
      window.location.hash = `/${next.replace(/^\/+/, "")}`;
    }
  }
  if (!launchToken) {
    launchToken = readHistoryLaunchToken();
  }
  persistLaunchToken();
}

// True when the process launch explicitly named a route (deep link, redirect,
// test harness), so the first-run gate must not override it.
export function launchRouteWasRequested(): boolean {
  return explicitLaunchRoute;
}

export function hasLaunchToken(): boolean {
  return launchToken !== null;
}

export function createClient(): NetApiClient {
  if (window.__TAURI_INTERNALS__) {
    return clientFromCall(tauriCall(window.__TAURI_INTERNALS__));
  }
  return clientFromCall(httpCall(launchToken));
}

function workflowIdempotencyKey(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `ui-workflow-${hex}`;
}

function clientFromCall(call: ApiCall): NetApiClient {
  return {
    readShareLink: (id, maxBytes = 0) =>
      call("read_share_link", { id, max_bytes: maxBytes }),
    startResourceTransfer: (destinationHex, contentHex) =>
      call("start_resource_transfer", {
        destination_hex: destinationHex,
        content_hex: contentHex,
      }),
    // oxlint-disable-next-line typescript/no-unnecessary-type-parameters
    workflowCall: async <T = unknown>(
      operation: string,
      args: Record<string, unknown> = {},
      payloadHex = "",
    ): Promise<{ result: T; payloadHex: string }> => {
      const response: unknown = await call("workflow_call", {
        operation,
        args,
        payload_hex: payloadHex,
        idempotency_key: workflowIdempotencyKey(),
      });
      if (!isRecord(response) || typeof response["payload_hex"] !== "string") {
        throw new Error("workflow call returned an invalid payload");
      }
      return { result: parseResult<T>(response["result"]), payloadHex: response["payload_hex"] };
    },
    installPlugin: (manifestPath, wasmPath, tokenChainHex, idempotencyKey) =>
      call("install_plugin", {
        manifest_path: manifestPath,
        wasm_path: wasmPath,
        token_chain_hex: tokenChainHex,
        idempotency_key: idempotencyKey,
      }),
    getDnsPolicy: () => call("get_dns_policy"),
    updateDnsBlocklist: (blocklistText, allowlistText, idempotencyKey) =>
      call("update_dns_blocklist", {
        blocklist_text: blocklistText,
        allowlist_text: allowlistText,
        idempotency_key: idempotencyKey,
      }),
    getWorkspace: () => call("get_workspace"),
    mutateContact: (action, peer, petname, claimedName, idempotencyKey, endpoint = "") =>
      call("mutate_contact", {
        action,
        peer,
        petname,
        claimed_name: claimedName,
        endpoint,
        idempotency_key: idempotencyKey,
      }),
    saveProfile: (name, description, toml, idempotencyKey) =>
      call("save_profile", {
        name,
        description,
        toml,
        idempotency_key: idempotencyKey,
      }),
    deleteProfile: (name, idempotencyKey) =>
      call("delete_profile", {
        name,
        idempotency_key: idempotencyKey,
      }),
    setConnectivityPaused: (paused, reason, idempotencyKey) =>
      call("set_connectivity_paused", {
        paused,
        reason,
        idempotency_key: idempotencyKey,
      }),
    mutateWorkspaceExtras: (request) => call("mutate_workspace_extras", { ...request }),
    getNodeStatus: () => call("status"),
    explainConfig: () => call("explain_config"),
    planConfig: (expectedGeneration, desiredToml) =>
      call("plan_config", {
        expected_generation: expectedGeneration,
        desired_toml: desiredToml,
      }),
    applyConfig: (expectedGeneration, desiredToml, idempotencyKey) =>
      call("apply_config", {
        expected_generation: expectedGeneration,
        desired_toml: desiredToml,
        idempotency_key: idempotencyKey,
      }),
    listWorkloads: () => call("list_workloads"),
    workloadAction: (workloadId, action, idempotencyKey) =>
      call("workload_action", {
        workload_id: workloadId,
        action,
        idempotency_key: idempotencyKey,
      }),
    getOperation: (operationId) => call("get_operation", { operation_id: operationId }),
    emergencyStop: (reason, idempotencyKey) =>
      call("emergency_stop", {
        reason,
        idempotency_key: idempotencyKey,
      }),
    shutdown: () => call("shutdown"),
    logTail: (maxLines) => call("log_tail", { max_lines: maxLines }),
    subscribe: (afterSequence) => call("subscribe", { after_sequence: afterSequence }),
    doctor: (repair) => call("doctor", { repair }),
    planUpdate: (signedManifestJson, manifestUrl = "") =>
      call("plan_update", {
        signed_manifest_json: signedManifestJson,
        manifest_url: manifestUrl,
      }),
    applyUpdate: (
      signedManifestJson,
      artifactPath,
      idempotencyKey,
      manifestUrl = "",
      artifactUrl = "",
    ) =>
      call("apply_update", {
        signed_manifest_json: signedManifestJson,
        manifest_url: manifestUrl,
        artifact_path: artifactPath,
        artifact_url: artifactUrl,
        idempotency_key: idempotencyKey,
      }),
    listDelegations: () => call("list_delegations"),
    revokeDelegation: (delegationId, idempotencyKey) =>
      call("revoke_delegation", {
        delegation_id: delegationId,
        idempotency_key: idempotencyKey,
      }),
    leakTest: () => call("leak_test"),
    sendMessage: (destination, body, expiresInSecs = 0) =>
      call("send_message", {
        destination,
        body,
        expires_in_secs: expiresInSecs,
      }),
    listMessages: () => call("list_messages"),
    transmitMessages: (nowMs, maxFrames) =>
      call("transmit_messages", { now_ms: nowMs, max_frames: maxFrames }),
    ingestMessageFrames: (frames, nowMs) =>
      call("ingest_message_frames", { frames, now_ms: nowMs }),
    markMessagesRead: (messageIds) => call("mark_messages_read", { message_ids: messageIds }),
    diagnostics: () => call("diagnostics"),
    grantTelemetryConsent: (
      privateExport,
      publicPublish,
      publicFields,
      expiresAtMs,
      ownerStepUp,
      authorizationExpiresAtMs,
    ) =>
      call("telemetry_consent_grant", {
        private_export: privateExport,
        public_publish: publicPublish,
        public_fields: publicFields,
        expires_at_ms: expiresAtMs,
        owner_step_up: ownerStepUp,
        authorization_expires_at_ms: authorizationExpiresAtMs,
      }),
    revokeTelemetryConsent: () => call("telemetry_consent_revoke"),
    prepareSupportBundle: () => call("support_bundle_prepare"),
    writeSupportBundle: (reviewer, expectedDigestHex, idempotencyKey) =>
      call("support_bundle_write", {
        reviewer,
        expected_digest_hex: expectedDigestHex,
        idempotency_key: idempotencyKey,
      }),
    createSupportInvite: (recipientHex, verificationCode, ttlSeconds) =>
      call("support_invite_create", {
        recipient_hex: recipientHex,
        verification_code: verificationCode,
        ttl_seconds: ttlSeconds,
      }),
    authorizeSupportReader: (readerHex, scopes, ttlSeconds) =>
      call("support_reader_authorize", {
        reader_hex: readerHex,
        scopes,
        ttl_seconds: ttlSeconds,
      }),
    revokeSupportReader: (readerHex) =>
      call("support_reader_revoke", { reader_hex: readerHex }),
    listSupportBundles: (readerHex) =>
      call("support_bundle_list", { reader_hex: readerHex }),
    readSupportBundleAsAgent: (readerHex, bundleIdHex) =>
      call("support_bundle_read_agent", {
        reader_hex: readerHex,
        bundle_id_hex: bundleIdHex,
      }),
    diagnosticProbes: () => call("diagnostic_probes"),
    shellDiagnostics: async () => {
      if (!window.__TAURI_INTERNALS__) {
        return null;
      }
      const result = await window.__TAURI_INTERNALS__.invoke("shell_diagnostics");
      const parsed = typeof result === "string" ? parseJsonUnknown(result) : result;
      if (!isShellDiagnostics(parsed)) {
        throw new Error("shell diagnostics returned an invalid payload");
      }
      return parsed;
    },
    ownerAccess: async (method, params = {}) => {
      if (!window.__TAURI_INTERNALS__) {
        throw new Error("owner access signing is available in the desktop app");
      }
      return window.__TAURI_INTERNALS__.invoke("owner_access_call", { method, params });
    },
  };
}

function httpCall(token: string | null): ApiCall {
  return async <T>(method: string, params: Record<string, unknown> = {}): Promise<T> => {
    if (!token) {
      throw new Error("launch token is missing from this session");
    }
    const response = await fetch(`/api/${method}`, {
      method: "POST",
      credentials: "omit",
      cache: "no-store",
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(params),
    });
    let envelope: BridgeEnvelope | null = null;
    try {
      const body: unknown = await response.json();
      envelope = isBridgeEnvelope(body) ? body : null;
    } catch {
      envelope = null;
    }
    if (!response.ok) {
      throw new Error(envelope?.error ?? `local API returned HTTP ${response.status}`);
    }
    if (!envelope) {
      throw new Error("local API returned an invalid JSON envelope");
    }
    if (!envelope.ok) {
      throw new Error(envelope.error ?? "local API call failed");
    }
    return parseResult<T>(envelope.result);
  };
}

function tauriCall(internals: TauriInternals): ApiCall {
  return async <T>(method: string, params: Record<string, unknown> = {}): Promise<T> => {
    const result = await internals.invoke("net_api_call", { method, params });
    if (typeof result === "string") {
      return parseResult<T>(parseJsonUnknown(result));
    }
    return parseResult<T>(result);
  };
}
