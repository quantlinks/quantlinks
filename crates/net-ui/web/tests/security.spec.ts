// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { BASE_URL, E2E_TOKEN, clickNav, openApp, requestWithHost, stripIsolation } from "./helpers";

function subscribeEvents(value: unknown): Array<{ sequence: number }> {
  if (typeof value !== "object" || value === null || !("result" in value)) {
    throw new Error("subscribe response missing result array");
  }
  const result = value.result;
  if (!Array.isArray(result)) throw new Error("subscribe response missing result array");
  const events: Array<{ sequence: number }> = [];
  for (const event of result) {
    const record: unknown = event;
    if (typeof record !== "object" || record === null || !("sequence" in record)) {
      throw new Error("subscribe event missing sequence");
    }
    const sequence: unknown = record.sequence;
    if (typeof sequence !== "number") throw new Error("subscribe event missing sequence");
    events.push({ sequence });
  }
  return events;
}

function delegationIds(value: unknown): string[] {
  if (typeof value !== "object" || value === null || !("result" in value)) {
    throw new Error("list_delegations response missing delegations");
  }
  const result = value.result;
  if (typeof result !== "object" || result === null || !("delegations" in result)) {
    throw new Error("list_delegations response missing delegations");
  }
  const delegations = result.delegations;
  if (!Array.isArray(delegations)) throw new Error("list_delegations response missing delegations");
  const ids: string[] = [];
  for (const item of delegations) {
    const record: unknown = item;
    if (typeof record !== "object" || record === null || !("id" in record)) {
      throw new Error("delegation missing id");
    }
    const id: unknown = record.id;
    if (typeof id !== "string") throw new Error("delegation missing id");
    ids.push(id);
  }
  return ids;
}

function diagnosticsLogs(value: unknown): unknown {
  if (typeof value !== "object" || value === null || !("result" in value)) {
    throw new Error("diagnostics response missing logs");
  }
  const result = value.result;
  if (typeof result !== "object" || result === null || !("logs" in result)) {
    throw new Error("diagnostics response missing logs");
  }
  return result.logs;
}

declare global {
  interface Window {
    __inlineScriptRan?: boolean;
  }
}

test.describe("security boundary", () => {
  test("CSP is strict and no inline script executes", async ({ page }) => {
    const response = await page.request.get(`${BASE_URL}/`);
    expect(response.status()).toBe(200);
    const csp = response.headers()["content-security-policy"] ?? "";
    expect(csp).toContain("default-src 'self'");
    expect(csp).toContain("script-src 'self'");
    expect(csp).toContain("connect-src 'self'");
    expect(csp).toContain("object-src 'none'");
    expect(csp).toContain("frame-ancestors 'none'");
    expect(csp).not.toContain("unsafe-inline");
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toContain("http://");
    expect(csp).not.toContain("https://");
    expect(response.headers()["x-content-type-options"]).toBe("nosniff");
    expect(response.headers()["referrer-policy"]).toBe("no-referrer");

    const html = await response.text();
    expect(html).not.toMatch(/<script(?![^>]*\bsrc=)/i);
    expect(html).not.toMatch(/\son[a-z]+=/i);
    expect(html).not.toContain("http://");
    expect(html).not.toContain("https://");

    await openApp(page);
    const inlineRan = await page.evaluate(async () => {
      const script = document.createElement("script");
      script.textContent = "window.__inlineScriptRan = true;";
      document.head.append(script);
      await new Promise((resolve) => setTimeout(resolve, 50));
      return Boolean(window.__inlineScriptRan);
    });
    expect(inlineRan).toBe(false);
  });

  test("renderer network calls stay same-origin local asset/API requests", async ({ page }) => {
    const requests: Array<{ url: string; method: string }> = [];
    page.on("request", (request) => requests.push({ url: request.url(), method: request.method() }));
    await openApp(page);
    for (const route of ["network", "diagnostics", "settings", "docs"]) {
      await clickNav(page, route);
      await expect(page.locator("#main-content .surface")).toBeVisible();
    }
    expect(requests.length).toBeGreaterThan(0);
    for (const request of requests) {
      const parsed = new URL(request.url);
      expect(parsed.origin).toBe(BASE_URL);
      expect(
        parsed.pathname.startsWith("/api/") ||
          ["/", "/app.js", "/app.css", "/index.html"].includes(parsed.pathname) ||
          parsed.pathname.startsWith("/fonts/"),
      ).toBe(true);
      if (parsed.pathname.startsWith("/api/")) {
        expect(request.method).toBe("POST");
      }
    }
    const apiRequests = requests.filter((request) => new URL(request.url).pathname.startsWith("/api/"));
    expect(apiRequests.length).toBeGreaterThan(0);
  });

  test("web API enforces launch token, Origin, Host, and rejects cookies", async ({ request }) => {
    const base = BASE_URL;
    const noToken = await request.post(`${base}/api/status`, {
      headers: { Origin: base, "Content-Type": "application/json" },
      data: {},
    });
    expect(noToken.status()).toBe(403);

    const wrongToken = await request.post(`${base}/api/status`, {
      headers: {
        Origin: base,
        Authorization: "Bearer wrong-token",
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(wrongToken.status()).toBe(403);

    const wrongOrigin = await request.post(`${base}/api/status`, {
      headers: {
        Origin: "http://evil.example",
        Authorization: `Bearer ${E2E_TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(wrongOrigin.status()).toBe(403);

    const cookie = await request.post(`${base}/api/status`, {
      headers: {
        Origin: base,
        Cookie: "session=forged",
        Authorization: `Bearer ${E2E_TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(cookie.status()).toBe(403);

    const good = await request.post(`${base}/api/status`, {
      headers: {
        Origin: base,
        Authorization: `Bearer ${E2E_TOKEN}`,
        "Content-Type": "application/json",
      },
      data: {},
    });
    expect(good.status()).toBe(200);
    const goodBody: unknown = await good.json();
    expect(goodBody).toMatchObject({ ok: true });

    const session = `contract-${Date.now()}`;
    const contractHeaders = {
      Origin: base,
      Authorization: `Bearer ${E2E_TOKEN}`,
      "Content-Type": "application/json",
      "X-Quantlinks-Test-Session": session,
    };
    const subscribeAll = await request.post(`${base}/api/subscribe`, {
      headers: contractHeaders,
      data: { after_sequence: 0 },
    });
    const subscribeAllBody: unknown = await subscribeAll.json();
    expect(subscribeAllBody).toMatchObject({ ok: true });
    const subscribeAllEvents = subscribeEvents(subscribeAllBody);
    const subscribeLater = await request.post(`${base}/api/subscribe`, {
      headers: contractHeaders,
      data: { after_sequence: 2 },
    });
    const subscribeLaterEvents = subscribeEvents(await subscribeLater.json());
    expect(subscribeLaterEvents.every((event) => event.sequence > 2)).toBe(true);
    expect(subscribeLaterEvents.length).toBeGreaterThan(0);
    expect(subscribeLaterEvents.length).toBeLessThan(subscribeAllEvents.length);

    const listed = await request.post(`${base}/api/list_delegations`, {
      headers: contractHeaders,
      data: {},
    });
    expect(delegationIds(await listed.json())).toContain("delegation-001");
    const revoked = await request.post(`${base}/api/revoke_delegation`, {
      headers: contractHeaders,
      data: { delegation_id: "delegation-001", idempotency_key: "revoke-1" },
    });
    expect(await revoked.json()).toMatchObject({ ok: true, result: { revoked: true } });
    const listedAfter = await request.post(`${base}/api/list_delegations`, {
      headers: contractHeaders,
      data: {},
    });
    expect(delegationIds(await listedAfter.json())).not.toContain("delegation-001");

    const diagnostics = await request.post(`${base}/api/diagnostics`, {
      headers: contractHeaders,
      data: {},
    });
    expect(Array.isArray(diagnosticsLogs(await diagnostics.json()))).toBe(true);

    const badApiHost = await requestWithHost(`${base}/api/status`, {
      method: "POST",
      host: "evil.example:4173",
      headers: {
        Origin: base,
        Authorization: `Bearer ${E2E_TOKEN}`,
        "Content-Type": "application/json",
      },
      body: "{}",
    });
    expect(badApiHost.status).toBe(403);
    expect(badApiHost.body).toContain("Host header must match the loopback authority");

    const badStaticHost = await requestWithHost(`${base}/`, {
      method: "GET",
      host: "evil.example:4173",
    });
    expect(badStaticHost.status).toBe(403);
    expect(badStaticHost.body).toContain("Host header must match the loopback authority");
  });

  test("renderer never displays token or chain material", async ({ page }) => {
    await openApp(page);
    for (const route of ["overview", "peers-requests", "settings", "diagnostics", "docs"]) {
      await clickNav(page, route);
      const content = stripIsolation(await page.locator("body").innerText());
      expect(content).not.toContain(E2E_TOKEN);
      expect(content).not.toMatch(/bearer_token|session_chain|admin_chain|read_only_chain/i);
      expect(content).not.toMatch(/Bearer\s+[a-z0-9-]{8,}/i);
    }
    const storage = await page.evaluate(() => ({
      local: JSON.stringify(window.localStorage),
      session: JSON.stringify(window.sessionStorage),
    }));
    expect(storage.local).not.toContain(E2E_TOKEN);
    expect(storage.session).not.toContain(E2E_TOKEN);
  });

  test("bundled catalogs render without raw message ids", async ({ page }) => {
    // The frontend embeds the catalogs at build time; ensure the build carries
    // every launch locale and renders copy without raw message ids. Catalog
    // source markers and untranslated-value checks live in locale_check.rs.
    for (const locale of ["fr", "zh-CN", "ar", "es", "pseudo"]) {
      await openApp(page, { locale });
      const text = stripIsolation(await page.locator("body").innerText());
      expect(text).not.toMatch(/\b(?:nav-overview|overview-title|delegation-count)\b/);
    }
  });
});
