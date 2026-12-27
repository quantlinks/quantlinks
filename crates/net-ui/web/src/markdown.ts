// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
export interface DocSection {
  anchor: string;
  title: string;
  body: string;
}

const SECTION_RE = /^##\s+(.+?)\s+\{#([a-z0-9-]+)\}\s*$/gm;

export function parseDocSections(markdown: string): DocSection[] {
  const sections: DocSection[] = [];
  const matches = Array.from(markdown.matchAll(SECTION_RE));
  for (let index = 0; index < matches.length; index += 1) {
    const match = matches[index];
    if (!match) continue;
    const start = match.index + match[0].length;
    const next = matches[index + 1];
    const end = next?.index ?? markdown.length;
    const anchor = match[2] ?? "";
    const title = (match[1] ?? "").trim();
    sections.push({ anchor, title, body: markdown.slice(start, end).trim() });
  }
  return sections;
}

function safeHref(href: string): string | null {
  const trimmed = href.trim();
  if (trimmed.length === 0) return null;
  if (trimmed.startsWith("#")) return trimmed;
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) return trimmed;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed) || trimmed.startsWith("//")) return null;
  return trimmed;
}

function appendLink(nodes: Node[], href: string, label: string): void {
  const safe = safeHref(href);
  if (!safe) {
    nodes.push(document.createTextNode(label));
    return;
  }
  const anchor = document.createElement("a");
  anchor.href = safe;
  anchor.textContent = label;
  if (/^https?:\/\//i.test(safe)) {
    anchor.rel = "noopener noreferrer";
  }
  nodes.push(anchor);
}

function renderInline(text: string): Node[] {
  const nodes: Node[] = [];
  const pattern =
    /(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)\s]+\)|<https?:\/\/[^>\s]+>|https?:\/\/[^\s<]+)/g;
  let cursor = 0;
  for (const match of text.matchAll(pattern)) {
    const index = match.index;
    if (index > cursor) nodes.push(document.createTextNode(text.slice(cursor, index)));
    const token = match[0];
    if (token.startsWith("`")) {
      const code = document.createElement("code");
      code.textContent = token.slice(1, -1);
      nodes.push(code);
    } else if (token.startsWith("**")) {
      const strong = document.createElement("strong");
      strong.textContent = token.slice(2, -2);
      nodes.push(strong);
    } else if (token.startsWith("[")) {
      const close = token.indexOf("](");
      appendLink(nodes, token.slice(close + 2, -1), token.slice(1, close));
    } else if (token.startsWith("<")) {
      const href = token.slice(1, -1);
      appendLink(nodes, href, href);
    } else {
      const href = token.replace(/[),.;:]+$/g, "");
      appendLink(nodes, href, href);
      if (href.length < token.length) {
        nodes.push(document.createTextNode(token.slice(href.length)));
      }
    }
    cursor = index + token.length;
  }
  if (cursor < text.length) nodes.push(document.createTextNode(text.slice(cursor)));
  return nodes;
}

const renderedMarkdown = new Map<string, DocumentFragment>();

function buildMarkdownFragment(markdown: string): DocumentFragment {
  const fragment = document.createDocumentFragment();
  const lines = markdown.split("\n");
  let paragraph: string[] = [];
  let list: HTMLUListElement | null = null;

  const flushParagraph = (): void => {
    if (paragraph.length === 0) return;
    const p = document.createElement("p");
    for (const [index, line] of paragraph.entries()) {
      if (index > 0) p.append(document.createElement("br"));
      for (const node of renderInline(line)) p.append(node);
    }
    fragment.append(p);
    paragraph = [];
  };

  const flushList = (): void => {
    if (list) fragment.append(list);
    list = null;
  };

  for (const rawLine of lines) {
    const line = rawLine.trimEnd();
    if (line.startsWith("- ")) {
      flushParagraph();
      if (!list) list = document.createElement("ul");
      const item = document.createElement("li");
      for (const node of renderInline(line.slice(2))) item.append(node);
      list.append(item);
      continue;
    }
    flushList();
    if (line.trim() === "") {
      flushParagraph();
      continue;
    }
    if (line.startsWith("### ")) {
      flushParagraph();
      const h3 = document.createElement("h3");
      h3.textContent = line.slice(4);
      fragment.append(h3);
      continue;
    }
    paragraph.push(line);
  }
  flushParagraph();
  flushList();
  return fragment;
}

export function renderMarkdownBody(container: HTMLElement, markdown: string): void {
  let fragment = renderedMarkdown.get(markdown);
  if (!fragment) {
    fragment = buildMarkdownFragment(markdown);
    renderedMarkdown.set(markdown, fragment);
  }
  container.replaceChildren(fragment.cloneNode(true));
}
