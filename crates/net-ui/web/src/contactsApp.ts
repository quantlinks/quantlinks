// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Contacts directory: a full-height list of saved contacts and discovered
//! peers, with the same detail body shown as a modal or a wide side pane.
//! Authoritative reads and mutations go through daemon workflow commands.
import { el } from "./dom";
import type { ViewContext } from "./views";
import { shortPeerIdentifier } from "./workspace";
import { selectConversation } from "./chat";
import { openSitePreview } from "./workflowUi";
import { friendlyErrorMessage } from "./errors";
import { lucideIcon, type NavIconName } from "./icons";

export const CONTACT_DETAIL_PANE_QUERY = "(min-width: 1280px)";
const ROW_HEIGHT = 52;
const VIRTUALIZE_AFTER = 80;
const SEARCH_DEBOUNCE_MS = 180;

type DirectoryFilter = "all" | "online" | "contacts" | "discovered" | "blocked";

export interface DirectoryPeer {
  id: string;
  endpoint: string;
  peer: string;
  label: string;
  claimedName: string;
  contact: boolean;
  discovered: boolean;
  blocked: boolean;
  verified: boolean;
  presence: string;
  online: boolean;
  rttMs: number | null;
  unread: number;
  lastActivityMs: number;
  lastMessage: string;
  serviceKinds: string[];
  conversationId: string;
}

interface ContactDetailState {
  id: string;
  label: string;
  endpoint: string;
  peer: string;
  contact: boolean;
  blocked: boolean;
  verified: boolean;
  presence: string;
  online: boolean;
  rttMs: number | null;
  conversationId: string;
  safetyNumber: string;
  services: Array<{ id: string; kind: string; label: string; locator: string; sequence: number; ownerDid: string }>;
  sites: Array<{ id: string; title: string; address: string }>;
  loading: boolean;
  error: string;
}

let directory: DirectoryPeer[] = [];
let directoryReady = false;
let directoryError = "";
let directoryLoading = false;
let contactsQuery = "";
let pendingQuery = "";
let searchTimer = 0;
let contactsFilter: DirectoryFilter = "all";
let selectedId = "";
let detail: ContactDetailState | null = null;
let detailLoadingFor = "";
let restoreFocusId = "";
let addOpen = false;
let addDraft = "";
let addPreview = "";
let sendFileOpen = false;
let removeConfirm = false;
let listScrollTop = 0;
let boundPaneQuery = false;

const SERVICE_KIND_KEYS: Record<string, string> = {
  chat: "service-kind-chat",
  "file-transfer": "service-kind-file-transfer",
  site: "service-kind-site",
  media: "service-kind-media",
  vpn: "service-kind-vpn",
  plugin: "service-kind-plugin",
  gateway: "service-kind-gateway",
  other: "service-kind-other",
};

function asRecord(value: unknown): Record<string, unknown> {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value)) out[key] = entry;
    return out;
  }
  return {};
}

function asString(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function asNumber(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function errorText(ctx: ViewContext, error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message.startsWith("validation-") ? ctx.i18n.t(message) : friendlyErrorMessage(message, ctx.i18n);
}

function paneMode(): boolean {
  return window.matchMedia(CONTACT_DETAIL_PANE_QUERY).matches;
}

function iconButton(
  id: string,
  label: string,
  icon: NavIconName,
  className = "secondary-button",
): HTMLButtonElement {
  const button = el(
    "button",
    { type: "button", id, class: `icon-button ${className}`.trim(), ariaLabel: label, title: label },
    [lucideIcon(icon, 16), el("span", { class: "icon-button-label" }, [label])],
  );
  return button;
}

function parsePeer(value: unknown): DirectoryPeer | null {
  const raw = asRecord(value);
  const id = asString(raw["id"]) || asString(raw["endpoint"]) || asString(raw["peer"]);
  if (!id) return null;
  const kinds = Array.isArray(raw["service_kinds"])
    ? raw["service_kinds"].filter((entry): entry is string => typeof entry === "string")
    : [];
  return {
    id,
    endpoint: asString(raw["endpoint"]),
    peer: asString(raw["peer"]) || id,
    label: asString(raw["label"]) || shortPeerIdentifier(id),
    claimedName: asString(raw["claimed_name"]),
    contact: raw["contact"] === true,
    discovered: raw["discovered"] === true || raw["contact"] !== true,
    blocked: raw["blocked"] === true,
    verified: raw["verified"] === true,
    presence: asString(raw["presence"]) || "unknown",
    online: raw["online"] === true,
    rttMs: typeof raw["rtt_ms"] === "number" ? raw["rtt_ms"] : null,
    unread: asNumber(raw["unread"]),
    lastActivityMs: asNumber(raw["last_activity_ms"]),
    lastMessage: asString(raw["last_message"]),
    serviceKinds: kinds,
    conversationId: asString(raw["conversation_id"]) || id,
  };
}

function matchesPeer(peer: DirectoryPeer, id: string): boolean {
  const needle = id.trim().toLowerCase();
  if (!needle) return false;
  return [peer.id, peer.endpoint, peer.peer, peer.conversationId].some((value) => value.toLowerCase() === needle);
}

export function directoryPeers(): DirectoryPeer[] {
  return directory;
}

export function ensureDirectory(ctx: ViewContext): void {
  if (!directoryReady && !directoryLoading) {
    void loadDirectory(ctx).then(() => ctx.rerender());
  }
}

export function reloadDirectory(ctx: ViewContext): void {
  if (directoryLoading) return;
  void loadDirectory(ctx).then(() => ctx.rerender());
}

export function isContactDetailOpen(): boolean {
  return selectedId.length > 0 && !paneMode();
}

export function closeContactMenu(): void {
  // The directory has no row context menu; kept for the previous render hook.
}

export function closeContactDetail(ctx?: ViewContext): void {
  const focusId = restoreFocusId;
  selectedId = "";
  detail = null;
  sendFileOpen = false;
  removeConfirm = false;
  const route = window.location.hash.startsWith("#/peers") ? "#/peers" : "#/contacts";
  if (window.location.hash !== route) window.location.hash = route;
  else ctx?.rerender();
  requestAnimationFrame(() => {
    if (!focusId) return;
    document.getElementById(focusId)?.focus();
  });
}

function filteredPeers(): DirectoryPeer[] {
  const query = contactsQuery.trim().toLowerCase();
  return directory.filter((peer) => {
    if (contactsFilter === "online" && !peer.online) return false;
    if (contactsFilter === "contacts" && !peer.contact) return false;
    if (contactsFilter === "discovered" && peer.contact) return false;
    if (contactsFilter === "blocked" && !peer.blocked) return false;
    if (contactsFilter !== "blocked" && peer.blocked && contactsFilter !== "all") return false;
    if (!query) return true;
    return [peer.label, peer.claimedName, peer.id, peer.endpoint, peer.peer, peer.lastMessage]
      .join(" ")
      .toLowerCase()
      .includes(query);
  });
}

async function loadDirectory(ctx: ViewContext): Promise<void> {
  directoryLoading = true;
  directoryError = "";
  try {
    const [peersReply, contactsReply] = await Promise.all([
      ctx.client.workflowCall<{ peers?: unknown[] }>("peers.list", {}),
      ctx.client.workflowCall<{ contacts?: unknown[] }>("contacts.list", {}),
    ]);
    const peers = Array.isArray(peersReply.result.peers) ? peersReply.result.peers : [];
    directory = peers.map(parsePeer).filter((peer): peer is DirectoryPeer => peer !== null);
    directoryReady = true;
    const contacts = Array.isArray(contactsReply.result.contacts) ? contactsReply.result.contacts : [];
    ctx.state.contacts = contacts.flatMap((value) => {
      const raw = asRecord(value);
      const peer = asString(raw["peer"]) || asString(raw["id"]);
      if (!peer) return [];
      const services = Array.isArray(raw["services"]) ? raw["services"] : [];
      return [{
        peer,
        petname: asString(raw["petname"]) || asString(raw["label"]),
        claimedName: asString(raw["claimed_name"]),
        note: asString(raw["note"]),
        verified: raw["verified"] === true,
        blocked: raw["blocked"] === true,
        createdAtMs: asNumber(raw["created_at_ms"]),
        endpoint: asString(raw["endpoint"]),
        services: services.flatMap((entry) => {
          const service = asRecord(entry);
          const id = asString(service["id"]);
          if (!id) return [];
          return [{
            id,
            kind: asString(service["kind"]),
            label: asString(service["label"]),
            locator: asString(service["locator"]),
            publishedAtMs: asNumber(service["published_at_ms"]),
            expiresAtMs: asNumber(service["expires_at_ms"]),
            ownerDid: asString(service["owner_did"]),
            sequence: asNumber(service["sequence"]),
          }];
        }),
      }];
    });
  } catch (error) {
    directoryError = errorText(ctx, error);
  } finally {
    directoryLoading = false;
  }
}

async function loadDetail(ctx: ViewContext, peer: DirectoryPeer): Promise<void> {
  detailLoadingFor = peer.id;
  detail = {
    id: peer.id,
    label: peer.label,
    endpoint: peer.endpoint,
    peer: peer.peer,
    contact: peer.contact,
    blocked: peer.blocked,
    verified: peer.verified,
    presence: peer.presence,
    online: peer.online,
    rttMs: peer.rttMs,
    conversationId: peer.conversationId,
    safetyNumber: "",
    services: [],
    sites: [],
    loading: true,
    error: "",
  };
  try {
    const key = peer.endpoint || peer.id;
    if (peer.contact) {
      const got = await ctx.client.workflowCall<{ contact?: Record<string, unknown> }>("contacts.get", { id: key });
      const contact = asRecord(got.result.contact);
      detail.label = asString(contact["label"]) || detail.label;
      detail.verified = contact["verified"] === true;
      detail.blocked = contact["blocked"] === true;
      detail.presence = asString(contact["presence"]) || detail.presence;
      detail.online = contact["online"] === true;
      detail.rttMs = typeof contact["rtt_ms"] === "number" ? contact["rtt_ms"] : detail.rttMs;
      detail.safetyNumber = asString(contact["safety_number"]);
      const services = Array.isArray(contact["services"]) ? contact["services"] : [];
      detail.services = services.flatMap((entry) => {
        const service = asRecord(entry);
        const id = asString(service["id"]);
        if (!id) return [];
        return [{
          id,
          kind: asString(service["kind"]),
          label: asString(service["label"]) || asString(service["kind"]),
          locator: asString(service["locator"]),
          sequence: asNumber(service["sequence"]),
          ownerDid: asString(service["owner_did"]),
        }];
      });
    }
    if (!detail.safetyNumber && /^[0-9a-f]{32}$/i.test(key)) {
      try {
        const safety = await ctx.client.workflowCall<{ safety_number?: string }>("contacts.safety.get", {
          endpoint: key,
        });
        detail.safetyNumber = asString(safety.result.safety_number);
      } catch {
        // Unbound or local identities have no safety number.
      }
    }
    if (peer.contact) {
      try {
        const services = await ctx.client.workflowCall<{ services?: unknown[] }>("contacts.services.get", { id: key });
        if (Array.isArray(services.result.services) && services.result.services.length > 0 && detail.services.length === 0) {
          detail.services = services.result.services.flatMap((entry) => {
            const service = asRecord(entry);
            const id = asString(service["id"]);
            if (!id) return [];
            return [{
              id,
              kind: asString(service["kind"]),
              label: asString(service["label"]) || asString(service["kind"]),
              locator: asString(service["locator"]),
              sequence: asNumber(service["sequence"]),
              ownerDid: asString(service["owner_did"]),
            }];
          });
        }
      } catch {
        // Keep the contact snapshot already loaded.
      }
    }
    try {
      const sites = await ctx.client.workflowCall<{ sites?: unknown[] }>("sites.peer.list", { peer: key });
      detail.sites = Array.isArray(sites.result.sites)
        ? sites.result.sites.flatMap((entry) => {
            const site = asRecord(entry);
            const id = asString(site["id"]);
            if (!id) return [];
            return [{
              id,
              title: asString(site["title"]) || id,
              address: asString(site["address"]),
            }];
          })
        : [];
    } catch {
      detail.sites = [];
    }
    detail.loading = false;
  } catch (error) {
    detail.loading = false;
    detail.error = errorText(ctx, error);
  }
}

function bindPaneQuery(ctx: ViewContext): void {
  if (boundPaneQuery) return;
  boundPaneQuery = true;
  window.matchMedia(CONTACT_DETAIL_PANE_QUERY).addEventListener("change", () => ctx.rerender());
}

function openPeer(peer: DirectoryPeer, rowId: string): void {
  restoreFocusId = rowId;
  selectedId = peer.id;
  removeConfirm = false;
  const next = `#/contacts/${encodeURIComponent(peer.id)}`;
  if (window.location.hash !== next) window.location.hash = next;
}

function presenceLabel(ctx: ViewContext, peer: { presence: string; blocked: boolean; online: boolean }): string {
  if (peer.blocked) return ctx.i18n.t("peers-state-blocked");
  if (peer.online || peer.presence === "online") return ctx.i18n.t("peers-state-connected");
  if (peer.presence === "connecting") return ctx.i18n.t("contacts-presence-connecting");
  if (peer.presence === "unsupported") return ctx.i18n.t("contacts-presence-unsupported");
  return ctx.i18n.t("contacts-presence-offline");
}

function renderTabs(ctx: ViewContext): HTMLElement {
  const nav = el("nav", { class: "surface-tabs", ariaLabel: ctx.i18n.t("nav-peers") });
  for (const item of [
    { route: "peers", labelKey: "peers-tab-all" },
    { route: "peers-requests", labelKey: "peers-tab-requests" },
    { route: "activity", labelKey: "peers-tab-activity" },
  ]) {
    const active = item.route === "peers";
    nav.append(
      el(
        "a",
        {
          href: `#/${item.route}`,
          class: active ? "surface-tab active" : "surface-tab",
          ...(active ? { ariaCurrent: "page" as const } : {}),
          data: { surfaceTab: item.route },
        },
        [ctx.i18n.t(item.labelKey)],
      ),
    );
  }
  return nav;
}

function renderRow(ctx: ViewContext, peer: DirectoryPeer): HTMLButtonElement {
  const rowId = `contact-row-${peer.id}`;
  const selected = selectedId === peer.id || matchesPeer(peer, selectedId);
  const row = el("button", {
    type: "button",
    id: rowId,
    class: selected ? "contact-dir-row selected" : "contact-dir-row",
    data: { peer: peer.id, focusKey: rowId },
  });
  if (selected) row.setAttribute("aria-current", "true");
  const presence = el("span", { class: `contact-presence ${peer.online ? "online" : "offline"}` }, [
    el("span", { class: "contact-presence-dot", ariaHidden: true }),
    presenceLabel(ctx, peer),
  ]);
  const meta = [
    peer.contact ? ctx.i18n.t("contacts-filter-contacts") : ctx.i18n.t("contacts-discovered"),
    peer.serviceKinds.map((kind) => ctx.i18n.t(SERVICE_KIND_KEYS[kind] ?? "service-kind-other")).join(", "),
    peer.lastActivityMs > 0 ? ctx.i18n.relativeTime(peer.lastActivityMs, Date.now()) : "",
  ]
    .filter((part) => part.length > 0)
    .join(" · ");
  row.append(
    el("span", { class: "contact-dir-main" }, [
      el("strong", { class: "contact-dir-label" }, [peer.label]),
      el("span", { class: "contact-dir-status" }, [meta]),
    ]),
    el("span", { class: "contact-dir-side" }, [
      presence,
      peer.unread > 0 ? el("span", { class: "contact-unread" }, [String(peer.unread)]) : "",
    ]),
  );
  row.addEventListener("click", () => openPeer(peer, rowId));
  return row;
}

function renderList(ctx: ViewContext): HTMLElement {
  const list = el("div", {
    class: "contact-dir-list",
    id: "contact-directory-list",
    data: { scrollKey: "contact-directory-list" },
  });
  const peers = filteredPeers();
  if (!directoryReady && directoryLoading) {
    list.append(el("p", { class: "empty" }, [ctx.i18n.t("contacts-loading")]));
    return list;
  }
  if (directoryError) {
    list.append(el("p", { class: "empty", id: "contact-directory-error" }, [directoryError]));
    return list;
  }
  if (peers.length === 0) {
    list.append(el("p", { class: "empty", id: "contacts-list-empty" }, [ctx.i18n.t("contacts-no-results")]));
    return list;
  }
  const paint = (scrollTop: number): void => {
    while (list.firstChild) list.removeChild(list.firstChild);
    const virtual = peers.length > VIRTUALIZE_AFTER;
    const start = virtual ? Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - 4) : 0;
    const visible = virtual ? Math.ceil(list.clientHeight / ROW_HEIGHT) + 8 : peers.length;
    const end = Math.min(peers.length, start + visible);
    if (virtual) {
      const spacer = el("div", { class: "contact-dir-spacer" });
      spacer.style.blockSize = `${peers.length * ROW_HEIGHT}px`;
      list.append(spacer);
    }
    for (let index = start; index < end; index += 1) {
      const peer = peers[index];
      if (!peer) continue;
      const row = renderRow(ctx, peer);
      if (virtual) {
        row.style.position = "absolute";
        row.style.insetInline = "0";
        row.style.insetBlockStart = `${index * ROW_HEIGHT}px`;
      }
      list.append(row);
    }
  };
  paint(listScrollTop);
  list.addEventListener("scroll", () => {
    listScrollTop = list.scrollTop;
    if (peers.length > VIRTUALIZE_AFTER) paint(listScrollTop);
  });
  requestAnimationFrame(() => {
    list.scrollTop = listScrollTop;
  });
  return list;
}

function bytesToHex(bytes: Uint8Array): string {
  let hex = "";
  for (const byte of bytes) hex += byte.toString(16).padStart(2, "0");
  return hex;
}

async function run(ctx: ViewContext, work: () => Promise<void>): Promise<void> {
  ctx.state.notice = "";
  ctx.state.error = "";
  try {
    await work();
    await loadDirectory(ctx);
    const peer = directory.find((entry) => matchesPeer(entry, selectedId));
    if (peer) await loadDetail(ctx, peer);
  } catch (error) {
    ctx.setError(errorText(ctx, error));
  }
  ctx.rerender();
}

function renderDetailBody(ctx: ViewContext): HTMLElement {
  const body = el("div", { class: "contact-detail-body", id: "contact-detail-body" });
  if (!detail) {
    body.append(el("p", { class: "empty" }, [ctx.i18n.t("contacts-select-intro")]));
    return body;
  }
  if (detail.error) body.append(el("p", { class: "error-banner" }, [detail.error]));
  body.append(
    el("dl", { class: "contact-detail-identity" }, [
      el("dt", {}, [ctx.i18n.t("contacts-detail-identity")]),
      el("dd", {}, [el("code", { id: "contact-detail-endpoint" }, [detail.endpoint || detail.peer])]),
      el("dt", {}, [ctx.i18n.t("contacts-detail-presence")]),
      el("dd", { id: "contact-detail-presence" }, [presenceLabel(ctx, detail)]),
      el("dt", {}, [ctx.i18n.t("contacts-detail-verification")]),
      el("dd", { id: "contact-detail-verified" }, [
        detail.verified ? ctx.i18n.t("contact-verified") : ctx.i18n.t("contact-unverified"),
      ]),
    ]),
  );
  if (removeConfirm && detail.contact) {
    body.append(
      el("p", { class: "contact-remove-confirm", id: "contact-remove-confirm" }, [
        ctx.i18n.t("contacts-danger-intro"),
      ]),
    );
  }
  if (detail.safetyNumber) {
    body.append(
      el("p", { class: "contact-safety" }, [
        el("span", {}, [ctx.i18n.t("safety-number-label")]),
        el("code", { id: "peer-safety-number" }, [detail.safetyNumber]),
      ]),
    );
  }
  const services = el("ul", { class: "contact-service-list", id: "contact-hub-service-list" });
  if (detail.services.length === 0 && detail.contact) {
    body.append(el("p", { class: "empty", id: "contact-hub-services-empty" }, [ctx.i18n.t("contact-services-empty")]));
  }
  for (const service of detail.services) {
    services.append(
      el("li", { class: "contact-service", data: { serviceKind: service.kind } }, [
        el("span", { class: "status-pill contact-service-kind" }, [
          ctx.i18n.t(SERVICE_KIND_KEYS[service.kind] ?? "service-kind-other"),
        ]),
        el("strong", {}, [service.label]),
        service.locator ? el("code", { class: "contact-service-locator" }, [service.locator]) : "",
      ]),
    );
  }
  if (detail.services.length > 0) {
    body.append(el("h3", {}, [ctx.i18n.t("contact-services-title")]), services);
  } else if (!detail.contact) {
    body.append(el("p", { class: "explainer" }, [ctx.i18n.t("contacts-save-for-services")]));
  }
  const sites = el("div", { class: "contact-hub-sites", id: "contact-hub-sites" });
  if (detail.sites.length === 0) {
    sites.append(el("p", { class: "empty" }, [ctx.i18n.t("contact-sites-empty")]));
  }
  for (const site of detail.sites) {
    const open = el(
      "button",
      {
        type: "button",
        class: "secondary-button contact-hub-site-open",
        ariaLabel: ctx.i18n.t("contact-site-open-action", { name: site.title }),
      },
      [lucideIcon("book-open", 16), ctx.i18n.t("contact-site-open")],
    );
    open.addEventListener("click", () => openSitePreview(ctx, site.id, site.title));
    sites.append(
      el("div", { class: "contact-site-row" }, [
        el("strong", {}, [site.title]),
        site.address ? el("code", {}, [site.address]) : "",
        open,
      ]),
    );
  }
  body.append(el("h3", {}, [ctx.i18n.t("contact-sites-title")]), sites);
  if (sendFileOpen) {
    const input = el("input", { type: "file", id: "contact-send-file-input" });
    input.addEventListener("change", () => {
      const file = input.files?.[0];
      if (!file || !detail) return;
      const peer = detail.endpoint || detail.id;
      void run(ctx, async () => {
        const bytes = new Uint8Array(await file.arrayBuffer());
        await ctx.client.workflowCall(
          "transfers.send",
          { peer, name: file.name, mime: file.type || "application/octet-stream" },
          bytesToHex(bytes),
        );
        ctx.setNotice(ctx.i18n.t("contacts-transfer-started", { name: file.name }));
        sendFileOpen = false;
      });
    });
    body.append(el("label", { class: "field-label", for: "contact-send-file-input" }, [ctx.i18n.t("contacts-send-file")]), input);
  }
  return body;
}

function trapFocus(dialog: HTMLElement, event: KeyboardEvent): void {
  if (event.key !== "Tab") return;
  const focusable = Array.from(
    dialog.querySelectorAll<HTMLElement>("button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])"),
  ).filter((node) => !node.hasAttribute("disabled"));
  if (focusable.length === 0) return;
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (!first || !last) return;
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

function renderDetail(ctx: ViewContext, modal: boolean): HTMLElement {
  const current = detail;
  const shell = el("div", {
    class: modal ? "contact-detail-modal" : "contact-detail-pane",
    id: "contact-detail",
    role: modal ? "dialog" : "region",
    ariaLabel: current ? current.label : ctx.i18n.t("contacts-select-title"),
  });
  if (modal) shell.setAttribute("aria-modal", "true");
  const header = el("header", { class: "contact-detail-header" });
  const heading = el("div", { class: "contact-detail-heading" }, [
    el("h2", { id: "contact-detail-title" }, [current?.label ?? ctx.i18n.t("contacts-select-title")]),
  ]);
  if (current) {
    heading.append(
      el("p", { class: "contact-detail-subtitle" }, [
        presenceLabel(ctx, current),
        current.contact ? ` · ${ctx.i18n.t("contacts-filter-contacts")}` : ` · ${ctx.i18n.t("contacts-filter-discovered")}`,
      ]),
    );
  }
  header.append(heading);
  const actions = el("div", { class: "contact-detail-actions" });
  const blocked = current?.blocked === true;
  const message = iconButton("peer-open-message", ctx.i18n.t("peers-message"), "message-square", "");
  message.disabled = !current || blocked;
  message.addEventListener("click", () => {
    if (!current) return;
    selectConversation(ctx.state, current.conversationId || current.endpoint || current.id);
    window.location.hash = "#/messages";
  });
  const transfer = iconButton("peer-focus-transfer", ctx.i18n.t("contacts-send-file"), "folder");
  transfer.disabled = !current || blocked;
  transfer.addEventListener("click", () => {
    sendFileOpen = true;
    ctx.rerender();
    requestAnimationFrame(() => document.getElementById("contact-send-file-input")?.focus());
  });
  const media = iconButton("peer-focus-media", ctx.i18n.t("peer-start-media"), "activity");
  media.disabled = !current || blocked;
  media.addEventListener("click", () => {
    if (!current) return;
    void run(ctx, async () => {
      await ctx.client.workflowCall("media.request", {
        peer: current.endpoint || current.id,
        modes: ["live-video"],
      });
      ctx.setNotice(ctx.i18n.t("workflow-media-requested", { peer: current.label }));
    });
  });
  actions.append(message, transfer, media);
  if (current && !current.contact) {
    const save = iconButton("contact-detail-save", ctx.i18n.t("contacts-save-contact"), "users", "secondary-button");
    save.addEventListener("click", () => {
      void run(ctx, async () => {
        await ctx.client.workflowCall("contacts.add", {
          endpoint: current.endpoint || current.id,
          petname: current.label,
        });
        ctx.state.notice = ctx.i18n.t("contact-added");
      });
    });
    actions.append(save);
  }
  if (current?.contact) {
    const verify = iconButton(
      "contact-detail-verify",
      current.verified ? ctx.i18n.t("contact-unverify") : ctx.i18n.t("contact-verify"),
      "shield-check",
      "secondary-button",
    );
    verify.disabled = blocked;
    verify.addEventListener("click", () => {
      void run(ctx, async () => {
        await ctx.client.workflowCall("contacts.verify", {
          id: current.endpoint || current.id,
          verified: !current.verified,
          safety_number: current.safetyNumber,
        });
      });
    });
    const block = iconButton(
      "contact-detail-block",
      current.blocked ? ctx.i18n.t("contact-unblock") : ctx.i18n.t("contact-block"),
      "shield-check",
      "secondary-button",
    );
    block.addEventListener("click", () => {
      void run(ctx, async () => {
        await ctx.client.workflowCall(current.blocked ? "contacts.unblock" : "contacts.block", {
          id: current.endpoint || current.id,
        });
      });
    });
    const refresh = iconButton(
      "contact-hub-refresh-sites",
      ctx.i18n.t("contact-sites-refresh"),
      "refresh-cw",
      "secondary-button",
    );
    refresh.addEventListener("click", () => {
      void run(ctx, async () => {
        const refreshed = await ctx.client.workflowCall<{ sites?: unknown[] }>("sites.peer.refresh", {
          peer: current.endpoint || current.id,
        });
        const count = Array.isArray(refreshed.result.sites) ? refreshed.result.sites.length : 0;
        ctx.setNotice(
          count > 0
            ? ctx.i18n.t("contact-sites-refreshed", { name: current.label, count })
            : ctx.i18n.t("contact-sites-none", { name: current.label }),
        );
      });
    });
    actions.append(verify, block, refresh);
    if (removeConfirm) {
      const confirm = iconButton(
        "contact-detail-remove-confirm",
        ctx.i18n.t("contacts-remove-confirm"),
        "trash-2",
        "danger-button",
      );
      confirm.addEventListener("click", () => {
        void run(ctx, async () => {
          await ctx.client.workflowCall("contacts.remove", { id: current.endpoint || current.id });
          removeConfirm = false;
          selectedId = "";
          detail = null;
          ctx.state.notice = ctx.i18n.t("contact-removed");
          closeContactDetail(ctx);
        });
      });
      const cancel = iconButton("contact-detail-remove-cancel", ctx.i18n.t("contacts-remove-cancel"), "x");
      cancel.addEventListener("click", () => {
        removeConfirm = false;
        ctx.rerender();
      });
      actions.append(confirm, cancel);
    } else {
      const remove = iconButton("contact-detail-remove", ctx.i18n.t("contact-remove"), "trash-2", "danger-button");
      remove.addEventListener("click", () => {
        removeConfirm = true;
        ctx.rerender();
        requestAnimationFrame(() => document.getElementById("contact-detail-remove-confirm")?.focus());
      });
      actions.append(remove);
    }
  }
  if (modal) {
    const close = iconButton("contact-detail-close", ctx.i18n.t("workflow-close"), "x");
    close.addEventListener("click", () => closeContactDetail(ctx));
    actions.append(close);
  }
  header.append(actions);
  shell.append(header, renderDetailBody(ctx));
  if (modal) {
    shell.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closeContactDetail(ctx);
        return;
      }
      trapFocus(shell, event);
    });
    requestAnimationFrame(() => {
      shell.querySelector<HTMLElement>("button")?.focus();
    });
  }
  return shell;
}

function renderAddForm(ctx: ViewContext): HTMLElement {
  const form = el("form", { class: "contact-add-inline", id: "contact-directory-add" });
  const input = el("input", {
    id: "contact-directory-add-input",
    value: addDraft,
    ariaLabel: ctx.i18n.t("contact-add-link-label"),
  });
  input.addEventListener("input", () => {
    addDraft = input.value;
  });
  const preview = iconButton("contact-directory-preview", ctx.i18n.t("contacts-preview-link"), "search");
  preview.addEventListener("click", () => {
    void (async () => {
      try {
        const result = await ctx.client.workflowCall<{ endpoint?: string; claimed_name?: string; safety_number?: string }>(
          "contacts.link.preview",
          { link: addDraft },
        );
        addPreview = [result.result.claimed_name, result.result.endpoint, result.result.safety_number]
          .filter((part) => typeof part === "string" && part.length > 0)
          .join(" · ");
        ctx.rerender();
      } catch (error) {
        ctx.setError(errorText(ctx, error));
        ctx.rerender();
      }
    })();
  });
  const add = el("button", { type: "submit", class: "icon-button", id: "contact-directory-add-button" }, [
    lucideIcon("users", 16),
    el("span", { class: "icon-button-label" }, [ctx.i18n.t("contact-add-button")]),
  ]);
  form.append(input, preview, add);
  if (addPreview) form.append(el("p", { class: "explainer", id: "contact-directory-preview-result" }, [addPreview]));
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void run(ctx, async () => {
      const previewed = await ctx.client.workflowCall<{ endpoint?: string; claimed_name?: string }>(
        "contacts.link.preview",
        { link: addDraft },
      );
      await ctx.client.workflowCall("contacts.add", {
        link: addDraft,
        petname: previewed.result.claimed_name || "",
      });
      addOpen = false;
      addDraft = "";
      addPreview = "";
      ctx.state.notice = ctx.i18n.t("contact-added");
    });
  });
  return form;
}

export function renderContactsWorkspace(ctx: ViewContext, routePeer = "", _routeTab = ""): HTMLElement {
  bindPaneQuery(ctx);
  selectedId = routePeer.trim();
  if (!directoryReady && !directoryLoading) {
    void loadDirectory(ctx).then(() => ctx.rerender());
  }
  const selected = directory.find((peer) => matchesPeer(peer, selectedId));
  if (selected && detailLoadingFor !== selected.id) {
    void loadDetail(ctx, selected).then(() => ctx.rerender());
  }
  if (!selectedId) {
    detail = null;
    detailLoadingFor = "";
  }

  const wide = paneMode();
  const section = el("section", { class: "surface workspace-surface contacts-surface contacts-directory" });
  section.setAttribute("aria-labelledby", "surface-heading");
  const heading = el("div", { class: "contact-dir-heading" }, [
    el("h1", { id: "surface-heading", class: "section-title" }, [
      ctx.i18n.t("contacts-workspace-title"),
      " ",
      el(
        "a",
        {
          class: "help-link",
          href: "#/docs/delegation",
          ariaLabel: ctx.i18n.t("help-link-aria", { control: ctx.i18n.t("contacts-workspace-title") }),
          data: { helpAnchor: "delegation", helpControl: "contacts-workspace-title" },
        },
        ["?"],
      ),
    ]),
    el("p", { class: "contact-dir-count" }, [ctx.i18n.t("contacts-count", { count: directory.length })]),
  ]);
  const toolbar = el("div", { class: "contact-dir-toolbar" });
  const search = el("input", {
    id: "contacts-search",
    class: "contact-dir-search",
    type: "search",
    value: pendingQuery || contactsQuery,
    ariaLabel: ctx.i18n.t("contacts-search-label"),
  });
  search.placeholder = ctx.i18n.t("contacts-search-label");
  search.addEventListener("input", () => {
    pendingQuery = search.value;
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => {
      contactsQuery = pendingQuery;
      pendingQuery = "";
      ctx.rerender();
      requestAnimationFrame(() => document.getElementById("contacts-search")?.focus());
    }, SEARCH_DEBOUNCE_MS);
  });
  const filters = el("div", { class: "contact-dir-filters", role: "group", ariaLabel: ctx.i18n.t("contacts-filter-label") });
  for (const filter of ["all", "online", "contacts", "discovered", "blocked"] as const) {
    const button = el(
      "button",
      {
        type: "button",
        class: contactsFilter === filter ? "contact-filter active" : "contact-filter",
        id: `contacts-filter-${filter}`,
      },
      [ctx.i18n.t(`contacts-filter-${filter}`)],
    );
    button.setAttribute("aria-pressed", contactsFilter === filter ? "true" : "false");
    button.addEventListener("click", () => {
      contactsFilter = filter;
      ctx.rerender();
    });
    filters.append(button);
  }
  const searchWrap = el("label", { class: "contact-dir-search-wrap", for: "contacts-search" }, [
    lucideIcon("search", 16),
    search,
  ]);
  const addToggle = iconButton("contacts-add-toggle", ctx.i18n.t("contacts-add-peer"), "users");
  addToggle.addEventListener("click", () => {
    addOpen = !addOpen;
    ctx.rerender();
  });
  const pairing = iconButton("contacts-open-pairing", ctx.i18n.t("contacts-manage-link"), "book-open");
  pairing.addEventListener("click", () => {
    window.location.hash = "#/peers-requests";
  });
  toolbar.append(searchWrap, filters, addToggle, pairing);

  const layout = el("div", {
    class: wide && selectedId ? "contact-dir-layout with-pane" : "contact-dir-layout",
    id: "contact-directory",
  });
  const listPane = el("div", { class: "contact-dir-pane", id: "contact-list-pane" });
  listPane.append(renderList(ctx));
  layout.append(listPane);
  if (selectedId && wide) layout.append(renderDetail(ctx, false));
  section.append(heading, renderTabs(ctx), toolbar);
  if (addOpen) section.append(renderAddForm(ctx));
  section.append(layout);
  if (selectedId && !wide) {
    const backdrop = el("div", { class: "contact-detail-backdrop", id: "contact-detail-backdrop" });
    backdrop.addEventListener("click", (event) => {
      if (event.target === backdrop) closeContactDetail(ctx);
    });
    backdrop.append(renderDetail(ctx, true));
    section.append(backdrop);
  }
  return section;
}
