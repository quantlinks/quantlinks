import { expect, type Page } from "@playwright/test";

export const BASE_URL = "http://127.0.0.1:4173";
export const E2E_TOKEN = "e2e-launch-token-7f3a9c2e5b1d";

export async function openApp(
  page: Page,
  options: { locale?: string; route?: string } = {},
): Promise<void> {
  const locale = options.locale ?? "en";
  const route = options.route ?? "overview";
  const errors: string[] = [];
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

export function stripIsolation(text: string): string {
  return text.replace(/[\u2066-\u2069]/g, "");
}

export async function surfaceText(page: Page): Promise<string> {
  return stripIsolation(await page.locator("#main-content").innerText());
}

export async function locatorText(locator: { innerText(): Promise<string> }): Promise<string> {
  return stripIsolation(await locator.innerText());
}
