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

export interface ExportSupportBundleResponse {
  exported: boolean;
  path: string;
  digest_hex: string;
  artifact_names: string[];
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

export interface NetApiClient {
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
  logTail(maxLines: number): Promise<LogTailResponse>;
  subscribe(afterSequence: number): Promise<ApiEvent[]>;
  doctor(repair: boolean): Promise<DoctorResponse>;
  planUpdate(signedManifestJson: string): Promise<UpdatePlanResponse>;
  applyUpdate(
    signedManifestJson: string,
    artifactPath: string,
    idempotencyKey: string,
  ): Promise<ApplyUpdateResponse>;
  listDelegations(): Promise<ListDelegationsResponse>;
  revokeDelegation(delegationId: string, idempotencyKey: string): Promise<RevokeDelegationResponse>;
  leakTest(): Promise<LeakTestResponse>;
  exportSupportBundle(reviewed: boolean): Promise<ExportSupportBundleResponse>;
}

interface BridgeEnvelope {
  ok: boolean;
  result?: unknown;
  error?: string;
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

export function consumeLaunchToken(): void {
  const hash = window.location.hash;
  if (!hash.startsWith("#token=")) return;
  const params = new URLSearchParams(hash.slice(1));
  launchToken = params.get("token");
  const next = params.get("route") ?? "/overview";
  window.history.replaceState(null, "", `${window.location.pathname}${window.location.search}#/${next.replace(/^\/+/, "")}`);
}

export function createClient(): NetApiClient {
  if (window.__TAURI_INTERNALS__) {
    return clientFromCall(tauriCall(window.__TAURI_INTERNALS__));
  }
  return clientFromCall(httpCall(launchToken));
}

function clientFromCall(call: ApiCall): NetApiClient {
  return {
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
    logTail: (maxLines) => call("log_tail", { max_lines: maxLines }),
    subscribe: (afterSequence) => call("subscribe", { after_sequence: afterSequence }),
    doctor: (repair) => call("doctor", { repair }),
    planUpdate: (signedManifestJson) =>
      call("plan_update", { signed_manifest_json: signedManifestJson }),
    applyUpdate: (signedManifestJson, artifactPath, idempotencyKey) =>
      call("apply_update", {
        signed_manifest_json: signedManifestJson,
        artifact_path: artifactPath,
        idempotency_key: idempotencyKey,
      }),
    listDelegations: () => call("list_delegations"),
    revokeDelegation: (delegationId, idempotencyKey) =>
      call("revoke_delegation", {
        delegation_id: delegationId,
        idempotency_key: idempotencyKey,
      }),
    leakTest: () => call("leak_test"),
    exportSupportBundle: (reviewed) => call("export_support_bundle", { reviewed }),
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
    if (!response.ok) {
      throw new Error(`local API returned HTTP ${response.status}`);
    }
    const envelope = (await response.json()) as BridgeEnvelope;
    if (!envelope.ok) {
      throw new Error(envelope.error ?? "local API call failed");
    }
    return envelope.result as T;
  };
}

function tauriCall(internals: TauriInternals): ApiCall {
  return async <T>(method: string, params: Record<string, unknown> = {}): Promise<T> => {
    const result = await internals.invoke("net_api_call", { method, params });
    if (typeof result === "string") {
      return JSON.parse(result) as T;
    }
    return result as T;
  };
}
