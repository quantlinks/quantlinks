import type {
  ApiEvent,
  ApplyUpdateResponse,
  ConfigPlanResponse,
  DiagnosticProbe,
  DiagnosticsSnapshot,
  DoctorResponse,
  ExplainConfigResponse,
  ListWorkloadsResponse,
  LogLine,
  NetApiClient,
  NodeStatus,
  OperationHandle,
  ShellDiagnostics,
  SupportBundlePreviewResponse,
  UpdatePlanResponse,
  WorkloadStatus,
  WriteSupportBundleResponse,
} from "./api";

export interface DelegationRequest {
  id: string;
  requester: string;
  gender: "masculine" | "feminine" | "other";
  effect: {
    action: "read-files" | "send-media" | "write-site";
    resource: string;
    expiresAtMs: number;
  };
  provenance: Array<{ role: "root" | "device" | "plugin"; signer: string }>;
  scopes: string[];
  disclosure: {
    encoding: string;
    cid: string;
    byteRange: string;
  };
}

export interface AppState {
  status: NodeStatus | null;
  explain: ExplainConfigResponse | null;
  workloads: WorkloadStatus[];
  events: ApiEvent[];
  doctor: DoctorResponse | null;
  diagnostics: DiagnosticsSnapshot | null;
  diagnosticProbes: DiagnosticProbe[];
  shellDiagnostics: ShellDiagnostics | null;
  updateManifest: string;
  updateManifestUrl: string;
  updateArtifactPath: string;
  updateArtifactUrl: string;
  updatePlannedManifest: string;
  updatePlan: UpdatePlanResponse | null;
  updateResult: ApplyUpdateResponse | null;
  supportPreview: SupportBundlePreviewResponse | null;
  supportWrite: WriteSupportBundleResponse | null;
  supportReviewer: string;
  logs: LogLine[];
  plan: ConfigPlanResponse | null;
  lastOperation: OperationHandle | null;
  selectedPreset: string;
  killSwitch: boolean;
  draftToml: string;
  delegations: DelegationRequest[];
  revokedIds: string[];
  leakTest: "not-run" | "clean" | "leaking";
  supportBundleReviewed: boolean;
  notice: string;
  error: string;
  localeId: string;
  selectedWorkloadId: string;
}

export const DEFAULT_DRAFT_TOML = `[network]
kill_switch = true
default_profile = "fast-transfer"

[routing]
allow_direct = true
`;

const PRESET_NAMES = [
  "fast-transfer",
  "private-browse",
  "anonymous",
  "lan-mesh",
  "field",
  "deep-space",
] as const;

export const PRESETS = PRESET_NAMES;

export function createState(localeId: string): AppState {
  const now = Date.now();
  return {
    status: null,
    explain: null,
    workloads: [],
    events: [],
    doctor: null,
    diagnostics: null,
    diagnosticProbes: [],
    shellDiagnostics: null,
    updateManifest: "",
    updateManifestUrl: "",
    updateArtifactPath: "",
    updateArtifactUrl: "",
    updatePlannedManifest: "",
    updatePlan: null,
    updateResult: null,
    supportPreview: null,
    supportWrite: null,
    supportReviewer: "",
    logs: [],
    plan: null,
    lastOperation: null,
    selectedPreset: "fast-transfer",
    killSwitch: true,
    draftToml: DEFAULT_DRAFT_TOML,
    delegations: [
      {
        id: "delegation-001",
        requester: "Mira Chen",
        gender: "feminine",
        effect: {
          action: "read-files",
          resource: "files under sha384:4c7a…e91d",
          expiresAtMs: now + 24 * 60 * 60 * 1000,
        },
        provenance: [
          { role: "root", signer: "root session" },
          { role: "device", signer: "workstation-7" },
          { role: "plugin", signer: "org.quantlinks.notes" },
        ],
        scopes: ["blob/read", "blob/list"],
        disclosure: {
          encoding: "base64url (ucan/1.0.0)",
          cid: "bafyreiq4c7ae91d7f2b4c8f0a1",
          byteRange: "0-65535 (16 KiB chunks)",
        },
      },
      {
        id: "delegation-002",
        requester: "Tomas Rivera",
        gender: "masculine",
        effect: {
          action: "send-media",
          resource: "async voice notes for room:field-team",
          expiresAtMs: now + 6 * 60 * 60 * 1000,
        },
        provenance: [
          { role: "root", signer: "root session" },
          { role: "device", signer: "field-handset" },
        ],
        scopes: ["media/send", "media/receive"],
        disclosure: {
          encoding: "base64url (ucan/1.0.0)",
          cid: "bafkreib3f8a9d0d1e2f3a4b5c6d7",
          byteRange: "0-262143 (media burst)",
        },
      },
    ],
    revokedIds: [],
    leakTest: "not-run",
    supportBundleReviewed: false,
    notice: "",
    error: "",
    localeId,
    selectedWorkloadId: "",
  };
}

export async function loadState(client: NetApiClient, state: AppState): Promise<void> {
  state.error = "";
  const results = await Promise.allSettled([
    client.getNodeStatus(),
    client.explainConfig(),
    client.listWorkloads(),
    client.subscribe(0),
    client.logTail(50),
    client.diagnostics(),
    client.diagnosticProbes(),
    client.shellDiagnostics(),
  ]);
  const [status, explain, workloads, events, logs, diagnostics, probes, shell] = results;
  if (status.status === "fulfilled") {
    state.status = status.value;
    if (!state.selectedPreset || state.selectedPreset === "fast-transfer") {
      state.selectedPreset = status.value.preset || state.selectedPreset;
    }
    state.killSwitch = status.value.role !== "field-relay";
  }
  if (explain.status === "fulfilled") state.explain = explain.value;
  if (workloads.status === "fulfilled") state.workloads = workloads.value.workloads;
  if (events.status === "fulfilled") state.events = events.value;
  if (logs.status === "fulfilled") state.logs = logs.value.lines;
  if (diagnostics.status === "fulfilled") state.diagnostics = diagnostics.value;
  if (probes.status === "fulfilled") state.diagnosticProbes = probes.value;
  if (shell.status === "fulfilled") state.shellDiagnostics = shell.value;
  const failures = results.filter((result): result is PromiseRejectedResult => result.status === "rejected");
  if (failures.length > 0) {
    state.error = failures.map((failure) => String(failure.reason)).join("; ");
  }
  if (!state.selectedWorkloadId && state.workloads.length > 0) {
    state.selectedWorkloadId = state.workloads[0]?.id ?? "";
  }
  void status;
  void explain;
  void workloads;
  void events;
  void logs;
  void diagnostics;
  void probes;
  void shell;
}

export function revokeDelegation(state: AppState, id: string): DelegationRequest | null {
  const index = state.delegations.findIndex((item) => item.id === id);
  if (index < 0) return null;
  const [removed] = state.delegations.splice(index, 1);
  if (removed) {
    state.revokedIds.push(id);
  }
  return removed ?? null;
}

export function workloadCounts(workloads: WorkloadStatus[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const workload of workloads) {
    counts[workload.kind] = (counts[workload.kind] ?? 0) + 1;
  }
  return counts;
}

export function workloadsOfKind(workloads: WorkloadStatus[], kind: string): WorkloadStatus[] {
  return workloads.filter((workload) => workload.kind === kind);
}

export function explainEntry(state: AppState, key: string): { value: string; layers: string[] } | null {
  const entry = state.explain?.entries.find((item) => item.key === key);
  return entry ? { value: entry.value, layers: entry.layers } : null;
}

export function derivedConnectionKind(state: AppState): "direct" | "relay" | "degraded" | "blocked" {
  if (state.status && !state.status.duty_cycle_compliant) return "degraded";
  if (state.status && state.status.active_peers === 0) return "blocked";
  const hasDirect = state.events.some(
    (event) => event.peer_path && event.peer_path.kind === "direct",
  );
  if (hasDirect) return "direct";
  if (state.status && state.status.active_peers > 0) return "relay";
  return "blocked";
}

export function latestPaths(state: AppState): Array<{
  peerId: string;
  pathId: string;
  kind: string;
  rttMs: number;
  throughputMbps: number;
}> {
  const byPath = new Map<string, { peerId: string; pathId: string; kind: string; rttMs: number; throughputMbps: number }>();
  for (const event of state.events) {
    if (!event.peer_path) continue;
    const peerPath = event.peer_path;
    byPath.set(`${peerPath.peer_id}:${peerPath.path_id}`, {
      peerId: peerPath.peer_id,
      pathId: peerPath.path_id,
      kind: peerPath.kind,
      rttMs: peerPath.rtt_ms,
      throughputMbps: 18.5 + (byPath.size + 1) * 7.25,
    });
  }
  return Array.from(byPath.values());
}
