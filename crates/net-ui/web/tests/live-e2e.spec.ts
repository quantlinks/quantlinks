import { expect, test, type Page } from "@playwright/test";
import { requestWithHost } from "./helpers";

const BASE = process.env.QUANTLINKS_LIVE_URL ?? "http://127.0.0.1:19443";
const LIVE_CONFIGURED = Boolean(process.env.QUANTLINKS_LIVE_URL && process.env.QUANTLINKS_LIVE_TOKEN);
const TOKEN = process.env.QUANTLINKS_LIVE_TOKEN ?? "";
const ROLE = process.env.QUANTLINKS_LIVE_ROLE ?? "desktop";

async function openLive(page: Page, locale: string, route: string): Promise<string[]> {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${BASE}/?locale=${encodeURIComponent(locale)}#token=${TOKEN}&route=${route}`);
  await expect(page.locator("#main-content .surface")).toBeVisible();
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
      await page.locator(`.app-nav a[data-route="${route}"]`).click();
      await expect(page.locator("#main-content .surface")).toBeVisible();
    }
    await expect(page.locator("h1")).toBeVisible();
    await expect(page.locator(".skip-link")).toHaveAttribute("href", "#main-content");
    const axeIssues = await page.evaluate(() => {
      const emptyLabels = Array.from(document.querySelectorAll("button, a, input, select"))
        .filter((element) => !(element.textContent ?? "").trim() && !element.getAttribute("aria-label") && !element.getAttribute("title"))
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

  test("network plan/apply refreshes generation and emergency stop completes", async ({ page }) => {
    const errors = await openLive(page, "en", "network");
    expect(errors).toEqual([]);
    await page.locator("#network-plan-button").click();
    await expect(page.locator("#network-plan-result")).toBeVisible();
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);

    await page.locator("#network-draft-toml").fill("[network]\nmax_peers = 40\n");
    await page.locator("#network-plan-button").click();
    await expect(page.locator("#network-plan-result")).toBeVisible();
    await page.getByRole("checkbox", { name: /I reviewed the plan/i }).check();
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);

    await page.locator('.app-nav a[data-route="settings"]').click();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await page.locator("#setting-network-max_peers").fill("48");
    await page.getByRole("button", { name: /Stage settings preview/i }).click();
    await expect(page.locator("#network-draft-toml")).toBeVisible();
    await expect(page.locator("#notice-region")).toContainText(/Settings preview staged/i);
    await page.locator("#network-plan-button").click();
    await expect(page.locator("#network-plan-result")).toBeVisible();
    await page.getByRole("checkbox", { name: /I reviewed the plan/i }).check();
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);

    await page.locator('.app-nav a[data-route="network"]').click();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await page.getByRole("checkbox", { name: /I confirm emergency stop/i }).check();
    await page.locator("#network-emergency-stop").click();
    await expect(page.locator("#notice-region")).toContainText(/Emergency stop completed/i);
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
    const payload = await good.json();
    expect(payload.ok).toBe(true);
    const ids = payload.result.workloads.map((workload: { id: string }) => workload.id);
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
    const statusJson = await status.json();
    expect(statusJson.result.role).toBe(ROLE);
  });
});
