// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { MessageRecord, SendMessageResponse } from "./api";
import { actionAnchorId, clearActionError, setActionError } from "./actionFeedback";
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import type { I18n } from "./i18n";
import type { AppState, ChatAttachment, ResourcePreview } from "./state";
import { latestPaths, loadState, saveChatLastRead, saveStringMap } from "./state";
import {
  bytesToHexContent,
  deleteAttachmentRecords,
  deleteConversation,
  deleteMessages,
  hexToBytesContent,
  markAttachmentSent,
  readAttachmentContent,
  uploadAttachment,
} from "./attachments";
import { contactLabel, shortPeerIdentifier } from "./workspace";
import { isPeerBlocked, loadWorkflowState, workflowAction } from "./workflows";
import type { ViewContext } from "./views";

const MAX_INLINE_PREVIEW_BYTES = 512 * 1024;
const MAX_ATTACHMENT_BYTES = 4 * 1024 * 1024;
const MAX_ATTACHMENTS = 8;
const MAX_MESSAGE_BODY_BYTES = 64 * 1024;
const DRAFT_ALL_KEY = "*";
let conversationsListOnly = false;

function contactPresence(
  state: AppState,
  contact: { peer: string; blocked: boolean; endpoint?: string },
): "online" | "offline" | "unknown" {
  if (contact.blocked) return "offline";
  const endpoint = (contact.endpoint ?? "").toLowerCase();
  const peer = contact.peer.toLowerCase();
  const livePeers = [
    ...latestPaths(state).map((path) => path.peerId.toLowerCase()),
    ...(state.diagnostics?.mesh_link_sessions ?? []).map((id) => id.toLowerCase()),
  ];
  if (livePeers.length === 0) return "unknown";
  const online = livePeers.some(
    (livePeer) => livePeer === peer || (endpoint.length > 0 && livePeer === endpoint),
  );
  return online ? "online" : "unknown";
}

function rememberPeerAlias(state: AppState, alias: string, stableKey: string): void {
  const normalized = alias.trim().toLowerCase();
  if (normalized.length === 0 || stableKey.length === 0) return;
  if (state.chatPeerAliases[normalized] === stableKey) return;
  state.chatPeerAliases[normalized] = stableKey;
  saveStringMap("quantlinks.ui.chat.peer-aliases.v1", state.chatPeerAliases);
}

function canonicalPeer(state: AppState, candidate: string): string {
  const trimmed = candidate.trim();
  if (trimmed.length === 0) return candidate;
  for (const contact of state.contacts) {
    if (contact.peer === trimmed) return contact.peer;
  }
  const lower = trimmed.toLowerCase();
  const remembered = state.chatPeerAliases[lower];
  if (remembered) return remembered;
  for (const contact of state.contacts) {
    const endpoint = contact.endpoint.trim().toLowerCase();
    if (endpoint.length > 0 && endpoint === lower) {
      rememberPeerAlias(state, trimmed, contact.peer);
      return contact.peer;
    }
  }
  for (const contact of state.contacts) {
    if (contact.peer.toLowerCase() === lower) return contact.peer;
    if (contact.claimedName.toLowerCase() === lower || contact.petname.toLowerCase() === lower) {
      rememberPeerAlias(state, trimmed, contact.peer);
      return contact.peer;
    }
  }
  return trimmed;
}

function utf8Bytes(value: string): number {
  return new TextEncoder().encode(value).length;
}

function localIdentity(state: AppState): string {
  return state.messages?.local_id || state.status?.local_endpoint_hex || "";
}

function conversationPeerFor(state: AppState, message: MessageRecord, localId: string): string {
  const stored = state.chatMessageConversations[message.id];
  if (stored) return stored;
  const raw =
    message.direction === "outbound"
      ? message.destination
      : message.direction === "inbound"
        ? message.source
        : message.source && message.source !== localId
          ? message.source
          : message.destination;
  const resolved = canonicalPeer(state, raw);
  const stable =
    state.contacts.some((contact) => contact.peer === resolved) ||
    /^[0-9a-f]{32}$/i.test(resolved);
  if (stable) {
    state.chatMessageConversations[message.id] = resolved;
    saveStringMap("quantlinks.ui.chat.message-conversations.v1", state.chatMessageConversations);
  }
  return resolved;
}

function conversationLabel(state: AppState, peer: string): string {
  const stable = canonicalPeer(state, peer);
  return contactLabel(state.contacts, stable) || shortPeerIdentifier(stable) || stable;
}

function peerPresence(state: AppState, peer: string): "online" | "offline" | "unknown" {
  const contact = state.contacts.find((item) => item.peer === canonicalPeer(state, peer));
  if (contact) return contactPresence(state, contact);
  return contactPresence(state, { peer, blocked: false, endpoint: "" });
}

function visibleMessages(state: AppState): MessageRecord[] {
  const blockedPeers = new Set<string>();
  for (const contact of state.contacts) {
    if (!contact.blocked) continue;
    blockedPeers.add(contact.peer.toLowerCase());
    const endpoint = contact.endpoint.trim().toLowerCase();
    if (endpoint.length > 0) blockedPeers.add(endpoint);
  }
  for (const peer of loadWorkflowState().blockedPeers) blockedPeers.add(peer.toLowerCase());
  return (state.messages?.messages ?? []).filter(
    (message) =>
      !blockedPeers.has(message.source.toLowerCase()) &&
      !blockedPeers.has(message.destination.toLowerCase()),
  );
}

function conversationPeers(state: AppState): string[] {
  const localId = localIdentity(state);
  const peers = new Set<string>();
  for (const contact of state.contacts) {
    if (!contact.blocked) peers.add(contact.peer);
  }
  for (const message of visibleMessages(state)) {
    const peer = conversationPeerFor(state, message, localId);
    if (peer && peer !== localId) peers.add(peer);
  }
  return Array.from(peers);
}

function messagesForConversation(state: AppState, peer: string): MessageRecord[] {
  const localId = localIdentity(state);
  const canonical = canonicalPeer(state, peer);
  return visibleMessages(state).filter((message) => {
    if (!peer) return true;
    return conversationPeerFor(state, message, localId) === canonical;
  });
}

function unreadMessages(state: AppState, peer: string): MessageRecord[] {
  const lastRead = state.chatLastRead[peer] ?? 0;
  return messagesForConversation(state, peer).filter(
    (message) =>
      message.direction === "inbound" &&
      message.created_ms > lastRead &&
      !state.chatMarkedIds.includes(message.id),
  );
}

function persistConversationDraft(state: AppState): void {
  const key = state.selectedConversation || DRAFT_ALL_KEY;
  state.conversationDrafts[key] = state.messageDraftBody;
}

export function selectConversation(state: AppState, peer: string): void {
  persistConversationDraft(state);
  conversationsListOnly = false;
  state.selectedConversation = peer;
  if (peer) state.messageDraftDestination = peer;
  state.messageDraftBody = state.conversationDrafts[peer || DRAFT_ALL_KEY] ?? "";
  state.messageReplyToId = "";
  state.chatStickToBottom = true;
}

export function acknowledgeOpenConversation(
  state: AppState,
  peer = state.selectedConversation,
): string[] {
  if (!peer) return [];
  const unread = unreadMessages(state, peer);
  if (unread.length === 0) return [];
  const latest = unread.reduce(
    (max, message) => Math.max(max, message.created_ms),
    state.chatLastRead[peer] ?? 0,
  );
  state.chatLastRead[peer] = latest;
  saveChatLastRead(state.chatLastRead);
  const ids = unread.map((message) => message.id).filter((id) => !state.chatMarkedIds.includes(id));
  state.chatMarkedIds = Array.from(new Set([...state.chatMarkedIds, ...ids])).slice(-2048);
  return ids;
}

// Delivery states come from the daemon, including delivered/read receipts.
function statusLabel(i18n: I18n, status: string): string {
  switch (status.toLowerCase()) {
    case "queued":
      return i18n.t("chat-status-queued");
    case "transmitted":
      return i18n.t("chat-status-transmitted");
    case "relay_queued":
      return i18n.t("chat-status-relay-queued");
    case "received":
      return i18n.t("chat-status-received");
    case "delivered":
      return i18n.t("chat-status-delivered");
    case "read":
      return i18n.t("chat-status-read");
    case "expired":
      return i18n.t("chat-status-expired");
    case "failed":
      return i18n.t("chat-status-failed");
    default:
      return status;
  }
}

function statusGlyph(status: string): string {
  switch (status.toLowerCase()) {
    case "queued":
      return "◷";
    case "transmitted":
      return "↑";
    case "relay_queued":
      return "↻";
    case "received":
      return "↓";
    case "delivered":
    case "read":
      return "✓✓";
    case "expired":
      return "⌛";
    case "failed":
      return "!";
    default:
      return "•";
  }
}

function statusTone(status: string): string {
  switch (status.toLowerCase()) {
    case "failed":
    case "expired":
      return "status-failed";
    case "delivered":
    case "read":
    case "received":
      return "status-delivered";
    default:
      return "status-pending";
  }
}

function splitReply(body: string, knownReply: string | undefined): { reply: string; text: string } {
  if (knownReply) {
    const normalized = knownReply.replace(/^>\s?/gm, "").trim();
    const quoted = `> ${normalized.replace(/\n/g, "\n> ")}`;
    if (body.startsWith(quoted)) {
      return { reply: normalized, text: body.slice(quoted.length).trimStart() };
    }
    const stripped = body.startsWith(knownReply) ? body.slice(knownReply.length).trimStart() : body;
    return { reply: normalized, text: stripped };
  }
  if (!body.startsWith("> ")) return { reply: "", text: body };
  const lines = body.split("\n");
  const quoteLines: string[] = [];
  let index = 0;
  while (index < lines.length && (lines[index] ?? "").startsWith(">")) {
    quoteLines.push((lines[index] ?? "").replace(/^>\s?/, ""));
    index += 1;
  }
  while (index < lines.length && (lines[index] ?? "").trim().length === 0) index += 1;
  return {
    reply: quoteLines.join("\n").trim(),
    text: lines.slice(index).join("\n"),
  };
}

function attachmentCard(
  ctx: ViewContext,
  attachment: ChatAttachment,
  removable: boolean,
): HTMLElement {
  const { i18n, state } = ctx;
  const card = el("article", {
    class: attachment.state === "error" ? "chat-attachment error" : "chat-attachment",
    data: { attachmentId: attachment.id },
  });
  const header = el("div", { class: "chat-attachment-header" }, [
    el("strong", { class: "chat-attachment-name" }, [attachment.name]),
    el("span", { class: "chat-attachment-size" }, [i18n.bytes(attachment.size)]),
  ]);
  card.append(header);
  if (attachment.previewUrl.length > 0 && attachment.mime.startsWith("image/")) {
    const image = el("img", {
      class: "chat-attachment-image",
      alt: i18n.t("chat-image-alt", { name: attachment.name }),
    });
    image.src = attachment.previewUrl;
    card.append(image);
  } else if (attachment.textPreview.length > 0) {
    card.append(el("pre", { class: "chat-attachment-preview" }, [attachment.textPreview]));
  }
  if (attachment.state !== "error") {
    const transfer = (state.diagnostics?.resource_transfers ?? []).find(
      (row) => row.resource_id === attachment.resourceId,
    );
    let percent = attachment.progress;
    let transferComplete = false;
    if (attachment.state === "sent") {
      if (transfer && transfer.total_bytes > 0) {
        percent = Math.min(100, Math.round((transfer.bytes_received / transfer.total_bytes) * 100));
        transferComplete = transfer.bytes_received >= transfer.total_bytes;
      } else {
        percent = attachment.resourceId.length > 0 ? Math.max(percent, 0) : 100;
        transferComplete = attachment.resourceId.length > 0;
      }
    } else if (attachment.state === "ready" || attachment.state === "queued" || attachment.state === "received") {
      percent = 100;
    }
    const progress = el("progress", {
      id: `chat-progress-${attachment.id}`,
      class: "chat-progress",
      ariaLabel: i18n.t("chat-upload-progress", { name: attachment.name }),
    });
    progress.max = 100;
    progress.value = percent;
    card.append(progress);
    if (attachment.state === "reading" || attachment.state === "sending") {
      card.append(
        el("span", { class: "explainer", id: `chat-progress-label-${attachment.id}` }, [
          i18n.t("chat-uploading", { progress: i18n.richNumber(Math.round(percent)) }),
        ]),
      );
    } else if (attachment.state === "sent") {
      card.append(
        el("span", { class: "explainer", id: `chat-progress-label-${attachment.id}` }, [
          transferComplete
            ? i18n.t("chat-transfer-complete")
            : i18n.t("chat-transfer-progress", { progress: i18n.richNumber(Math.round(percent)) }),
        ]),
      );
    } else {
      card.append(
        el("span", { class: "explainer", id: `chat-progress-label-${attachment.id}` }, [
          i18n.t("chat-file-ready"),
        ]),
      );
    }
  }
  if (attachment.state === "sent" && attachment.shareLink.length > 0) {
    const linkLine = el("code", { class: "chat-share-link", id: `chat-share-link-${attachment.id}` }, [
      attachment.shareLink,
    ]);
    card.append(linkLine);
    const copy = el(
      "button",
      { type: "button", class: "secondary-button", ariaLabel: i18n.t("chat-copy-link", { name: attachment.name }) },
      [i18n.t("share-copy")],
    );
    copy.addEventListener("click", () => {
      void (async () => {
        try {
          await navigator.clipboard.writeText(attachment.shareLink);
          ctx.setNotice(i18n.t("share-copied"));
          ctx.rerender();
        } catch {
          ctx.setError(i18n.t("setup-copy-failed"));
          ctx.rerender();
        }
      })();
    });
    card.append(el("div", { class: "action-row" }, [copy]));
  } else if (attachment.state === "error") {
    card.append(
      el("p", { class: "chat-attachment-error", role: "alert" }, [
        attachment.error || i18n.t("chat-upload-failed"),
      ]),
    );
    if (attachment.contentHex.length > 0) {
      const retry = el(
        "button",
        {
          type: "button",
          class: "secondary-button",
          id: `chat-attachment-retry-${attachment.id}`,
          ariaLabel: i18n.t("chat-file-preview-retry"),
        },
        [i18n.t("chat-file-preview-retry")],
      );
      retry.addEventListener("click", () => {
        attachment.state = "ready";
        attachment.error = "";
        attachment.progress = 0;
        state.error = "";
        ctx.rerender();
      });
      card.append(retry);
    }
  }
  if (removable) {
    const remove = el(
      "button",
      {
        type: "button",
        class: "secondary-button",
        id: `chat-attachment-remove-${attachment.id}`,
        ariaLabel: i18n.t("chat-attachment-remove", { name: attachment.name }),
      },
      [i18n.t("chat-attachment-remove-label")],
    );
    remove.addEventListener("click", () => {
      void (async () => {
        try {
          if (attachment.persisted) await deleteAttachmentRecords(ctx.client, [attachment.id]);
          else state.attachments = state.attachments.filter((item) => item.id !== attachment.id);
          await loadState(ctx.client, state);
        } catch (error) {
          ctx.setError(friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n));
        }
        ctx.rerender();
      })();
    });
    card.append(remove);
  }
  return card;
}

function fileKind(mime: string, name: string): "image" | "text" | "other" {
  if (mime.startsWith("image/")) return "image";
  if (
    mime.startsWith("text/") ||
    /\.(txt|md|json|toml|yaml|yml|csv|log|ts|rs|js)$/i.test(name)
  ) {
    return "text";
  }
  return "other";
}

function readFileBytesWithProgress(
  file: File,
  onProgress: (percent: number) => void,
): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.addEventListener("progress", (event) => {
      if (event.lengthComputable && event.total > 0) {
        onProgress(Math.min(99, (event.loaded / event.total) * 100));
      }
    });
    reader.addEventListener("error", () => reject(new Error("reader-failed")));
    reader.addEventListener("load", () => {
      if (reader.result instanceof ArrayBuffer) resolve(new Uint8Array(reader.result));
      else reject(new Error("reader-failed"));
    });
    reader.readAsArrayBuffer(file);
  });
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunk) {
    const slice = bytes.subarray(offset, offset + chunk);
    let piece = "";
    for (const byte of slice) piece += String.fromCharCode(byte);
    binary += piece;
  }
  return btoa(binary);
}

function base64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

function parseFileLink(raw: string): { id: string; name: string; mime: string } | null {
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }
  if (url.protocol.toLowerCase() !== "p2p:" || url.hostname.toLowerCase() !== "file") return null;
  const id = url.pathname.replace(/^\/+/, "");
  if (!/^[A-Za-z0-9._-]{1,128}$/.test(id)) return null;
  let rawName = "";
  for (const ch of (url.searchParams.get("name") ?? "").trim()) {
    const code = ch.codePointAt(0) ?? 0;
    if (code >= 0x20 && code !== 0x7f) rawName += ch;
  }
  const name = rawName.length > 0 ? rawName.slice(0, 160) : id;
  const rawMime = (url.searchParams.get("mime") ?? "").trim().toLowerCase();
  const mime = /^[a-z0-9.+-]+\/[a-z0-9.+-]+$/.test(rawMime) ? rawMime : "application/octet-stream";
  return { id, name, mime };
}

function safeImagePreviewMime(mime: string): boolean {
  return ["image/png", "image/jpeg", "image/gif", "image/webp"].includes(mime);
}

function safeTextPreview(meta: { mime: string; name: string }): boolean {
  return (
    meta.mime.startsWith("text/") ||
    /\.(txt|md|json|toml|yaml|yml|csv|log|ts|rs|js)$/i.test(meta.name)
  );
}

function ensureResourcePreview(
  ctx: ViewContext,
  meta: { id: string; name: string; mime: string },
): ResourcePreview {
  const existing = ctx.state.resourcePreviews[meta.id];
  if (existing) return existing;
  const pending: ResourcePreview = { state: "loading", base64: "", error: "" };
  ctx.state.resourcePreviews[meta.id] = pending;
  void (async () => {
    try {
      const response = await ctx.client.readShareLink(meta.id, 8 * 1024 * 1024);
      ctx.state.resourcePreviews[meta.id] = {
        state: "ready",
        base64: response.content,
        error: "",
      };
    } catch (error) {
      ctx.state.resourcePreviews[meta.id] = {
        state: "error",
        base64: "",
        error: friendlyErrorMessage(error instanceof Error ? error.message : String(error), ctx.i18n),
      };
    }
    ctx.rerender();
  })();
  return pending;
}

function ensureStoredAttachmentPreview(
  ctx: ViewContext,
  attachment: ChatAttachment,
): ResourcePreview {
  const key = `stored:${attachment.id}`;
  const existing = ctx.state.resourcePreviews[key];
  if (existing) return existing;
  const pending: ResourcePreview = { state: "loading", base64: "", error: "" };
  ctx.state.resourcePreviews[key] = pending;
  void (async () => {
    try {
      const hex = attachment.contentHex || (await readAttachmentContent(ctx.client, attachment.id));
      const bytes = hexToBytesContent(hex);
      ctx.state.resourcePreviews[key] = {
        state: "ready",
        base64: bytesToBase64(bytes),
        error: "",
      };
    } catch (error) {
      ctx.state.resourcePreviews[key] = {
        state: "error",
        base64: "",
        error: friendlyErrorMessage(error instanceof Error ? error.message : String(error), ctx.i18n),
      };
    }
    ctx.rerender();
  })();
  return pending;
}

function removedFilePlaceholder(i18n: I18n): HTMLElement {
  const placeholder = el("span", {
    class: "chat-file-removed",
    role: "img",
    ariaLabel: i18n.t("chat-file-removed-alt"),
  });
  const image = el("img", {
    class: "chat-file-removed-image",
    alt: "",
  });
  image.setAttribute(
    "src",
    "data:image/svg+xml,%3Csvg xmlns='http:%2F%2Fwww.w3.org%2F2000%2Fsvg' width='320' height='120' viewBox='0 0 320 120'%3E%3Crect width='320' height='120' rx='10' fill='%23eef1f5'/%3E%3Cpath d='M146 39h20l8 9v33h-28z' fill='none' stroke='%23707b8a' stroke-width='3'/%3E%3Cpath d='M126 84l68-52' stroke='%23707b8a' stroke-width='4'/%3E%3C/svg%3E",
  );
  placeholder.append(image, el("span", { class: "chat-file-removed-label" }, [i18n.t("chat-file-deleted")]));
  return placeholder;
}

function renderFileLink(
  ctx: ViewContext,
  meta: { id: string; name: string; mime: string },
  rawLink: string,
): HTMLElement {
  const { i18n, state } = ctx;
  const record = state.attachments.find((entry) => entry.shareLink === rawLink);
  if (record?.state === "deleted") {
    return removedFilePlaceholder(i18n);
  }
  const previewKey = record ? `stored:${record.id}` : meta.id;
  const preview = record
    ? (state.resourcePreviews[previewKey] ?? ensureStoredAttachmentPreview(ctx, record))
    : (state.resourcePreviews[previewKey] ?? ensureResourcePreview(ctx, meta));
  const card = el("span", {
    class: "chat-file-link",
    id: `chat-file-${meta.id}`,
    role: "group",
    ariaLabel: i18n.t("chat-file-link-label", { name: meta.name }),
  });
  const header = el("span", { class: "chat-file-link-header" }, [
    el("strong", { class: "chat-file-link-name" }, [meta.name]),
    el("span", { class: "chat-file-link-mime" }, [meta.mime]),
  ]);
  card.append(header);
  if (preview.state === "loading") {
    card.append(el("span", { class: "explainer" }, [i18n.t("chat-file-preview-loading")]));
    return card;
  }
  if (preview.state === "error") {
    card.append(
      el("span", { class: "chat-attachment-error", role: "alert" }, [
        preview.error || i18n.t("chat-file-preview-failed"),
      ]),
    );
    const retry = el(
      "button",
      { type: "button", class: "secondary-button", ariaLabel: i18n.t("chat-file-preview-retry") },
      [i18n.t("chat-file-preview-retry")],
    );
    retry.addEventListener("click", () => {
      delete state.resourcePreviews[previewKey];
      ctx.rerender();
    });
    card.append(retry);
    return card;
  }
  if (safeImagePreviewMime(meta.mime)) {
    const image = el("img", {
      class: "chat-attachment-image",
      alt: i18n.t("chat-image-alt", { name: meta.name }),
    });
    image.src = `data:${meta.mime};base64,${preview.base64}`;
    card.append(image);
  } else if (safeTextPreview(meta)) {
    try {
      const text = new TextDecoder().decode(base64ToBytes(preview.base64).slice(0, 4096));
      card.append(el("pre", { class: "chat-attachment-preview" }, [text]));
    } catch {
      card.append(el("span", { class: "explainer" }, [i18n.t("chat-file-preview-unavailable")]));
    }
  } else {
    card.append(el("span", { class: "explainer" }, [i18n.t("chat-file-preview-unavailable")]));
  }
  const download = el("a", {
    class: "secondary-button chat-file-download",
    ariaLabel: i18n.t("chat-file-download", { name: meta.name }),
  }, [i18n.t("chat-file-download", { name: meta.name })]);
  download.href = `data:application/octet-stream;base64,${preview.base64}`;
  download.download = meta.name;
  card.append(download);
  return card;
}

async function processFile(ctx: ViewContext, file: File, peer: string): Promise<void> {
  const { i18n, state } = ctx;
  const conversation = canonicalPeer(state, peer);
  const active = state.attachments.filter(
    (item) => item.peer === conversation && item.state !== "deleted" && item.state !== "sent" && item.state !== "received",
  );
  if (active.length >= MAX_ATTACHMENTS) {
    ctx.setError(i18n.t("chat-attachment-limit"));
    ctx.rerender();
    return;
  }
  if (file.size > MAX_ATTACHMENT_BYTES) {
    ctx.setError(i18n.t("chat-file-too-large", { max: i18n.bytes(MAX_ATTACHMENT_BYTES) }));
    ctx.rerender();
    return;
  }
  const pendingId = `pending-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
  const attachment: ChatAttachment = {
    id: pendingId,
    name: file.name.slice(0, 160) || i18n.t("chat-unnamed-file"),
    size: file.size,
    mime: file.type || "application/octet-stream",
    progress: 0,
    state: "reading",
    shareLink: "",
    resourceId: "",
    contentHex: "",
    previewUrl: "",
    textPreview: "",
    error: "",
    peer: conversation,
    conversation,
    direction: "outbound",
    messageId: "",
    persisted: false,
  };
  state.attachments.push(attachment);
  ctx.rerender();
  try {
    const bytes = await readFileBytesWithProgress(file, (percent) => {
      attachment.progress = percent;
      const progress = document.getElementById(`chat-progress-${attachment.id}`);
      if (progress instanceof HTMLProgressElement) progress.value = percent;
    });
    attachment.contentHex = bytesToHexContent(bytes);
    const kind = fileKind(attachment.mime, attachment.name);
    if (file.size <= MAX_INLINE_PREVIEW_BYTES && kind === "image") {
      attachment.previewUrl = `data:${attachment.mime};base64,${bytesToBase64(bytes)}`;
    } else if (file.size <= MAX_INLINE_PREVIEW_BYTES && kind === "text") {
      attachment.textPreview = new TextDecoder().decode(bytes.slice(0, 4096)).slice(0, 4096);
    }
    const saved = await uploadAttachment(ctx.client, {
      conversation,
      direction: "outbound",
      name: attachment.name,
      mime: attachment.mime,
      size: attachment.size,
      contentHex: attachment.contentHex,
    });
    attachment.id = saved.id;
    attachment.state = "queued";
    attachment.progress = 100;
    attachment.persisted = true;
    ctx.setNotice(i18n.t("chat-file-shared", { name: attachment.name }));
  } catch (error) {
    attachment.state = "error";
    attachment.error =
      error instanceof Error && error.message === "reader-failed"
        ? i18n.t("chat-upload-failed")
        : friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n);
    ctx.setError(attachment.error);
  }
  ctx.rerender();
}

async function ingestFiles(ctx: ViewContext, files: FileList | File[], peer: string): Promise<void> {
  const incoming = Array.from(files);
  if (incoming.length === 0) return;
  await Promise.allSettled(incoming.map((file) => processFile(ctx, file, peer)));
}

function renderMessage(
  ctx: ViewContext,
  message: MessageRecord,
): HTMLElement {
  const { i18n, state, client } = ctx;
  const outbound = message.direction === "outbound";
  const localId = localIdentity(state);
  const peerId = conversationPeerFor(state, message, localId);
  const peerName = conversationLabel(state, peerId) || i18n.t("chat-your-peer");
  const sender = outbound ? `${i18n.t("chat-you")} → ${peerName}` : peerName;
  const { reply, text } = splitReply(message.body, state.messageReplies[message.id]);
  const status = statusLabel(i18n, message.status);
  const article = el("article", {
    class: outbound ? "chat-message chat-outbound" : "chat-message chat-inbound",
    data: { messageId: message.id },
    ariaLabel: i18n.t("chat-message-label", { sender }),
  });
  const header = el("div", { class: "chat-message-header" }, [
    el("strong", { class: "chat-sender" }, [sender]),
    el("time", { class: "chat-time", dateTime: new Date(message.created_ms).toISOString() }, [
      i18n.dateTime(message.created_ms),
    ]),
  ]);
  article.append(header);
  if (reply.length > 0) {
    article.append(el("blockquote", { class: "chat-reply-quote" }, [reply]));
  }
  const bodyParagraph = el("p", { class: "chat-message-body" });
  const shareRegex = /p2p:\/\/(?:file\/[A-Za-z0-9._-]+(?:\?[^\s]*)?|share\/[A-Za-z0-9._/-]+)/g;
  let cursor = 0;
  let match = shareRegex.exec(text);
  while (match !== null) {
    let before = text.slice(cursor, match.index);
    const fileMeta = parseFileLink(match[0]);
    if (fileMeta) {
      const label = `${fileMeta.name}:`;
      if (before.endsWith(label)) before = before.slice(0, before.length - label.length);
      else if (before.endsWith(`${label} `)) before = before.slice(0, before.length - label.length - 1);
    }
    if (before.length > 0) bodyParagraph.append(document.createTextNode(before));
    if (fileMeta) {
      bodyParagraph.append(renderFileLink(ctx, fileMeta, match[0]));
    } else {
      const linkUrl = match[0];
      const link = el("a", {
        class: "chat-inline-link",
        href: linkUrl,
      }, [linkUrl]);
      link.addEventListener("click", (event) => {
        event.preventDefault();
        window.quantlinksHandleDeepLink?.(linkUrl);
      });
      bodyParagraph.append(link);
    }
    cursor = match.index + match[0].length;
    match = shareRegex.exec(text);
  }
  const tail = text.slice(cursor);
  if (tail.length > 0 || text.length === 0) bodyParagraph.append(document.createTextNode(tail));
  article.append(bodyParagraph);
  const footer = el("div", { class: "chat-message-footer" }, [
    el("span", { class: `status-pill chat-status ${statusTone(message.status)}`, id: `message-status-${message.id}` }, [
      `${statusGlyph(message.status)} ${status}`,
    ]),
  ]);
  const replyButton = el(
    "button",
    {
      type: "button",
      class: "secondary-button chat-reply-button",
      id: `message-reply-${message.id}`,
      ariaLabel: i18n.t("chat-reply-aria", { sender }),
    },
    [i18n.t("chat-reply")],
  );
  replyButton.addEventListener("click", () => {
    state.messageReplyToId = message.id;
    ctx.rerender();
  });
  footer.append(replyButton);
  if (!outbound) {
    const existing = state.contacts.find((entry) => entry.peer === message.source);
    if (!existing) {
      const addContact = el("button", {
        type: "button",
        class: "secondary-button",
        id: `message-add-contact-${message.id}`,
      }, [i18n.t("workflow-add-contact")]);
      addContact.addEventListener("click", () => {
        const anchor = actionAnchorId();
        clearActionError(anchor);
        void (async () => {
          try {
            await workflowAction("chat.add_contact", {
              message_id: message.id,
              petname: shortPeerIdentifier(message.source),
            });
            await loadState(client, state);
            ctx.setNotice(i18n.t("contact-added"));
          } catch (error) {
            const messageText = friendlyErrorMessage(
              error instanceof Error ? error.message : String(error),
              i18n,
            );
            if (anchor) setActionError(anchor, messageText);
            else state.error = messageText;
          }
          ctx.rerender();
        })();
      });
      footer.append(addContact);
    }
    const blocked = existing?.blocked === true || isPeerBlocked(message.source);
    if (!blocked) {
      const block = el("button", {
        type: "button",
        class: "secondary-button",
        id: `message-block-${message.id}`,
      }, [i18n.t("workflow-block-sender")]);
      block.addEventListener("click", () => {
        const anchor = actionAnchorId();
        clearActionError(anchor);
        void (async () => {
          try {
            const peer = existing
              ? (existing.endpoint || existing.peer)
              : message.source;
            await workflowAction("policy.block", { peer });
            await loadState(client, state);
            ctx.setNotice(i18n.t("workflow-sender-blocked"));
          } catch (error) {
            const messageText = friendlyErrorMessage(
              error instanceof Error ? error.message : String(error),
              i18n,
            );
            if (anchor) setActionError(anchor, messageText);
            else state.error = messageText;
          }
          ctx.rerender();
        })();
      });
      footer.append(block);
    }
  }
  const deleteMessage = el("button", {
    type: "button",
    class: "secondary-button",
    id: `message-delete-${message.id}`,
  }, [i18n.t("workflow-delete-message")]);
  deleteMessage.addEventListener("click", () => {
    void (async () => {
      if (!window.confirm(i18n.t("workflow-delete-message-confirm"))) return;
      const files = state.attachments.filter(
        (entry) => entry.messageId === message.id && entry.state !== "deleted",
      );
      let removeFiles = true;
      if (files.length > 0) {
        removeFiles = window.confirm(i18n.t("workflow-delete-message-files-prompt", { count: files.length }));
      }
      try {
        await deleteMessages(client, [message.id], removeFiles);
        await loadState(client, state);
        ctx.setNotice(i18n.t("workflow-message-deleted"));
      } catch (error) {
        state.error = friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n);
      }
      ctx.rerender();
    })();
  });
  footer.append(deleteMessage);
  article.append(footer);
  return article;
}

function peerKey(peer: string): string {
  return peer.replace(/[^A-Za-z0-9_-]/g, "-").slice(0, 96) || "conversation";
}

export interface RenderChatOptions {
  /** Render only this conversation (used by the contact workspace). */
  peer?: string;
  /** Hide the conversation search toolbar and open the thread unconditionally. */
  embedded?: boolean;
}

export function renderChat(ctx: ViewContext, options: RenderChatOptions = {}): HTMLElement {
  const { i18n, state, client } = ctx;
  const rootEl = el("div", {
    class: options.embedded ? "chat-stack chat-stack-embedded" : "chat-stack",
    id: options.embedded ? "contact-chat-card" : "chat-card",
  });

  const searchInput = el("input", {
    id: "messages-search",
    type: "search",
    name: "message_search",
    ariaLabel: i18n.t("chat-search-label"),
    value: state.messageSearch,
  });
  searchInput.setAttribute("placeholder", i18n.t("chat-search-placeholder"));
  let searchTimer: number | null = null;
  searchInput.addEventListener("input", () => {
    state.messageSearch = searchInput.value;
    if (searchTimer !== null) window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => {
      searchTimer = null;
      ctx.rerender();
    }, 150);
  });
  if (!options.embedded) {
    const searchWrap = el("div", { class: "card messages-toolbar" }, [
      el("div", { class: "form-row chat-search-row" }, [
        el("label", { class: "field-label", for: "messages-search" }, [i18n.t("chat-search-label")]),
        searchInput,
      ]),
    ]);
    if (state.messageSearch.length > 0) {
      const clearButton = el(
        "button",
        { type: "button", id: "messages-search-clear", class: "secondary-button", ariaLabel: i18n.t("chat-search-clear") },
        [i18n.t("chat-search-clear")],
      );
      clearButton.addEventListener("click", () => {
        state.messageSearch = "";
        ctx.rerender();
      });
      searchWrap.append(clearButton);
    }
    rootEl.append(searchWrap);
  }

  if (!state.messages) {
    rootEl.append(el("p", { class: "loading", role: "status", id: "messages-loading" }, [i18n.t("loading")]));
  }

  const query = options.embedded ? "" : state.messageSearch.trim().toLowerCase();
  const peers = options.peer
    ? [options.peer]
    : conversationPeers(state).slice().sort((left, right) => {
        const leftLast = messagesForConversation(state, left).at(-1)?.created_ms ?? 0;
        const rightLast = messagesForConversation(state, right).at(-1)?.created_ms ?? 0;
        if (leftLast !== rightLast) return rightLast - leftLast;
        return conversationLabel(state, left).localeCompare(conversationLabel(state, right));
      });
  if (peers.length === 0) {
    rootEl.append(el("p", { class: "empty", id: "messages-empty" }, [i18n.t("messages-empty")]));
    return rootEl;
  }

  if (state.selectedConversation) conversationsListOnly = false;
  const selectedKey = canonicalPeer(state, state.selectedConversation);
  let activePeer = peers.find((peer) => canonicalPeer(state, peer) === selectedKey) ?? "";
  if (!activePeer && !conversationsListOnly && !options.embedded) {
    activePeer = peers[0] ?? "";
    if (activePeer) state.selectedConversation = activePeer;
  }
  if (options.peer) activePeer = options.peer;
  if (conversationsListOnly) activePeer = "";

  const layout = el("div", {
    class: activePeer ? "chat-layout messages-chat with-thread" : "chat-layout messages-chat",
    id: "messages-chat",
  });
  const list = el("div", {
    class: "conversation-list",
    id: "messages-conversation-list",
    role: "list",
    ariaLabel: i18n.t("chat-conversations"),
  });
  for (const peer of peers) {
    const label = conversationLabel(state, peer);
    const safe = peerKey(peer);
    const thread = messagesForConversation(state, peer).slice().sort((a, b) => a.created_ms - b.created_ms);
    const lastMessage = thread.at(-1);
    const preview = lastMessage
      ? lastMessage.body.replace(/\s+/g, " ").trim().slice(0, 72)
      : i18n.t("chat-no-preview");
    const haystack = `${label} ${peer} ${preview} ${thread.map((message) => message.body).join(" ")}`.toLowerCase();
    if (query.length > 0 && !haystack.includes(query)) continue;
    const presenceState = peerPresence(state, peer);
    const presenceLabel =
      presenceState === "online"
        ? i18n.t("chat-contact-online")
        : presenceState === "offline"
          ? i18n.t("chat-contact-offline")
          : i18n.t("chat-contact-unknown");
    const unread = unreadMessages(state, peer).length;
    const selected = Boolean(activePeer) && canonicalPeer(state, peer) === canonicalPeer(state, activePeer);
    const row = el("button", {
      type: "button",
      id: `conversation-${safe}`,
      class: selected ? "conversation-item selected" : "conversation-item",
      data: { peer, focusKey: `conversation-${safe}` },
    });
    if (selected) row.setAttribute("aria-current", "true");
    row.append(
      el("span", { class: "conversation-copy" }, [
        el("strong", { class: "conversation-name" }, [label]),
        el("span", { class: "conversation-preview" }, [preview]),
        el("span", { class: `conversation-presence ${presenceState}` }, [
          el("span", { class: `presence-dot ${presenceState}`, ariaHidden: true }),
          presenceLabel,
        ]),
      ]),
      el("span", { class: "conversation-meta" }, [
        lastMessage ? el("span", { class: "conversation-time" }, [i18n.relativeTime(lastMessage.created_ms, Date.now())]) : "",
        unread > 0 ? el("span", { class: "conversation-unread" }, [String(unread)]) : "",
      ]),
    );
    row.addEventListener("click", () => {
      conversationsListOnly = false;
      selectConversation(state, peer);
      ctx.rerender();
      void flushReadReceipts(ctx, peer).then((changed) => {
        if (changed) ctx.rerender();
        return undefined;
      });
    });
    list.append(el("div", { role: "listitem" }, [row]));
  }
  if (list.childElementCount === 0) {
    list.append(el("p", { class: "empty", id: "messages-search-empty" }, [i18n.t("chat-search-empty")]));
  }
  const threadPane = el("div", { class: "chat-thread-pane", id: "messages-thread-pane" });
  layout.append(list, threadPane);
  rootEl.append(layout);

  for (const peer of activePeer ? [activePeer] : []) {
    const label = conversationLabel(state, peer);
    const safe = peerKey(peer);
    const presenceState = peerPresence(state, peer);
    const presenceLabel =
      presenceState === "online"
        ? i18n.t("chat-contact-online")
        : presenceState === "offline"
          ? i18n.t("chat-contact-offline")
          : i18n.t("chat-contact-unknown");
    const unread = unreadMessages(state, peer).length;
    const thread = messagesForConversation(state, peer).slice().sort((a, b) => a.created_ms - b.created_ms);
    const description =
      unread > 0 ? `${presenceLabel} · ${i18n.t("chat-unread-count", { count: unread })}` : presenceLabel;
    const rows = thread.filter((message) => {
      if (query.length === 0) return true;
      const haystack = `${message.body} ${message.source} ${message.destination} ${contactLabel(state.contacts, message.source)} ${contactLabel(state.contacts, message.destination)}`.toLowerCase();
      return haystack.includes(query);
    });
    const children: Array<Node | string | null | undefined> = [];

    const replyTarget = state.messageReplyToId
      ? visibleMessages(state).find((message) => message.id === state.messageReplyToId)
      : undefined;
    if (replyTarget && conversationPeerFor(state, replyTarget, localIdentity(state)) === peer) {
      const excerpt = (state.messageReplies[replyTarget.id] ?? replyTarget.body)
        .replace(/^>\s?.*$/gm, "")
        .trim()
        .slice(0, 140);
      const cancelReply = el(
        "button",
        { type: "button", class: "secondary-button", ariaLabel: i18n.t("chat-reply-cancel") },
        [i18n.t("chat-reply-cancel")],
      );
      cancelReply.addEventListener("click", () => {
        state.messageReplyToId = "";
        ctx.rerender();
      });
      children.push(
        el("div", { class: "chat-reply-banner", id: `messages-reply-banner-${safe}` }, [
          el("span", {}, [i18n.t("chat-replying-to", { text: excerpt || i18n.t("chat-message-fallback") })]),
          cancelReply,
        ]),
      );
    }

    const chatLog = el("div", {
      class: "chat-log",
      id: `chat-log-${safe}`,
      role: "log",
      ariaLive: "polite",
      ariaLabel: i18n.t("chat-log-label"),
      data: { scrollKey: `chat-log:${peer}` },
    });
    if (rows.length === 0) {
      chatLog.append(
        el("p", { class: "empty", id: `chat-empty-${safe}` }, [
          query.length > 0 ? i18n.t("chat-search-empty") : i18n.t("messages-empty"),
        ]),
      );
    } else {
      let currentDay = "";
      let previousKey = "";
      let previousCreated = 0;
      for (const message of rows) {
        const day = i18n.dateOnly(message.created_ms);
        if (day !== currentDay) {
          currentDay = day;
          previousKey = "";
          chatLog.append(
            el("div", { class: "chat-date-separator", role: "separator", ariaLabel: day }, [day]),
          );
        }
        const senderKey = `${message.direction}:${message.direction === "outbound" ? message.destination : message.source}`;
        const grouped = senderKey === previousKey && message.created_ms - previousCreated <= 300_000;
        const messageEl = renderMessage(ctx, message);
        if (grouped) messageEl.classList.add("chat-grouped");
        previousKey = senderKey;
        previousCreated = message.created_ms;
        chatLog.append(messageEl);
      }
    }
    children.push(chatLog);

    const bodyId = `messages-body-${safe}`;
    const expiryId = `messages-expiry-${safe}`;
    const typing = el("p", { class: "chat-typing", id: `chat-typing-${safe}`, ariaLive: "polite" }, [""]);
    const body = el("textarea", {
      id: bodyId,
      name: "body",
      ariaLabel: i18n.t("messages-body-label"),
    });
    body.rows = 2;
    body.value = state.conversationDrafts[peer] ?? "";
    const byteCount = el("p", { class: "chat-byte-count", id: `messages-byte-count-${safe}` }, [
      i18n.t("chat-byte-count", {
        used: utf8Bytes(body.value),
        max: MAX_MESSAGE_BODY_BYTES,
      }),
    ]);
    const expiry = el("input", {
      id: expiryId,
      name: "expires_in_secs",
      type: "number",
      ariaLabel: i18n.t("messages-expiry-label"),
      value: state.messageDraftExpiry,
    });
    expiry.min = "0";
    expiry.addEventListener("input", () => {
      state.messageDraftExpiry = expiry.value;
    });
    const contactOptions = el("datalist", { id: `messages-contact-options-${safe}` });
    contactOptions.append(el("option", { value: peer }, [label]));
    const fileInput = el("input", {
      id: `chat-file-input-${safe}`,
      type: "file",
      ariaLabel: i18n.t("chat-file-pick"),
      class: "visually-hidden",
    });
    fileInput.multiple = true;
    fileInput.addEventListener("change", () => {
      if (fileInput.files) void ingestFiles(ctx, fileInput.files, peer);
    });
    const filePick = el(
      "button",
      { type: "button", id: `chat-file-pick-${safe}`, class: "secondary-button", ariaLabel: i18n.t("chat-file-pick") },
      [i18n.t("chat-file-pick")],
    );
    filePick.addEventListener("click", () => {
      fileInput.click();
    });
    const dropzone = el("div", {
      id: `chat-dropzone-${safe}`,
      class: "chat-dropzone",
      role: "group",
      tabIndex: 0,
      ariaLabel: i18n.t("chat-dropzone"),
    }, [
      el("span", { class: "chat-dropzone-icon", ariaHidden: true }, ["⬆"]),
      el("span", {}, [i18n.t("chat-dropzone")]),
    ]);
    dropzone.addEventListener("click", () => {
      fileInput.click();
    });
    dropzone.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        fileInput.click();
      }
    });
    dropzone.addEventListener("dragover", (event) => {
      event.preventDefault();
      dropzone.classList.add("dragging");
    });
    dropzone.addEventListener("dragleave", () => {
      dropzone.classList.remove("dragging");
    });
    dropzone.addEventListener("drop", (event) => {
      event.preventDefault();
      dropzone.classList.remove("dragging");
      const files = event.dataTransfer?.files;
      if (files && files.length > 0) void ingestFiles(ctx, files, peer);
    });

    const readyAttachmentsForPeer = (): ChatAttachment[] =>
      state.attachments.filter(
        (item) => item.peer === peer && (item.state === "ready" || item.state === "queued"),
      );
    const send = el(
      "button",
      {
        type: "button",
        id: `messages-send-${safe}`,
        ariaLabel: i18n.t("messages-send"),
        data: { helpAnchor: "control-message-send" },
      },
      [i18n.t("messages-send")],
    );
    const updateComposerState = (): void => {
      const used = utf8Bytes(body.value);
      byteCount.textContent = i18n.t("chat-byte-count", { used, max: MAX_MESSAGE_BODY_BYTES });
      typing.textContent =
        body.value.trim().length > 0
          ? i18n.t("chat-typing-self", { destination: label })
          : "";
      send.disabled =
        state.messageComposerBusy ||
        used > MAX_MESSAGE_BODY_BYTES ||
        (body.value.trim().length === 0 && readyAttachmentsForPeer().length === 0);
    };
    body.addEventListener("input", () => {
      state.conversationDrafts[peer] = body.value;
      state.messageComposerCaretStart = body.selectionStart;
      state.messageComposerCaretEnd = body.selectionEnd;
      updateComposerState();
    });
    body.addEventListener("keyup", () => {
      state.messageComposerCaretStart = body.selectionStart;
      state.messageComposerCaretEnd = body.selectionEnd;
    });
    body.addEventListener("click", () => {
      state.messageComposerCaretStart = body.selectionStart;
      state.messageComposerCaretEnd = body.selectionEnd;
    });

    const sendCurrentMessage = (): void => {
      if (send.disabled) return;
      void (async () => {
        state.messageComposerBusy = true;
        send.disabled = true;
        try {
          const target = peer;
          const readyAttachments = readyAttachmentsForPeer();
          if (body.value.trim().length === 0 && readyAttachments.length === 0) {
            throw new Error(i18n.t("messages-required"));
          }
          if (utf8Bytes(body.value) > MAX_MESSAGE_BODY_BYTES) {
            throw new Error(i18n.t("messages-too-long"));
          }
          const recipient = state.contacts.find((contact) => contact.peer === target);
          if (recipient?.blocked) {
            throw new Error(i18n.t("contact-blocked-send"));
          }
          const recipientContact = state.contacts.find((contact) => contact.peer === target);
          const endpoint = /^[0-9a-f]{32}$/.test(target)
            ? target
            : (recipientContact?.endpoint ?? "");
          const messageDestination = endpoint.length > 0 ? endpoint : target;
          if (readyAttachments.length > 0 && endpoint.length === 0) {
            throw new Error(i18n.t("chat-file-endpoint-missing"));
          }
          await Promise.all(
            readyAttachments.map(async (attachment) => {
              attachment.state = "sending";
              attachment.progress = 0;
              attachment.error = "";
              if (attachment.contentHex.length === 0 && attachment.persisted) {
                attachment.contentHex = await readAttachmentContent(client, attachment.id);
              }
            }),
          );
          if (readyAttachments.length > 0) ctx.rerender();
          await Promise.all(
            readyAttachments.map(async (attachment) => {
              if (attachment.resourceId.length > 0 && attachment.shareLink.length > 0) return;
              try {
                const transfer = await client.startResourceTransfer(endpoint, attachment.contentHex);
                attachment.resourceId = transfer.resource_id;
                attachment.shareLink = `p2p://file/${transfer.resource_id}?name=${encodeURIComponent(attachment.name)}&mime=${encodeURIComponent(attachment.mime)}`;
                attachment.progress = 0;
              } catch (error) {
                attachment.state = "error";
                attachment.progress = 0;
                attachment.error = friendlyErrorMessage(
                  error instanceof Error ? error.message : String(error),
                  i18n,
                );
              }
            }),
          );
          const failedAttachments = readyAttachments.filter((attachment) => attachment.state === "error");
          if (failedAttachments.length > 0) {
            for (const attachment of readyAttachments) {
              if (attachment.state === "sending") attachment.state = "ready";
            }
            throw new Error(failedAttachments[0]?.error || i18n.t("chat-upload-failed"));
          }
          const expires = Number.parseInt(state.messageDraftExpiry || "0", 10);
          const replying = state.messageReplyToId;
          let replyExcerpt = "";
          if (replying.length > 0) {
            const targetMessage = visibleMessages(state).find((message) => message.id === replying);
            replyExcerpt =
              state.messageReplies[replying] ??
              (targetMessage?.body ?? "").replace(/^>\s?.*$/gm, "").trim().slice(0, 140);
          }
          const lines: string[] = [];
          if (replyExcerpt.length > 0) lines.push(`> ${replyExcerpt.replace(/\n/g, "\n> ")}`, "");
          if (body.value.trim().length > 0) lines.push(body.value);
          for (const attachment of readyAttachments) {
            lines.push(attachment.shareLink);
          }
          const outgoing = lines.join("\n");
          let response: SendMessageResponse;
          try {
            response = await client.sendMessage(
              messageDestination,
              outgoing,
              Number.isFinite(expires) && expires > 0 ? expires : 0,
            );
          } catch (error) {
            for (const attachment of readyAttachments) {
              if (attachment.state === "sending") attachment.state = "ready";
            }
            throw error;
          }
          if (replyExcerpt.length > 0) state.messageReplies[response.message_id] = replyExcerpt;
          await Promise.all(
            readyAttachments.map(async (attachment) => {
              attachment.state = "sent";
              attachment.shareLink = `p2p://file/${attachment.resourceId}?name=${encodeURIComponent(attachment.name)}&mime=${encodeURIComponent(attachment.mime)}`;
              attachment.messageId = response.message_id;
              await markAttachmentSent(
                client,
                attachment.id,
                response.message_id,
                attachment.shareLink,
              );
            }),
          );
          state.conversationDrafts[peer] = "";
          state.messageDraftBody = "";
          state.messageReplyToId = "";
          state.notice = i18n.t("messages-sent", { id: response.message_id });
          state.error = "";
          await loadState(client, state);
          if (
            state.messages &&
            !state.messages.messages.some((message) => message.id === response.message_id)
          ) {
            state.messages.messages.push({
              id: response.message_id,
              direction: "outbound",
              source: response.local_id || state.messages.local_id,
              destination: messageDestination,
              body: outgoing,
              envelope: response.envelope,
              status: response.status,
              fragments: response.fragments,
              created_ms: Date.now(),
              expires_ms: response.expires_at_ms,
            });
          }
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          state.error = message.startsWith("validation-") ? i18n.t(message) : friendlyErrorMessage(message, i18n);
        }
        state.messageComposerBusy = false;
        ctx.rerender();
      })();
    };
    send.addEventListener("click", () => {
      sendCurrentMessage();
    });
    body.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
      event.preventDefault();
      sendCurrentMessage();
    });
    updateComposerState();

    const trayForPeer = state.attachments.filter(
      (attachment) =>
        attachment.peer === peer &&
        attachment.direction === "outbound" &&
        attachment.state !== "sent" &&
        attachment.state !== "deleted" &&
        attachment.state !== "received",
    );
    const composerChildren: Array<Node | string | null | undefined> = [
      contactOptions,
      typing,
      el("div", { class: "form-row chat-composer-body" }, [
        el("label", { class: "field-label visually-hidden", for: bodyId }, [i18n.t("messages-body-label")]),
        body,
      ]),
      fileInput,
      dropzone,
    ];
    if (trayForPeer.length > 0) {
      const tray = el("div", { class: "chat-attachment-tray", id: `chat-attachment-tray-${safe}` });
      for (const attachment of trayForPeer) tray.append(attachmentCard(ctx, attachment, true));
      composerChildren.push(tray);
    }
    const advanced = el("details", { class: "chat-advanced", id: `chat-advanced-${safe}` }, [
      el("summary", {}, [i18n.t("chat-advanced")]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: expiryId }, [i18n.t("messages-expiry-label")]),
        expiry,
      ]),
    ]);
    composerChildren.push(
      el("div", { class: "chat-composer-toolbar" }, [
        filePick,
        advanced,
        el("div", { class: "chat-composer-meta" }, [
          byteCount,
          el("p", { class: "explainer" }, [i18n.t("chat-enter-hint")]),
        ]),
        el("div", { class: "action-row" }, [
          send,
          el("a", {
            class: "help-link",
            href: "#/docs/control-message-send",
            ariaLabel: i18n.t("help-link-aria", { control: i18n.t("messages-send") }),
            data: { helpAnchor: "control-message-send", helpControl: "messages-send" },
          }, ["?"]),
        ]),
      ]),
    );
    children.push(
      el("div", { class: "chat-composer" }, [
        el("h3", { class: "visually-hidden" }, [i18n.t("chat-composer-title")]),
        ...composerChildren,
      ]),
    );

    const deleteThread = el(
      "button",
      {
        type: "button",
        class: "secondary-button chat-delete-thread",
        id: `chat-delete-thread-${safe}`,
      },
      [i18n.t("chat-delete-thread")],
    );
    deleteThread.addEventListener("click", () => {
      if (!window.confirm(i18n.t("chat-delete-thread-confirm"))) return;
      void (async () => {
        try {
          const ids = messagesForConversation(state, peer).map((message) => message.id);
          await deleteConversation(client, peer, ids);
          delete state.conversationDrafts[peer];
          delete state.chatLastRead[peer];
          saveChatLastRead(state.chatLastRead);
          for (const id of ids) delete state.chatMessageConversations[id];
          saveStringMap("quantlinks.ui.chat.message-conversations.v1", state.chatMessageConversations);
          state.selectedConversation = "";
          conversationsListOnly = false;
          await loadState(client, state);
        } catch (error) {
          state.error = friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n);
        }
        ctx.rerender();
      })();
    });
    const back = el(
      "button",
      { type: "button", id: "messages-back", class: "secondary-button messages-back" },
      [i18n.t("chat-back-conversations")],
    );
    back.addEventListener("click", () => {
      conversationsListOnly = true;
      state.selectedConversation = "";
      ctx.rerender();
    });
    const sectionEl = el("div", {
      class: "chat-thread",
      id: `section-messages-contact-${safe}`,
      data: { contactPeer: peer },
    });
    sectionEl.append(
      el("header", { class: "chat-thread-header" }, [
        back,
        el("div", { class: "chat-thread-heading" }, [
          el("h2", { class: "chat-thread-title", id: `messages-thread-title-${safe}` }, [label]),
          el("p", { class: "chat-thread-subtitle" }, [description]),
        ]),
        deleteThread,
      ]),
    );
    for (const child of children) {
      if (child === null || child === undefined) continue;
      sectionEl.append(child);
    }
    threadPane.append(sectionEl);
  }
  if (!activePeer) {
    threadPane.append(el("p", { class: "empty", id: "messages-select-conversation" }, [i18n.t("chat-select-conversation")]));
  }
  return rootEl;
}

export function conversationUnreadCount(state: AppState, peer: string): number {
  return unreadMessages(state, peer).length;
}

export function conversationPreview(state: AppState, peer: string): string {
  const thread = messagesForConversation(state, peer).slice().sort((a, b) => a.created_ms - b.created_ms);
  const lastMessage = thread.at(-1);
  if (!lastMessage) return "";
  return lastMessage.body.replace(/\s+/g, " ").trim().slice(0, 96);
}

export function conversationLastActivityMs(state: AppState, peer: string): number {
  return messagesForConversation(state, peer).at(-1)?.created_ms ?? 0;
}

export function conversationPresence(state: AppState, peer: string): "online" | "offline" | "unknown" {
  return peerPresence(state, peer);
}

export function canPeersChat(state: AppState, peer: string): boolean {
  return conversationPeers(state).includes(peer);
}

export function chatUnreadCount(state: AppState): number {
  return conversationPeers(state).reduce((sum, peer) => sum + unreadMessages(state, peer).length, 0);
}

export async function flushReadReceipts(
  ctx: ViewContext,
  peer = ctx.state.selectedConversation,
): Promise<boolean> {
  const ids = acknowledgeOpenConversation(ctx.state, peer);
  if (ids.length === 0) return false;
  try {
    await ctx.client.markMessagesRead(ids);
    ctx.state.messages = await ctx.client.listMessages();
    return true;
  } catch {
    ctx.state.chatMarkedIds = ctx.state.chatMarkedIds.filter((id) => !ids.includes(id));
    return false;
  }
}
