// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { consumeLaunchToken, createClient, launchRouteWasRequested } from "./api";
import { clear, el } from "./dom";
import { I18n, isSupportedLocale } from "./i18n";
import { friendlyErrorMessage } from "./errors";
import { createState, derivedConnectionKind, loadState, refreshLiveState } from "./state";
import { parseContactLink } from "./workspace";
import { chatUnreadCount, flushReadReceipts } from "./chat";
import {
  MORE_NAV_ROUTES,
  PRIMARY_NAV_ROUTES,
  SURFACES,
  ensureSurfaceHelpAnchor,
  renderSurface,
  type ViewContext,
} from "./views";
import { BUILD_VERSION, SUPPORTED_LOCALES } from "../.generated/content";

const STORAGE_LOCALE_KEY = "quantlinks.ui.locale";
const root = document.getElementById("app");

if (!root) {
  throw new Error("UI root element is missing");
}
const rootNode: HTMLElement = root;

consumeLaunchToken();

function initialLocale(): string {
  const params = new URLSearchParams(window.location.search);
  const fromQuery = params.get("locale");
  if (fromQuery && isSupportedLocale(fromQuery)) return fromQuery;
  try {
    const stored = window.localStorage.getItem(STORAGE_LOCALE_KEY);
    if (stored && isSupportedLocale(stored)) return stored;
  } catch {
    // Storage can be disabled; the default locale still works.
  }
  return "en";
}

let navMoreOpen = false;

function closeMoreMenu(focusSummary = false): void {
  navMoreOpen = false;
  const more = document.getElementById("nav-more");
  if (more instanceof HTMLDetailsElement && more.open) {
    more.open = false;
  }
  if (focusSummary) {
    document.getElementById("nav-more-summary")?.focus();
  }
}

document.addEventListener("click", (event) => {
  const more = document.getElementById("nav-more");
  if (
    more instanceof HTMLDetailsElement &&
    more.open &&
    event.target instanceof Node &&
    !more.contains(event.target)
  ) {
    closeMoreMenu();
  }
});

document.addEventListener("keydown", (event) => {
  const more = document.getElementById("nav-more");
  if (event.key === "Escape" && more instanceof HTMLDetailsElement && more.open) {
    event.preventDefault();
    closeMoreMenu(true);
  }
});

const i18n = new I18n(initialLocale());
i18n.setLocale(i18n.locale.id);
const state = createState();
const client = createClient();
let loaded = false;
let lastRenderedRoute = "";

function currentRoute(): { route: string; docAnchor: string | null } {
  const hash = window.location.hash.replace(/^#/, "");
  const path = hash.startsWith("/") ? hash.slice(1) : hash;
  const [route, extra] = path.split("/");
  if (route === "docs") {
    return { route: "docs", docAnchor: extra && extra.length > 0 ? extra : null };
  }
  const known = SURFACES.find((surface) => surface.route === route);
  return { route: known?.route ?? "overview", docAnchor: null };
}

function render(): void {
  const scrollState = new Map<string, { top: number; left: number }>();
  for (const node of document.querySelectorAll<HTMLElement>("[data-scroll-key]")) {
    const key = node.dataset["scrollKey"];
    if (key) scrollState.set(key, { top: node.scrollTop, left: node.scrollLeft });
  }
  const activeElement = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const activeId = activeElement?.id ?? "";
  const activeFocusKey = activeElement?.dataset["focusKey"] ?? "";
  const hadFocus = activeElement !== null && activeElement !== document.body;
  const { route, docAnchor: requestedDocAnchor } = currentRoute();
  const routeChanged = route !== lastRenderedRoute;
  if (routeChanged && !(MORE_NAV_ROUTES as readonly string[]).includes(route)) {
    navMoreOpen = false;
  }
  const chatLog = document.getElementById("chat-log");
  if (chatLog) {
    state.chatStickToBottom = chatLog.scrollTop + chatLog.clientHeight >= chatLog.scrollHeight - 32;
  }
  const docAnchor = requestedDocAnchor ? ensureSurfaceHelpAnchor(requestedDocAnchor) : null;

  const context: ViewContext = {
    i18n,
    state,
    client,
    rerender: render,
    setNotice: (message) => {
      state.notice = message;
      state.error = "";
    },
    setError: (message) => {
      state.error = message;
    },
  };

  const skip = el("a", { class: "skip-link", href: "#main-content" }, [i18n.t("skip-content")]);
  skip.addEventListener("click", (event) => {
    event.preventDefault();
    const main = document.getElementById("main-content");
    if (main instanceof HTMLElement) {
      main.focus();
      main.scrollIntoView({ block: "start" });
    }
  });
  const brand = el("div", { class: "brand" }, [
    el("span", { class: "brand-mark", ariaHidden: true }, ["◈"]),
    el("span", { class: "brand-name" }, [i18n.t("app-title")]),
  ]);

  const localeId = "language-select";
  const localeSelect = el("select", {
    id: localeId,
    name: "locale",
    ariaLabel: i18n.t("locale-label"),
    data: { helpAnchor: "localization" },
  });
  for (const locale of SUPPORTED_LOCALES) {
    const option = el("option", { value: locale.id }, [i18n.t(locale.labelKey)]);
    if (locale.id === i18n.locale.id) option.selected = true;
    localeSelect.append(option);
  }
  localeSelect.addEventListener("change", () => {
    const next = localeSelect.value;
    i18n.setLocale(next);
    try {
      window.localStorage.setItem(STORAGE_LOCALE_KEY, next);
    } catch {
      // Storage can be disabled; switching locale still works for this session.
    }
    state.notice = i18n.t("locale-changed");
    render();
    const select = document.getElementById(localeId);
    if (select instanceof HTMLSelectElement) {
      select.focus();
    }
  });

  const connection = state.status ? derivedConnectionKind(state) : "blocked";
  const connectionHelp = i18n.t(`connection-${connection}-help`);
  const connectionBadge = el(
    "span",
    {
      class: `connection-badge connection-${connection}`,
      role: "status",
      title: connectionHelp,
      ariaLabel: i18n.t("connection-status-aria", {
        state: `${i18n.t(`connection-${connection}`)}. ${connectionHelp}`,
      }),
      data: { connectionState: connection },
    },
    [i18n.t(`connection-${connection}`)],
  );

  const localeWrap = el("div", { class: "locale-wrap" }, [
    el("label", { class: "field-label", for: localeId }, [i18n.t("locale-label")]),
    localeSelect,
    el(
      "a",
      {
        class: "help-link",
        href: "#/docs/localization",
        ariaLabel: i18n.t("help-link-aria", { control: i18n.t("locale-label") }),
        data: { helpAnchor: "localization", focusKey: "help:localization:locale-label" },
      },
      ["?"],
    ),
  ]);

  const header = el("header", { class: "app-header" }, [
    brand,
    el("div", { class: "header-status" }, [connectionBadge, localeWrap]),
  ]);

  const nav = el("nav", { class: "app-nav", ariaLabel: i18n.t("nav-label") });
  const navList = el("ul");
  const surfaceByRoute = new Map(SURFACES.map((surface) => [surface.route, surface]));
  const appendNavLink = (routeName: string): void => {
    const surface = surfaceByRoute.get(routeName);
    if (!surface) return;
    const isActive = surface.route === route;
    const link = el(
      "a",
      {
        href: `#/${surface.route}`,
        ...(isActive ? { ariaCurrent: "page" as const } : {}),
        class: isActive ? "nav-link active" : "nav-link",
        data: { route: surface.route, focusKey: `nav:${surface.route}` },
      },
      [i18n.t(surface.navKey)],
    );
    if (routeName === "messages") {
      const unread = chatUnreadCount(state);
      if (unread > 0) {
        link.append(
          el("span", { class: "nav-unread", id: "nav-messages-unread", ariaLabel: i18n.t("chat-unread-count", { count: unread }) }, [
            String(unread),
          ]),
        );
      }
    }
    navList.append(el("li", {}, [link]));
  };
  for (const routeName of PRIMARY_NAV_ROUTES) {
    appendNavLink(routeName);
  }
  const moreActive = (MORE_NAV_ROUTES as readonly string[]).includes(route);
  const moreDetails = el("details", {
    class: "nav-more",
    id: "nav-more",
  });
  moreDetails.open = navMoreOpen;
  moreDetails.addEventListener("toggle", () => {
    navMoreOpen = moreDetails.open;
  });
  moreDetails.addEventListener("click", (event) => {
    if (event.target instanceof Element && event.target.closest("a")) {
      closeMoreMenu();
    }
  });
  moreDetails.append(
    el(
      "summary",
      {
        id: "nav-more-summary",
        class: moreActive ? "nav-link active" : "nav-link",
      },
      [i18n.t("nav-more")],
    ),
  );
  const moreList = el("ul", { class: "nav-more-list" });
  for (const routeName of MORE_NAV_ROUTES) {
    const surface = surfaceByRoute.get(routeName);
    if (!surface) continue;
    const isActive = surface.route === route;
    const link = el(
      "a",
      {
        href: `#/${surface.route}`,
        ...(isActive ? { ariaCurrent: "page" as const } : {}),
        class: isActive ? "nav-link active" : "nav-link",
        data: { route: surface.route, focusKey: `nav:${surface.route}` },
      },
      [i18n.t(surface.navKey)],
    );
    moreList.append(el("li", {}, [link]));
  }
  moreDetails.append(moreList);
  navList.append(el("li", { class: "nav-more-item" }, [moreDetails]));
  nav.append(navList);

  const notice = el("div", {
    id: "notice-region",
    class: state.notice ? "notice" : "notice empty",
    role: "status",
    ariaLive: "polite",
  }, [state.notice]);
  const error = el("div", {
    id: "error-region",
    class: state.error ? "error-banner" : "error-banner empty",
    role: "alert",
    ariaLive: "assertive",
  }, [state.error]);

  const main = el("main", { id: "main-content", class: "app-main", tabIndex: -1 });
  if (!loaded) {
    main.append(el("p", { class: "loading" }, [i18n.t("loading")]));
  } else {
    main.append(renderSurface(route, docAnchor, context));
  }

  const footer = el("footer", { class: "app-footer" }, [
    el("p", { class: "footer-meta" }, [i18n.t("footer-build", { version: BUILD_VERSION })]),
  ]);

  clear(rootNode);
  rootNode.append(skip, header, nav, notice, error, main, footer);
  for (const node of rootNode.querySelectorAll<HTMLElement>("[data-scroll-key]")) {
    const key = node.dataset["scrollKey"];
    const previous = key ? scrollState.get(key) : null;
    if (!previous) continue;
    node.scrollTop = previous.top;
    node.scrollLeft = previous.left;
  }
  const restoredChatLog = document.getElementById("chat-log");
  if (restoredChatLog && state.chatStickToBottom) {
    restoredChatLog.scrollTop = restoredChatLog.scrollHeight;
  }
  const composer = document.getElementById("messages-body");
  if (composer instanceof HTMLTextAreaElement && activeId === "messages-body") {
    composer.focus();
    composer.setSelectionRange(state.messageComposerCaretStart, state.messageComposerCaretEnd);
  }

  let restored = false;
  if (activeFocusKey) {
    const target = Array.from(document.querySelectorAll<HTMLElement>("[data-focus-key]")).find(
      (node) => node.dataset["focusKey"] === activeFocusKey,
    );
    if (target) {
      target.focus();
      restored = true;
    }
  }
  if (!restored && !activeFocusKey && activeId) {
    const target = document.getElementById(activeId);
    if (target instanceof HTMLElement) {
      target.focus();
      restored = true;
    }
  }
  if (!restored && (routeChanged || activeId || activeFocusKey || hadFocus)) {
    main.focus();
  }
  lastRenderedRoute = route;
  if (route === "docs" && docAnchor) {
    const target = document.getElementById(`doc-${docAnchor}`);
    target?.scrollIntoView({ block: "start" });
  }
  if (route === "messages") {
    void flushReadReceipts(context).then((changed) => {
      if (changed && currentRoute().route === "messages") render();
      return undefined;
    });
  }
}

window.addEventListener("hashchange", () => render());

function handleDeepLink(raw: string): void {
  const trimmed = raw.trim();
  if (trimmed.length === 0) return;
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return;
  }
  if (url.protocol.toLowerCase() !== "p2p:") return;
  const host = url.hostname.toLowerCase();
  if (host === "contact") {
    try {
      parseContactLink(trimmed);
    } catch {
      state.error = i18n.t("deep-link-invalid-contact");
      render();
      return;
    }
    state.pendingContactLink = trimmed;
    state.formDrafts.contactAddLink = trimmed;
    try {
      state.formDrafts.contactAddPetname = parseContactLink(trimmed).claimedName;
    } catch {
      state.formDrafts.contactAddPetname = "";
    }
    if (window.location.hash !== "#/peers-requests") {
      window.location.hash = "#/peers-requests";
    }
    state.error = "";
    state.notice = i18n.t("deep-link-contact-loaded");
    render();
    return;
  }
  if (host === "share") {
    const id = url.pathname.replace(/^\/+/, "").trim();
    if (id.length > 0) {
      state.pendingShareId = id;
      if (window.location.hash !== "#/messages") {
        window.location.hash = "#/messages";
      }
      state.error = "";
      state.notice = i18n.t("deep-link-share-loaded", { id });
      render();
    }
    return;
  }
}

declare global {
  interface Window {
    quantlinksHandleDeepLink?: (url: string) => void;
  }
}

window.quantlinksHandleDeepLink = handleDeepLink;

function isEditableFocus(): boolean {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement)) return false;
  if (active.isContentEditable) return true;
  return active.tagName === "INPUT" || active.tagName === "TEXTAREA" || active.tagName === "SELECT";
}

let liveTimer: number | null = null;
let liveRefreshFailures = 0;
let liveRefreshErrorActive = false;
function startLiveRefresh(): void {
  if (liveTimer !== null) return;
  liveTimer = window.setInterval(() => {
    if (document.visibilityState !== "visible") return;
    const composingOnMessages = currentRoute().route === "messages" && isEditableFocus();
    if (state.setupBusy || state.dashboardBusy || (isEditableFocus() && !composingOnMessages)) return;
    void (async () => {
      const result = await refreshLiveState(client, state);
      if (result.error) {
        liveRefreshFailures += 1;
        if (liveRefreshFailures >= 2) {
          state.error = friendlyErrorMessage(result.error, i18n);
          liveRefreshErrorActive = true;
          render();
        }
        return;
      }
      liveRefreshFailures = 0;
      if (liveRefreshErrorActive) {
        state.error = "";
        liveRefreshErrorActive = false;
        render();
        return;
      }
      if (result.changed && (!isEditableFocus() || currentRoute().route === "messages")) render();
    })();
  }, 5000);
}

async function boot(): Promise<void> {
  render();
  try {
    await loadState(client, state);
    if (state.error) {
      state.error = friendlyErrorMessage(state.error, i18n);
    }
  } catch (error) {
    if (!state.error) {
      state.error = friendlyErrorMessage(
        error instanceof Error ? error.message : String(error),
        i18n,
      );
    }
  }
  loaded = true;
  const pairParam = new URLSearchParams(window.location.search).get("pair");
  if (pairParam) {
    handleDeepLink(pairParam);
  } else {
    const currentHash = window.location.hash.replace(/^#\/?/, "");
    const firstRun =
      !launchRouteWasRequested() &&
      (currentHash === "" || currentHash === "overview") &&
      !state.setup.completed &&
      !state.onboardingDismissed;
    if (firstRun) {
      loaded = true;
      window.location.hash = "#/setup";
    }
  }
  render();
  startLiveRefresh();
}

void boot();
