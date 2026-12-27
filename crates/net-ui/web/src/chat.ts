// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { MessageRecord, SendMessageResponse } from "./api";
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import { pageSection } from "./layout";
import type { I18n } from "./i18n";
import type { AppState, ChatAttachment, ResourcePreview } from "./state";
import { latestPaths, loadState, saveChatLastRead } from "./state";
import { contactLabel, shortPeerIdentifier } from "./workspace";
import type { ViewContext } from "./views";

const MAX_INLINE_PREVIEW_BYTES = 512 * 1024;
const MAX_ATTACHMENT_BYTES = 4 * 1024 * 1024;
const MAX_ATTACHMENTS = 8;
const MAX_MESSAGE_BODY_BYTES = 64 * 1024;
const DRAFT_ALL_KEY = "*";

function contactPresence(
  state: AppState,
  contact: { peer: string; blocked: boolean },
): "online" | "offline" | "unknown" {
  if (contact.blocked) return "offline";
  if ((state.status?.active_peers ?? 0) === 0) return "offline";
  const paths = latestPaths(state);
  if (paths.length === 0) return "unknown";
  const endpoint = (state.contactEndpoints[contact.peer] ?? "").toLowerCase();
  const peer = contact.peer.toLowerCase();
  const online = paths.some((path) => {
    const pathPeer = path.peerId.toLowerCase();
    return pathPeer === peer || (endpoint.length > 0 && pathPeer === endpoint);
  });
  return online ? "online" : "unknown";
}

function isRecordValue(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function bindTextDraft(
  input: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement,
  value: string,
  write: (next: string) => void,
): void {
  input.value = value;
  const eventName = input instanceof HTMLSelectElement ? "change" : "input";
  input.addEventListener(eventName, () => {
    write(input.value);
  });
}

function utf8Bytes(value: string): number {
  return new TextEncoder().encode(value).length;
}

function localIdentity(state: AppState): string {
  return state.messages?.local_id || state.status?.local_endpoint_hex || "";
}

function conversationPeerFor(message: MessageRecord, localId: string): string {
  if (message.direction === "outbound") return message.destination;
  if (message.direction === "inbound") return message.source;
  if (message.source && message.source !== localId) return message.source;
  return message.destination;
}

function conversationLabel(state: AppState, peer: string): string {
  return contactLabel(state.contacts, peer) || shortPeerIdentifier(peer) || peer;
}

function peerPresence(state: AppState, peer: string): "online" | "offline" | "unknown" {
  const contact = state.contacts.find((item) => item.peer === peer);
  if (contact) return contactPresence(state, contact);
  return contactPresence(state, { peer, blocked: false });
}

function visibleMessages(state: AppState): MessageRecord[] {
  const blockedPeers = new Set(
    state.contacts.filter((contact) => contact.blocked).map((contact) => contact.peer),
  );
  return (state.messages?.messages ?? []).filter(
    (message) => !blockedPeers.has(message.source) && !blockedPeers.has(message.destination),
  );
}

function conversationPeers(state: AppState): string[] {
  const localId = localIdentity(state);
  const peers = new Set<string>();
  for (const contact of state.contacts) {
    if (!contact.blocked) peers.add(contact.peer);
  }
  for (const message of visibleMessages(state)) {
    const peer = conversationPeerFor(message, localId);
    if (peer && peer !== localId) peers.add(peer);
  }
  return Array.from(peers);
}

function messagesForConversation(state: AppState, peer: string): MessageRecord[] {
  const localId = localIdentity(state);
  return visibleMessages(state).filter((message) => {
    if (!peer) return true;
    return conversationPeerFor(message, localId) === peer;
  });
}

function unreadMessages(state: AppState, peer: string): MessageRecord[] {
  const lastRead = state.chatLastRead[peer] ?? 0;
  return messagesForConversation(state, peer).filter(
    (message) => message.direction === "inbound" && message.created_ms > lastRead,
  );
}

function persistConversationDraft(state: AppState): void {
  const key = state.selectedConversation || DRAFT_ALL_KEY;
  state.conversationDrafts[key] = state.messageDraftBody;
}

export function selectConversation(state: AppState, peer: string): void {
  persistConversationDraft(state);
  state.selectedConversation = peer;
  if (peer) state.messageDraftDestination = peer;
  state.messageDraftBody = state.conversationDrafts[peer || DRAFT_ALL_KEY] ?? "";
  state.messageReplyToId = "";
  state.chatStickToBottom = true;
}

export function acknowledgeOpenConversation(state: AppState): string[] {
  const peer = state.selectedConversation;
  if (!peer) return [];
  const unread = unreadMessages(state, peer);
  if (unread.length === 0) return [];
  const latest = unread.reduce((max, message) => Math.max(max, message.created_ms), state.chatLastRead[peer] ?? 0);
  state.chatLastRead[peer] = latest;
  saveChatLastRead(state.chatLastRead);
  const ids = unread.map((message) => message.id).filter((id) => !state.chatMarkedIds.includes(id));
  state.chatMarkedIds = [...state.chatMarkedIds, ...ids];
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
    } else if (attachment.state === "ready") {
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
      state.attachments = state.attachments.filter((item) => item.id !== attachment.id);
      ctx.rerender();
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

function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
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

function renderFileLink(
  ctx: ViewContext,
  meta: { id: string; name: string; mime: string },
): HTMLElement {
  const { i18n, state } = ctx;
  const preview = state.resourcePreviews[meta.id] ?? ensureResourcePreview(ctx, meta);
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
      delete state.resourcePreviews[meta.id];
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

async function processFile(ctx: ViewContext, file: File): Promise<void> {
  const { i18n, state } = ctx;
  if (state.attachments.length >= MAX_ATTACHMENTS) {
    ctx.setError(i18n.t("chat-attachment-limit"));
    ctx.rerender();
    return;
  }
  const attachment: ChatAttachment = {
    id: `att-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`,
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
  };
  state.attachments.push(attachment);
  if (file.size > MAX_ATTACHMENT_BYTES) {
    attachment.state = "error";
    attachment.error = i18n.t("chat-file-too-large", { max: i18n.bytes(MAX_ATTACHMENT_BYTES) });
    ctx.rerender();
    return;
  }
  ctx.rerender();
  try {
    const setProgress = (percent: number): void => {
      attachment.progress = percent;
      const progress = document.getElementById(`chat-progress-${attachment.id}`);
      if (progress instanceof HTMLProgressElement) progress.value = percent;
      const label = document.getElementById(`chat-progress-label-${attachment.id}`);
      if (label) {
        label.textContent = i18n.t("chat-uploading", {
          progress: i18n.richNumber(Math.round(percent)),
        });
      }
    };
    const bytes = await readFileBytesWithProgress(file, setProgress);
    attachment.contentHex = bytesToHex(bytes);
    const kind = fileKind(attachment.mime, attachment.name);
    if (file.size <= MAX_INLINE_PREVIEW_BYTES && kind === "image") {
      attachment.previewUrl = `data:${attachment.mime};base64,${bytesToBase64(bytes)}`;
    } else if (file.size <= MAX_INLINE_PREVIEW_BYTES && kind === "text") {
      attachment.textPreview = new TextDecoder()
        .decode(bytes.slice(0, 4096))
        .slice(0, 4096);
    }
    attachment.progress = 100;
    attachment.state = "ready";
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

async function ingestFiles(ctx: ViewContext, files: FileList | File[]): Promise<void> {
  const incoming = Array.from(files);
  if (incoming.length === 0) return;
  await Promise.allSettled(incoming.map((file) => processFile(ctx, file)));
}

function renderMessage(
  ctx: ViewContext,
  message: MessageRecord,
): HTMLElement {
  const { i18n, state } = ctx;
  const outbound = message.direction === "outbound";
  const peerId = outbound ? message.destination : message.source || message.destination;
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
  const shareRegex = /p2p:\/\/(?:file\/[A-Za-z0-9._-]+(?:\?[^\s]*)?|share\/[A-Za-z0-9._-]+)/g;
  let cursor = 0;
  let match = shareRegex.exec(text);
  while (match !== null) {
    const before = text.slice(cursor, match.index);
    if (before.length > 0) bodyParagraph.append(document.createTextNode(before));
    const fileMeta = parseFileLink(match[0]);
    if (fileMeta) {
      bodyParagraph.append(renderFileLink(ctx, fileMeta));
    } else {
      bodyParagraph.append(el("code", { class: "chat-inline-link" }, [match[0]]));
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
  article.append(footer);
  return article;
}

export function renderChat(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const cardEl = el("div", { class: "chat-stack", id: "chat-card" });
  const inboxChildren: Array<Node | string | null | undefined> = [];
  const messages = state.messages;
  if (!messages) {
    inboxChildren.push(el("p", { class: "loading", role: "status" }, [i18n.t("loading")]));
  }
  const typing = el("p", { class: "chat-typing", id: "chat-typing", ariaLive: "polite" }, [""]);
  inboxChildren.push(typing);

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
  const searchWrap = el("div", { class: "form-row chat-search-row" }, [
    el("label", { class: "field-label", for: "messages-search" }, [i18n.t("chat-search-label")]),
    searchInput,
  ]);
  if (state.messageSearch.length > 0) {
    const clear = el(
      "button",
      { type: "button", id: "messages-search-clear", class: "secondary-button", ariaLabel: i18n.t("chat-search-clear") },
      [i18n.t("chat-search-clear")],
    );
    clear.addEventListener("click", () => {
      state.messageSearch = "";
      ctx.rerender();
    });
    searchWrap.append(clear);
  }
  inboxChildren.push(searchWrap);

  const query = state.messageSearch.trim().toLowerCase();
  const threadMessages = messagesForConversation(state, state.selectedConversation);
  const rows = threadMessages
    .filter((message) => {
      if (query.length === 0) return true;
      const haystack = `${message.body} ${message.source} ${message.destination} ${contactLabel(state.contacts, message.source)} ${contactLabel(state.contacts, message.destination)}`.toLowerCase();
      return haystack.includes(query);
    })
    .slice()
    .sort((left, right) => left.created_ms - right.created_ms);

  const chatLayout = el("div", { class: "chat-layout" });
  const conversationList = el("div", {
    class: "conversation-list",
    id: "chat-conversations",
    role: "group",
    ariaLabel: i18n.t("chat-conversations"),
  });
  const allUnread = conversationPeers(state).reduce(
    (sum, peer) => sum + unreadMessages(state, peer).length,
    0,
  );
  const allButton = el(
    "button",
    {
      type: "button",
      class: state.selectedConversation === "" ? "conversation-item selected" : "conversation-item",
      id: "conversation-all",
    },
    [
      el("span", { class: "conversation-name" }, [i18n.t("chat-conversations-all")]),
      allUnread > 0
        ? el("span", { class: "conversation-unread", ariaLabel: i18n.t("chat-unread-count", { count: allUnread }) }, [
            String(allUnread),
          ])
        : null,
    ],
  );
  allButton.addEventListener("click", () => {
    selectConversation(state, "");
    ctx.rerender();
  });
  conversationList.append(allButton);

  const peers = conversationPeers(state).slice().sort((left, right) => {
    const leftLast = messagesForConversation(state, left).at(-1)?.created_ms ?? 0;
    const rightLast = messagesForConversation(state, right).at(-1)?.created_ms ?? 0;
    if (leftLast !== rightLast) return rightLast - leftLast;
    return conversationLabel(state, left).localeCompare(conversationLabel(state, right));
  });
  for (const peer of peers) {
    const label = conversationLabel(state, peer);
    const presenceState = peerPresence(state, peer);
    const presenceLabel =
      presenceState === "online"
        ? i18n.t("chat-contact-online")
        : presenceState === "offline"
          ? i18n.t("chat-contact-offline")
          : i18n.t("chat-contact-unknown");
    const thread = messagesForConversation(state, peer);
    const last = thread.at(-1);
    const unread = unreadMessages(state, peer).length;
    const button = el(
      "button",
      {
        type: "button",
        class: state.selectedConversation === peer ? "conversation-item selected" : "conversation-item",
        id: `conversation-${peer}`,
        data: { conversationPeer: peer, presence: presenceState },
      },
      [
        el("span", {
          class: presenceState === "online" ? "presence-dot online" : "presence-dot",
          ariaHidden: true,
        }),
        el("span", { class: "conversation-copy" }, [
          el("span", { class: "conversation-name" }, [label]),
          el("span", { class: "conversation-preview" }, [
            last ? last.body.replace(/\s+/g, " ").trim().slice(0, 72) : i18n.t("chat-no-preview"),
          ]),
          last
            ? el("span", { class: "conversation-time" }, [i18n.dateTime(last.created_ms)])
            : null,
        ]),
        unread > 0
          ? el("span", { class: "conversation-unread", ariaLabel: i18n.t("chat-unread-count", { count: unread }) }, [
              String(unread),
            ])
          : null,
        el("span", { class: "visually-hidden" }, [` — ${presenceLabel}`]),
      ],
    );
    button.addEventListener("click", () => {
      selectConversation(state, peer);
      ctx.rerender();
    });
    conversationList.append(button);
  }
  if (peers.length === 0) {
    conversationList.append(
      el("p", { class: "conversation-empty explainer" }, [i18n.t("dashboard-reachability-no-contacts")]),
    );
  }
  chatLayout.append(conversationList);

  const threadPane = el("div", { class: "chat-thread" });
  const threadTitle = state.selectedConversation
    ? conversationLabel(state, state.selectedConversation)
    : i18n.t("chat-conversations-all");
  threadPane.append(el("h3", { class: "chat-thread-title", id: "chat-thread-title" }, [threadTitle]));
  const chatLog = el("div", {
    class: "chat-log",
    id: "chat-log",
    role: "log",
    ariaLive: "polite",
    ariaLabel: i18n.t("chat-log-label"),
    data: { scrollKey: "chat-log" },
  });
  if (rows.length === 0) {
    chatLog.append(
      el("p", { class: "empty", id: "chat-empty" }, [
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
  threadPane.append(chatLog);
  chatLayout.append(threadPane);

  const details = el("aside", {
    class: "chat-details",
    id: "chat-details",
    ariaLabel: i18n.t("chat-details"),
  });
  const detailsBody = el("div", { class: "chat-details-body" });
  if (state.selectedConversation) {
    const peer = state.selectedConversation;
    const contact = state.contacts.find((item) => item.peer === peer);
    detailsBody.append(
      el("p", {}, [`${i18n.t("chat-peer-name")}: ${conversationLabel(state, peer)}`]),
      el("p", { class: "chat-peer-id" }, [`${i18n.t("chat-peer-id")}: ${shortPeerIdentifier(peer)}`]),
      el("p", {}, [
        contact?.verified ? i18n.t("chat-peer-verified") : i18n.t("chat-peer-unverified"),
      ]),
      el("p", {}, [
        peerPresence(state, peer) === "unknown"
          ? i18n.t("chat-contact-unknown")
          : `${i18n.t("chat-contact-presence")}: ${
              peerPresence(state, peer) === "online"
                ? i18n.t("chat-contact-online")
                : i18n.t("chat-contact-offline")
            }`,
      ]),
    );
    const openContact = el(
      "a",
      { class: "inline-link", href: "#/peers-requests", ariaLabel: i18n.t("chat-open-contact") },
      [i18n.t("chat-open-contact")],
    );
    detailsBody.append(openContact);
  } else {
    detailsBody.append(el("p", { class: "explainer" }, [i18n.t("chat-details-all")]));
  }
  details.append(detailsBody);
  inboxChildren.push(chatLayout);

  const shared = el("section", { class: "chat-shared-files" }, [
    el("h3", {}, [i18n.t("chat-shared-files-title")]),
  ]);
  const list = el("div", { class: "chat-shared-list" });
  if (state.sharedFiles.length === 0) {
    shared.append(el("p", { class: "empty" }, [i18n.t("chat-shared-files-empty")]));
  } else {
    for (const attachment of state.sharedFiles) {
      list.append(attachmentCard(ctx, attachment, false));
    }
    shared.append(list);
  }

  const destinationId = "messages-destination";
  const bodyId = "messages-body";
  const expiryId = "messages-expiry";
  const destination = el("input", {
    id: destinationId,
    name: "destination",
    type: "text",
    ariaLabel: i18n.t("messages-destination-label"),
    value: state.selectedConversation || state.messageDraftDestination,
    readOnly: state.selectedConversation.length > 0,
  });
  if (state.selectedConversation) {
    state.messageDraftDestination = state.selectedConversation;
  }
  destination.setAttribute("list", "messages-contact-options");
  destination.addEventListener("input", () => {
    if (state.selectedConversation) return;
    state.messageDraftDestination = destination.value;
  });
  const body = el("textarea", {
    id: bodyId,
    name: "body",
    ariaLabel: i18n.t("messages-body-label"),
  });
  body.rows = 3;
  body.value = state.messageDraftBody;
  const byteCount = el("p", { class: "chat-byte-count", id: "messages-byte-count" }, [
    i18n.t("chat-byte-count", {
      used: utf8Bytes(state.messageDraftBody),
      max: MAX_MESSAGE_BODY_BYTES,
    }),
  ]);
  const updateComposerState = (): void => {
    const used = utf8Bytes(state.messageDraftBody);
    byteCount.textContent = i18n.t("chat-byte-count", { used, max: MAX_MESSAGE_BODY_BYTES });
    typing.textContent =
      body.value.trim().length > 0
        ? i18n.t("chat-typing-self", {
            destination: destination.value.trim() || i18n.t("chat-your-peer"),
          })
        : "";
    const readyAttachments = state.attachments.some((item) => item.state === "ready");
    send.disabled =
      state.messageComposerBusy ||
      used > MAX_MESSAGE_BODY_BYTES ||
      state.messageDraftDestination.trim().length === 0 ||
      (state.messageDraftBody.trim().length === 0 && !readyAttachments);
  };
  body.addEventListener("input", () => {
    state.messageDraftBody = body.value;
    persistConversationDraft(state);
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
  const contactOptions = el("datalist", { id: "messages-contact-options" });
  for (const contact of state.contacts) {
    if (contact.blocked) continue;
    contactOptions.append(
      el("option", { value: contact.peer }, [contactLabel(state.contacts, contact.peer)]),
    );
  }

  const composerChildren: Array<Node | string | null | undefined> = [
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: destinationId }, [i18n.t("messages-destination-label")]),
      destination,
    ]),
  ];

  const allMessages = visibleMessages(state);
  if (state.messageReplyToId.length > 0) {
    const target = allMessages.find((message) => message.id === state.messageReplyToId);
    const excerpt = target
      ? target.body.replace(/^>\s?.*$/gm, "").trim().slice(0, 140)
      : state.messageReplies[state.messageReplyToId] ?? "";
    const cancel = el(
      "button",
      { type: "button", id: "messages-reply-cancel", class: "secondary-button", ariaLabel: i18n.t("chat-reply-cancel") },
      [i18n.t("chat-reply-cancel")],
    );
    cancel.addEventListener("click", () => {
      state.messageReplyToId = "";
      ctx.rerender();
    });
    composerChildren.push(
      el("div", { class: "chat-reply-banner", id: "messages-reply-banner" }, [
        el("span", {}, [i18n.t("chat-replying-to", { text: excerpt || i18n.t("chat-message-fallback") })]),
        cancel,
      ]),
    );
  }

  composerChildren.push(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: bodyId }, [i18n.t("messages-body-label")]),
      body,
    ]),
    byteCount,
    el("p", { class: "explainer", id: "chat-enter-hint" }, [i18n.t("chat-enter-hint")]),
  );

  const fileInput = el("input", {
    id: "chat-file-input",
    type: "file",
    ariaLabel: i18n.t("chat-file-pick"),
    class: "visually-hidden",
  });
  fileInput.multiple = true;
  fileInput.addEventListener("change", () => {
    if (fileInput.files) void ingestFiles(ctx, fileInput.files);
  });
  const filePick = el(
    "button",
    { type: "button", id: "chat-file-pick", class: "secondary-button", ariaLabel: i18n.t("chat-file-pick") },
    [i18n.t("chat-file-pick")],
  );
  filePick.addEventListener("click", () => {
    fileInput.click();
  });
  const dropzone = el("div", {
    id: "chat-dropzone",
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
    if (files && files.length > 0) void ingestFiles(ctx, files);
  });
  composerChildren.push(fileInput, el("div", { class: "chat-attach-row" }, [filePick, dropzone]));

  if (state.attachments.length > 0) {
    const tray = el("div", { class: "chat-attachment-tray", id: "chat-attachment-tray" });
    for (const attachment of state.attachments) {
      tray.append(attachmentCard(ctx, attachment, true));
    }
    composerChildren.push(tray);
  }

  const advanced = el("details", { class: "chat-advanced", id: "chat-advanced" });
  advanced.append(
    el("summary", {}, [i18n.t("chat-advanced")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: expiryId }, [i18n.t("messages-expiry-label")]),
      expiry,
    ]),
  );
  composerChildren.push(advanced);

  const send = el(
    "button",
    {
      type: "button",
      id: "messages-send",
      ariaLabel: i18n.t("messages-send"),
      data: { helpAnchor: "control-message-send" },
    },
    [i18n.t("messages-send")],
  );

  const sendCurrentMessage = (): void => {
    if (send.disabled) return;
    void (async () => {
      state.messageComposerBusy = true;
      send.disabled = true;
      try {
        const target = state.messageDraftDestination.trim();
        const readyAttachments = state.attachments.filter((item) => item.state === "ready");
        if (!target || (state.messageDraftBody.trim().length === 0 && readyAttachments.length === 0)) {
          throw new Error(i18n.t("messages-required"));
        }
        if (utf8Bytes(state.messageDraftBody) > MAX_MESSAGE_BODY_BYTES) {
          throw new Error(i18n.t("messages-too-long"));
        }
        const recipient = state.contacts.find((contact) => contact.peer === target);
        if (recipient?.blocked) {
          throw new Error(i18n.t("contact-blocked-send"));
        }
        const endpoint = /^[0-9a-f]{32}$/.test(target)
          ? target
          : (state.contactEndpoints[target] ?? "");
        if (readyAttachments.length > 0 && endpoint.length === 0) {
          throw new Error(i18n.t("chat-file-endpoint-missing"));
        }
        for (const attachment of readyAttachments) {
          attachment.state = "sending";
          attachment.progress = 0;
          attachment.error = "";
        }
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
          const targetMessage = allMessages.find((message) => message.id === replying);
          replyExcerpt =
            state.messageReplies[replying] ??
            (targetMessage?.body ?? "").replace(/^>\s?.*$/gm, "").trim().slice(0, 140);
        }
        const lines: string[] = [];
        if (replyExcerpt.length > 0) {
          lines.push(`> ${replyExcerpt.replace(/\n/g, "\n> ")}`, "");
        }
        if (state.messageDraftBody.trim().length > 0) lines.push(state.messageDraftBody);
        for (const attachment of readyAttachments) {
          lines.push(`${attachment.name}: ${attachment.shareLink}`);
        }
        const outgoing = lines.join("\n");
        let response: SendMessageResponse;
        try {
          response = await client.sendMessage(
            target,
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
        for (const attachment of readyAttachments) {
          attachment.state = "sent";
          state.sharedFiles.push(attachment);
        }
        state.attachments = state.attachments.filter((item) => !readyAttachments.includes(item));
        state.messageDraftBody = "";
        persistConversationDraft(state);
        state.messageReplyToId = "";
        state.chatStickToBottom = true;
        state.notice = i18n.t("messages-sent", {
          id: response.message_id,
        });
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
            destination: target,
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

  composerChildren.push(
    el("div", { class: "action-row" }, [
      send,
      el("a", { class: "help-link", href: "#/docs/control-message-send", ariaLabel: i18n.t("help-link-aria", { control: i18n.t("messages-send") }), data: { helpAnchor: "control-message-send", helpControl: "messages-send" } }, ["?"]),
    ]),
  );

  const transportMaxId = "messages-transport-max";
  const transportMax = el("input", {
    id: transportMaxId,
    type: "number",
    name: "message_transport_max_frames",
    ariaLabel: i18n.t("chat-transport-max-label"),
  });
  transportMax.min = "1";
  transportMax.max = "1024";
  bindTextDraft(transportMax, state.formDrafts.transportMaxFrames, (value) => {
    state.formDrafts.transportMaxFrames = value;
  });
  const transmitButton = el(
    "button",
    {
      type: "button",
      id: "messages-transmit-button",
      ariaLabel: i18n.t("chat-transport-transmit"),
    },
    [i18n.t("chat-transport-transmit")],
  );
  transmitButton.addEventListener("click", () => {
    void (async () => {
      try {
        const maxFrames = Number.parseInt(transportMax.value || "16", 10);
        if (!Number.isFinite(maxFrames) || maxFrames < 1 || maxFrames > 1024) {
          throw new Error(i18n.t("chat-transport-invalid"));
        }
        const response = await client.transmitMessages(Date.now(), maxFrames);
        state.transportLastResult = i18n.t("chat-transport-transmitted", {
          frames: i18n.richNumber(response.frames.length),
          remaining: i18n.richNumber(response.remaining),
        });
        ctx.setNotice(state.transportLastResult);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        ctx.setError(friendlyErrorMessage(message, i18n));
      }
      ctx.rerender();
    })();
  });
  const framesId = "messages-transport-frames";
  const framesInput = el("textarea", {
    id: framesId,
    name: "message_transport_frames",
    ariaLabel: i18n.t("chat-transport-frames-label"),
  });
  framesInput.rows = 4;
  framesInput.setAttribute("placeholder", i18n.t("chat-transport-frames-placeholder"));
  bindTextDraft(framesInput, state.formDrafts.transportFramesJson, (value) => {
    state.formDrafts.transportFramesJson = value;
  });
  const ingestButton = el(
    "button",
    {
      type: "button",
      id: "messages-ingest-button",
      class: "secondary-button",
      ariaLabel: i18n.t("chat-transport-ingest"),
    },
    [i18n.t("chat-transport-ingest")],
  );
  ingestButton.addEventListener("click", () => {
    void (async () => {
      try {
        let parsed: unknown;
        try {
          parsed = JSON.parse(framesInput.value);
        } catch {
          throw new Error(i18n.t("chat-transport-invalid"));
        }
        if (!Array.isArray(parsed)) throw new Error(i18n.t("chat-transport-invalid"));
        const frames = parsed.map((item) => {
          if (!isRecordValue(item)) throw new Error(i18n.t("chat-transport-invalid"));
          const messageId = typeof item["message_id"] === "string" ? item["message_id"] : "";
          const source = typeof item["source"] === "string" ? item["source"] : "";
          const frameDestination = typeof item["destination"] === "string" ? item["destination"] : "";
          const envelope = typeof item["envelope"] === "string" ? item["envelope"] : "";
          const rawBytes = Array.isArray(item["bytes"]) ? item["bytes"] : [];
          const bytes = rawBytes.map((byte) => (typeof byte === "number" && byte >= 0 && byte <= 255 ? byte : 0));
          if (!messageId || !source || !frameDestination || !envelope) {
            throw new Error(i18n.t("chat-transport-invalid"));
          }
          return { message_id: messageId, source, destination: frameDestination, envelope, bytes };
        });
        const response = await client.ingestMessageFrames(frames, Date.now());
        state.transportLastResult = i18n.t("chat-transport-ingested", {
          accepted: i18n.richNumber(response.accepted),
          received: i18n.richNumber(response.received),
          relayed: i18n.richNumber(response.relayed),
          rejected: i18n.richNumber(response.rejected),
        });
        ctx.setNotice(state.transportLastResult);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        ctx.setError(friendlyErrorMessage(message, i18n));
      }
      ctx.rerender();
    })();
  });
  const transportHelp = el(
    "a",
    {
      class: "help-link",
      href: "#/docs/control-message-transport",
      ariaLabel: i18n.t("help-link-aria", { control: i18n.t("chat-transport-title") }),
      data: { helpAnchor: "control-message-transport", helpControl: "chat-transport-title" },
    },
    ["?"],
  );
  const transportChildren: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("chat-transport-desc")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: transportMaxId }, [i18n.t("chat-transport-max-label")]),
      transportMax,
    ]),
    el("div", { class: "action-row" }, [
      el("span", { class: "button-with-help" }, [transmitButton, transportHelp]),
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: framesId }, [i18n.t("chat-transport-frames-label")]),
      framesInput,
    ]),
    el("div", { class: "action-row" }, [ingestButton]),
  ];
  if (state.transportLastResult.length > 0) {
    transportChildren.push(
      el("p", { class: "provenance-note", id: "chat-transport-result", role: "status" }, [
        state.transportLastResult,
      ]),
    );
  }
  cardEl.append(
    pageSection({
      id: "messages-inbox",
      title: i18n.t("messages-inbox-title"),
      description: i18n.t("messages-inbox-desc"),
      className: "chat-card",
      children: inboxChildren,
    }),
    pageSection({
      id: "messages-composer",
      title: i18n.t("chat-composer-title"),
      description: i18n.t("messages-composer-desc"),
      children: [
        el("div", { class: "chat-composer" }, [contactOptions, ...composerChildren]),
      ],
    }),
    pageSection({
      id: "messages-shared-files",
      title: i18n.t("chat-shared-files-title"),
      description: i18n.t("messages-shared-files-desc"),
      collapsed: state.sharedFiles.length === 0,
      children: [shared],
    }),
    pageSection({
      id: "messages-details",
      title: i18n.t("chat-details"),
      description: i18n.t("messages-details-desc"),
      collapsed: true,
      children: [details],
    }),
    pageSection({
      id: "messages-transport",
      title: i18n.t("chat-transport-title"),
      description: i18n.t("chat-transport-desc"),
      collapsed: true,
      children: transportChildren,
    }),
  );
  return cardEl;
}

export function chatUnreadCount(state: AppState): number {
  return conversationPeers(state).reduce((sum, peer) => sum + unreadMessages(state, peer).length, 0);
}

export async function flushReadReceipts(ctx: ViewContext): Promise<boolean> {
  const ids = acknowledgeOpenConversation(ctx.state);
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
