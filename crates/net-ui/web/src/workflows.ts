// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local control-plane records for incoming requests, VPN groups, media
//! sessions, and site visibility. These records describe user intent; the
//! transport and TUN/media data planes enforce their own capabilities.

export const WORKFLOW_STORAGE_KEY = "quantlinks.ui.workflows.v1";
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
  gateways: string[];
  exitNode: string;
  epoch: number;
  serviceRunning: boolean;
  localConnected: boolean;
  ownershipTransferTo: string;
  createdAtMs: number;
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
}

export interface SiteVisibility {
  siteId: string;
  peer: string;
  listed: boolean;
}

export type TransferDecision = "accepted" | "declined" | "cancelled";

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
  };
}

function nextId(prefix: string): string {
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

export function loadWorkflowState(): WorkflowState {
  try {
    const raw = window.localStorage.getItem(WORKFLOW_STORAGE_KEY);
    if (!raw) return emptyWorkflowState();
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion
    const parsed = JSON.parse(raw) as Partial<WorkflowState>;
    if (parsed.version !== 1) return emptyWorkflowState();
    return {
      ...emptyWorkflowState(),
      ...parsed,
      notifications: Array.isArray(parsed.notifications) ? parsed.notifications : [],
      vpnNetworks: Array.isArray(parsed.vpnNetworks) ? parsed.vpnNetworks : [],
      vpnInvites: Array.isArray(parsed.vpnInvites) ? parsed.vpnInvites : [],
      mediaSessions: Array.isArray(parsed.mediaSessions) ? parsed.mediaSessions : [],
      siteVisibility: Array.isArray(parsed.siteVisibility) ? parsed.siteVisibility : [],
      siteAudience: parsed.siteAudience && typeof parsed.siteAudience === "object" ? parsed.siteAudience : {},
      transferDecisions:
        parsed.transferDecisions && typeof parsed.transferDecisions === "object"
          ? parsed.transferDecisions
          : {},
      autoAcceptPeers: Array.isArray(parsed.autoAcceptPeers) ? parsed.autoAcceptPeers : [],
      blockedPeers: Array.isArray(parsed.blockedPeers) ? parsed.blockedPeers : [],
      fileOffers:
        parsed.fileOffers && typeof parsed.fileOffers === "object" ? parsed.fileOffers : {},
    };
  } catch {
    return emptyWorkflowState();
  }
}

type WorkflowSyncClient = {
  mutateWorkspaceExtras: (request: {
    action: string;
    resolution: string;
    idempotency_key: string;
  }) => Promise<unknown>;
};

let workflowSyncClient: WorkflowSyncClient | null = null;
let workflowSyncQueue: Promise<void> = Promise.resolve();
let hydratedFromDaemon = false;

export function configureWorkflowSync(client: WorkflowSyncClient): void {
  workflowSyncClient = client;
}

export function hydrateWorkflowState(json: string | undefined): void {
  if (hydratedFromDaemon) return;
  hydratedFromDaemon = true;
  if (!json || json.trim().length === 0) return;
  try {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion
    const parsed = JSON.parse(json) as Partial<WorkflowState>;
    if (parsed.version !== 1) return;
    window.localStorage.setItem(WORKFLOW_STORAGE_KEY, json);
  } catch {
    // Keep locally valid state when the daemon copy cannot be parsed.
  }
}

export function resetWorkflowHydrationForTests(): void {
  hydratedFromDaemon = false;
}

export function saveWorkflowState(state: WorkflowState): void {
  const json = JSON.stringify(state);
  window.localStorage.setItem(WORKFLOW_STORAGE_KEY, json);
  if (workflowSyncClient) {
    const client = workflowSyncClient;
    workflowSyncQueue = workflowSyncQueue
      .then(() =>
        client
          .mutateWorkspaceExtras({
            action: "workflow_save",
            resolution: json,
            idempotency_key: `workflow-save-${Date.now()}-${Math.random().toString(36).slice(2)}`,
          })
          .then(() => undefined),
      )
      .catch(() => undefined);
  }
}

export function resetWorkflowStateForTests(): void {
  window.localStorage.removeItem(WORKFLOW_STORAGE_KEY);
}

export function notify(
  state: WorkflowState,
  input: Omit<WorkflowNotification, "id" | "createdAtMs" | "read" | "state">,
): WorkflowNotification {
  const item: WorkflowNotification = {
    ...input,
    id: nextId("notification"),
    createdAtMs: Date.now(),
    read: false,
    state: "pending",
  };
  state.notifications.unshift(item);
  return item;
}

export function markNotificationRead(state: WorkflowState, id: string): void {
  const item = state.notifications.find((entry) => entry.id === id);
  if (item) item.read = true;
}

export function markAllNotificationsRead(state: WorkflowState): void {
  for (const item of state.notifications) item.read = true;
}

export function dismissNotification(state: WorkflowState, id: string): void {
  state.notifications = state.notifications.filter((entry) => entry.id !== id);
}

export function unreadNotificationCount(state: WorkflowState): number {
  return state.notifications.filter((entry) => !entry.read).length;
}

export function vpnMember(network: VpnNetwork, peer: string): VpnMember | undefined {
  return network.members.find((member) => member.peer === peer);
}

function requireMember(network: VpnNetwork, peer: string): VpnMember {
  const member = vpnMember(network, peer);
  if (!member || member.state !== "active") throw new Error("vpn-not-a-member");
  return member;
}

export function isVpnOwner(network: VpnNetwork, actor: string): boolean {
  return network.owner === actor;
}

export function isVpnAdmin(network: VpnNetwork, actor: string): boolean {
  const member = vpnMember(network, actor);
  return network.owner === actor || (member?.state === "active" && member.role === "admin");
}

export function canVpnConnect(network: VpnNetwork, actor: string): boolean {
  const member = vpnMember(network, actor);
  return member?.state === "active" && member.connect;
}

export function createVpnNetwork(name: string, invitedPeers: string[]): VpnNetwork {
  const trimmed = name.trim();
  if (trimmed.length === 0) throw new Error("vpn-name-required");
  const now = Date.now();
  const id = nextId("vpn");
  const network: VpnNetwork = {
    id,
    name: trimmed,
    owner: LOCAL_ACTOR,
    members: [{ peer: LOCAL_ACTOR, role: "owner", connect: false, state: "active" }],
    routes: [],
    gateways: [],
    exitNode: "",
    epoch: 1,
    serviceRunning: false,
    localConnected: false,
    ownershipTransferTo: "",
    createdAtMs: now,
  };
  const state = loadWorkflowState();
  state.vpnNetworks.unshift(network);
  for (const peer of invitedPeers.filter((entry) => entry.length > 0 && entry !== LOCAL_ACTOR)) {
    const invite: VpnInvite = {
      id: nextId("vpn-invite"),
      networkId: id,
      networkName: trimmed,
      from: LOCAL_ACTOR,
      to: peer,
      state: "pending",
      createdAtMs: now,
    };
    state.vpnInvites.unshift(invite);
    notify(state, {
      kind: "vpn-invite",
      actor: LOCAL_ACTOR,
      targetId: invite.id,
      summary: `Invitation to join VPN “${trimmed}”`,
    });
  }
  saveWorkflowState(state);
  return network;
}

export function addVpnMember(networkId: string, peer: string): VpnInvite {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnAdmin(network, LOCAL_ACTOR)) throw new Error("vpn-admin-required");
  if (peer.length === 0) throw new Error("vpn-member-required");
  if (vpnMember(network, peer)) throw new Error("vpn-already-member");
  const invite: VpnInvite = {
    id: nextId("vpn-invite"),
    networkId,
    networkName: network.name,
    from: LOCAL_ACTOR,
    to: peer,
    state: "pending",
    createdAtMs: Date.now(),
  };
  state.vpnInvites.unshift(invite);
  saveWorkflowState(state);
  return invite;
}

/** Applies an invitation on the recipient's device. */
export function acceptVpnInvite(inviteId: string, actor = LOCAL_ACTOR): VpnNetwork {
  const state = loadWorkflowState();
  const invite = state.vpnInvites.find((entry) => entry.id === inviteId);
  if (!invite || invite.state !== "pending") throw new Error("vpn-invite-not-found");
  if (invite.to !== actor) throw new Error("vpn-invite-not-for-actor");
  invite.state = "accepted";
  let network = state.vpnNetworks.find((entry) => entry.id === invite.networkId);
  if (!network) {
    network = {
      id: invite.networkId,
      name: invite.networkName,
      owner: invite.from,
      members: [
        { peer: invite.from, role: "owner", connect: false, state: "active" },
        { peer: actor, role: "member", connect: false, state: "active" },
      ],
      routes: [],
      gateways: [],
      exitNode: "",
      epoch: 1,
      serviceRunning: false,
      localConnected: false,
      ownershipTransferTo: "",
      createdAtMs: Date.now(),
    };
    state.vpnNetworks.unshift(network);
  } else if (!vpnMember(network, actor)) {
    network.members.push({ peer: actor, role: "member", connect: false, state: "active" });
  }
  const notification = state.notifications.find((entry) => entry.targetId === invite.id);
  if (notification) notification.state = "accepted";
  saveWorkflowState(state);
  return network;
}

export function setVpnConnect(networkId: string, peer: string, grant: boolean): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnAdmin(network, LOCAL_ACTOR)) throw new Error("vpn-admin-required");
  const member = requireMember(network, peer);
  if (member.role === "owner" && !grant) member.connect = false;
  else member.connect = grant;
  if (!grant) {
    if (peer === LOCAL_ACTOR) network.localConnected = false;
    network.epoch += 1;
  }
  saveWorkflowState(state);
  return network;
}

export function setVpnAdmin(networkId: string, peer: string, admin: boolean): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnOwner(network, LOCAL_ACTOR)) throw new Error("vpn-owner-required");
  if (peer === network.owner) throw new Error("vpn-cannot-demote-owner");
  const member = requireMember(network, peer);
  member.role = admin ? "admin" : "member";
  saveWorkflowState(state);
  return network;
}

export function removeVpnMember(networkId: string, peer: string): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnAdmin(network, LOCAL_ACTOR)) throw new Error("vpn-admin-required");
  const member = requireMember(network, peer);
  if (member.role === "owner") throw new Error("vpn-owner-required");
  if (member.role === "admin" && !isVpnOwner(network, LOCAL_ACTOR)) {
    throw new Error("vpn-owner-required");
  }
  network.members = network.members.filter((entry) => entry.peer !== peer);
  network.epoch += 1;
  saveWorkflowState(state);
  return network;
}

export function setVpnService(networkId: string, running: boolean): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnAdmin(network, LOCAL_ACTOR)) throw new Error("vpn-admin-required");
  network.serviceRunning = running;
  if (!running) {
    network.localConnected = false;
    network.epoch += 1;
  }
  saveWorkflowState(state);
  return network;
}

export function connectVpn(networkId: string, actor = LOCAL_ACTOR): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!canVpnConnect(network, actor)) throw new Error("vpn-connect-not-granted");
  if (!network.serviceRunning) throw new Error("vpn-service-offline");
  if (actor === LOCAL_ACTOR) network.localConnected = true;
  saveWorkflowState(state);
  return network;
}

export function disconnectVpn(networkId: string): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  network.localConnected = false;
  saveWorkflowState(state);
  return network;
}

export function proposeVpnOwnership(networkId: string, successor: string): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnOwner(network, LOCAL_ACTOR)) throw new Error("vpn-owner-required");
  requireMember(network, successor);
  if (successor === network.owner) throw new Error("vpn-already-owner");
  network.ownershipTransferTo = successor;
  const notification = notify(state, {
    kind: "ownership-transfer",
    actor: LOCAL_ACTOR,
    targetId: network.id,
    summary: `Transfer ownership of VPN “${network.name}” to ${successor}`,
  });
  notification.state = "pending";
  saveWorkflowState(state);
  return network;
}

/** Accepts a pending ownership transfer on the successor's device. */
export function acceptVpnOwnership(networkId: string, actor = LOCAL_ACTOR): VpnNetwork {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!network.ownershipTransferTo || network.ownershipTransferTo !== actor) {
    throw new Error("vpn-ownership-not-for-actor");
  }
  const previous = requireMember(network, network.owner);
  const successor = requireMember(network, actor);
  previous.role = "member";
  previous.connect = false;
  successor.role = "owner";
  network.owner = actor;
  network.ownershipTransferTo = "";
  for (const notification of state.notifications) {
    if (notification.kind === "ownership-transfer" && notification.targetId === networkId) {
      notification.state = "accepted";
    }
  }
  saveWorkflowState(state);
  return network;
}

export function deleteVpnNetwork(networkId: string): void {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (!isVpnOwner(network, LOCAL_ACTOR)) throw new Error("vpn-owner-required");
  state.vpnNetworks = state.vpnNetworks.filter((entry) => entry.id !== networkId);
  state.vpnInvites = state.vpnInvites.filter((entry) => entry.networkId !== networkId);
  saveWorkflowState(state);
}

export function leaveVpnNetwork(networkId: string): void {
  const state = loadWorkflowState();
  const network = state.vpnNetworks.find((entry) => entry.id === networkId);
  if (!network) throw new Error("vpn-not-found");
  if (network.owner === LOCAL_ACTOR) throw new Error("vpn-transfer-required");
  network.members = network.members.filter((entry) => entry.peer !== LOCAL_ACTOR);
  state.vpnNetworks = state.vpnNetworks.filter((entry) => entry.id !== networkId);
  saveWorkflowState(state);
}

export function requestMediaSession(peer: string, modes: MediaMode[]): MediaSession {
  if (peer.length === 0) throw new Error("media-peer-required");
  if (modes.length === 0) throw new Error("media-mode-required");
  const state = loadWorkflowState();
  const session: MediaSession = {
    id: nextId("media"),
    peer,
    from: LOCAL_ACTOR,
    to: peer,
    modes: [...new Set(modes)],
    state: "pending",
    createdAtMs: Date.now(),
    startedAtMs: 0,
    endedAtMs: 0,
  };
  state.mediaSessions.unshift(session);
  saveWorkflowState(state);
  return session;
}

/** Accepts a media request on the recipient's device. */
export function acceptMediaSession(sessionId: string, actor = LOCAL_ACTOR): MediaSession {
  const state = loadWorkflowState();
  const session = state.mediaSessions.find((entry) => entry.id === sessionId);
  if (!session || session.state !== "pending") throw new Error("media-request-not-found");
  if (session.to !== actor) throw new Error("media-request-not-for-actor");
  session.state = "active";
  session.startedAtMs = Date.now();
  const notification = state.notifications.find((entry) => entry.targetId === session.id);
  if (notification) notification.state = "accepted";
  saveWorkflowState(state);
  return session;
}

export function declineMediaSession(sessionId: string, actor = LOCAL_ACTOR): MediaSession {
  const state = loadWorkflowState();
  const session = state.mediaSessions.find((entry) => entry.id === sessionId);
  if (!session || session.state !== "pending") throw new Error("media-request-not-found");
  if (session.to !== actor) throw new Error("media-request-not-for-actor");
  session.state = "declined";
  const notification = state.notifications.find((entry) => entry.targetId === session.id);
  if (notification) notification.state = "declined";
  saveWorkflowState(state);
  return session;
}

export function endMediaSession(sessionId: string): MediaSession {
  const state = loadWorkflowState();
  const session = state.mediaSessions.find((entry) => entry.id === sessionId);
  if (!session) throw new Error("media-session-not-found");
  session.state = "ended";
  session.endedAtMs = Date.now();
  saveWorkflowState(state);
  return session;
}

export function setSiteAudience(
  siteId: string,
  audience: "public" | "contacts" | "selected",
): void {
  const state = loadWorkflowState();
  state.siteAudience[siteId] = audience;
  saveWorkflowState(state);
}

export function siteAudienceFor(state: WorkflowState, siteId: string): "public" | "contacts" | "selected" {
  return state.siteAudience[siteId] ?? "contacts";
}

export function setSiteVisibility(siteId: string, peer: string, listed: boolean): void {
  const state = loadWorkflowState();
  const existing = state.siteVisibility.find((entry) => entry.siteId === siteId && entry.peer === peer);
  if (existing) existing.listed = listed;
  else state.siteVisibility.push({ siteId, peer, listed });
  saveWorkflowState(state);
}

export function decideTransfer(resourceId: string, decision: TransferDecision): void {
  const state = loadWorkflowState();
  state.transferDecisions[resourceId] = decision;
  saveWorkflowState(state);
}

export function clearTransferDecisions(resourceIds: string[]): void {
  const state = loadWorkflowState();
  for (const id of resourceIds) delete state.transferDecisions[id];
  saveWorkflowState(state);
}

export function setAutoAcceptPeer(peer: string, enabled: boolean): void {
  const state = loadWorkflowState();
  const current = new Set(state.autoAcceptPeers);
  if (enabled) current.add(peer);
  else current.delete(peer);
  state.autoAcceptPeers = Array.from(current);
  saveWorkflowState(state);
}

export function autoAcceptsFrom(state: WorkflowState, peer: string): boolean {
  return state.autoAcceptPeers.includes(peer);
}

export function fileOfferDecision(key: string): "accepted" | "declined" | undefined {
  return loadWorkflowState().fileOffers[key];
}

export function ensureFileOfferNotification(key: string, name: string, peer: string): boolean {
  const state = loadWorkflowState();
  if (
    state.notifications.some(
      (entry) => entry.kind === "file-offer" && entry.targetId === key,
    )
  ) {
    return false;
  }
  notify(state, {
    kind: "file-offer",
    actor: peer,
    targetId: key,
    summary: `Incoming file “${name}”`,
  });
  saveWorkflowState(state);
  return true;
}

export function decideFileOffer(key: string, decision: "accepted" | "declined"): void {
  const state = loadWorkflowState();
  state.fileOffers[key] = decision;
  const notification = state.notifications.find(
    (entry) => entry.kind === "file-offer" && entry.targetId === key,
  );
  if (notification) {
    notification.state = decision;
    notification.read = true;
  }
  saveWorkflowState(state);
}

export function setPeerBlocked(peer: string, blocked: boolean): void {
  const state = loadWorkflowState();
  const current = new Set(state.blockedPeers);
  if (blocked) current.add(peer);
  else current.delete(peer);
  state.blockedPeers = Array.from(current);
  saveWorkflowState(state);
}

export function isPeerBlocked(peer: string): boolean {
  return loadWorkflowState().blockedPeers.includes(peer);
}

/** Blocked identities are hidden from inbox-facing activity. */
export function filterBlockedPeers<T extends { source?: string; destination?: string; peer?: string }>(
  items: T[],
): T[] {
  const blocked = new Set(loadWorkflowState().blockedPeers);
  if (blocked.size === 0) return items;
  return items.filter(
    (item) =>
      !(item.source && blocked.has(item.source)) &&
      !(item.destination && blocked.has(item.destination)) &&
      !(item.peer && blocked.has(item.peer)),
  );
}

/** Incoming transfer offers that still require a recipient decision. */
export function pendingTransferNotifications(
  state: WorkflowState,
  transfers: Array<{ resource_id: string; direction: string; state: string }>,
): string[] {
  return transfers
    .filter(
      (transfer) =>
        (transfer.direction === "incoming" || transfer.direction === "inbound") &&
        (transfer.state === "receiving" || transfer.state === "transferring") &&
        state.transferDecisions[transfer.resource_id] === undefined,
    )
    .map((transfer) => transfer.resource_id);
}
