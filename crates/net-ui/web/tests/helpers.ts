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

export async function openApp(
  page: Page,
  options: { locale?: string; route?: string } = {},
): Promise<void> {
  const locale = options.locale ?? "en";
  const route = options.route ?? "overview";
  const errors: string[] = [];
  const testSession = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
  await page.setExtraHTTPHeaders({ "X-Quantlinks-Test-Session": testSession });
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${BASE_URL}/?locale=${encodeURIComponent(locale)}#token=${E2E_TOKEN}&route=${route}`);
  await expect(page.locator("#main-content .surface")).toBeVisible();
  expect(errors, `page errors: ${errors.join("\n")}`).toEqual([]);
}

export async function navigate(page: Page, route: string): Promise<void> {
  await page.evaluate((target) => {
    window.location.hash = `#/${target}`;
  }, route);
  await expect(page.locator("#main-content .surface")).toBeVisible();
}

export function navLink(page: Page, route: string) {
  return page.locator(`.app-nav a[data-route="${route}"]`);
}

const SECONDARY_ROUTES = new Set([
  "setup",
  "transfers",
  "sites",
  "media",
  "plugins",
  "policy",
  "resilience",
  "settings",
  "docs",
]);

export async function clickNav(page: Page, route: string): Promise<void> {
  if (SECONDARY_ROUTES.has(route) && (await navLink(page, route).count()) === 0) {
    await page.locator('.app-nav a[data-route="more"]').click();
    await expect(page.locator(".nav-tabs-secondary")).toBeVisible();
  }
  await expect(navLink(page, route)).toBeVisible();
  await navLink(page, route).click();
  await expect(page).toHaveURL(new RegExp(`#/${route.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`));
  await expect(navLink(page, route)).toHaveAttribute("aria-current", "page");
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
