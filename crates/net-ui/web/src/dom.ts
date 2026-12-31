// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
export type AttrValue = string | number | boolean | undefined | null;

export interface ElementOptions {
  id?: string;
  for?: string;
  class?: string;
  title?: string;
  alt?: string;
  dateTime?: string;
  href?: string;
  type?: string;
  name?: string;
  value?: string;
  readOnly?: boolean;
  disabled?: boolean;
  hidden?: boolean;
  role?: string;
  ariaLabel?: string;
  ariaLabelledBy?: string;
  ariaDescribedBy?: string;
  ariaErrorMessage?: string;
  ariaHidden?: boolean;
  ariaLive?: "off" | "polite" | "assertive";
  ariaCurrent?: "page" | "step" | "location" | "date" | "time" | "true" | "false";
  ariaExpanded?: boolean;
  ariaModal?: boolean;
  ariaSelected?: boolean;
  ariaControls?: string;
  ariaRequired?: boolean;
  ariaInvalid?: boolean;
  scope?: "col" | "row" | "colgroup" | "rowgroup";
  tabIndex?: number;
  data?: Record<string, string>;
  dir?: "ltr" | "rtl" | "auto";
  lang?: string;
}

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  options: ElementOptions = {},
  children: Array<Node | string | null | undefined> = [],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (options.id) node.id = options.id;
  if (options.for && node instanceof HTMLLabelElement) {
    node.htmlFor = options.for;
  }
  if (options.class) node.className = options.class;
  if (options.title) node.title = options.title;
  if (options.alt && node instanceof HTMLImageElement) node.alt = options.alt;
  if (options.dateTime && node instanceof HTMLTimeElement) node.dateTime = options.dateTime;
  if (options.href && (node instanceof HTMLAnchorElement || node instanceof HTMLAreaElement || node instanceof HTMLLinkElement)) {
    node.href = options.href;
  }
  if (options.type && (node instanceof HTMLInputElement || node instanceof HTMLButtonElement)) {
    node.type = options.type;
  }
  if (options.name && (node instanceof HTMLInputElement || node instanceof HTMLSelectElement || node instanceof HTMLTextAreaElement)) {
    node.name = options.name;
  }
  if (
    options.value !== undefined &&
    (node instanceof HTMLInputElement ||
      node instanceof HTMLSelectElement ||
      node instanceof HTMLTextAreaElement ||
      node instanceof HTMLOptionElement ||
      node instanceof HTMLButtonElement)
  ) {
    node.value = options.value;
  }
  if (options.readOnly && (node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement)) {
    node.readOnly = true;
  }
  if (options.disabled && "disabled" in node && (node instanceof HTMLButtonElement || node instanceof HTMLInputElement || node instanceof HTMLSelectElement || node instanceof HTMLTextAreaElement)) {
    node.disabled = true;
  }
  if (options.hidden) node.hidden = true;
  if (options.role) node.setAttribute("role", options.role);
  if (options.ariaLabel) node.setAttribute("aria-label", options.ariaLabel);
  if (options.ariaLabelledBy) node.setAttribute("aria-labelledby", options.ariaLabelledBy);
  if (options.ariaDescribedBy) node.setAttribute("aria-describedby", options.ariaDescribedBy);
  if (options.ariaErrorMessage) node.setAttribute("aria-errormessage", options.ariaErrorMessage);
  if (options.ariaHidden !== undefined) node.setAttribute("aria-hidden", String(options.ariaHidden));
  if (options.ariaLive) node.setAttribute("aria-live", options.ariaLive);
  if (options.tabIndex !== undefined) node.tabIndex = options.tabIndex;
  if (options.ariaCurrent) node.setAttribute("aria-current", options.ariaCurrent);
  if (options.ariaExpanded !== undefined) {
    node.setAttribute("aria-expanded", String(options.ariaExpanded));
  }
  if (options.ariaModal !== undefined) {
    node.setAttribute("aria-modal", String(options.ariaModal));
  }
  if (options.ariaSelected !== undefined) {
    node.setAttribute("aria-selected", String(options.ariaSelected));
  }
  if (options.ariaControls) node.setAttribute("aria-controls", options.ariaControls);
  if (options.ariaRequired !== undefined) {
    node.setAttribute("aria-required", String(options.ariaRequired));
  }
  if (options.ariaInvalid !== undefined) {
    node.setAttribute("aria-invalid", String(options.ariaInvalid));
  }
  if (options.scope && node instanceof HTMLTableCellElement) {
    node.setAttribute("scope", options.scope);
  }
  if (options.dir) node.dir = options.dir;
  if (options.lang) node.lang = options.lang;
  if (options.data) {
    for (const [key, value] of Object.entries(options.data)) {
      node.dataset[key] = value;
    }
  }
  for (const child of children) {
    if (child === null || child === undefined) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

export function clear(node: HTMLElement): void {
  while (node.firstChild) node.removeChild(node.firstChild);
}
