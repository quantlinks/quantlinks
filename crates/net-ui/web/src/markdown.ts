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
    const start = (match.index ?? 0) + match[0].length;
    const next = matches[index + 1];
    const end = next?.index ?? markdown.length;
    const anchor = match[2] ?? "";
    const title = (match[1] ?? "").trim();
    sections.push({ anchor, title, body: markdown.slice(start, end).trim() });
  }
  return sections;
}

export function extractDocAnchors(markdown: string): string[] {
  return parseDocSections(markdown).map((section) => section.anchor);
}

function renderInline(text: string): Node[] {
  const nodes: Node[] = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*)/g;
  let cursor = 0;
  for (const match of text.matchAll(pattern)) {
    const index = match.index ?? 0;
    if (index > cursor) nodes.push(document.createTextNode(text.slice(cursor, index)));
    const token = match[0];
    if (token.startsWith("`")) {
      const code = document.createElement("code");
      code.textContent = token.slice(1, -1);
      nodes.push(code);
    } else {
      const strong = document.createElement("strong");
      strong.textContent = token.slice(2, -2);
      nodes.push(strong);
    }
    cursor = index + token.length;
  }
  if (cursor < text.length) nodes.push(document.createTextNode(text.slice(cursor)));
  return nodes;
}

export function renderMarkdownBody(container: HTMLElement, markdown: string): void {
  container.replaceChildren();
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
    container.append(p);
    paragraph = [];
  };

  const flushList = (): void => {
    if (list) container.append(list);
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
      container.append(h3);
      continue;
    }
    paragraph.push(line);
  }
  flushParagraph();
  flushList();
}
