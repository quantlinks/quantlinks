// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { clear, el } from "./dom";
import type { I18n } from "./i18n";
import { lucideIcon, type NavIconName } from "./icons";

export type CommandGroup = "commands" | "views" | "settings";
export type CommandMenu = "file" | "view" | "help";

export interface PaletteCommand {
  id: string;
  label: string;
  keywords: string[];
  group: CommandGroup;
  icon?: NavIconName;
  shortcut?: string;
  menu?: CommandMenu;
  run: () => void | Promise<void>;
}

const RECENT_KEY = "quantlinks.ui.command-recent.v1";
const MAX_RECENT = 8;
let paletteOpen = false;
let shortcutsOpen = false;
let paletteQuery = "";
let selectedIndex = 0;
let openerFocusKey = "";
let openerElementId = "";

function recentIds(): string[] {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(RECENT_KEY) ?? "[]");
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((entry): entry is string => typeof entry === "string").slice(0, MAX_RECENT);
  } catch {
    return [];
  }
}

function remember(id: string): void {
  const next = [id, ...recentIds().filter((entry) => entry !== id)].slice(0, MAX_RECENT);
  try {
    window.localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Recency is advisory presentation state and may be unavailable.
  }
}

function fuzzyScore(haystack: string, needle: string): number {
  if (needle.length === 0) return 1;
  const source = haystack.toLowerCase();
  const target = needle.toLowerCase();
  const direct = source.indexOf(target);
  if (direct >= 0) return 100 - direct + target.length * 4;
  let cursor = 0;
  let score = 0;
  for (const char of target) {
    const found = source.indexOf(char, cursor);
    if (found < 0) return -1;
    score += found === cursor ? 6 : 2;
    cursor = found + 1;
  }
  return score;
}

export function filterCommands(commands: PaletteCommand[], query: string): PaletteCommand[] {
  const recent = recentIds();
  const text = query.trim();
  return commands
    .map((command, order) => {
      const score = Math.max(
        fuzzyScore(command.label, text),
        ...command.keywords.map((keyword) => fuzzyScore(keyword, text) - 5),
        fuzzyScore(command.id, text) - 10,
      );
      const recency = recent.indexOf(command.id);
      return { command, order, score, recency };
    })
    .filter((entry) => entry.score >= 0)
    .sort((left, right) => {
      if (left.score !== right.score) return right.score - left.score;
      if (left.recency >= 0 && right.recency < 0) return -1;
      if (right.recency >= 0 && left.recency < 0) return 1;
      if (left.recency >= 0 && right.recency >= 0) return left.recency - right.recency;
      return left.order - right.order;
    })
    .map((entry) => entry.command);
}

export function isOverlayOpen(): boolean {
  return paletteOpen || shortcutsOpen;
}

export function overlayFocusTarget(): { focusKey: string; id: string } {
  return { focusKey: openerFocusKey, id: openerElementId };
}

export function openPalette(rerender: () => void): void {
  openerFocusKey = document.activeElement instanceof HTMLElement ? document.activeElement.dataset["focusKey"] ?? "" : "";
  openerElementId = document.activeElement instanceof HTMLElement ? document.activeElement.id : "";
  paletteOpen = true;
  shortcutsOpen = false;
  paletteQuery = "";
  selectedIndex = 0;
  rerender();
}

export function openShortcuts(rerender: () => void): void {
  openerFocusKey = document.activeElement instanceof HTMLElement ? document.activeElement.dataset["focusKey"] ?? "" : "";
  openerElementId = document.activeElement instanceof HTMLElement ? document.activeElement.id : "";
  shortcutsOpen = true;
  paletteOpen = false;
  rerender();
}

export function closeOverlays(rerender: () => void): void {
  if (!paletteOpen && !shortcutsOpen) return;
  paletteOpen = false;
  shortcutsOpen = false;
  rerender();
  queueMicrotask(() => {
    const byKey = openerFocusKey
      ? Array.from(document.querySelectorAll<HTMLElement>("[data-focus-key]")).find(
          (node) => node.dataset["focusKey"] === openerFocusKey,
        )
      : null;
    const byId = openerElementId ? document.getElementById(openerElementId) : null;
    const target = byKey ?? (byId instanceof HTMLElement ? byId : null);
    target?.focus();
  });
}

export function shortcutLabel(i18n: I18n, shortcut: string): string {
  return shortcut.replace("Mod", i18n.locale.id === "en" ? (navigator.platform.includes("Mac") ? "⌘" : "Ctrl") : navigator.platform.includes("Mac") ? "⌘" : "Ctrl");
}

export function shortcutMatches(shortcut: string, event: KeyboardEvent): boolean {
  const parts = shortcut.split("+");
  const key = parts[parts.length - 1] ?? "";
  const needsMod = parts.includes("Mod");
  const needsShift = parts.includes("Shift");
  const needsAlt = parts.includes("Alt");
  const mod = event.metaKey || event.ctrlKey;
  if (needsMod !== mod || needsShift !== event.shiftKey || needsAlt !== event.altKey) return false;
  return event.key.toLowerCase() === key.toLowerCase();
}

export function runCommandById(
  commands: PaletteCommand[],
  id: string,
  i18n: I18n,
  rerender: () => void,
  setError: (text: string) => void,
): boolean {
  const command = commands.find((entry) => entry.id === id);
  if (!command) return false;
  execute(command, i18n, rerender, setError);
  return true;
}

function execute(command: PaletteCommand, i18n: I18n, rerender: () => void, setError: (text: string) => void): void {
  remember(command.id);
  paletteOpen = false;
  shortcutsOpen = false;
  rerender();
  void Promise.resolve()
    .then(() => command.run())
    .catch((error: unknown) => {
      const message = error instanceof Error ? error.message : String(error);
      setError(message || i18n.t("palette-empty"));
      rerender();
    });
}

function optionDomId(index: number): string {
  return `palette-option-${index}`;
}

function updatePaletteDom(
  dialog: HTMLElement,
  input: HTMLInputElement,
  list: HTMLElement,
  commands: PaletteCommand[],
  i18n: I18n,
  rerender: () => void,
  setError: (text: string) => void,
): void {
  const filtered = filterCommands(commands, paletteQuery);
  selectedIndex = Math.max(0, Math.min(selectedIndex, Math.max(0, filtered.length - 1)));
  clear(list);
  list.setAttribute("aria-label", i18n.t("palette-title"));
  filtered.forEach((command, index) => {
    const option = el(
      "div",
      {
        id: optionDomId(index),
        class: index === selectedIndex ? "palette-option selected" : "palette-option",
        role: "option",
        ariaSelected: index === selectedIndex,
        data: { commandId: command.id },
      },
      [
        el("span", { class: "palette-option-icon", ariaHidden: true }, [lucideIcon(command.icon ?? "command", 16)]),
        el("span", { class: "palette-option-label" }, [command.label]),
        el("span", { class: "palette-option-group" }, [
          command.group === "views"
            ? i18n.t("palette-group-views")
            : command.group === "settings"
              ? i18n.t("palette-group-settings")
              : i18n.t("palette-group-commands"),
        ]),
        command.shortcut
          ? el("kbd", { class: "palette-shortcut" }, [shortcutLabel(i18n, command.shortcut)])
          : null,
      ],
    );
    option.addEventListener("click", () => execute(command, i18n, rerender, setError));
    list.append(option);
  });
  if (filtered.length === 0) {
    list.append(el("p", { class: "palette-empty" }, [i18n.t("palette-empty")]));
    input.removeAttribute("aria-activedescendant");
  } else {
    input.setAttribute("aria-activedescendant", optionDomId(selectedIndex));
    input.setAttribute("aria-expanded", "true");
    list.children[selectedIndex]?.scrollIntoView({ block: "nearest" });
  }
  dialog.dataset["filtered"] = String(filtered.length);
}

function renderPalette(
  commands: PaletteCommand[],
  i18n: I18n,
  rerender: () => void,
  setError: (text: string) => void,
): HTMLElement {
  const backdrop = el("div", { class: "overlay-backdrop", id: "command-palette" });
  const dialog = el("div", {
    class: "command-dialog",
    role: "dialog",
    ariaModal: true,
    ariaLabel: i18n.t("palette-title"),
  });
  const titleId = "palette-title";
  dialog.setAttribute("aria-labelledby", titleId);
  const close = el("button", {
    type: "button",
    class: "overlay-close",
    id: "palette-close",
    ariaLabel: i18n.t("shortcuts-close"),
    title: i18n.t("shortcuts-close"),
  }, ["×"]);
  close.addEventListener("click", () => closeOverlays(rerender));
  const input = el("input", {
    id: "palette-input",
    type: "text",
    role: "combobox",
    class: "palette-input",
    ariaLabel: i18n.t("palette-placeholder"),
    ariaControls: "palette-listbox",
    ariaExpanded: true,
    ariaRequired: false,
  });
  input.setAttribute("aria-autocomplete", "list");
  input.autocomplete = "off";
  input.spellcheck = false;
  input.placeholder = i18n.t("palette-placeholder");
  input.value = paletteQuery;
  const list = el("div", { id: "palette-listbox", class: "palette-list", role: "listbox" });
  const refresh = () => updatePaletteDom(dialog, input, list, commands, i18n, rerender, setError);
  input.addEventListener("input", () => {
    paletteQuery = input.value;
    selectedIndex = 0;
    refresh();
  });
  input.addEventListener("keydown", (event) => {
    const filtered = filterCommands(commands, paletteQuery);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      selectedIndex = (selectedIndex + 1) % Math.max(1, filtered.length);
      refresh();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      selectedIndex = (selectedIndex - 1 + Math.max(1, filtered.length)) % Math.max(1, filtered.length);
      refresh();
    } else if (event.key === "Enter") {
      event.preventDefault();
      const command = filtered[selectedIndex];
      if (command) execute(command, i18n, rerender, setError);
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeOverlays(rerender);
    }
  });
  dialog.addEventListener("keydown", (event) => {
    if (event.key !== "Tab") return;
    const focusable = Array.from(dialog.querySelectorAll<HTMLElement>("button, input, [tabindex='0']"));
    if (focusable.length === 0) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last?.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first?.focus();
    }
  });
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) closeOverlays(rerender);
  });
  dialog.append(
    el("div", { class: "overlay-head" }, [
      el("h2", { id: titleId, class: "overlay-title" }, [i18n.t("palette-title")]),
      close,
    ]),
    input,
    list,
    el("p", { class: "palette-hint" }, [i18n.t("palette-hint")]),
  );
  backdrop.append(dialog);
  refresh();
  return backdrop;
}

function renderShortcuts(commands: PaletteCommand[], i18n: I18n, rerender: () => void): HTMLElement {
  const backdrop = el("div", { class: "overlay-backdrop", id: "shortcut-sheet" });
  const dialog = el("div", {
    class: "command-dialog shortcut-dialog",
    role: "dialog",
    ariaModal: true,
    ariaLabel: i18n.t("shortcuts-title"),
  });
  const close = el("button", {
    type: "button",
    class: "overlay-close",
    id: "shortcuts-close",
    ariaLabel: i18n.t("shortcuts-close"),
    title: i18n.t("shortcuts-close"),
  }, ["×"]);
  close.addEventListener("click", () => closeOverlays(rerender));
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      closeOverlays(rerender);
    }
    if (event.key === "Tab") {
      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>("button, a[href], input"));
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last?.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first?.focus();
      }
    }
  });
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) closeOverlays(rerender);
  });
  const list = el("dl", { class: "shortcut-list" });
  const rows = commands.filter((command) => command.shortcut);
  rows.push(
    {
      id: "builtin.palette",
      label: i18n.t("shortcut-open-palette"),
      keywords: [],
      group: "commands",
      shortcut: "Mod+K",
      run: () => undefined,
    },
    {
      id: "builtin.help",
      label: i18n.t("shortcut-help"),
      keywords: [],
      group: "commands",
      shortcut: "Shift+?",
      run: () => undefined,
    },
    {
      id: "builtin.close",
      label: i18n.t("shortcut-close"),
      keywords: [],
      group: "commands",
      shortcut: "Escape",
      run: () => undefined,
    },
  );
  for (const row of rows) {
    list.append(
      el("div", { class: "shortcut-row" }, [
        el("dt", {}, [row.label]),
        el("dd", {}, [el("kbd", {}, [shortcutLabel(i18n, row.shortcut ?? "")])]),
      ]),
    );
  }
  dialog.append(
    el("div", { class: "overlay-head" }, [
      el("h2", { class: "overlay-title" }, [i18n.t("shortcuts-title")]),
      close,
    ]),
    el("p", { class: "intro" }, [i18n.t("shortcuts-intro")]),
    list,
  );
  backdrop.append(dialog);
  queueMicrotask(() => close.focus());
  return backdrop;
}

export function renderCommandOverlays(
  commands: PaletteCommand[],
  i18n: I18n,
  rerender: () => void,
  setError: (text: string) => void,
): HTMLElement | null {
  if (paletteOpen) {
    const node = renderPalette(commands, i18n, rerender, setError);
    queueMicrotask(() => {
      const input = document.getElementById("palette-input");
      if (input instanceof HTMLInputElement) {
        input.focus();
        input.setSelectionRange(input.value.length, input.value.length);
      }
    });
    return node;
  }
  if (shortcutsOpen) return renderShortcuts(commands, i18n, rerender);
  return null;
}


function nativeAccelerator(shortcut: string): string | undefined {
  if (shortcut === "Shift+?") return "Shift+/";
  const mapped = shortcut.replace("Mod", "CmdOrCtrl");
  if (mapped.startsWith("CmdOrCtrl+,")) return mapped;
  return mapped;
}

export function nativeMenuModel(commands: PaletteCommand[], i18n: I18n): unknown {
  const commandItem = (command: PaletteCommand) => ({
    kind: "command",
    id: command.id,
    label: command.label,
    ...(command.shortcut ? { accelerator: nativeAccelerator(command.shortcut) } : {}),
  });
  const forMenu = (menu: CommandMenu) => commands.filter((command) => command.menu === menu).map(commandItem);
  return {
    menus: [
      {
        label: i18n.t("menu-file"),
        items: [
          ...forMenu("file"),
          { kind: "separator" },
          { kind: "native", id: "quit", label: i18n.t("menu-quit") },
        ],
      },
      {
        label: i18n.t("menu-edit"),
        items: [
          { kind: "native", id: "undo", label: i18n.t("menu-undo") },
          { kind: "native", id: "redo", label: i18n.t("menu-redo") },
          { kind: "separator" },
          { kind: "native", id: "cut", label: i18n.t("menu-cut") },
          { kind: "native", id: "copy", label: i18n.t("menu-copy") },
          { kind: "native", id: "paste", label: i18n.t("menu-paste") },
          { kind: "native", id: "select_all", label: i18n.t("menu-select-all") },
        ],
      },
      { label: i18n.t("menu-view"), items: forMenu("view") },
      {
        label: i18n.t("menu-window"),
        items: [
          { kind: "native", id: "minimize", label: i18n.t("menu-minimize") },
          { kind: "native", id: "zoom", label: i18n.t("menu-zoom") },
          { kind: "separator" },
          { kind: "native", id: "close_window", label: i18n.t("menu-close-window") },
        ],
      },
      { label: i18n.t("menu-help"), items: forMenu("help") },
    ],
  };
}

let lastNativeMenu = "";

export function syncNativeMenu(commands: PaletteCommand[], i18n: I18n): void {
  if (typeof window === "undefined" || !window.__TAURI_INTERNALS__) return;
  const model = nativeMenuModel(commands, i18n);
  const serialized = JSON.stringify(model);
  if (serialized === lastNativeMenu) return;
  lastNativeMenu = serialized;
  void window.__TAURI_INTERNALS__.invoke("install_app_menu", { model }).catch(() => {
    lastNativeMenu = "";
  });
}
