// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, type Page } from "@playwright/test";
import { request as httpRequest } from "node:http";

export const BASE_URL = "http://127.0.0.1:4173";
export const E2E_TOKEN = "e2e-launch-token-7f3a9c2e5b1d";

export async function requestWithHost(
  url: string,
  options: { method: string; host: string; headers?: Record<string, string>; body?: string },
): Promise<{ status: number; body: string }> {
  const parsed = new URL(url);
  return new Promise((resolve, reject) => {
    const req = httpRequest(
      {
        hostname: parsed.hostname,
        port: parsed.port,
        path: `${parsed.pathname}${parsed.search}`,
        method: options.method,
        headers: { Host: options.host, ...options.headers },
      },
      (res) => {
        const chunks: Buffer[] = [];
        res.on("data", (chunk: Buffer) => {
          chunks.push(chunk);
        });
        res.on("end", () => {
          resolve({ status: res.statusCode ?? 0, body: Buffer.concat(chunks).toString("utf8") });
        });
      },
    );
    req.on("error", reject);
    if (options.body) req.write(options.body);
    req.end();
  });
}

export async function openAllPageSections(page: Page): Promise<void> {
  await page.evaluate(() => {
    for (const details of document.querySelectorAll<HTMLDetailsElement>("details.page-section")) {
      if (!details.open) {
        details.open = true;
        details.dispatchEvent(new Event("toggle"));
      }
    }
  });
}

export async function openApp(
  page: Page,
  options: { locale?: string; route?: string; openSections?: boolean } = {},
): Promise<void> {
  const locale = options.locale ?? "en";
  const route = options.route ?? "overview";
  const errors: string[] = [];
  const testSession = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
  await page.setExtraHTTPHeaders({ "X-Quantlinks-Test-Session": testSession });
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${BASE_URL}/?locale=${encodeURIComponent(locale)}#token=${E2E_TOKEN}&route=${route}`);
  await expect(page.locator("#main-content .surface")).toBeVisible();
  if (options.openSections !== false) await openAllPageSections(page);
  expect(errors, `page errors: ${errors.join("\n")}`).toEqual([]);
}

export async function navigate(
  page: Page,
  route: string,
  options: { openSections?: boolean } = {},
): Promise<void> {
  await page.evaluate((target) => {
    window.location.hash = `#/${target}`;
  }, route);
  await expect(page.locator("#main-content .surface")).toBeVisible();
  if (options.openSections !== false) await openAllPageSections(page);
}

export function navLink(page: Page, route: string) {
  return page.locator(`.app-nav a[data-route="${route}"]`);
}

export const LEGACY_NAV_ALIASES: Record<string, string> = {
  setup: "overview",
  connect: "network",
  "peers-requests": "peers",
  activity: "peers",
  peer: "peers",
  transfers: "peers",
  media: "peers",
  files: "peers",
  sites: "workloads",
  plugins: "workloads",
  policy: "network",
  resilience: "network",
  "policy-resilience": "network",
  docs: "",
};

export function canonicalNavRoute(route: string): string {
  return LEGACY_NAV_ALIASES[route] ?? route;
}

export async function clickNav(page: Page, route: string): Promise<void> {
  const canonical = canonicalNavRoute(route);
  if (canonical === "") {
    await navigate(page, route);
    return;
  }
  if (canonical !== route) {
    await navigate(page, route);
    await expect(navLink(page, canonical)).toHaveAttribute("aria-current", "page");
    return;
  }
  await expect(navLink(page, route)).toBeVisible();
  await navLink(page, route).click();
  await expect(page).toHaveURL(new RegExp(`#/${route.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`));
  await expect(navLink(page, route)).toHaveAttribute("aria-current", "page");
  await openAllPageSections(page);
}

export async function openSection(page: Page, id: string): Promise<void> {
  const details = page.locator(`#section-${id}`);
  const open = await details.evaluate((node) => (node instanceof HTMLDetailsElement ? node.open : true));
  if (!open) {
    await details.locator(":scope > summary").click();
  }
  await expect(details).toHaveAttribute("open", "");
}

export function stripIsolation(text: string): string {
  return text.replace(/[\u2066-\u2069]/g, "");
}

export async function surfaceText(page: Page): Promise<string> {
  return stripIsolation(await page.locator("#main-content").innerText());
}

export async function locatorText(locator: { innerText(): Promise<string> }): Promise<string> {
  return stripIsolation(await locator.innerText());
}
