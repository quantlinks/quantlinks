// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-backed workflow state cache. The renderer never stores workflow
//! authority locally: every read and mutation goes through `WorkflowCall`.

import type { NetApiClient } from "./api";

export const LOCAL_ACTOR = "self";

export type NotificationKind =
  | "system"
  | "file-offer"
  | "vpn-invite"
  | "ownership-transfer"
  | "media-request";
export type NotificationState = "pending" | "accepted" | "declined" | "done";

export interface WorkflowNotification {
  id: string;
  kind: NotificationKind;
  actor: string;
  targetId: string;
  summary: string;
  createdAtMs: number;
  read: boolean;
  state: NotificationState;
  requestId: string;
  feature: string;
  requestKind: string;
  detail: Record<string, unknown>;
}

export type VpnRole = "owner" | "admin" | "member";
export type MembershipState = "invited" | "active";

export interface VpnMember {
  peer: string;
  role: VpnRole;
  connect: boolean;
  state: MembershipState;
}

export interface VpnNetwork {
  id: string;
  name: string;
  owner: string;
  members: VpnMember[];
  routes: string[];
  gateways: Array<{ member: string; routes: string[]; exit: boolean }>;
  exitNode: string;
  epoch: number;
  serviceRunning: boolean;
  autoConnect: boolean;
  localConnected: boolean;
  ownershipTransferTo: string;
  createdAtMs: number;
  acceptedPolicy: boolean;
  mayConnect: boolean;
  addresses: Record<string, string>;
  deviceError: string;
}

export interface VpnInvite {
  id: string;
  networkId: string;
  networkName: string;
  from: string;
  to: string;
  state: "pending" | "accepted" | "declined";
  createdAtMs: number;
}

export type MediaMode = "voice-note" | "video-note" | "ptt" | "live-video";
export type MediaSessionState = "pending" | "active" | "declined" | "ended";

export interface MediaSession {
  id: string;
  peer: string;
  from: string;
  to: string;
  modes: MediaMode[];
  state: MediaSessionState;
  createdAtMs: number;
  startedAtMs: number;
  endedAtMs: number;
  mode: MediaMode;
  preview: string | null;
  reason: string;
  pttState: string;
}

export interface SiteVisibility {
  siteId: string;
  peer: string;
  listed: boolean;
}

export type TransferDecision = "accepted" | "declined" | "cancelled";

export interface DaemonTransfer {
  id: string;
  resource_id: string;
  direction: string;
  peer: string;
  state: string;
  name: string;
  mime: string;
  purpose: string;
  size: number;
  bytes_received: number;
  total_bytes: number;
  attachment_id: string | null;
  request_id: string | null;
  can_accept: boolean;
  can_cancel: boolean;
  reason: string | null;
}

export interface HostedSite {
  id: string;
  address: string;
  title: string;
  visibility: "public" | "contacts" | "selected";
  selected: string[];
}

export interface DaemonRequest {
  id: string;
  feature: string;
  kind: string;
  actor: string;
  recipient: string;
  target: string;
  summary: string;
  detail: Record<string, unknown>;
  state: string;
  created_ms: number;
  expires_ms: number;
  read: boolean;
  dismissed: boolean;
}

export interface WorkflowGate {
  open: boolean;
  platform: string;
  reason: string;
  development: boolean;
}

export interface WorkflowState {
  version: 1;
  notifications: WorkflowNotification[];
  vpnNetworks: VpnNetwork[];
  vpnInvites: VpnInvite[];
  mediaSessions: MediaSession[];
  siteVisibility: SiteVisibility[];
  siteAudience: Record<string, "public" | "contacts" | "selected">;
  transferDecisions: Record<string, TransferDecision>;
  autoAcceptPeers: string[];
  blockedPeers: string[];
  fileOffers: Record<string, "accepted" | "declined">;
  requests: DaemonRequest[];
  transfers: DaemonTransfer[];
  sites: HostedSite[];
  self: string;
  selfLink: string;
  unreadRequests: number;
  gates: {
    vpn: WorkflowGate;
    media: WorkflowGate;
  };
  mediaAvailable: Record<MediaMode, boolean>;
  mediaReasons: Record<MediaMode, string>;
}

export function emptyWorkflowState(): WorkflowState {
  return {
    version: 1,
    notifications: [],
    vpnNetworks: [],
    vpnInvites: [],
    mediaSessions: [],
    siteVisibility: [],
    siteAudience: {},
    transferDecisions: {},
    autoAcceptPeers: [],
    blockedPeers: [],
    fileOffers: {},
    requests: [],
    transfers: [],
    sites: [],
    self: "",
    selfLink: "",
    unreadRequests: 0,
    gates: {
      vpn: { open: true, platform: "", reason: "", development: false },
      media: { open: true, platform: "", reason: "", development: false },
    },
    mediaAvailable: {
      "voice-note": true,
      "video-note": true,
      ptt: true,
      "live-video": true,
    },
    mediaReasons: {
      "voice-note": "",
      "video-note": "",
      ptt: "",
      "live-video": "",
    },
  };
}

let snapshot: WorkflowState = emptyWorkflowState();
let daemonClient: NetApiClient | null = null;
let refreshPromise: Promise<void> | null = null;
let refreshChain: Promise<void> = Promise.resolve();

export function configureWorkflowSync(client: NetApiClient): void {
  daemonClient = client;
}

export function loadWorkflowState(): WorkflowState {
  return snapshot;
}

function asString(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function asNumber(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function asRecord(value: unknown): Record<string, unknown> {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value)) out[key] = entry;
    return out;
  }
  return {};
}

function requestKind(request: DaemonRequest): NotificationKind {
  if (request.feature === "transfers" || request.kind === "file_offer") return "file-offer";
  if (request.feature === "vpn" && request.kind === "vpn_invite") return "vpn-invite";
  if (request.feature === "vpn" && request.kind === "vpn_transfer") return "ownership-transfer";
  if (request.feature === "media") return "media-request";
  return "system";
}

function requestState(state: string): NotificationState {
  if (state === "pending") return "pending";
  if (state === "accepted") return "accepted";
  if (state === "declined" || state === "cancelled" || state === "expired") return "declined";
  return "done";
}

function mediaMode(value: string): MediaMode {
  return value === "voice-note" || value === "video-note" || value === "ptt" || value === "live-video"
    ? value
    : "voice-note";
}

function mapSession(raw: Record<string, unknown>): MediaSession {
  const modeText = asString(raw["mode"]) || asString(raw["kind"]) || "voice-note";
  const mode = mediaMode(modeText);
  const rawModes = Array.isArray(raw["modes"]) ? raw["modes"] : [modeText];
  const modes = rawModes
    .filter((entry): entry is string => typeof entry === "string")
    .map(mediaMode);
  const rawState = asString(raw["state"]);
  const state: MediaSessionState =
    rawState === "active" || rawState === "declined"
      ? rawState
      : rawState === "ended" || rawState === "failed"
        ? "ended"
        : rawState === "pending"
          ? "pending"
          : "pending";
  const direction = asString(raw["media_direction"]) || "outgoing";
  const peer = asString(raw["peer"]);
  const self = asString(raw["me"]) || asString(snapshot.self);
  const from = direction === "incoming" ? peer : self || asString(raw["from"]) || LOCAL_ACTOR;
  const to = direction === "incoming" ? self || asString(raw["to"]) || LOCAL_ACTOR : peer;
  return {
    id: asString(raw["id"]),
    peer,
    from,
    to,
    modes: modes.length > 0 ? modes : [mode],
    state,
    createdAtMs: asNumber(raw["created_ms"]),
    startedAtMs: asNumber(raw["started_ms"]),
    endedAtMs: asNumber(raw["ended_ms"]),
    mode,
    preview: typeof raw["preview"] === "string" ? raw["preview"] : null,
    reason: asString(raw["reason"]),
    pttState: asString(raw["ptt_state"]),
  };
}

function mapNetwork(raw: Record<string, unknown>): VpnNetwork {
  const members = Array.isArray(raw["members"]) ? raw["members"] : [];
  const addresses: Record<string, string> = {};
  const transfer = asRecord(raw["transfer"]);
  return {
    id: asString(raw["network"]) || asString(raw["id"]),
    name: asString(raw["name"]),
    owner: asString(raw["owner"]),
    members: members.map((value) => {
      const member = asRecord(value);
      const peer = asString(member["peer"]);
      const address = asString(member["address"]);
      if (address.length > 0) addresses[peer] = address;
      const rawRole = asString(member["role"]);
      const role: VpnRole =
        rawRole === "owner" ? "owner" : rawRole === "admin" ? "admin" : "member";
      const granted = member["granted"] === true || member["connect"] === true;
      return { peer, role, connect: granted, state: "active" as const };
    }),
    routes: Array.isArray(raw["routes"]) ? raw["routes"].filter((v): v is string => typeof v === "string") : [],
    gateways: (() => {
      const rawGateways = asRecord(raw["policy"])["gateways"];
      if (!Array.isArray(rawGateways)) return [];
      const out: Array<{ member: string; routes: string[]; exit: boolean }> = [];
      for (const value of rawGateways) {
        const gateway = asRecord(value);
        out.push({
          member: asString(gateway["member"]),
          routes: Array.isArray(gateway["routes"])
            ? gateway["routes"].filter((v): v is string => typeof v === "string")
            : [],
          exit: gateway["exit"] === true,
        });
      }
      return out;
    })(),
    exitNode: asString(raw["exit_node"]),
    epoch: asNumber(raw["epoch"]),
    serviceRunning: raw["service_running"] === true,
    autoConnect: raw["auto_connect"] !== false,
    localConnected: raw["connected"] === true || raw["local_connected"] === true,
    ownershipTransferTo: asString(transfer["successor"]),
    createdAtMs: asNumber(raw["created_ms"]),
    acceptedPolicy: raw["accepted_policy"] === true,
    mayConnect: raw["may_connect"] === true,
    addresses,
    deviceError: asString(raw["device_error"]),
  };
}

function mediaAvailability(
  mediaStatusRaw: Record<string, unknown>,
): Record<MediaMode, boolean> {
  const capabilities = asRecord(mediaStatusRaw["capabilities"]);
  const known = ["voice_notes", "video_notes", "ptt", "live_video"].some(
    (key) => typeof capabilities[key] === "boolean",
  );
  if (!known) {
    return {
      "voice-note": true,
      "video-note": true,
      ptt: true,
      "live-video": true,
    };
  }
  return {
    "voice-note": capabilities["voice_notes"] !== false,
    "video-note": capabilities["video_notes"] === true,
    ptt: capabilities["ptt"] === true || capabilities["push_to_talk"] === true,
    "live-video":
      capabilities["live_video"] === true || capabilities["one_way_video"] === true,
  };
}

function rebuildWorkflowState(
  snapshotRaw: Record<string, unknown>,
  requestsRaw: Record<string, unknown>,
  policyRaw: Record<string, unknown>,
  vpnRaw: Record<string, unknown>,
  mediaRaw: Record<string, unknown>,
  mediaStatusRaw: Record<string, unknown>,
  sitesRaw: Record<string, unknown>,
  transfersRaw: Record<string, unknown>,
): WorkflowState {
  const state = emptyWorkflowState();
  const requests = Array.isArray(requestsRaw["requests"])
    ? requestsRaw["requests"].map((value) => {
        const item = asRecord(value);
        return {
          id: asString(item["id"]),
          feature: asString(item["feature"]),
          kind: asString(item["kind"]),
          actor: asString(item["actor"]),
          recipient: asString(item["recipient"]),
          target: asString(item["target"]),
          summary: asString(item["summary"]),
          detail: asRecord(item["detail"]),
          state: asString(item["state"]),
          created_ms: asNumber(item["created_ms"]),
          expires_ms: asNumber(item["expires_ms"]),
          read: item["read"] === true,
          dismissed: item["dismissed"] === true,
        } satisfies DaemonRequest;
      })
    : [];
  state.requests = requests;
  state.unreadRequests = asNumber(requestsRaw["unread"]);
  const self = asString(asRecord(snapshotRaw["vpn"])["me"]) || asString(snapshotRaw["endpoint"]);
  state.self = self;
  const contactsSnapshot = asRecord(snapshotRaw["contacts"]);
  state.selfLink = asString(contactsSnapshot["self_link"]);
  const gates = asRecord(snapshotRaw["gates"]);
  for (const capability of ["vpn", "media"] as const) {
    const raw = asRecord(gates[capability]);
    if (Object.keys(raw).length > 0) {
      state.gates[capability] = {
        open: raw["open"] !== false,
        platform: asString(raw["platform"]),
        reason: asString(raw["reason"]),
        development: raw["development"] === true,
      };
    }
  }
  state.mediaAvailable = mediaAvailability(mediaStatusRaw);
  const mediaReasons = asRecord(mediaStatusRaw["reasons"]);
  state.mediaReasons = {
    "voice-note": asString(mediaReasons["voice-note"]),
    "video-note": asString(mediaReasons["video-note"]),
    ptt: asString(mediaReasons["ptt"]),
    "live-video": asString(mediaReasons["live-video"]),
  };
  state.notifications = requests.map((request) => ({
    id: request.id,
    kind: requestKind(request),
    actor: request.actor,
    targetId: request.target,
    summary: request.summary,
    createdAtMs: request.created_ms,
    read: request.read,
    state: requestState(request.state),
    requestId: request.id,
    feature: request.feature,
    requestKind: request.kind,
    detail: request.detail,
  }));
  const blocked = Array.isArray(policyRaw["blocked"]) ? policyRaw["blocked"] : [];
  state.blockedPeers = blocked
    .map((value) => asString(asRecord(value)["peer"]))
    .filter((value) => value.length > 0);
  const auto = policyRaw["auto_accept"];
  if (Array.isArray(auto)) {
    state.autoAcceptPeers = auto.filter((value): value is string => typeof value === "string");
  } else if (auto && typeof auto === "object" && !Array.isArray(auto)) {
    state.autoAcceptPeers = Object.entries(auto)
      .filter(([, enabled]) => enabled === true)
      .map(([peer]) => peer);
  }
  const networks = Array.isArray(vpnRaw["networks"]) ? vpnRaw["networks"] : [];
  state.vpnNetworks = networks.map((value) => mapNetwork(asRecord(value)));
  const invites: VpnInvite[] = [];
  for (const network of networks) {
    const raw = asRecord(network);
    const networkId = asString(raw["network"]) || asString(raw["id"]);
    const networkName = asString(raw["name"]);
    const list = Array.isArray(raw["invites"]) ? raw["invites"] : [];
    for (const value of list) {
      const invite = asRecord(value);
      invites.push({
        id: asString(invite["id"]),
        networkId,
        networkName,
        from: asString(raw["me"]) || self,
        to: asString(invite["peer"]),
        state: asString(invite["state"]) === "declined" ? "declined" : "pending",
        createdAtMs: 0,
      });
    }
  }
  for (const request of requests) {
    if (request.feature === "vpn" && request.kind === "vpn_invite" && request.state === "pending") {
      invites.push({
        id: asString(request.detail["invite"]) || request.id,
        networkId: asString(request.detail["network"]) || request.target,
        networkName: asString(request.detail["name"]) || "VPN",
        from: request.actor,
        to: self,
        state: "pending",
        createdAtMs: request.created_ms,
      });
    }
  }
  state.vpnInvites = invites;
  const rawSessions = Array.isArray(mediaRaw["sessions"]) ? mediaRaw["sessions"] : [];
  state.mediaSessions = rawSessions.map((value) => mapSession(asRecord(value)));
  const rawSites = Array.isArray(sitesRaw["sites"]) ? sitesRaw["sites"] : [];
  state.sites = rawSites.map((value) => {
    const site = asRecord(value);
    const id = asString(site["id"]);
    const visibility = asString(site["visibility"]);
    const audience =
      visibility === "public" || visibility === "contacts" || visibility === "selected"
        ? visibility
        : "contacts";
    const selected = Array.isArray(site["selected"])
      ? site["selected"].filter((entry): entry is string => typeof entry === "string")
      : [];
    if (id.length > 0) {
      state.siteAudience[id] = audience;
      for (const peer of selected) state.siteVisibility.push({ siteId: id, peer, listed: true });
    }
    return { id, address: asString(site["address"]), title: asString(site["title"]), visibility: audience, selected };
  });
  const rawTransfers = Array.isArray(transfersRaw["transfers"]) ? transfersRaw["transfers"] : [];
  state.transfers = rawTransfers.map((value) => {
    const transfer = asRecord(value);
    const size = asNumber(transfer["size"]) || asNumber(transfer["total_bytes"]);
    return {
      id: asString(transfer["id"]),
      resource_id: asString(transfer["resource_id"]) || asString(transfer["id"]),
      direction: asString(transfer["direction"]),
      peer: asString(transfer["peer"]),
      state: asString(transfer["state"]),
      name: asString(transfer["name"]),
      mime: asString(transfer["mime"]),
      purpose: asString(transfer["purpose"]),
      size,
      bytes_received: asNumber(transfer["bytes_transferred"]) || asNumber(transfer["bytes_received"]),
      total_bytes: size,
      attachment_id: typeof transfer["attachment_id"] === "string" ? transfer["attachment_id"] : null,
      request_id: typeof transfer["request_id"] === "string" ? transfer["request_id"] : null,
      can_accept: transfer["can_accept"] === true,
      can_cancel: transfer["can_cancel"] === true,
      reason: typeof transfer["reason"] === "string" ? transfer["reason"] : null,
    } satisfies DaemonTransfer;
  });
  return state;
}

async function fetchWorkflowState(client: NetApiClient): Promise<void> {
  try {
    const [snap, requests, policy, vpn, media, mediaStatus, sites, transfers] =
      await Promise.all([
        client.workflowCall<Record<string, unknown>>("system.snapshot", {}),
        client.workflowCall<Record<string, unknown>>("requests.list", {}),
        client.workflowCall<Record<string, unknown>>("policy.list", {}),
        client.workflowCall<Record<string, unknown>>("vpn.list", {}),
        client.workflowCall<Record<string, unknown>>("media.list", { include_ended: true }),
        client.workflowCall<Record<string, unknown>>("media.status", {}),
        client.workflowCall<Record<string, unknown>>("sites.list", {}),
        client.workflowCall<Record<string, unknown>>("transfers.list", {}),
      ]);
    snapshot = rebuildWorkflowState(
      snap.result,
      requests.result,
      policy.result,
      vpn.result,
      media.result,
      mediaStatus.result,
      sites.result,
      transfers.result,
    );
  } catch {
    // Keep the last daemon snapshot when a feature is unavailable on this role.
  }
}

export async function refreshWorkflowState(force = false): Promise<void> {
  if (!daemonClient) return;
  if (!force && refreshPromise) return refreshPromise;
  const client = daemonClient;
  const run = (): Promise<void> => {
    const promise = fetchWorkflowState(client).finally(() => {
      if (refreshPromise === promise) refreshPromise = null;
    });
    refreshPromise = promise;
    refreshChain = promise.catch(() => undefined);
    return promise;
  };
  if (!force) return run();
  await refreshChain.catch(() => undefined);
  return run();
}

export async function workflowCall<T = unknown>(
  operation: string,
  args: Record<string, unknown> = {},
  payloadHex = "",
): Promise<T> {
  if (!daemonClient) throw new Error("daemon client is not configured");
  const reply = await daemonClient.workflowCall<T>(operation, args, payloadHex);
  await refreshWorkflowState(true);
  return reply.result;
}

export async function workflowAction(
  operation: string,
  args: Record<string, unknown> = {},
  payloadHex = "",
): Promise<void> {
  await workflowCall(operation, args, payloadHex);
}

export function unreadNotificationCount(state: WorkflowState): number {
  return state.unreadRequests + state.notifications.filter((entry) => !entry.read && entry.state === "pending").length;
}

export function autoAcceptsFrom(state: WorkflowState, peer: string): boolean {
  return state.autoAcceptPeers.includes(peer);
}

export function isPeerBlocked(peer: string): boolean {
  return snapshot.blockedPeers.includes(peer);
}

export function filterBlockedPeers<T extends { source?: string; destination?: string; peer?: string }>(
  items: T[],
): T[] {
  const blocked = new Set(snapshot.blockedPeers);
  if (blocked.size === 0) return items;
  return items.filter(
    (item) =>
      !(item.source && blocked.has(item.source)) &&
      !(item.destination && blocked.has(item.destination)) &&
      !(item.peer && blocked.has(item.peer)),
  );
}

export async function acceptRequest(id: string): Promise<void> {
  await workflowAction("requests.accept", { id });
}

export async function declineRequest(id: string): Promise<void> {
  await workflowAction("requests.decline", { id });
}

export async function markRequestsRead(id = ""): Promise<void> {
  await workflowAction("requests.mark_read", id ? { id } : {});
}

export async function dismissRequest(id: string): Promise<void> {
  await workflowAction("requests.dismiss", { id });
}

export async function setAutoAcceptPeer(peer: string, enabled: boolean): Promise<void> {
  await workflowAction("policy.auto_accept", { peer, enabled });
}

export async function setPeerBlocked(peer: string, blocked: boolean): Promise<void> {
  await workflowAction(blocked ? "policy.block" : "policy.unblock", { peer });
}

export async function acceptMediaSession(id: string): Promise<void> {
  await workflowAction("media.accept", { session: id });
}

export async function declineMediaSession(id: string): Promise<void> {
  await workflowAction("media.decline", { session: id });
}

export async function endMediaSession(id: string): Promise<void> {
  await workflowAction("media.stop", { session: id });
}

export async function requestMediaSession(peer: string, modes: MediaMode[]): Promise<void> {
  await workflowAction("media.request", { peer, modes });
}

export async function vpnAction(operation: string, args: Record<string, unknown>): Promise<void> {
  await workflowAction(`vpn.${operation}`, args);
}

export async function mediaAction(operation: string, args: Record<string, unknown>): Promise<void> {
  await workflowAction(`media.${operation}`, args);
}
