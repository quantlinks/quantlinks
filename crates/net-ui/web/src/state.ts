// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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
  WorkspaceAttachmentRecord,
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
import { parseVpnRoutes, vpnRoutesDisplayText } from "./vpnRoutes";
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
  loadSetupGuideHidden,
  profilesFromRecords,
  saveContactEndpoint,
  saveSetupDismissed,
} from "./workspace";
import { configureWorkflowSync, hydrateWorkflowState } from "./workflows";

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

export interface FormDrafts {
  contactAddLink: string;
  contactAddPetname: string;
  profileName: string;
  profileDescription: string;
  pauseReason: string;
  shareKind: string;
  shareTarget: string;
  shareLabel: string;
  syncName: string;
  syncPath: string;
  syncPolicy: string;
  pluginManifestPath: string;
  pluginWasmPath: string;
  pluginTokenChain: string;
  transferDestination: string;
  transferPayload: string;
  siteHostTarget: string;
  siteHostLabel: string;
  siteHostExpiry: string;
  transportMaxFrames: string;
  transportFramesJson: string;
}

export interface ConfirmGates {
  networkApply: boolean;
  connectApply: boolean;
  setupApply: boolean;
  pluginInstall: boolean;
  emergencyStop: boolean;
  doctorRepair: boolean;
  updateApply: boolean;
  workloadTransfer: boolean;
  workloadSite: boolean;
  workloadMedia: boolean;
  workloadPlugin: boolean;
  workloadOther: boolean;
}

export interface LiveRefreshResult {
  changed: boolean;
  error: string;
}

export interface ChatAttachment {
  id: string;
  name: string;
  size: number;
  mime: string;
  progress: number;
  state: "reading" | "ready" | "sending" | "sent" | "error" | "queued" | "received" | "deleted";
  shareLink: string;
  resourceId: string;
  contentHex: string;
  previewUrl: string;
  textPreview: string;
  error: string;
  peer: string;
  conversation: string;
  direction: "outbound" | "received";
  messageId: string;
  persisted: boolean;
}

export interface ResourcePreview {
  state: "loading" | "ready" | "error";
  base64: string;
  error: string;
}

export interface AppliedVpnState {
  enabled: boolean;
  splitTunnel: boolean;
  exitNode: string;
  dnsMode: SetupDnsMode;
  killSwitch: boolean;
  routesText: string;
}

export interface ThroughputSample {
  timestampMs: number;
  txBytes: number;
  rxBytes: number;
}

export interface ThroughputRates {
  txBps: number;
  rxBps: number;
  sampledAtMs: number;
}

export interface AppState {
  status: NodeStatus | null;
  explain: ExplainConfigResponse | null;
  workloads: WorkloadStatus[];
  messages: ListMessagesResponse | null;
  messageDraftDestination: string;
  messageDraftBody: string;
  messageDraftExpiry: string;
  selectedConversation: string;
  conversationDrafts: Record<string, string>;
  chatLastRead: Record<string, number>;
  chatMarkedIds: string[];
  chatMessageConversations: Record<string, string>;
  chatPeerAliases: Record<string, string>;
  messageComposerBusy: boolean;
  messageComposerCaretStart: number;
  messageComposerCaretEnd: number;
  chatStickToBottom: boolean;
  chatDetailsOpen: boolean;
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
  transferFileHex: string;
  transferFileName: string;
  transferStartNotice: string;
  transportLastResult: string;
  dnsBlocklistText: string;
  dnsAllowlistText: string;
  dnsDraftDirty: boolean;
  dnsStatus: DnsPolicyStatus | null;
  connectivityPaused: boolean;
  connectivityReason: string;
  connectionCheck: ConnectionCheckResult | null;
  onboardingDismissed: boolean;
  setupGuideHidden: boolean;
  setup: SetupDraft;
  setupPlan: ConfigPlanResponse | null;
  setupPlannedToml: string;
  setupBusy: boolean;
  setupAutoPlanStarted: boolean;
  setupHydrated: boolean;
  eventEpoch: number;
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
  appliedVpn: AppliedVpnState | null;
  throughputSample: ThroughputSample | null;
  throughputRates: ThroughputRates | null;
  messageSearch: string;
  messageReplyToId: string;
  messageReplies: Record<string, string>;
  pendingContactLink: string;
  pendingShareId: string;
  attachments: ChatAttachment[];
  sharedFiles: ChatAttachment[];
  formDrafts: FormDrafts;
  confirmGates: ConfirmGates;
  notice: string;
  error: string;
}

function workspaceAttachmentRecords(workspace: {
  attachments?: WorkspaceAttachmentRecord[];
}): WorkspaceAttachmentRecord[] {
  return workspace.attachments ?? [];
}

function attachmentState(value: string): ChatAttachment["state"] {
  switch (value) {
    case "reading":
    case "ready":
    case "sending":
    case "sent":
    case "error":
    case "queued":
    case "received":
    case "deleted":
      return value;
    default:
      return "error";
  }
}

function mergeAttachmentRecords(
  records: WorkspaceAttachmentRecord[],
  existing: ChatAttachment[],
): ChatAttachment[] {
  const previous = new Map(existing.map((entry) => [entry.id, entry]));
  return records.map((record) => {
    const old = previous.get(record.id);
    return {
      id: record.id,
      name: record.name,
      size: record.size,
      mime: record.mime,
      progress: old?.progress ?? (record.state === "queued" ? 100 : 0),
      state: attachmentState(record.state),
      shareLink: record.share_link,
      resourceId: old?.resourceId ?? "",
      contentHex: old?.contentHex ?? "",
      previewUrl: old?.previewUrl ?? "",
      textPreview: old?.textPreview ?? "",
      error: "",
      peer: record.conversation,
      conversation: record.conversation,
      direction: record.direction === "received" ? "received" : "outbound",
      messageId: record.message_id,
      persisted: true,
    };
  });
}

export const DEFAULT_DRAFT_TOML = `[routing]
default_profile = "direct-multipath"
`;

const CHAT_LAST_READ_KEY = "quantlinks.ui.chat.lastread.v1";

function loadChatLastRead(): Record<string, number> {
  try {
    const raw = window.localStorage.getItem(CHAT_LAST_READ_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const result: Record<string, number> = {};
    for (const [peer, value] of Object.entries(parsed)) {
      if (typeof value === "number" && Number.isFinite(value) && peer.length > 0) {
        result[peer] = value;
      }
    }
    return result;
  } catch {
    return {};
  }
}

function loadStringMap(key: string): Record<string, string> {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const result: Record<string, string> = {};
    for (const [name, value] of Object.entries(parsed)) {
      if (typeof value === "string" && name.length > 0 && value.length > 0) {
        result[name] = value;
      }
    }
    return result;
  } catch {
    return {};
  }
}

export function saveStringMap(key: string, values: Record<string, string>): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(values));
  } catch {
    // Persistent UI state is best-effort when storage is disabled.
  }
}

export function saveChatLastRead(marks: Record<string, number>): void {
  try {
    window.localStorage.setItem(CHAT_LAST_READ_KEY, JSON.stringify(marks));
  } catch {
    // Storage can be disabled; unread state still works for this session.
  }
}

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
    selectedConversation: "",
    conversationDrafts: {},
    chatLastRead: loadChatLastRead(),
    chatMarkedIds: [],
    chatMessageConversations: loadStringMap("quantlinks.ui.chat.message-conversations.v1"),
    chatPeerAliases: loadStringMap("quantlinks.ui.chat.peer-aliases.v1"),
    messageComposerBusy: false,
    messageComposerCaretStart: 0,
    messageComposerCaretEnd: 0,
    chatStickToBottom: true,
    chatDetailsOpen: true,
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
    killSwitch: true,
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
    transferFileHex: "",
    transferFileName: "",
    transferStartNotice: "",
    transportLastResult: "",
    dnsBlocklistText: "",
    dnsAllowlistText: "",
    dnsDraftDirty: false,
    dnsStatus: null,
    connectivityPaused: false,
    connectivityReason: "",
    connectionCheck: null,
    onboardingDismissed: loadSetupDismissed(),
    setupGuideHidden: loadSetupGuideHidden(),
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
    setupAutoPlanStarted: false,
    setupHydrated: false,
    eventEpoch: 0,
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
    appliedVpn: null,
    throughputSample: null,
    throughputRates: null,
    messageSearch: "",
    messageReplyToId: "",
    messageReplies: {},
    pendingContactLink: "",
    pendingShareId: "",
    attachments: [],
    sharedFiles: [],
    formDrafts: {
      contactAddLink: "",
      contactAddPetname: "",
      profileName: "",
      profileDescription: "",
      pauseReason: "",
      shareKind: "file",
      shareTarget: "",
      shareLabel: "",
      syncName: "",
      syncPath: "",
      syncPolicy: "prompt",
      pluginManifestPath: "",
      pluginWasmPath: "",
      pluginTokenChain: "",
      transferDestination: "",
      transferPayload: "",
      siteHostTarget: "",
      siteHostLabel: "",
      siteHostExpiry: "0",
      transportMaxFrames: "16",
      transportFramesJson: "[]",
    },
    confirmGates: {
      networkApply: false,
      connectApply: false,
      setupApply: false,
      pluginInstall: false,
      emergencyStop: false,
      doctorRepair: false,
      updateApply: false,
      workloadTransfer: false,
      workloadSite: false,
      workloadMedia: false,
      workloadPlugin: false,
      workloadOther: false,
    },
    notice: "",
    error: "",
  };
}

export function setKillSwitch(state: AppState, enabled: boolean): void {
  state.killSwitch = enabled;
  state.vpnKillSwitch = enabled;
}

function byteCounterMetric(
  metrics: NonNullable<DiagnosticsSnapshot["metrics"]>,
  names: string[],
): number | null {
  let total = 0;
  let found = false;
  for (const metric of metrics) {
    const metricName = metric.name.toLowerCase();
    if (!names.includes(metricName)) continue;
    const value = Number.parseFloat(metric.value);
    if (!Number.isFinite(value) || value < 0) continue;
    total += value;
    found = true;
  }
  return found ? total : null;
}

/**
 * Derives live Tx/Rx rates from daemon-owned monotonic byte counters by
 * comparing the current diagnostics snapshot with the previous sample. No
 * extra daemon API is required; a first sample only establishes a baseline.
 */
export function updateThroughputSample(state: AppState, nowMs = Date.now()): void {
  const metrics = state.diagnostics?.metrics ?? [];
  const airtimeTx = byteCounterMetric(metrics, ["airtime_tx_bytes"]);
  const airtimeRx = byteCounterMetric(metrics, ["airtime_rx_bytes"]);
  const tx = airtimeTx !== null && airtimeRx !== null
    ? airtimeTx
    : byteCounterMetric(metrics, ["host_network_tx_bytes"]);
  const rx = airtimeTx !== null && airtimeRx !== null
    ? airtimeRx
    : byteCounterMetric(metrics, ["host_network_rx_bytes"]);
  if (tx === null || rx === null) return;
  const previous = state.throughputSample;
  state.throughputSample = { timestampMs: nowMs, txBytes: tx, rxBytes: rx };
  if (!previous) {
    state.throughputRates = null;
    return;
  }
  const elapsedMs = nowMs - previous.timestampMs;
  if (elapsedMs <= 0 || tx < previous.txBytes || rx < previous.rxBytes) {
    state.throughputRates = null;
    return;
  }
  state.throughputRates = {
    txBps: ((tx - previous.txBytes) * 8 * 1000) / elapsedMs,
    rxBps: ((rx - previous.rxBytes) * 8 * 1000) / elapsedMs,
    sampledAtMs: nowMs,
  };
}

export function vpnDraftHasChanges(state: AppState): boolean {
  const applied = state.appliedVpn;
  if (!applied) return state.vpnDraftDirty;
  const { routes } = parseVpnRoutes(state.vpnRoutesText);
  const appliedRoutes = parseVpnRoutes(applied.routesText).routes;
  return (
    state.vpnEnabled !== applied.enabled ||
    state.vpnSplitTunnel !== applied.splitTunnel ||
    state.vpnExitNode !== applied.exitNode ||
    state.vpnDnsMode !== applied.dnsMode ||
    state.killSwitch !== applied.killSwitch ||
    routes.length !== appliedRoutes.length ||
    routes.some((route, index) => route !== appliedRoutes[index])
  );
}

export async function loadState(client: NetApiClient, state: AppState): Promise<void> {
  state.error = "";
  configureWorkflowSync(client);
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
  const killSwitchLocked = hasStagedKillSwitch || state.vpnDraftDirty;
  let derivedKillSwitch: boolean | null = null;
  if (status.status === "fulfilled") {
    state.status = status.value;
    state.eventEpoch = status.value.event_epoch ?? 0;
    if (initialLoad) {
      state.selectedPreset = status.value.preset || state.selectedPreset;
    }
    if (!killSwitchLocked) {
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
    if (!killSwitchLocked) {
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
  if (diagnostics.status === "fulfilled") {
    state.diagnostics = diagnostics.value;
    updateThroughputSample(state);
  }
  if (probes.status === "fulfilled") state.diagnosticProbes = probes.value;
  if (shell.status === "fulfilled") state.shellDiagnostics = shell.value;
  if (workspace.status === "fulfilled") {
    state.contacts = contactsFromRecords(workspace.value.contacts);
    for (const record of workspace.value.contacts) {
      const endpoint = (record.endpoint ?? "").trim().toLowerCase();
      if (endpoint.length > 0) {
        state.contactEndpoints = saveContactEndpoint(record.peer, endpoint, state.contactEndpoints);
      }
    }
    const endpointUpdates = state.contacts.flatMap((contact) => {
      const endpoint = (state.contactEndpoints[contact.peer] ?? "").trim().toLowerCase();
      const stored = (workspace.value.contacts.find((record) => record.peer === contact.peer)?.endpoint ?? "")
        .trim()
        .toLowerCase();
      if (endpoint.length === 0 || endpoint === stored) return [];
      return [
        client
          .mutateContact(
            "upsert",
            contact.peer,
            contact.petname,
            contact.claimedName,
            `contact-endpoint-${contact.peer}-${endpoint}`,
            endpoint,
          )
          .catch(() => undefined),
      ];
    });
    await Promise.all(endpointUpdates);
    state.profiles = profilesFromRecords(workspace.value.profiles);
    state.shareLinks = workspace.value.share_links;
    state.syncFolders = workspace.value.sync_folders;
    state.syncConflicts = workspace.value.sync_conflicts;
    state.installedPlugins = workspace.value.installed_plugins;
    hydrateWorkflowState(workspace.value.workflows_json);
    state.attachments = mergeAttachmentRecords(workspaceAttachmentRecords(workspace.value), state.attachments);
    state.connectivityPaused = workspace.value.connectivity?.paused === true;
    state.connectivityReason = workspace.value.connectivity?.reason ?? "";
  } else {
    state.error = String(workspace.reason);
  }
  if (state.diagnostics && state.explain) {
    const vpnEntry = (key: string): string | null =>
      state.explain?.entries.find((entry) => entry.key === key)?.value ?? null;
    const enabledEntry = vpnEntry("vpn.enabled");
    const splitEntry = vpnEntry("vpn.split_tunnel");
    const dnsEntry = vpnEntry("vpn.dns_mode");
    const exitEntry = vpnEntry("vpn.exit_node");
    const killSwitchEntry = vpnEntry("vpn.kill_switch");
    const routesEntry = vpnEntry("vpn.routes");
    const applied: AppliedVpnState = {
      enabled: enabledEntry === null ? (state.appliedVpn?.enabled ?? state.vpnEnabled) : enabledEntry === "true",
      splitTunnel: splitEntry === null ? (state.appliedVpn?.splitTunnel ?? state.vpnSplitTunnel) : splitEntry === "true",
      exitNode: exitEntry ?? state.appliedVpn?.exitNode ?? state.vpnExitNode,
      dnsMode:
        dnsEntry === "remote"
          ? "remote"
          : dnsEntry === "local-split"
            ? "local-split"
            : dnsEntry === "disabled"
              ? "disabled"
              : (state.appliedVpn?.dnsMode ?? state.vpnDnsMode),
      killSwitch:
        killSwitchEntry === null
          ? (state.appliedVpn?.killSwitch ?? state.vpnKillSwitch)
          : killSwitchEntry === "true",
      routesText: vpnRoutesDisplayText(
        routesEntry ?? state.appliedVpn?.routesText ?? "",
      ),
    };
    state.appliedVpn = applied;
    if (!state.vpnDraftDirty) {
      state.vpnEnabled = applied.enabled;
      state.vpnSplitTunnel = applied.splitTunnel;
      state.vpnDnsMode = applied.dnsMode;
      state.vpnExitNode = applied.exitNode;
      setKillSwitch(state, killSwitchEntry === null ? state.killSwitch : applied.killSwitch);
      state.vpnRoutesText = applied.routesText;
    }
    if (!state.setupHydrated) {
      const stateDir = state.diagnostics.service?.state_dir ?? state.shellDiagnostics?.state_dir ?? "";
      const saved = hasSavedSetupDraft();
      const belongsToOtherState =
        saved && state.setup.stateDir.length > 0 && stateDir.length > 0 && state.setup.stateDir !== stateDir;
      const explainedName = vpnEntry("node.display_name");
      const configuredName = explainedName && explainedName !== "null" ? explainedName : "";
      if (!saved || belongsToOtherState) {
        const setupPreset = state.status?.preset || "fast-transfer";
        const presetConstrained =
          setupPreset === "lan-mesh" || setupPreset === "field" || setupPreset === "deep-space";
        const splitTunnelEntry = vpnEntry("vpn.split_tunnel");
        state.setup = defaultSetupDraft({
          displayName:
            configuredName || state.messages?.local_id.trim() || state.status?.role || "quantlinks-node",
          stateDir,
          storageLocation:
            stateDir.length > 0 ? `${stateDir.replace(/\/+$/, "")}/store-forward` : "store-forward",
          preset: setupPreset,
          vpnEnabled: vpnEntry("vpn.enabled") === "true",
          routingMode: splitTunnelEntry === "false" ? "full" : splitTunnelEntry === "true" ? "split" : (state.vpnSplitTunnel ? "split" : "full"),
          exitNode: vpnEntry("vpn.exit_node") ?? "",
          dnsMode:
            vpnEntry("vpn.dns_mode") === "remote"
              ? "remote"
              : vpnEntry("vpn.dns_mode") === "local-split"
                ? "local-split"
                : "disabled",
          killSwitch: state.killSwitch,
          natTraversal: !presetConstrained,
          peerDiscovery: !presetConstrained,
        });
        if (belongsToOtherState) {
          state.onboardingDismissed = false;
          saveSetupDismissed(false);
        }
        saveSetupDraft(state.setup);
      } else {
        if (state.setup.stateDir.length === 0) state.setup.stateDir = stateDir;
        if (!state.setup.storageLocation) {
          state.setup.storageLocation =
            stateDir.length > 0 ? `${stateDir.replace(/\/+$/, "")}/store-forward` : "store-forward";
        }
        if (!state.setup.displayName) {
          state.setup.displayName =
            configuredName || state.messages?.local_id.trim() || "quantlinks-node";
        }
        saveSetupDraft(state.setup);
      }
      state.setupHydrated = true;
    }
  }
  if (hasStagedKillSwitch) {
    setKillSwitch(state, state.settingsDraft["vpn.kill_switch"] === "true");
  } else if (state.vpnDraftDirty) {
    setKillSwitch(state, state.killSwitch);
  } else if (derivedKillSwitch !== null) {
    setKillSwitch(state, derivedKillSwitch);
    if (initialLoad) {
      state.draftToml = setTomlKillSwitch(state.draftToml, state.killSwitch);
    }
  } else if (initialLoad) {
    setKillSwitch(state, state.killSwitch);
    state.draftToml = setTomlKillSwitch(state.draftToml, state.killSwitch);
  } else {
    setKillSwitch(state, state.killSwitch);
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
export async function refreshLiveState(
  client: NetApiClient,
  state: AppState,
): Promise<LiveRefreshResult> {
  if (liveRefreshInFlight) return { changed: false, error: "" };
  liveRefreshInFlight = true;
  try {
    const after = lastEventSequence(state.events);
    const [status, messages, diagnostics, events, workspace] = await Promise.allSettled([
      client.getNodeStatus(),
      client.listMessages(),
      client.diagnostics(),
      client.subscribe(after),
      client.getWorkspace(),
    ]);
    let changed = false;
    let epochChanged = false;
    if (status.status === "fulfilled") {
      if (JSON.stringify(status.value) !== JSON.stringify(state.status)) {
        state.status = status.value;
        changed = true;
      }
      const nextEpoch = status.value.event_epoch ?? 0;
      if (state.eventEpoch !== 0 && nextEpoch !== state.eventEpoch) {
        epochChanged = true;
      }
      state.eventEpoch = nextEpoch;
    }
    if (messages.status === "fulfilled" && JSON.stringify(messages.value) !== JSON.stringify(state.messages)) {
      state.messages = messages.value;
      changed = true;
    }
    if (workspace.status === "fulfilled") {
      const nextContacts = contactsFromRecords(workspace.value.contacts);
      if (JSON.stringify(nextContacts) !== JSON.stringify(state.contacts)) {
        state.contacts = nextContacts;
        changed = true;
      }
      for (const record of workspace.value.contacts) {
        const endpoint = (record.endpoint ?? "").trim().toLowerCase();
        if (endpoint.length > 0) {
          state.contactEndpoints = saveContactEndpoint(record.peer, endpoint, state.contactEndpoints);
        }
      }
      const nextAttachments = mergeAttachmentRecords(
        workspace.value.attachments,
        state.attachments,
      );
      if (JSON.stringify(nextAttachments) !== JSON.stringify(state.attachments)) {
        state.attachments = nextAttachments;
        changed = true;
      }
    }
    if (
      diagnostics.status === "fulfilled" &&
      JSON.stringify(diagnostics.value) !== JSON.stringify(state.diagnostics)
    ) {
      state.diagnostics = diagnostics.value;
      updateThroughputSample(state);
      changed = true;
    }
    if (epochChanged) {
      const reset = await client.subscribe(0);
      state.events = reset.slice(-2000);
      changed = true;
    } else if (events.status === "fulfilled" && events.value.length > 0) {
      const known = new Set(state.events.map((event) => event.sequence));
      const fresh = events.value.filter((event) => !known.has(event.sequence));
      if (fresh.length > 0) {
        state.events = [...state.events, ...fresh].sort((left, right) => left.sequence - right.sequence).slice(-2000);
        changed = true;
      }
    }
    const failures = [status, messages, diagnostics, events, workspace].filter(
      (result): result is PromiseRejectedResult => result.status === "rejected",
    );
    const error =
      failures.length === 0
        ? ""
        : Array.from(new Set(failures.map((failure) => String(failure.reason)))).join("; ");
    return { changed, error };
  } catch (error) {
    return {
      changed: false,
      error: error instanceof Error ? error.message : String(error),
    };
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

export function activePeerCount(state: AppState): number {
  const reported = state.status?.active_peers ?? 0;
  if (reported > 0) return reported;
  const peers = new Set<string>();
  for (const session of state.diagnostics?.fast_path_sessions ?? []) {
    const id = (session.peer_key_prefix || session.remote || session.session_id).trim();
    if (id.length > 0) peers.add(id);
  }
  for (const path of state.diagnostics?.mesh_paths ?? []) {
    if (path.destination.length > 0) peers.add(path.destination);
  }
  for (const endpoint of state.diagnostics?.mesh_link_sessions ?? []) {
    if (endpoint.length > 0) peers.add(endpoint);
  }
  return peers.size;
}

function hasDirectTunnel(state: AppState): boolean {
  const sessions = state.diagnostics?.fast_path_sessions ?? [];
  if (sessions.some((session) => session.path.toLowerCase() === "direct")) return true;
  const meshPaths = state.diagnostics?.mesh_paths ?? [];
  return meshPaths.some((path) => path.hops === 1);
}

export function derivedConnectionKind(state: AppState): "direct" | "relay" | "degraded" | "blocked" {
  if (state.status && !state.status.duty_cycle_compliant) return "degraded";
  const peers = activePeerCount(state);
  const vpnTunnelActive = state.appliedVpn?.enabled === true;
  if (peers === 0) return vpnTunnelActive ? "relay" : "blocked";
  const hasLivePath = latestPaths(state).length > 0 || hasDirectTunnel(state);
  if (hasLivePath) return "direct";
  if (peers > 0) return "relay";
  return vpnTunnelActive ? "relay" : "blocked";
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
