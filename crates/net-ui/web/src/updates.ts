// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { BUILD_VERSION } from "../.generated/content";
import type { NetApiClient } from "./api";
import { el } from "./dom";
import type { I18n } from "./i18n";

const FEED_KEY = "quantlinks.ui.update-feed.v1";
const DISMISSED_KEY = "quantlinks.ui.update-dismissed.v1";
const LAST_CHECK_KEY = "quantlinks.ui.update-last-check.v1";
const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;

let availableVersion = "";
let statusMessage = "";
let statusTone: "idle" | "available" | "current" | "error" = "idle";
let checking = false;
let onChange: (() => void) | null = null;

function storageGet(key: string): string {
  try {
    return window.localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}

function storageSet(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Best-effort preference storage.
  }
}

export function updateFeedUrl(): string {
  return storageGet(FEED_KEY).trim();
}

function dismissedVersion(): string {
  return storageGet(DISMISSED_KEY);
}

function setStatus(message: string, tone: typeof statusTone): void {
  statusMessage = message;
  statusTone = tone;
  onChange?.();
}

export async function checkForUpdates(
  client: NetApiClient,
  i18n: I18n,
  manual: boolean,
): Promise<void> {
  if (checking) return;
  const feed = updateFeedUrl();
  if (feed.length === 0) {
    if (manual) {
      setStatus(i18n.t("updates-source-missing"), "error");
    }
    return;
  }
  checking = true;
  if (manual) setStatus(i18n.t("updates-checking"), "idle");
  try {
    const plan = await client.planUpdate("", feed);
    storageSet(LAST_CHECK_KEY, String(Date.now()));
    const latest = plan.release_id.trim();
    if (latest.length > 0 && latest !== BUILD_VERSION) {
      availableVersion = latest;
      if (dismissedVersion() !== latest) {
        setStatus(i18n.t("updates-available", { current: BUILD_VERSION, latest }), "available");
      } else {
        setStatus(i18n.t("updates-current", { version: BUILD_VERSION }), "current");
      }
    } else {
      availableVersion = "";
      setStatus(i18n.t("updates-current", { version: BUILD_VERSION }), "current");
    }
  } catch (error) {
    if (manual) {
      const detail = error instanceof Error ? error.message : String(error);
      setStatus(i18n.t("updates-check-failed", { detail }), "error");
    }
  } finally {
    checking = false;
    onChange?.();
  }
}

export async function maybeAutoCheckUpdates(
  client: NetApiClient,
  i18n: I18n,
): Promise<void> {
  if (updateFeedUrl().length === 0) return;
  const last = Number.parseInt(storageGet(LAST_CHECK_KEY) || "0", 10);
  if (Number.isFinite(last) && Date.now() - last < CHECK_INTERVAL_MS) return;
  await checkForUpdates(client, i18n, false);
}

export function createVersionControl(
  i18n: I18n,
  client: NetApiClient,
  rerender: () => void,
): HTMLElement {
  onChange = rerender;
  const details = el("details", { class: "version-control", id: "app-version-control" });
  const summary = el("summary", {}, [
    el("span", { class: "version-badge" }, [`v${BUILD_VERSION}`]),
  ]);
  if (availableVersion.length > 0 && dismissedVersion() !== availableVersion) {
    summary.append(el("span", { class: "version-update-dot", ariaLabel: i18n.t("updates-available-short") }, ["●"]));
  }
  details.append(summary);
  const body = el("div", { class: "version-panel" });
  body.append(
    el("p", {}, [i18n.t("updates-running", { version: BUILD_VERSION })]),
    el("p", { class: "version-feed-format" }, [i18n.t("updates-feed-label")]),
  );
  const feedInput = el("input", {
    type: "url",
    id: "update-feed-url",
    ariaLabel: i18n.t("updates-feed-label"),
  });
  feedInput.placeholder = i18n.t("updates-feed-placeholder");
  feedInput.value = updateFeedUrl();
  feedInput.addEventListener("change", () => {
    storageSet(FEED_KEY, feedInput.value.trim());
  });
  const actions = el("div", { class: "inline-actions" });
  const check = el("button", { type: "button", class: "secondary-button", id: "check-updates-button" }, [
    checking ? i18n.t("updates-checking") : i18n.t("updates-check"),
  ]);
  check.addEventListener("click", () => {
    storageSet(FEED_KEY, feedInput.value.trim());
    void checkForUpdates(client, i18n, true);
  });
  actions.append(check);
  if (availableVersion.length > 0) {
    const dismiss = el("button", { type: "button", class: "secondary-button" }, [
      i18n.t("updates-dismiss"),
    ]);
    dismiss.addEventListener("click", () => {
      storageSet(DISMISSED_KEY, availableVersion);
      setStatus(i18n.t("updates-current", { version: BUILD_VERSION }), "current");
    });
    actions.append(dismiss);
  }
  body.append(actions);
  if (statusMessage.length > 0) {
    body.append(
      el("p", { class: `version-status ${statusTone}`, role: statusTone === "error" ? "alert" : "status" }, [
        statusMessage,
      ]),
    );
  }
  const link = el("a", { class: "inline-link", href: "#/diagnostics" }, [i18n.t("updates-open-diagnostics")]);
  body.append(link);
  details.append(body);
  return details;
}
