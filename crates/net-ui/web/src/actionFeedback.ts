// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only

const errors = new Map<string, string>();
let lastActivatedId: string | null = null;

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

export function clearActionError(anchorId: string): void {
  if (anchorId) errors.delete(anchorId);
}

export function clearActionErrors(): void {
  errors.clear();
}

export function setActionError(anchorId: string, message: string): void {
  if (!anchorId) return;
  errors.set(anchorId, message);
}

export function applyActionFeedback(): void {
  for (const node of document.querySelectorAll<HTMLElement>("[data-action-error]")) {
    node.remove();
  }
  for (const [anchorId, message] of errors) {
    const anchor = document.getElementById(anchorId);
    if (!anchor) continue;
    const group =
      anchor.closest<HTMLElement>(
        ".action-row, .form-row, .inline-actions, .chat-message-footer, article, .workflow-item",
      ) ?? anchor.parentElement;
    if (!group) continue;
    const feedback = document.createElement("p");
    feedback.className = "action-error";
    feedback.dataset["actionError"] = anchorId;
    feedback.setAttribute("role", "alert");
    feedback.textContent = message;
    if (group.classList.contains("chat-message-footer")) group.append(feedback);
    else group.insertAdjacentElement("afterend", feedback);
  }
}
