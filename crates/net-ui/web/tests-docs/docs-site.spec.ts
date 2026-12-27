// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { AxeBuilder } from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

test.describe("localized docs site", () => {
  test("axe accessibility audit passes across locales and themes", async ({ page }) => {
    const paths = [
      "/en/index.html",
      "/en/quickstart.html",
      "/fr/quickstart.html",
      "/ar/index.html",
      "/zh-CN/quickstart.html",
      "/es/install.html",
    ];
    for (const path of paths) {
      await page.goto(path);
      for (const theme of ["dark", "light"]) {
        if (theme === "light") {
          await page.click(".theme-toggle");
          await page.waitForTimeout(250);
        }
        const results = await new AxeBuilder({ page })
          .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
          .analyze();
        expect(
          results.violations.map((violation) => ({
            id: violation.id,
            impact: violation.impact,
            nodes: violation.nodes.map((node) => node.target.join(" ")),
          })),
          `${path} ${theme}`,
        ).toEqual([]);
      }
      await page.click(".theme-toggle");
      await page.waitForTimeout(250);
    }
  });

  test("search status, keyboard navigation, skip link, TOC, and copy state are accessible", async ({ page }) => {
    await page.goto("/en/index.html");
    await page.fill("#site-search", "policy");
    await expect(page.locator(".search-result").first()).toBeVisible();
    await expect(page.locator("#search-status")).toContainText(/Results: \d+/);
    await page.locator("#site-search").focus();
    await page.keyboard.press("ArrowDown");
    await expect(page.locator(".search-result").first()).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.locator(".search-result").nth(1)).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator("#search-results")).toBeHidden();
    await expect(page.locator("#site-search")).toBeFocused();

    await page.goto("/en/quickstart.html");
    await expect(page.locator(".toc-link[aria-current='location']").first()).toBeVisible();
    await page.locator(".skip").focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#content")).toBeFocused();
    const copyButton = page.locator("[data-copy-button]").first();
    await copyButton.click();
    await expect(copyButton).toHaveAttribute("aria-label", "Copied!");
    await expect(page.locator("#copy-status")).toHaveText("Copied!");
  });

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
    await expect(page.locator(".hero-mark")).toBeVisible();
    await expect(page.locator(".brand-title")).toContainText("quantlinks documentation");
    await expect(page.locator(".alpha-pill")).toHaveCount(0);
    await expect(page.locator(".toc-link").first()).toBeVisible();
    await page.locator(".hero h1").click();
    await page.keyboard.press("/");
    await expect(page.locator("#site-search")).toBeFocused();

    await page.fill("#site-search", "policy");
    const result = page.locator(".search-result").first();
    await expect(result).toBeVisible();
    await expect(result).toHaveAttribute("href", "../en/policy.html");
    await result.click();
    await expect(page).toHaveURL(/\/en\/policy\.html$/);
    await expect(page.locator("h1")).toContainText("Policy bundles");

    await page.goto("/en/quickstart.html");
    await expect(page.locator(".callout").first()).toBeVisible();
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

  test("generated pages declare restrictive CSP and referrer policies", async ({ page }) => {
    for (const path of ["/index.html", "/en/index.html", "/ar/quickstart.html"]) {
      await page.goto(path);
      const policy = await page
        .locator('meta[http-equiv="Content-Security-Policy"]')
        .getAttribute("content");
      expect(policy).toContain("default-src 'self'");
      expect(policy).toContain("script-src 'self'");
      expect(policy).toContain("style-src 'self'");
      expect(policy).not.toContain("unsafe-inline");
      expect(policy).not.toContain("unsafe-eval");
      await expect(page.locator('meta[name="referrer"]')).toHaveAttribute("content", "no-referrer");
    }
  });

  test("RTL and localized locale navigation stay reachable and overflow-free", async ({ page }) => {
    await page.goto("/ar/index.html");
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    await expect(page.locator(".translation-note")).toContainText("ترجمة آلية");
    await expect(page.locator(".site-alert")).toContainText("ترجمة آلية");
    await expect(page.locator(".site-alert")).toHaveAttribute("role", "note");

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
