// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only

const errors = new Map<string, string>();
const notices = new Map<string, string>();
const fallbacks = new Map<string, string>();
let lastActivatedId: string | null = null;
let activeActionAnchor: string | null = null;

if (typeof document !== "undefined") {
  const remember = (event: Event): void => {
    const target = event.target;
    const element =
      target instanceof Element
        ? target
        : target instanceof Node
          ? target.parentElement
          : null;
    const control = element?.closest<HTMLElement>("button, [role='button'], a");
    if (control?.classList.contains("conversation-item") || control?.classList.contains("messages-back")) {
      return;
    }
    if (control) lastActivatedId = control.id;
  };
  for (const name of ["click", "mousedown", "pointerdown", "touchstart"]) {
    document.addEventListener(name, remember, true);
  }
}

export function actionAnchorId(): string {
  if (lastActivatedId !== null) return lastActivatedId;
  const active = document.activeElement;
  return active instanceof HTMLElement ? active.id : "";
}

export function beginAction(anchorId: string): void {
  activeActionAnchor = anchorId || null;
  if (anchorId) clearActionErrors();
}

export function endAction(): void {
  activeActionAnchor = null;
}

export function currentActionAnchor(): string {
  return activeActionAnchor ?? "";
}

export function clearActionError(anchorId: string): void {
  if (!anchorId) return;
  errors.delete(anchorId);
  notices.delete(anchorId);
  fallbacks.delete(anchorId);
}

export function clearActionErrors(): void {
  errors.clear();
  notices.clear();
  fallbacks.clear();
}

function rememberFallback(anchorId: string): void {
  const anchor = document.getElementById(anchorId);
  const container =
    anchor?.closest<HTMLElement>(".page-section[id], .card[id], .chat-thread[id]") ??
    anchor?.closest<HTMLElement>("section[id]");
  if (container?.id) fallbacks.set(anchorId, container.id);
}

export function setActionError(anchorId: string, message: string): void {
  if (!anchorId) return;
  errors.clear();
  notices.clear();
  fallbacks.clear();
  rememberFallback(anchorId);
  errors.set(anchorId, message);
}

export function setActionNotice(anchorId: string, message: string): void {
  if (!anchorId) return;
  errors.clear();
  notices.clear();
  fallbacks.clear();
  rememberFallback(anchorId);
  notices.set(anchorId, message);
}

function renderFeedback(
  anchorId: string,
  message: string,
  kind: "error" | "notice",
): void {
  const anchor = document.getElementById(anchorId);
  const fallback = anchor ? null : document.getElementById(fallbacks.get(anchorId) ?? "");
  if (!anchor && !fallback) return;
  const group =
    anchor?.closest<HTMLElement>(
      ".action-row, .form-row, .inline-actions, .chat-message-footer, article, .workflow-item",
    ) ?? anchor?.parentElement;
  const feedback = document.createElement("p");
  feedback.className = kind === "error" ? "action-error" : "action-notice";
  feedback.dataset[kind === "error" ? "actionError" : "actionNotice"] = anchorId;
  feedback.setAttribute("role", kind === "error" ? "alert" : "status");
  feedback.textContent = message;
  if (!anchor && fallback) {
    fallback.append(feedback);
    return;
  }
  if (!group) return;
  if (group.classList.contains("chat-message-footer")) group.append(feedback);
  else group.insertAdjacentElement("afterend", feedback);
}

export function applyActionFeedback(): void {
  for (const node of document.querySelectorAll<HTMLElement>(
    "[data-action-error], [data-action-notice]",
  )) {
    node.remove();
  }
  for (const [anchorId, message] of errors) renderFeedback(anchorId, message, "error");
  for (const [anchorId, message] of notices) renderFeedback(anchorId, message, "notice");
}
