import { expect, test } from "@playwright/test";

test.describe("localized docs site", () => {
  test("home search, TOC, code copy, and theme persistence work without console errors", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("console", (message) => {
      if (message.type() === "error") {
        errors.push(message.text());
      }
    });

    await page.goto("/en/index.html");
    await expect(page.locator(".hero")).toBeVisible();
    await expect(page.locator(".brand-title")).toContainText("quantlinks documentation");
    await expect(page.locator(".alpha-pill").first()).toContainText("Alpha");
    await expect(page.locator(".toc-link").first()).toBeVisible();

    await page.fill("#site-search", "policy");
    const result = page.locator(".search-result").first();
    await expect(result).toBeVisible();
    await expect(result).toHaveAttribute("href", "../en/policy.html");
    await result.click();
    await expect(page).toHaveURL(/\/en\/policy\.html$/);
    await expect(page.locator("h1")).toContainText("Policy bundles");

    await page.goto("/en/quickstart.html");
    const copyButton = page.locator("[data-copy-button]").first();
    await copyButton.click();
    await expect(copyButton.locator(".copy-label")).toHaveText("Copied!");

    const initialTheme = await page.evaluate(() => document.documentElement.dataset.theme);
    await page.click(".theme-toggle");
    await expect
      .poll(() => page.evaluate(() => document.documentElement.dataset.theme))
      .not.toBe(initialTheme);
    const toggledTheme = await page.evaluate(() => document.documentElement.dataset.theme);
    await page.reload();
    expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe(toggledTheme);
    expect(errors).toEqual([]);
  });

  test("nested runbook search resolves to the locale root and mobile navigation toggles cleanly", async ({ page }) => {
    await page.goto("/en/runbooks/incident-response.html");
    await page.fill("#site-search", "policy");
    const result = page.locator(".search-result").first();
    await expect(result).toBeVisible();
    await expect(result).toHaveAttribute("href", "../../en/policy.html");
    await result.click();
    await expect(page).toHaveURL(/\/en\/policy\.html$/);

    await page.goto("/en/quickstart.html");
    await page.setViewportSize({ width: 390, height: 844 });
    await page.click(".nav-toggle");
    await expect(page.locator("body")).toHaveClass(/nav-open/);
    await expect(page.locator(".nav-toggle")).toHaveAttribute("aria-expanded", "true");
    await page.keyboard.press("Escape");
    await expect(page.locator("body")).not.toHaveClass(/nav-open/);
  });

  test("RTL and localized locale navigation stay reachable and overflow-free", async ({ page }) => {
    await page.goto("/ar/index.html");
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    await expect(page.locator(".translation-note")).toContainText("ترجمة آلية");

    await page.goto("/fr/quickstart.html");
    await expect(page.locator("html")).toHaveAttribute("dir", "ltr");
    await expect(page.locator(".language-link[aria-current='true']")).toContainText("Français");
    await page.setViewportSize({ width: 390, height: 844 });
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
  });
});
