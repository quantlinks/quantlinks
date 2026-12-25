import type {
  ApiEvent,
  ApplyUpdateResponse,
  ConfigPlanResponse,
  DelegationRecord,
  DiagnosticProbe,
  DiagnosticsSnapshot,
  DnsPolicyStatus,
  DoctorResponse,
  ExplainConfigResponse,
  ListMessagesResponse,
  LogLine,
  NetApiClient,
  NodeStatus,
  WorkspaceInstalledPluginRecord,
  WorkspaceShareLinkRecord,
  WorkspaceSyncConflictRecord,
  WorkspaceSyncFolderRecord,
  OperationHandle,
  ShellDiagnostics,
  SupportBundlePreviewResponse,
  UpdatePlanResponse,
  WorkloadStatus,
  WriteSupportBundleResponse,
  SupportAgentBundleInfo,
  SupportBundleInfo,
} from "./api";
import type { ConnectionCheckResult } from "./health";
import { setTomlKillSwitch } from "./settings";
import {
  type SetupDraft,
  type SetupDnsMode,
  defaultSetupDraft,
  hasSavedSetupDraft,
  loadSetupDraft,
  saveSetupDraft,
} from "./onboarding";
import {
  type Contact,
  type SavedProfile,
  contactsFromRecords,
  loadContactEndpoints,
  loadSetupDismissed,
  profilesFromRecords,
  saveSetupDismissed,
} from "./workspace";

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

export interface TelemetryConsentDraft {
  privateExport: boolean;
  publicPublish: boolean;
  publicFields: string;
  expiresAtMs: string;
  authorizationExpiresAtMs: string;
  ownerStepUp: boolean;
}

export interface SupportInboxDraft {
  inviteRecipient: string;
  inviteCode: string;
  inviteTtlHours: string;
  inviteMessageHex: string;
  readerId: string;
  readerScopes: string;
  readerTtlHours: string;
  bundleId: string;
}

export interface ChatAttachment {
  id: string;
  name: string;
  size: number;
  mime: string;
  progress: number;
  state: "reading" | "ready" | "sending" | "sent" | "error";
  shareLink: string;
  resourceId: string;
  contentHex: string;
  previewUrl: string;
  textPreview: string;
  error: string;
}

export interface ResourcePreview {
  state: "loading" | "ready" | "error";
  base64: string;
  error: string;
}

export interface AppState {
  status: NodeStatus | null;
  explain: ExplainConfigResponse | null;
  workloads: WorkloadStatus[];
  messages: ListMessagesResponse | null;
  messageDraftDestination: string;
  messageDraftBody: string;
  messageDraftExpiry: string;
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
  supportBundles: SupportBundleInfo[];
  supportAgentBundle: SupportAgentBundleInfo | null;
  telemetryDraft: TelemetryConsentDraft | null;
  supportInboxDraft: SupportInboxDraft | null;
  logs: LogLine[];
  plan: ConfigPlanResponse | null;
  plannedToml: string;
  planSource: "network" | "connect" | null;
  lastOperation: OperationHandle | null;
  selectedPreset: string;
  killSwitch: boolean;
  draftToml: string;
  settingsDraft: Record<string, string>;
  delegations: DelegationRequest[];
  revokedIds: string[];
  leakTest: "not-run" | "clean" | "leaking";
  leakDetail: string;
  supportBundlePath: string;
  supportBundleReviewed: boolean;
  contacts: Contact[];
  contactEndpoints: Record<string, string>;
  resourcePreviews: Record<string, ResourcePreview>;
  profiles: SavedProfile[];
  shareLinks: WorkspaceShareLinkRecord[];
  syncFolders: WorkspaceSyncFolderRecord[];
  syncConflicts: WorkspaceSyncConflictRecord[];
  installedPlugins: WorkspaceInstalledPluginRecord[];
  dnsBlocklistText: string;
  dnsAllowlistText: string;
  dnsDraftDirty: boolean;
  dnsStatus: DnsPolicyStatus | null;
  connectivityPaused: boolean;
  connectivityReason: string;
  connectionCheck: ConnectionCheckResult | null;
  onboardingDismissed: boolean;
  setup: SetupDraft;
  setupPlan: ConfigPlanResponse | null;
  setupPlannedToml: string;
  setupBusy: boolean;
  setupHydrated: boolean;
  dashboardPlan: ConfigPlanResponse | null;
  dashboardPlannedToml: string;
  dashboardBusy: boolean;
  dashboardConfirmed: boolean;
  vpnDraftDirty: boolean;
  vpnEnabled: boolean;
  vpnSplitTunnel: boolean;
  vpnExitNode: string;
  vpnDnsMode: SetupDnsMode;
  vpnKillSwitch: boolean;
  vpnRoutesText: string;
  messageSearch: string;
  messageReplyToId: string;
  messageReplies: Record<string, string>;
  pendingContactLink: string;
  attachments: ChatAttachment[];
  sharedFiles: ChatAttachment[];
  notice: string;
  error: string;
}

export const DEFAULT_DRAFT_TOML = `[routing]
default_profile = "direct-multipath"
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

export function createState(): AppState {
  return {
    status: null,
    explain: null,
    workloads: [],
    messages: null,
    messageDraftDestination: "",
    messageDraftBody: "",
    messageDraftExpiry: "0",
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
    supportBundles: [],
    supportAgentBundle: null,
    telemetryDraft: null,
    supportInboxDraft: null,
    logs: [],
    plan: null,
    plannedToml: "",
    planSource: null,
    lastOperation: null,
    selectedPreset: "fast-transfer",
    killSwitch: false,
    draftToml: DEFAULT_DRAFT_TOML,
    settingsDraft: {},
    delegations: [],
    revokedIds: [],
    leakTest: "not-run",
    leakDetail: "",
    supportBundleReviewed: false,
    supportBundlePath: "",
    contacts: [],
    contactEndpoints: loadContactEndpoints(),
    resourcePreviews: {},
    profiles: [],
    shareLinks: [],
    syncFolders: [],
    syncConflicts: [],
    installedPlugins: [],
    dnsBlocklistText: "",
    dnsAllowlistText: "",
    dnsDraftDirty: false,
    dnsStatus: null,
    connectivityPaused: false,
    connectivityReason: "",
    connectionCheck: null,
    onboardingDismissed: loadSetupDismissed(),
    setup: loadSetupDraft(defaultSetupDraft({
      displayName: "",
      stateDir: "",
      storageLocation: "",
      preset: "fast-transfer",
      vpnEnabled: false,
      routingMode: "split",
      exitNode: "",
      dnsMode: "disabled",
      killSwitch: true,
    })),
    setupPlan: null,
    setupPlannedToml: "",
    setupBusy: false,
    setupHydrated: false,
    dashboardPlan: null,
    dashboardPlannedToml: "",
    dashboardBusy: false,
    dashboardConfirmed: false,
    vpnDraftDirty: false,
    vpnEnabled: false,
    vpnSplitTunnel: false,
    vpnExitNode: "",
    vpnDnsMode: "disabled",
    vpnKillSwitch: true,
    vpnRoutesText: "",
    messageSearch: "",
    messageReplyToId: "",
    messageReplies: {},
    pendingContactLink: "",
    attachments: [],
    sharedFiles: [],
    notice: "",
    error: "",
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
    client.listDelegations(),
    client.listMessages(),
    client.diagnostics(),
    client.diagnosticProbes(),
    client.shellDiagnostics(),
    client.getWorkspace(),
    client.getDnsPolicy(),
  ]);
  const [status, explain, workloads, events, logs, delegations, messages, diagnostics, probes, shell, workspace, dns] = results;
  const initialLoad = state.status === null;
  const hasStagedKillSwitch = state.settingsDraft["vpn.kill_switch"] !== undefined;
  let derivedKillSwitch: boolean | null = null;
  if (status.status === "fulfilled") {
    state.status = status.value;
    if (initialLoad) {
      state.selectedPreset = status.value.preset || state.selectedPreset;
    }
    if (!hasStagedKillSwitch) {
      derivedKillSwitch = status.value.role !== "field-relay";
    }
  }
  if (dns.status === "fulfilled") {
    state.dnsStatus = dns.value.status;
    if (!state.dnsDraftDirty) {
      state.dnsBlocklistText = dns.value.blocklist_text;
      state.dnsAllowlistText = dns.value.allowlist_text;
    }
  }
  if (explain.status === "fulfilled") {
    state.explain = explain.value;
    if (!hasStagedKillSwitch) {
      const killSwitchEntry = explain.value.entries.find((entry) => entry.key === "vpn.kill_switch");
      if (killSwitchEntry) derivedKillSwitch = killSwitchEntry.value === "true";
    }
  }
  if (workloads.status === "fulfilled") state.workloads = workloads.value.workloads;
  if (events.status === "fulfilled") {
    // The daemon retains the authoritative bounded event buffer. Replacing on
    // every refresh resets the cursor across daemon restarts instead of
    // reusing a process-local sequence from an earlier daemon lifetime.
    state.events = events.value.slice(-2000);
  }
  if (logs.status === "fulfilled") state.logs = logs.value.lines;
  if (delegations.status === "fulfilled") {
    state.delegations = delegations.value.delegations.map(delegationFromApi);
  }
  if (messages.status === "fulfilled") state.messages = messages.value;
  if (diagnostics.status === "fulfilled") state.diagnostics = diagnostics.value;
  if (probes.status === "fulfilled") state.diagnosticProbes = probes.value;
  if (shell.status === "fulfilled") state.shellDiagnostics = shell.value;
  if (workspace.status === "fulfilled") {
    state.contacts = contactsFromRecords(workspace.value.contacts);
    state.profiles = profilesFromRecords(workspace.value.profiles);
    state.shareLinks = workspace.value.share_links;
    state.syncFolders = workspace.value.sync_folders;
    state.syncConflicts = workspace.value.sync_conflicts;
    state.installedPlugins = workspace.value.installed_plugins;
    state.connectivityPaused = workspace.value.connectivity?.paused === true;
    state.connectivityReason = workspace.value.connectivity?.reason ?? "";
  } else {
    state.error = String(workspace.reason);
  }
  if (state.diagnostics && state.explain) {
    const vpnEntry = (key: string): string | null =>
      state.explain?.entries.find((entry) => entry.key === key)?.value ?? null;
    if (!state.vpnDraftDirty) {
      const enabledEntry = vpnEntry("vpn.enabled");
      if (enabledEntry !== null) state.vpnEnabled = enabledEntry === "true";
      const splitEntry = vpnEntry("vpn.split_tunnel");
      if (splitEntry !== null) state.vpnSplitTunnel = splitEntry === "true";
      const dnsMode = vpnEntry("vpn.dns_mode");
      if (dnsMode !== null) {
        state.vpnDnsMode =
          dnsMode === "remote" ? "remote" : dnsMode === "local-split" ? "local-split" : "disabled";
      }
      const exitNode = vpnEntry("vpn.exit_node");
      if (exitNode !== null) state.vpnExitNode = exitNode;
      state.vpnKillSwitch = state.killSwitch;
    }
    if (!state.setupHydrated) {
      const stateDir = state.diagnostics.service?.state_dir ?? state.shellDiagnostics?.state_dir ?? "";
      const saved = hasSavedSetupDraft();
      const belongsToOtherState =
        saved && state.setup.stateDir.length > 0 && stateDir.length > 0 && state.setup.stateDir !== stateDir;
      if (!saved || belongsToOtherState) {
        state.setup = defaultSetupDraft({
          displayName: state.messages?.local_id.trim() || state.status?.role || "quantlinks-node",
          stateDir,
          storageLocation:
            stateDir.length > 0 ? `${stateDir.replace(/\/+$/, "")}/store-forward` : "store-forward",
          preset: state.status?.preset || "fast-transfer",
          vpnEnabled: vpnEntry("vpn.enabled") === "true",
          routingMode: "split",
          exitNode: vpnEntry("vpn.exit_node") ?? "",
          dnsMode:
            vpnEntry("vpn.dns_mode") === "remote"
              ? "remote"
              : vpnEntry("vpn.dns_mode") === "local-split"
                ? "local-split"
                : "disabled",
          killSwitch: state.killSwitch,
        });
        state.onboardingDismissed = false;
        saveSetupDismissed(false);
        saveSetupDraft(state.setup);
      } else {
        if (state.setup.stateDir.length === 0) state.setup.stateDir = stateDir;
        if (!state.setup.storageLocation) {
          state.setup.storageLocation =
            stateDir.length > 0 ? `${stateDir.replace(/\/+$/, "")}/store-forward` : "store-forward";
        }
        if (!state.setup.displayName) {
          state.setup.displayName = state.messages?.local_id.trim() || "quantlinks-node";
        }
        saveSetupDraft(state.setup);
      }
      state.setupHydrated = true;
    }
    if (!state.vpnRoutesText) {
      state.vpnRoutesText = vpnEntry("vpn.routes") ?? "";
    }
  }
  if (!hasStagedKillSwitch) {
    if (derivedKillSwitch !== null) {
      state.killSwitch = derivedKillSwitch;
      if (initialLoad) {
        state.draftToml = setTomlKillSwitch(state.draftToml, state.killSwitch);
      }
    } else if (initialLoad) {
      state.draftToml = setTomlKillSwitch(state.draftToml, state.killSwitch);
    }
  }
  const failures = results.filter((result): result is PromiseRejectedResult => result.status === "rejected");
  if (failures.length > 0) {
    const errorMessages = new Set(failures.map((failure) => String(failure.reason)));
    state.error = Array.from(errorMessages).join("; ");
  }
}

let liveRefreshInFlight = false;

function lastEventSequence(events: ApiEvent[]): number {
  let max = 0;
  for (const event of events) {
    if (event.sequence > max) max = event.sequence;
  }
  return max;
}

// Lightweight background refresh used by the UI's live mode. It only updates
// daemon-owned state (status, messages, diagnostics, and new events) and leaves
// every local draft/search/focus field untouched.
export async function refreshLiveState(client: NetApiClient, state: AppState): Promise<boolean> {
  if (liveRefreshInFlight) return false;
  liveRefreshInFlight = true;
  try {
    const after = lastEventSequence(state.events);
    const [status, messages, diagnostics, events] = await Promise.allSettled([
      client.getNodeStatus(),
      client.listMessages(),
      client.diagnostics(),
      client.subscribe(after),
    ]);
    let changed = false;
    if (status.status === "fulfilled" && JSON.stringify(status.value) !== JSON.stringify(state.status)) {
      state.status = status.value;
      changed = true;
    }
    if (messages.status === "fulfilled" && JSON.stringify(messages.value) !== JSON.stringify(state.messages)) {
      state.messages = messages.value;
      changed = true;
    }
    if (
      diagnostics.status === "fulfilled" &&
      JSON.stringify(diagnostics.value) !== JSON.stringify(state.diagnostics)
    ) {
      state.diagnostics = diagnostics.value;
      changed = true;
    }
    if (events.status === "fulfilled" && events.value.length > 0) {
      const known = new Set(state.events.map((event) => event.sequence));
      const fresh = events.value.filter((event) => !known.has(event.sequence));
      if (fresh.length > 0) {
        state.events = [...state.events, ...fresh].sort((left, right) => left.sequence - right.sequence).slice(-2000);
        changed = true;
      }
    }
    return changed;
  } finally {
    liveRefreshInFlight = false;
  }
}

function delegationFromApi(record: DelegationRecord): DelegationRequest {
  const action = record.effect?.action;
  const gender = record.gender === "masculine" || record.gender === "feminine" ? record.gender : "other";
  return {
    id: record.id,
    requester: record.requester,
    gender,
    effect: {
      action:
        action === "send-media" || action === "write-site" || action === "read-files"
          ? action
          : "read-files",
      resource: record.effect?.resource ?? "",
      expiresAtMs: record.effect?.expires_at_ms ?? 0,
    },
    provenance: record.provenance.map((entry) => ({
      role: entry.role === "device" || entry.role === "plugin" ? entry.role : "root",
      signer: entry.signer,
    })),
    scopes: record.scopes,
    disclosure: {
      encoding: record.disclosure?.encoding ?? "",
      cid: record.disclosure?.cid ?? "",
      byteRange: record.disclosure?.byte_range ?? "",
    },
  };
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
  const hasLivePath = latestPaths(state).length > 0;
  if (hasLivePath) return "direct";
  if (state.status && state.status.active_peers > 0) return "relay";
  return "blocked";
}

const latestPathsCache = new WeakMap<ApiEvent[], Array<{
  peerId: string;
  pathId: string;
  kind: string;
  rttMs: number;
}>>();

export function latestPaths(state: AppState): Array<{
  peerId: string;
  pathId: string;
  kind: string;
  rttMs: number;
}> {
  const cached = latestPathsCache.get(state.events);
  if (cached) return cached;
  const byPath = new Map<string, { peerId: string; pathId: string; kind: string; rttMs: number }>();
  for (const event of state.events) {
    if (!event.peer_path) continue;
    const peerPath = event.peer_path;
    const key = `${peerPath.peer_id}:${peerPath.path_id}`;
    if (peerPath.kind === "removed") {
      byPath.delete(key);
      continue;
    }
    if (peerPath.kind === "added" || peerPath.kind === "migrated") {
      byPath.set(key, {
        peerId: peerPath.peer_id,
        pathId: peerPath.path_id,
        kind: peerPath.kind,
        rttMs: peerPath.rtt_ms,
      });
    }
  }
  const result = Array.from(byPath.values());
  latestPathsCache.set(state.events, result);
  return result;
}
