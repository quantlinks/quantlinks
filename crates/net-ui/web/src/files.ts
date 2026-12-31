// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import {
  deleteAttachmentRecords,
  deleteAttachmentScope,
  hexToBytesContent,
  readAttachmentContent,
} from "./attachments";
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import type { AppState, ChatAttachment } from "./state";
import { loadState } from "./state";
import type { ViewContext } from "./views";
import { contactLabel, shortPeerIdentifier } from "./workspace";
import { autoAcceptsFrom, loadWorkflowState, setAutoAcceptPeer } from "./workflows";

let activeScope: "outbound" | "received" = "outbound";
const selected = new Set<string>();

function scopeEntries(state: AppState, scope: "outbound" | "received", peer = ""): ChatAttachment[] {
  return state.attachments
    .filter(
      (entry) =>
        entry.direction === scope &&
        entry.state !== "deleted" &&
        (scope === "outbound" || entry.state === "received" || entry.state === "sent") &&
        (peer === "" || entry.peer === peer || entry.conversation === peer),
    )
    .sort((left, right) => right.id.localeCompare(left.id));
}

function peerLabel(state: AppState, conversation: string): string {
  const contact = state.contacts.find((entry) => entry.peer === conversation);
  if (contact) return contactLabel(state.contacts, contact.peer) || shortPeerIdentifier(conversation);
  return shortPeerIdentifier(conversation) || conversation;
}

function stateLabel(entry: ChatAttachment, i18n: ViewContext["i18n"]): string {
  switch (entry.state) {
    case "queued":
    case "ready":
    case "reading":
    case "sending":
      return i18n.t("files-state-queued");
    case "sent":
      return i18n.t("files-state-sent");
    case "received":
      return i18n.t("files-state-received");
    case "error":
      return i18n.t("files-state-failed");
    case "deleted":
      return i18n.t("chat-file-deleted");
    default:
      return entry.state;
  }
}

async function downloadEntry(ctx: ViewContext, entry: ChatAttachment): Promise<void> {
  const hex = entry.contentHex || (await readAttachmentContent(ctx.client, entry.id));
  const bytes = hexToBytesContent(hex);
  const copy = new Uint8Array(bytes);
  const url = URL.createObjectURL(new Blob([copy.buffer], { type: entry.mime || "application/octet-stream" }));
  const anchor = el("a", { href: url });
  anchor.download = entry.name;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function refresh(ctx: ViewContext): Promise<void> {
  await loadState(ctx.client, ctx.state);
  ctx.rerender();
}

function fileRow(ctx: ViewContext, entry: ChatAttachment): HTMLElement {
  const { i18n, state } = ctx;
  const row = el("article", { class: "shared-file-row", data: { attachmentId: entry.id } });
  const checkbox = el("input", {
    type: "checkbox",
    ariaLabel: i18n.t("files-select", { name: entry.name }),
  });
  checkbox.checked = selected.has(entry.id);
  checkbox.addEventListener("change", () => {
    if (checkbox.checked) selected.add(entry.id);
    else selected.delete(entry.id);
  });
  const info = el("div", { class: "shared-file-info" }, [
    el("strong", {}, [entry.name]),
    el("span", { class: "explainer" }, [
      `${peerLabel(state, entry.conversation)} · ${i18n.bytes(entry.size)} · ${stateLabel(entry, i18n)}`,
    ]),
  ]);
  const actions = el("div", { class: "inline-actions" }, []);
  const download = el("button", { type: "button", class: "secondary-button" }, [
    i18n.t("chat-file-download", { name: entry.name }),
  ]);
  download.addEventListener("click", () => {
    void (async () => {
      try {
        await downloadEntry(ctx, entry);
      } catch (error) {
        ctx.setError(friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n));
        ctx.rerender();
      }
    })();
  });
  actions.append(download);
  if (entry.shareLink.length > 0) {
    const copy = el("button", { type: "button", class: "secondary-button" }, [i18n.t("share-copy")]);
    copy.addEventListener("click", () => {
      void (async () => {
        await navigator.clipboard.writeText(entry.shareLink);
        ctx.setNotice(i18n.t("share-copied"));
        ctx.rerender();
      })();
    });
    actions.append(copy);
  }
  row.append(checkbox, info, actions);
  return row;
}

export function renderSharedFiles(ctx: ViewContext, peer = ""): HTMLElement {
  const { i18n, state, client } = ctx;
  const outbound = scopeEntries(state, "outbound", peer);
  const received = scopeEntries(state, "received", peer);
  const entries = activeScope === "outbound" ? outbound : received;
  for (const id of Array.from(selected)) {
    if (!entries.some((entry) => entry.id === id)) selected.delete(id);
  }
  const root = el("section", { class: "shared-files-view" });
  root.append(el("h2", {}, [i18n.t("files-title")]), el("p", { class: "explainer" }, [i18n.t("files-intro")]));
  const tabs = el("div", { class: "inline-actions", role: "tablist" }, []);
  for (const scope of ["outbound", "received"] as const) {
    const button = el(
      "button",
      {
        type: "button",
        role: "tab",
        class: activeScope === scope ? "shared-files-tab active" : "secondary-button shared-files-tab",
      },
      [`${i18n.t(scope === "outbound" ? "files-scope-shared" : "files-scope-received")} (${scope === "outbound" ? outbound.length : received.length})`],
    );
    button.setAttribute("aria-selected", activeScope === scope ? "true" : "false");
    button.addEventListener("click", () => {
      activeScope = scope;
      selected.clear();
      ctx.rerender();
    });
    tabs.append(button);
  }
  root.append(tabs);
  const toolbar = el("div", { class: "inline-actions" }, []);
  const removeSelected = el("button", { type: "button", class: "secondary-button" }, [
    i18n.t("files-delete-selected"),
  ]);
  removeSelected.addEventListener("click", () => {
    if (selected.size === 0 || !window.confirm(i18n.t("workflow-remove-files-confirm"))) return;
    void (async () => {
      try {
        await deleteAttachmentRecords(client, Array.from(selected));
        selected.clear();
        await refresh(ctx);
      } catch (error) {
        ctx.setError(friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n));
        ctx.rerender();
      }
    })();
  });
  const removeAll = el("button", { type: "button", class: "secondary-button" }, [
    i18n.t("files-delete-all"),
  ]);
  removeAll.addEventListener("click", () => {
    if (!window.confirm(i18n.t("workflow-remove-files-confirm"))) return;
    void (async () => {
      try {
        await deleteAttachmentScope(client, activeScope);
        selected.clear();
        await refresh(ctx);
      } catch (error) {
        ctx.setError(friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n));
        ctx.rerender();
      }
    })();
  });
  toolbar.append(removeSelected, removeAll);
  root.append(toolbar);
  if (entries.length === 0) {
    root.append(el("p", { class: "empty" }, [i18n.t("files-empty")]));
  } else {
    const list = el("div", { class: "shared-file-list" });
    for (const entry of entries) list.append(fileRow(ctx, entry));
    root.append(list);
  }

  const workflow = loadWorkflowState();
  const acceptance = el("section", { class: "card shared-file-acceptance", id: "file-acceptance-settings" }, [
    el("h3", {}, [i18n.t("workflow-file-acceptance-title")]),
    el("p", { class: "explainer" }, [i18n.t("workflow-file-acceptance-intro")]),
  ]);
  for (const contact of state.contacts.filter((entry) => !entry.blocked)) {
    const requireAcceptance = !autoAcceptsFrom(workflow, contact.peer);
    const toggle = el("input", {
      type: "checkbox",
      id: `file-acceptance-${contact.peer}`,
      ariaLabel: i18n.t("workflow-file-acceptance-toggle", { name: peerLabel(state, contact.peer) }),
    });
    toggle.checked = requireAcceptance;
    toggle.addEventListener("change", () => {
      void (async () => {
        try {
          await setAutoAcceptPeer(contact.peer, !toggle.checked);
          ctx.setNotice(
            i18n.t(toggle.checked ? "workflow-file-acceptance-required" : "workflow-file-acceptance-auto", {
              name: peerLabel(state, contact.peer),
            }),
          );
        } catch (error) {
          ctx.setError(friendlyErrorMessage(error instanceof Error ? error.message : String(error), i18n));
        }
        ctx.rerender();
      })();
    });
    acceptance.append(
      el("div", { class: "form-row" }, [
        toggle,
        el("label", { class: "field-label", for: `file-acceptance-${contact.peer}` }, [
          i18n.t("workflow-file-acceptance-for", { name: peerLabel(state, contact.peer) }),
        ]),
      ]),
    );
  }
  if (state.contacts.length === 0) {
    acceptance.append(el("p", { class: "empty" }, [i18n.t("workflow-file-acceptance-no-contacts")]));
  }
  root.append(acceptance);
  return root;
}
