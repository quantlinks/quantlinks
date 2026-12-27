// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { el } from "./dom";

export interface PageSectionOptions {
  id: string;
  title: string;
  description: string;
  children: Array<Node | string | null | undefined>;
  collapsed?: boolean | undefined;
  openByDefault?: boolean | undefined;
  danger?: boolean | undefined;
  className?: string | undefined;
}

const sectionOpenState = new Map<string, boolean>();

export function pageSection(options: PageSectionOptions): HTMLElement {
  const { id, title, description, children, danger = false, className = "" } = options;
  const details = el("details", {
    id: `section-${id}`,
    class: `page-section card${danger ? " page-section-danger" : ""}${className ? ` ${className}` : ""}`,
    data: { sectionId: id, defaultCollapsed: "true" },
  });
  const stored = sectionOpenState.get(id);
  details.open = stored ?? options.openByDefault ?? false;
  details.addEventListener("toggle", () => {
    sectionOpenState.set(id, details.open);
  });
  const summary = el("summary", { class: "page-section-summary" }, [
    el("span", { class: "page-section-heading" }, [
      el("h2", { class: "card-title page-section-title" }, [title]),
      el("span", { class: "page-section-desc" }, [description]),
    ]),
  ]);
  const body = el("div", { class: "page-section-body" }, children);
  details.append(summary, body);
  return details;
}

export function pageRow(
  label: string | Node,
  hint: string,
  control: Node,
  options: { id?: string; className?: string } = {},
): HTMLElement {
  const labelNode = typeof label === "string" ? document.createTextNode(label) : label;
  const row = el("div", {
    class: options.className ? `page-row ${options.className}` : "page-row",
  }, [
    el("div", { class: "page-row-copy" }, [
      el("div", { class: "page-row-label" }, [labelNode]),
      hint.length > 0 ? el("p", { class: "page-row-hint" }, [hint]) : null,
    ]),
    el("div", { class: "page-row-control" }, [control]),
  ]);
  if (options.id) row.id = options.id;
  return row;
}
