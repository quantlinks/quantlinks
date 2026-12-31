// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import {
  consumeLaunchToken,
  createClient,
  launchRouteWasRequested,
  persistLaunchToken,
} from "./api";
import { clear, el } from "./dom";
import { applyActionFeedback, clearActionErrors } from "./actionFeedback";
import { I18n, isSupportedLocale } from "./i18n";
import { friendlyErrorMessage } from "./errors";
import { createState, derivedConnectionKind, loadState, refreshLiveState } from "./state";
import { lucideIcon, type NavIconName } from "./icons";
import { parseContactLink } from "./workspace";
import { chatUnreadCount, flushReadReceipts } from "./chat";
import { renderNotificationBell } from "./workflowUi";
import {
  SURFACES,
  ensureSurfaceHelpAnchor,
  isSiteBrowserOpen,
  renderSurface,
  type ViewContext,
} from "./views";
import { BUILD_VERSION, SUPPORTED_LOCALES } from "../.generated/content";
import {
  createVersionControl,
  maybeAutoCheckUpdates,
} from "./updates";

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

const i18n = new I18n(initialLocale());
i18n.setLocale(i18n.locale.id);
const state = createState();
const client = createClient();
let loaded = false;
let lastRenderedRoute = "";
let shutdownInProgress = false;

const NAV_ITEMS: Array<{
  route: string;
  labelKey: string;
  match: string[];
  icon: NavIconName;
}> = [
  { route: "overview", labelKey: "nav-overview", match: ["overview"], icon: "layout-dashboard" },
  { route: "peers-requests", labelKey: "nav-peers-requests", match: ["peers-requests"], icon: "users" },
  { route: "messages", labelKey: "nav-messages", match: ["messages"], icon: "message-square" },
  { route: "files", labelKey: "nav-files", match: ["files"], icon: "folder" },
  { route: "connect", labelKey: "nav-connect", match: ["connect"], icon: "plug" },
  { route: "network", labelKey: "nav-network", match: ["network"], icon: "network" },
  { route: "workloads", labelKey: "nav-workloads", match: ["workloads", "transfers", "sites", "media", "plugins"], icon: "layers" },
  { route: "policy-resilience", labelKey: "nav-policy-resilience", match: ["policy-resilience", "policy", "resilience"], icon: "shield-check" },
  { route: "diagnostics", labelKey: "nav-diagnostics", match: ["diagnostics"], icon: "activity" },
  { route: "settings", labelKey: "nav-settings", match: ["settings"], icon: "settings" },
  { route: "setup", labelKey: "nav-setup", match: ["setup"], icon: "rocket" },
  { route: "docs", labelKey: "nav-docs", match: ["docs"], icon: "book-open" },
];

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

async function waitForAppsToStop(deadline = Date.now() + 15_000): Promise<boolean> {
  try {
    await client.getNodeStatus();
  } catch {
    return true;
  }
  if (Date.now() >= deadline) return false;
  await new Promise((resolve) => window.setTimeout(resolve, 150));
  return waitForAppsToStop(deadline);
}

function showShutdownComplete(): void {
  window.close();
  clear(rootNode);
  document.title = i18n.t("shutdown-complete-title");
  rootNode.append(
    el("main", { id: "shutdown-complete", class: "shutdown-complete", role: "status" }, [
      el("h1", {}, [i18n.t("shutdown-complete")]),
      el("p", {}, [i18n.t("shutdown-complete-hint")]),
    ]),
  );
}

async function shutdownAll(): Promise<void> {
  if (shutdownInProgress) return;
  shutdownInProgress = true;
  if (liveTimer !== null) {
    window.clearInterval(liveTimer);
    liveTimer = null;
  }
  state.error = "";
  state.notice = i18n.t("shutdown-progress");
  render();
  try {
    const response = await client.shutdown();
    if (!response.completed) {
      throw new Error(i18n.t("shutdown-incomplete"));
    }
    const stopped = await waitForAppsToStop();
    if (!stopped) {
      throw new Error(i18n.t("shutdown-timeout"));
    }
    showShutdownComplete();
  } catch (error) {
    shutdownInProgress = false;
    state.notice = "";
    const message = error instanceof Error ? error.message : String(error);
    state.error = friendlyErrorMessage(message, i18n);
    render();
    startLiveRefresh();
  }
}

function updateUnreadIndicators(): void {
  const unread = chatUnreadCount(state);
  document.title = unread > 0 ? `(${unread}) ${i18n.t("app-title")}` : i18n.t("app-title");
  const messagesLink = document.querySelector<HTMLAnchorElement>(
    '.app-nav a[data-route="messages"]',
  );
  if (messagesLink) {
    let badge = messagesLink.querySelector<HTMLElement>("#nav-messages-unread");
    if (unread > 0) {
      if (!badge) {
        badge = el("span", { class: "nav-unread", id: "nav-messages-unread" }, [String(unread)]);
        messagesLink.append(badge);
      }
      badge.textContent = String(unread);
      badge.setAttribute("aria-label", i18n.t("chat-unread-count", { count: unread }));
    } else if (badge) {
      badge.remove();
    }
  }
  const banner = document.getElementById("new-message-indicator");
  if (banner instanceof HTMLElement) {
    banner.classList.toggle("empty", unread === 0);
    banner.replaceChildren();
    if (unread > 0) {
      banner.append(
        el("a", { class: "inline-link", href: "#/messages" }, [
          `${i18n.t("nav-messages")} · ${i18n.t("chat-unread-count", { count: unread })}`,
        ]),
      );
    }
  }
}

async function acknowledgeOpenConversations(ctx: ViewContext): Promise<void> {
  const peers = Array.from(
    document.querySelectorAll<HTMLDetailsElement>('details[id^="section-messages-contact-"]'),
  )
    .filter((details) => details.open)
    .map((details) => details.dataset["contactPeer"] ?? "")
    .filter((peer) => peer.length > 0);
  if (peers.length === 0) return;
  const results = await Promise.all(peers.map((peer) => flushReadReceipts(ctx, peer)));
  if (results.some(Boolean) && currentRoute().route === "messages") render();
}

const NOTICE_TIMEOUT_MS = 5_000;
let noticeTimer: number | null = null;
let scheduledNotice = "";

function clearNoticeTimer(): void {
  if (noticeTimer !== null) {
    window.clearTimeout(noticeTimer);
    noticeTimer = null;
  }
}

function scheduleNoticeAutoDismiss(): void {
  if (state.notice === scheduledNotice && noticeTimer !== null) return;
  clearNoticeTimer();
  scheduledNotice = state.notice;
  if (state.notice.length === 0) return;
  const text = state.notice;
  noticeTimer = window.setTimeout(() => {
    noticeTimer = null;
    if (state.notice !== text) return;
    state.notice = "";
    scheduledNotice = "";
    const region = document.getElementById("notice-region");
    if (region instanceof HTMLElement) {
      region.className = "notice empty";
      region.replaceChildren();
    }
  }, NOTICE_TIMEOUT_MS);
}

function dismissalButton(target: "notice" | "error"): HTMLButtonElement {
  const button = el(
    "button",
    {
      type: "button",
      class: "notification-dismiss",
      id: `${target}-dismiss`,
      ariaLabel: i18n.t("notice-dismiss"),
      title: i18n.t("notice-dismiss"),
    },
    ["×"],
  );
  button.addEventListener("click", () => {
    if (target === "notice") {
      state.notice = "";
      clearNoticeTimer();
      scheduledNotice = "";
    } else {
      state.error = "";
    }
    const region = document.getElementById(`${target}-region`);
    if (region instanceof HTMLElement) {
      region.className = target === "notice" ? "notice empty" : "error-banner empty";
      region.replaceChildren();
    }
  });
  return button;
}

function render(): void {
  persistLaunchToken();
  const scrollState = new Map<string, { top: number; left: number }>();
  for (const node of document.querySelectorAll<HTMLElement>("[data-scroll-key]")) {
    const key = node.dataset["scrollKey"];
    if (key) scrollState.set(key, { top: node.scrollTop, left: node.scrollLeft });
  }
  const windowScroll = { x: window.scrollX, y: window.scrollY };
  const activeElement = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const activeId = activeElement?.id ?? "";
  const activeFocusKey = activeElement?.dataset["focusKey"] ?? "";
  const hadFocus = activeElement !== null && activeElement !== document.body;
  const { route, docAnchor: requestedDocAnchor } = currentRoute();
  const routeChanged = route !== lastRenderedRoute;
  if (routeChanged) clearActionErrors();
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
    el("span", { class: "brand-mark", ariaHidden: true }, [lucideIcon("waypoints", 22)]),
    el("span", { class: "brand-name" }, [i18n.t("app-title")]),
  ]);

  const localeId = "language-select";
  const localeSelect = el("select", {
    id: localeId,
    name: "locale",
    ariaLabel: i18n.t("locale-label"),
    data: { helpAnchor: "control-locale" },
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
  const connectionHelp = `${i18n.t(`connection-${connection}-help`)} ${i18n.t("connection-state-source")}`;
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
        href: "#/docs/control-locale",
        ariaLabel: i18n.t("help-link-aria", { control: i18n.t("locale-label") }),
        data: { helpAnchor: "control-locale", helpControl: "locale-label", focusKey: "help:control-locale:locale-label" },
      },
      ["?"],
    ),
  ]);

  const shutdownButton = el(
    "button",
    {
      type: "button",
      id: "shutdown-all-button",
      class: "danger-button shutdown-button",
      title: i18n.t("shutdown-button-hint"),
      disabled: shutdownInProgress,
    },
    [shutdownInProgress ? i18n.t("shutdown-progress") : i18n.t("shutdown-button")],
  );
  shutdownButton.addEventListener("click", () => {
    void shutdownAll();
  });

  const header = el("header", { class: "app-header" }, [
    connectionBadge,
    el("div", { class: "header-status" }, [
      renderNotificationBell(context),
      createVersionControl(i18n, client, () => render()),
      localeWrap,
      shutdownButton,
    ]),
  ]);

  const nav = el("nav", { class: "app-nav", ariaLabel: i18n.t("nav-label") });
  const navList = el("ul", { class: "nav-tabs nav-tabs-primary" });
  for (const item of NAV_ITEMS) {
    const isActive = item.match.includes(route);
    const label = i18n.t(item.labelKey);
    const link = el(
      "a",
      {
        href: `#/${item.route}`,
        ...(isActive ? { ariaCurrent: "page" as const } : {}),
        class: isActive ? "nav-link active" : "nav-link",
        title: label,
        data: { route: item.route, focusKey: `nav:${item.route}` },
      },
      [lucideIcon(item.icon, 20), el("span", { class: "nav-label" }, [label])],
    );
    if (item.route === "messages") {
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
  }
  nav.append(navList);

  const notice = el("div", {
    id: "notice-region",
    class: state.notice ? "notice" : "notice empty",
    role: "status",
    ariaLive: "polite",
  }, state.notice ? [el("span", { class: "notification-text" }, [state.notice]), dismissalButton("notice")] : []);
  const error = el("div", {
    id: "error-region",
    class: state.error ? "error-banner" : "error-banner empty",
    role: "alert",
    ariaLive: "assertive",
  }, state.error ? [el("span", { class: "notification-text" }, [state.error]), dismissalButton("error")] : []);
  scheduleNoticeAutoDismiss();

  const main = el("main", { id: "main-content", class: "app-main", tabIndex: -1 });
  if (!loaded) {
    main.append(el("p", { class: "loading" }, [i18n.t("loading")]));
  } else {
    main.append(renderSurface(route, docAnchor, context));
    void maybeAutoCheckUpdates(client, i18n);
  }

  const footer = el("footer", { class: "app-footer" }, [
    el("p", { class: "footer-meta" }, [i18n.t("footer-build", { version: BUILD_VERSION })]),
  ]);

  const githubLink = el(
    "a",
    {
      class: "rail-link",
      id: "github-link",
      href: ["https:", "", "github.com", "quantlinks", "quantlinks"].join("/"),
      ariaLabel: i18n.t("github-link-label"),
      title: i18n.t("github-link-label"),
      data: { helpAnchor: "control-github", helpControl: "github-link" },
    },
    [lucideIcon("github", 18), el("span", { class: "nav-label" }, [i18n.t("github-link-label")])],
  );
  githubLink.target = "_blank";
  githubLink.rel = "noopener noreferrer";
  const rail = el("aside", { class: "app-rail" }, [brand, nav, githubLink]);
  const newMessageIndicator = el("div", {
    id: "new-message-indicator",
    class: chatUnreadCount(state) > 0 ? "new-message-indicator" : "new-message-indicator empty",
    role: "status",
    ariaLive: "polite",
  });
  const workspace = el("div", { class: "app-workspace" }, [
    header,
    newMessageIndicator,
    notice,
    error,
    main,
    footer,
  ]);
  clear(rootNode);
  rootNode.append(skip, rail, workspace);
  applyActionFeedback();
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
  if (routeChanged) {
    window.scrollTo(0, 0);
  } else {
    window.scrollTo(windowScroll.x, windowScroll.y);
  }
  if (route === "docs" && docAnchor) {
    const target = document.getElementById(`doc-${docAnchor}`);
    target?.scrollIntoView({ block: "start" });
  }
  updateUnreadIndicators();
  if (route === "messages" && document.visibilityState === "visible") {
    void acknowledgeOpenConversations(context);
  }
}

window.addEventListener("hashchange", () => {
  state.error = "";
  clearActionErrors();
  render();
});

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

function isShutdownInProgress(): boolean {
  return shutdownInProgress;
}

let liveTimer: number | null = null;
let liveRefreshFailures = 0;
let liveRefreshErrorActive = false;
function startLiveRefresh(): void {
  if (liveTimer !== null) return;
  liveTimer = window.setInterval(() => {
    if (isShutdownInProgress()) return;
    const route = currentRoute().route;
    if ((route === "sites" || route === "workloads") && isSiteBrowserOpen()) return;
    const composingOnMessages = route === "messages" && isEditableFocus();
    if (state.setupBusy || state.dashboardBusy || (isEditableFocus() && !composingOnMessages)) return;
    void (async () => {
      const result = await refreshLiveState(client, state);
      if (isShutdownInProgress()) return;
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
      if (result.changed) {
        updateUnreadIndicators();
        if (!isEditableFocus() || currentRoute().route === "messages") render();
      }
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
