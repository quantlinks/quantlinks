// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { clickNav, openAllPageSections, requestWithHost, stripIsolation } from "./helpers";

function hasWorkloadIds(
  value: unknown,
): value is { result: { workloads: Array<{ id: string }> } } {
  if (typeof value !== "object" || value === null || !("result" in value)) return false;
  const result = value.result;
  if (typeof result !== "object" || result === null || !("workloads" in result)) return false;
  return Array.isArray(result.workloads);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function inboundMessageIds(value: unknown): string[] {
  if (!isRecord(value) || !isRecord(value["result"])) return [];
  const messages = value["result"]["messages"];
  if (!Array.isArray(messages)) return [];
  const ids: string[] = [];
  for (const message of messages) {
    if (!isRecord(message) || message["direction"] !== "inbound") continue;
    if (typeof message["id"] !== "string") continue;
    ids.push(message["id"]);
  }
  return ids;
}

const BASE = process.env["QUANTLINKS_LIVE_URL"] ?? "http://127.0.0.1:19443";
const LIVE_CONFIGURED = Boolean(process.env["QUANTLINKS_LIVE_URL"] && process.env["QUANTLINKS_LIVE_TOKEN"]);
const TOKEN = process.env["QUANTLINKS_LIVE_TOKEN"] ?? "";
const ROLE = process.env["QUANTLINKS_LIVE_ROLE"] ?? "desktop";
const PEER_BASE = process.env["QUANTLINKS_LIVE_PEER_URL"] ?? "";
const PEER_TOKEN = process.env["QUANTLINKS_LIVE_PEER_TOKEN"] ?? "";
const PEER_ENDPOINT = process.env["QUANTLINKS_LIVE_PEER_ENDPOINT"] ?? "";
const OWN_ENDPOINT = process.env["QUANTLINKS_LIVE_ENDPOINT"] ?? "";
const TWO_NODE_CONFIGURED = Boolean(PEER_BASE && PEER_TOKEN && PEER_ENDPOINT && OWN_ENDPOINT);

const LIVE_ROUTES = [
  "overview",
  "setup",
  "messages",
  "connect",
  "peers",
  "contacts",
  "peer",
  "activity",
  "peers-requests",
  "workloads",
  "policy-resilience",
  "transfers",
  "sites",
  "media",
  "plugins",
  "network",
  "policy",
  "resilience",
  "diagnostics",
  "settings",
  "docs",
];

const WEB_API_METHODS = [
  "status",
  "explain_config",
  "plan_config",
  "apply_config",
  "plan_update",
  "apply_update",
  "diagnostics",
  "diagnostic_probes",
  "support_bundle_prepare",
  "support_bundle_write",
  "support_bundle_list",
  "support_bundle_read_agent",
  "support_invite_create",
  "support_reader_authorize",
  "support_reader_revoke",
  "telemetry_consent_grant",
  "telemetry_consent_revoke",
  "list_workloads",
  "workload_action",
  "get_operation",
  "emergency_stop",
  "shutdown",
  "log_tail",
  "subscribe",
  "doctor",
  "list_delegations",
  "revoke_delegation",
  "leak_test",
  "send_message",
  "list_messages",
  "mark_messages_read",
  "transmit_messages",
  "ingest_message_frames",
  "get_workspace",
  "mutate_contact",
  "save_profile",
  "delete_profile",
  "set_connectivity_paused",
  "read_share_link",
  "start_resource_transfer",
  "workflow_call",
  "install_plugin",
  "get_dns_policy",
  "update_dns_blocklist",
  "mutate_workspace_extras",
];

async function openLive(page: Page, locale: string, route: string): Promise<string[]> {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${BASE}/?locale=${encodeURIComponent(locale)}#token=${TOKEN}&route=${route}`);
  await expect(page.locator("#main-content .surface")).toBeVisible();
  await openAllPageSections(page);
  return errors;
}

test.describe("live Tauri bridge / netd --web E2E", () => {
  test.skip(!LIVE_CONFIGURED, "live netd --web E2E is launched by scripts/release/live-e2e.sh");

  test("shipped frontend talks to real netd --web with strict CSP and redacted token", async ({ page }) => {
    expect(TOKEN.length).toBeGreaterThan(16);
    const errors = await openLive(page, "en", "overview");
    expect(errors).toEqual([]);
    const main = page.locator("#main-content");
    await expect(main).toContainText(ROLE);
    const body = await page.locator("body").innerText();
    expect(body).not.toContain(TOKEN);
    const storage = await page.evaluate(() => ({
      local: JSON.stringify(window.localStorage),
      session: JSON.stringify(window.sessionStorage),
      hash: window.location.hash,
    }));
    expect(storage.local).not.toContain(TOKEN);
    expect(storage.session).not.toContain(TOKEN);
    expect(storage.hash).not.toContain(TOKEN);
    expect(page.url()).not.toContain("token=");
  });

  test("service-backed workloads, locales, RTL/CJK, and accessibility basics work live", async ({ page }) => {
    await openLive(page, "en", "transfers");
    await expect(page.locator("#main-content")).toContainText("blob-store");
    for (const route of ["sites", "media", "plugins", "diagnostics", "settings", "docs"]) {
      await clickNav(page, route);
      await expect(page.locator("#main-content .surface")).toBeVisible();
    }
    await expect(page.locator("h1")).toBeVisible();
    await expect(page.locator(".skip-link")).toHaveAttribute("href", "#main-content");
    const axeIssues = await page.evaluate(() => {
      const emptyLabels = Array.from(document.querySelectorAll("button, a, input, select"))
        .filter((element) => !element.textContent.trim() && !element.getAttribute("aria-label") && !element.getAttribute("title"))
        .length;
      return { emptyLabels };
    });
    expect(axeIssues.emptyLabels).toBe(0);

    for (const locale of ["ar", "zh-CN", "fr", "es", "pseudo"]) {
      const errors = await openLive(page, locale, "overview");
      expect(errors).toEqual([]);
      const dir = await page.locator("html").getAttribute("dir");
      expect(dir).toBe(locale === "ar" ? "rtl" : "ltr");
      const text = await page.locator("#main-content").innerText();
      expect(text).not.toMatch(/\b(?:overview-title|overview-role|nav-overview)\b/);
    }
  });

  test("every shipped UI route renders live against the real daemon", async ({ page }) => {
    for (const route of LIVE_ROUTES) {
      const errors = await openLive(page, "en", route);
      expect(errors, `route ${route} had page errors`).toEqual([]);
      await expect(page.locator("#main-content .surface")).toBeVisible();
      const text = await page.locator("#main-content").innerText();
      expect(text.trim().length, `route ${route} rendered empty`).toBeGreaterThan(0);
      expect(text).not.toMatch(/\b(?:nav-|overview-title|diagnostics-title|settings-title)[a-z-]*\b/);
    }
  });

  test("live API rejects every web method without a valid bearer token or origin", async ({ request }) => {
    const origin = BASE;
    for (const method of WEB_API_METHODS) {
      const noToken = await request.post(`${BASE}/api/${method}`, {
        headers: { Origin: origin, "Content-Type": "application/json" },
        data: {},
      });
      expect(noToken.status(), `${method} accepted without a token`).toBe(403);
      const badOrigin = await request.post(`${BASE}/api/${method}`, {
        headers: {
          Origin: "http://evil.example",
          Authorization: `Bearer ${TOKEN}`,
          "Content-Type": "application/json",
        },
        data: {},
      });
      expect(badOrigin.status(), `${method} accepted a cross-origin request`).toBe(403);
    }
  });

  test("messages composer sends and lists live daemon messages", async ({ page }) => {
    const errors = await openLive(page, "en", "peers-requests");
    expect(errors).toEqual([]);
    await page.locator("#contact-add-input").fill("moon");
    await page.locator("#contact-add-petname").fill("Moon");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact (added|updated)/i);
    await clickNav(page, "messages");
    await page.locator("#messages-body-moon").fill("live ui message from desktop");
    await page.locator("#messages-send-moon").click();
    await expect
      .poll(async () => stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText()))
      .toMatch(/Message queued\. It will send when you are connected\./);
    await expect(page.locator("#main-content")).toContainText("live ui message from desktop");
    await expect(page.locator("#main-content")).toContainText(/moon/i);
    const listed = await page.request.post(`${BASE}/api/list_messages`, {
      headers: {
        Origin: BASE,
        Authorization: `Bearer ${TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(listed.ok()).toBeTruthy();
    const listedPayload: unknown = await listed.json();
    const inboundIds = inboundMessageIds(listedPayload);
    const marked = await page.request.post(`${BASE}/api/mark_messages_read`, {
      headers: {
        Origin: BASE,
        Authorization: `Bearer ${TOKEN}`,
        "Content-Type": "application/json",
      },
      data: { message_ids: inboundIds },
    });
    expect(marked.ok(), "mark_messages_read should succeed against the live daemon").toBeTruthy();
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
  });

  test("diagnostics leak test, doctor inspect, and support bundle review work live", async ({ page }) => {
    const errors = await openLive(page, "en", "diagnostics");
    expect(errors).toEqual([]);
    await page.locator("#leak-test-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Leak test passed/i);
    await expect(page.locator(".leak-detail")).toContainText(/kill_switch_firewall/);

    await page.locator("#doctor-inspect").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Doctor result updated/i);
    await expect(page.locator("#main-content")).toContainText(/Healthy/);

    await page.locator("#support-bundle-prepare").click();
    await expect(page.locator("#support-bundle-preview")).toContainText(/service\.json/);
    await page.locator("#support-bundle-reviewer").fill("live-reviewer");
    const write = page.locator("#support-bundle-write");
    await expect(write).toBeEnabled();
    await write.click();
    await expect(page.locator("#support-bundle-written")).toContainText(/support-bundles\//);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
  });

  test("telemetry consent grant and revoke work live with owner step-up", async ({ page }) => {
    const errors = await openLive(page, "en", "diagnostics");
    expect(errors).toEqual([]);
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-expires-at").fill("2000000000000");
    await page.locator("#telemetry-step-up-passphrase").fill("live passphrase 123");
    await page.locator("#telemetry-step-up-enroll").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/passphrase enrolled/i);
    const grantButton = page.locator("#telemetry-consent-grant");
    await expect(grantButton).toBeEnabled();
    await grantButton.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
    await expect(page.locator("#main-content")).toContainText(/protocol_version,\s*platform_family/i);
    await page.locator("#telemetry-consent-revoke").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent revoked/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*No/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
  });

  test("support inbox invite, authorize, list, and revoke work live", async ({ page }) => {
    const errors = await openLive(page, "en", "diagnostics");
    expect(errors).toEqual([]);
    const recipient = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const reader = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    await page.locator("#support-invite-recipient").fill(recipient);
    await page.locator("#support-invite-code").fill("123456");
    await page.locator("#support-invite-ttl").fill("24");
    await page.locator("#support-invite-create").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Invite created/i);

    await page.locator("#support-reader-id").fill(reader);
    await page.locator("#support-reader-scopes").fill("list,read");
    await page.locator("#support-reader-ttl").fill("24");
    await page.locator("#support-reader-authorize").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Reader authorized/i);
    await page.locator("#support-bundle-list").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/List bundles/i);
    await page.locator("#support-reader-revoke").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Reader revoked/i);
    await expect(page.locator("#main-content")).toContainText(/Authorized readers\s*0/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
  });

  test("browser adds a live second daemon and delivers a message across the mesh", async ({ page, request }) => {
    test.skip(!TWO_NODE_CONFIGURED, "two-node live environment is launched by scripts/release/live-e2e.sh");
    const errors = await openLive(page, "en", "peers-requests");
    expect(errors).toEqual([]);
    await page.locator("#contact-add-input").fill(PEER_ENDPOINT);
    await page.locator("#contact-add-petname").fill("Live Peer");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact (added|updated)/i);
    await expect(page.locator("#contact-list")).toContainText("Live Peer");
    await clickNav(page, "messages");
    if ((await page.locator(`#messages-body-${PEER_ENDPOINT}`).count()) === 0) {
      await page.locator(`#conversation-${PEER_ENDPOINT}`).click();
    }
    await page.locator(`#messages-body-${PEER_ENDPOINT}`).fill("live two-node browser message");
    await page.locator(`#messages-send-${PEER_ENDPOINT}`).click();
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
    await expect
      .poll(
        async () => {
          const response = await request.post(`${PEER_BASE}/api/list_messages`, {
            headers: {
              Origin: PEER_BASE,
              Authorization: `Bearer ${PEER_TOKEN}`,
              "Content-Type": "application/json",
            },
            data: {},
          });
          if (!response.ok()) return false;
          const payload: unknown = await response.json();
          if (!isRecord(payload) || payload["ok"] !== true || !isRecord(payload["result"])) return false;
          const messages = payload["result"]["messages"];
          if (!Array.isArray(messages)) return false;
          return messages.some(
            (message) => isRecord(message) && message["body"] === "live two-node browser message",
          );
        },
        { timeout: 30_000 },
      )
      .toBe(true);
    await expect(page.locator("#main-content")).toContainText("live two-node browser message");
  });

  test("network direct apply refreshes generation and emergency stop completes", async ({ page }) => {
    const errors = await openLive(page, "en", "network");
    expect(errors).toEqual([]);
    await page.locator("#network-draft-toml").fill("[network]\nmax_peers = 40\n");
    await expect(page.getByRole("checkbox", { name: /I reviewed|I confirm/i })).toHaveCount(0);
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);

    await clickNav(page, "settings");
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await page.locator("#setting-network-max_peers").fill("48");
    await page.locator("#settings-apply-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);

    await clickNav(page, "network");
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await page.locator("#network-emergency-stop").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Emergency stop completed/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
  });

  test("live API enforces Host/Origin/token and returns real daemon workloads", async ({ request }) => {
    const origin = BASE;
    const noToken = await request.post(`${BASE}/api/list_workloads`, {
      headers: { Origin: origin, "Content-Type": "application/json" },
      data: {},
    });
    expect(noToken.status()).toBe(403);
    const wrongCookie = await request.post(`${BASE}/api/list_workloads`, {
      headers: {
        Origin: origin,
        Authorization: `Bearer ${TOKEN}`,
        Cookie: "session=forged",
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(wrongCookie.status()).toBe(403);
    const badHost = `evil.example:${new URL(BASE).port || "80"}`;
    const badApiHost = await requestWithHost(`${BASE}/api/list_workloads`, {
      method: "POST",
      host: badHost,
      headers: {
        Origin: origin,
        Authorization: `Bearer ${TOKEN}`,
        "Content-Type": "application/json",
      },
      body: "{}",
    });
    expect(badApiHost.status).toBe(403);
    const badStaticHost = await requestWithHost(`${BASE}/`, {
      method: "GET",
      host: badHost,
    });
    expect(badStaticHost.status).toBe(403);
    const good = await request.post(`${BASE}/api/list_workloads`, {
      headers: {
        Origin: origin,
        Authorization: `Bearer ${TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(good.status()).toBe(200);
    const payload: unknown = await good.json();
    expect(payload).toMatchObject({ ok: true });
    if (!hasWorkloadIds(payload)) throw new Error("workloads response missing result.workloads");
    const ids = payload.result.workloads.map((workload) => workload.id);
    expect(ids).toContain("control-plane");
    expect(ids).toContain("site-gateway");
    expect(ids).toContain("blob-store");
    expect(ids).toContain("plugin-host");
    const status = await request.post(`${BASE}/api/status`, {
      headers: {
        Origin: origin,
        Authorization: `Bearer ${TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(status.status()).toBe(200);
    const statusJson: unknown = await status.json();
    expect(statusJson).toMatchObject({ result: { role: ROLE } });
  });
});
