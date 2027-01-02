// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
const SVG_NS = ["http:", "", "www.w3.org", "2000", "svg"].join("/");

export type NavIconName =
  | "layout-dashboard"
  | "users"
  | "message-square"
  | "folder"
  | "plug"
  | "network"
  | "layers"
  | "shield-check"
  | "activity"
  | "settings"
  | "rocket"
  | "book-open"
  | "waypoints"
  | "github"
  | "command"
  | "refresh-cw"
  | "keyboard"
  | "search"
  | "trash-2"
  | "x";

type IconChild =
  | { tag: "path"; d: string }
  | { tag: "circle"; cx: string; cy: string; r: string }
  | { tag: "rect"; x: string; y: string; width: string; height: string; rx?: string }
  | { tag: "line"; x1: string; y1: string; x2: string; y2: string };

// Lucide icon geometry (ISC licensed), inlined so the renderer stays
// dependency-light and works under the strict no-remote-code CSP.
const ICONS: Record<NavIconName, IconChild[]> = {
  folder: [
    { tag: "path", d: "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" },
  ],
  "layout-dashboard": [
    { tag: "rect", x: "3", y: "3", width: "7", height: "9", rx: "1" },
    { tag: "rect", x: "14", y: "3", width: "7", height: "5", rx: "1" },
    { tag: "rect", x: "14", y: "12", width: "7", height: "9", rx: "1" },
    { tag: "rect", x: "3", y: "16", width: "7", height: "5", rx: "1" },
  ],
  users: [
    { tag: "path", d: "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" },
    { tag: "circle", cx: "9", cy: "7", r: "4" },
    { tag: "path", d: "M22 21v-2a4 4 0 0 0-3-3.87" },
    { tag: "path", d: "M16 3.13a4 4 0 0 1 0 7.75" },
  ],
  "message-square": [
    { tag: "path", d: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" },
  ],
  plug: [
    { tag: "path", d: "M12 22v-5" },
    { tag: "path", d: "M9 8V2" },
    { tag: "path", d: "M15 8V2" },
    { tag: "path", d: "M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" },
  ],
  network: [
    { tag: "rect", x: "16", y: "16", width: "6", height: "6", rx: "1" },
    { tag: "rect", x: "2", y: "16", width: "6", height: "6", rx: "1" },
    { tag: "rect", x: "9", y: "2", width: "6", height: "6", rx: "1" },
    { tag: "path", d: "M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3" },
    { tag: "path", d: "M12 12V8" },
  ],
  layers: [
    { tag: "path", d: "m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z" },
    { tag: "path", d: "m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65" },
    { tag: "path", d: "m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65" },
  ],
  "shield-check": [
    { tag: "path", d: "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" },
    { tag: "path", d: "m9 12 2 2 4-4" },
  ],
  activity: [{ tag: "path", d: "M22 12h-4l-3 9L9 3l-3 9H2" }],
  settings: [
    { tag: "path", d: "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" },
    { tag: "circle", cx: "12", cy: "12", r: "3" },
  ],
  rocket: [
    { tag: "path", d: "M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z" },
    { tag: "path", d: "m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z" },
    { tag: "path", d: "M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0" },
    { tag: "path", d: "M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5" },
  ],
  "book-open": [
    { tag: "path", d: "M12 7v14" },
    { tag: "path", d: "M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z" },
  ],
  github: [
    { tag: "path", d: "M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4" },
    { tag: "path", d: "M9 18c-4.51 2-5-2-7-2" },
  ],
  command: [
    { tag: "path", d: "M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3" },
  ],
  "refresh-cw": [
    { tag: "path", d: "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" },
    { tag: "path", d: "M21 3v5h-5" },
    { tag: "path", d: "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" },
    { tag: "path", d: "M8 16H3v5" },
  ],
  search: [
    { tag: "circle", cx: "11", cy: "11", r: "8" },
    { tag: "path", d: "m21 21-4.3-4.3" },
  ],
  "trash-2": [
    { tag: "path", d: "M3 6h18" },
    { tag: "path", d: "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" },
    { tag: "path", d: "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" },
    { tag: "line", x1: "10", y1: "11", x2: "10", y2: "17" },
    { tag: "line", x1: "14", y1: "11", x2: "14", y2: "17" },
  ],
  x: [
    { tag: "path", d: "M18 6 6 18" },
    { tag: "path", d: "m6 6 12 12" },
  ],
  keyboard: [
    { tag: "rect", x: "2", y: "5", width: "20", height: "14", rx: "2" },
    { tag: "path", d: "M6 9h.01M10 9h.01M14 9h.01M18 9h.01M8 13h.01M12 13h.01M16 13h.01M7 17h10" },
  ],
  waypoints: [
    { tag: "circle", cx: "12", cy: "4.5", r: "2.5" },
    { tag: "path", d: "m10.2 6.3-3.9 3.9" },
    { tag: "circle", cx: "4.5", cy: "12", r: "2.5" },
    { tag: "path", d: "M7 12h10" },
    { tag: "circle", cx: "19.5", cy: "12", r: "2.5" },
    { tag: "path", d: "m13.8 17.7 3.9-3.9" },
    { tag: "circle", cx: "12", cy: "19.5", r: "2.5" },
  ],
};

export function lucideIcon(name: NavIconName, size = 20): Element {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.8");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  svg.classList.add("lucide", `lucide-${name}`, "nav-icon");
  svg.setAttribute("data-icon", name);
  for (const child of ICONS[name]) {
    const node = document.createElementNS(SVG_NS, child.tag);
    if (child.tag === "path") node.setAttribute("d", child.d);
    else if (child.tag === "circle") {
      node.setAttribute("cx", child.cx);
      node.setAttribute("cy", child.cy);
      node.setAttribute("r", child.r);
    } else if (child.tag === "rect") {
      node.setAttribute("x", child.x);
      node.setAttribute("y", child.y);
      node.setAttribute("width", child.width);
      node.setAttribute("height", child.height);
      if (child.rx) node.setAttribute("rx", child.rx);
    } else {
      node.setAttribute("x1", child.x1);
      node.setAttribute("y1", child.y1);
      node.setAttribute("x2", child.x2);
      node.setAttribute("y2", child.y2);
    }
    svg.append(node);
  }
  return svg;
}
