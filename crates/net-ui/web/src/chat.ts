import type { MessageRecord, SendMessageResponse } from "./api";
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import type { I18n } from "./i18n";
import type { AppState, ChatAttachment, ResourcePreview } from "./state";
import { latestPaths, loadState } from "./state";
import { contactLabel } from "./workspace";
import type { ViewContext } from "./views";

const MAX_INLINE_PREVIEW_BYTES = 512 * 1024;
const MAX_ATTACHMENT_BYTES = 4 * 1024 * 1024;
const MAX_ATTACHMENTS = 8;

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

// Only protocol-supported states are labelled. The daemon reports queued,
// transmitted, relay_queued, received, and expired; there is no end-to-end
// read-receipt message in the wire protocol, so none is claimed here.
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
  const sender = outbound
    ? `${i18n.t("chat-you")} → ${contactLabel(state.contacts, message.destination) || i18n.t("chat-your-peer")}`
    : contactLabel(state.contacts, message.source || message.destination);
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
    el("span", { class: "chat-envelope" }, [message.envelope.toUpperCase()]),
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
  const cardEl = el("section", { class: "card chat-card", id: "chat-card" });
  cardEl.append(
    el("h2", { class: "card-title" }, [i18n.t("messages-card")]),
    el("p", { class: "intro" }, [i18n.t("messages-intro")]),
  );

  const messages = state.messages;
  if (messages) {
    cardEl.append(
      el("dl", { class: "kv-list chat-meta" }, [
        el("dt", {}, [i18n.t("messages-local-id")]),
        el("dd", {}, [messages.local_id]),
        el("dt", {}, [i18n.t("messages-store-location")]),
        el("dd", {}, [messages.store_forward_location || "—"]),
        el("dt", {}, [i18n.t("messages-store-usage")]),
        el("dd", {}, [
          `${i18n.bytes(messages.store_forward_bytes)} / ${i18n.bytes(messages.store_forward_max_bytes)}`,
        ]),
        el("dt", {}, [i18n.t("messages-expiry")]),
        el("dd", {}, [`${i18n.richNumber(messages.store_forward_message_expiry_secs)} s`]),
      ]),
    );
  } else {
    cardEl.append(el("p", { class: "loading", role: "status" }, [i18n.t("loading")]));
  }

  const peers = state.status?.active_peers ?? 0;
  const presence = el("p", { class: "chat-presence", id: "chat-presence", role: "status" }, [
    el("span", { class: peers > 0 ? "presence-dot online" : "presence-dot", ariaHidden: true }),
    peers > 0 ? i18n.t("chat-presence-online", { count: peers }) : i18n.t("chat-presence-offline"),
  ]);
  const typing = el("p", { class: "chat-typing", id: "chat-typing", ariaLive: "polite" }, [""]);
  cardEl.append(el("div", { class: "chat-status-row" }, [presence, typing]));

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
  cardEl.append(searchWrap);

  const blockedPeers = new Set(
    state.contacts.filter((contact) => contact.blocked).map((contact) => contact.peer),
  );
  const query = state.messageSearch.trim().toLowerCase();
  const allMessages = (messages?.messages ?? []).filter(
    (message) => !blockedPeers.has(message.source) && !blockedPeers.has(message.destination),
  );
  const rows = allMessages
    .filter((message) => {
      if (query.length === 0) return true;
      const haystack = `${message.body} ${message.source} ${message.destination} ${contactLabel(state.contacts, message.source)} ${contactLabel(state.contacts, message.destination)}`.toLowerCase();
      return haystack.includes(query);
    })
    .slice()
    .sort((left, right) => left.created_ms - right.created_ms);

  const chatLayout = el("div", { class: "chat-layout" });
  const conversationList = el("div", { class: "conversation-list", id: "chat-conversations", role: "group", ariaLabel: i18n.t("chat-conversations") });
  const allButton = el(
    "button",
    {
      type: "button",
      class: state.messageDraftDestination === "" ? "conversation-item selected" : "conversation-item",
      id: "conversation-all",
      ariaLabel: i18n.t("chat-conversations-all"),
    },
    [i18n.t("chat-conversations-all")],
  );
  allButton.addEventListener("click", () => {
    state.messageDraftDestination = "";
    ctx.rerender();
  });
  conversationList.append(allButton);
  for (const contact of state.contacts) {
    if (contact.blocked) continue;
    const label = contactLabel(state.contacts, contact.peer);
    const presenceState = contactPresence(state, contact);
    const presenceLabel =
      presenceState === "online"
        ? i18n.t("chat-contact-online")
        : presenceState === "offline"
          ? i18n.t("chat-contact-offline")
          : i18n.t("chat-contact-unknown");
    const button = el(
      "button",
      {
        type: "button",
        class: state.messageDraftDestination === contact.peer ? "conversation-item selected" : "conversation-item",
        data: { conversationPeer: contact.peer, presence: presenceState },
        ariaLabel: i18n.t("chat-open-conversation", { name: label }),
      },
      [
        el("span", {
          class: presenceState === "online" ? "presence-dot online" : "presence-dot",
          ariaHidden: true,
        }),
        el("span", { class: "conversation-name" }, [label]),
        el("span", { class: "visually-hidden" }, [` — ${presenceLabel}`]),
      ],
    );
    button.addEventListener("click", () => {
      state.messageDraftDestination = contact.peer;
      ctx.rerender();
    });
    conversationList.append(button);
  }
  if (state.contacts.length === 0) {
    conversationList.append(
      el("p", { class: "conversation-empty explainer" }, [i18n.t("dashboard-reachability-no-contacts")]),
    );
  }
  chatLayout.append(conversationList);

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
  chatLayout.append(chatLog);
  cardEl.append(chatLayout);

  if (state.sharedFiles.length > 0) {
    const shared = el("section", { class: "chat-shared-files" }, [
      el("h3", {}, [i18n.t("chat-shared-files-title")]),
    ]);
    const list = el("div", { class: "chat-shared-list" });
    for (const attachment of state.sharedFiles) {
      list.append(attachmentCard(ctx, attachment, false));
    }
    shared.append(list);
    cardEl.append(shared);
  }

  // Composer
  const destinationId = "messages-destination";
  const bodyId = "messages-body";
  const expiryId = "messages-expiry";
  const destination = el("input", {
    id: destinationId,
    name: "destination",
    type: "text",
    ariaLabel: i18n.t("messages-destination-label"),
    value: state.messageDraftDestination,
  });
  destination.setAttribute("list", "messages-contact-options");
  destination.addEventListener("input", () => {
    state.messageDraftDestination = destination.value;
  });
  const body = el("textarea", {
    id: bodyId,
    name: "body",
    ariaLabel: i18n.t("messages-body-label"),
  });
  body.rows = 3;
  body.value = state.messageDraftBody;
  body.addEventListener("input", () => {
    state.messageDraftBody = body.value;
    typing.textContent =
      body.value.trim().length > 0
        ? i18n.t("chat-typing-self", { destination: destination.value.trim() || i18n.t("chat-your-peer") })
        : "";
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
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: expiryId }, [i18n.t("messages-expiry-label")]),
      expiry,
    ]),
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

  const send = el(
    "button",
    {
      type: "button",
      id: "messages-send",
      ariaLabel: i18n.t("messages-send"),
      data: { helpAnchor: "connect" },
    },
    [i18n.t("messages-send")],
  );
  send.addEventListener("click", () => {
    void (async () => {
      try {
        const target = state.messageDraftDestination.trim();
        const readyAttachments = state.attachments.filter((item) => item.state === "ready");
        if (!target || (state.messageDraftBody.trim().length === 0 && readyAttachments.length === 0)) {
          throw new Error(i18n.t("messages-required"));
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
        state.messageReplyToId = "";
        state.notice = i18n.t("messages-sent", {
          id: response.message_id,
          envelope: response.envelope,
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
      ctx.rerender();
    })();
  });

  composerChildren.push(
    el("div", { class: "action-row" }, [
      send,
      el("a", { class: "help-link", href: "#/docs/connect", ariaLabel: i18n.t("help-link-aria", { control: i18n.t("messages-send") }) }, ["?"]),
    ]),
  );

  cardEl.append(
    el("div", { class: "chat-composer" }, [
      el("h3", {}, [i18n.t("chat-composer-title")]),
      contactOptions,
      ...composerChildren,
    ]),
  );
  return cardEl;
}

export function chatUnreadCount(state: AppState): number {
  return (state.messages?.messages ?? []).filter((message) => message.direction === "inbound").length;
}
