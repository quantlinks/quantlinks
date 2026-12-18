export type AttrValue = string | number | boolean | undefined | null;

export interface ElementOptions {
  id?: string;
  for?: string;
  class?: string;
  title?: string;
  href?: string;
  type?: string;
  name?: string;
  value?: string;
  disabled?: boolean;
  hidden?: boolean;
  role?: string;
  ariaLabel?: string;
  ariaLabelledBy?: string;
  ariaHidden?: boolean;
  ariaLive?: "off" | "polite" | "assertive";
  ariaCurrent?: "page" | "step" | "location" | "date" | "time" | "true" | "false";
  ariaExpanded?: boolean;
  ariaControls?: string;
  ariaRequired?: boolean;
  ariaInvalid?: boolean;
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
  if (options.for && "htmlFor" in node) {
    (node as HTMLLabelElement).htmlFor = options.for;
  }
  if (options.class) node.className = options.class;
  if (options.title) node.title = options.title;
  if (options.href && "href" in node) {
    (node as HTMLAnchorElement).href = options.href;
  }
  if (options.type && "type" in node) {
    (node as HTMLInputElement).type = options.type;
  }
  if (options.name && "name" in node) {
    (node as HTMLInputElement).name = options.name;
  }
  if (options.value !== undefined && "value" in node) {
    (node as HTMLInputElement).value = options.value;
  }
  if (options.disabled && "disabled" in node) {
    (node as HTMLButtonElement).disabled = true;
  }
  if (options.hidden) node.hidden = true;
  if (options.role) node.setAttribute("role", options.role);
  if (options.ariaLabel) node.setAttribute("aria-label", options.ariaLabel);
  if (options.ariaLabelledBy) node.setAttribute("aria-labelledby", options.ariaLabelledBy);
  if (options.ariaHidden !== undefined) node.setAttribute("aria-hidden", String(options.ariaHidden));
  if (options.ariaLive) node.setAttribute("aria-live", options.ariaLive);
  if (options.tabIndex !== undefined) node.tabIndex = options.tabIndex;
  if (options.ariaCurrent) node.setAttribute("aria-current", options.ariaCurrent);
  if (options.ariaExpanded !== undefined) {
    node.setAttribute("aria-expanded", String(options.ariaExpanded));
  }
  if (options.ariaControls) node.setAttribute("aria-controls", options.ariaControls);
  if (options.ariaRequired !== undefined) {
    node.setAttribute("aria-required", String(options.ariaRequired));
  }
  if (options.ariaInvalid !== undefined) {
    node.setAttribute("aria-invalid", String(options.ariaInvalid));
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

export function replace(node: HTMLElement, children: Array<Node | string | null | undefined>): void {
  clear(node);
  for (const child of children) {
    if (child === null || child === undefined) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
}

export function labelFor(id: string, text: string): HTMLLabelElement {
  return el("label", { class: "field-label" }, [text, el("span", { class: "label-id" }, [` ${id}`])]);
}
