// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { AxeBuilder } from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { navigate, openApp } from "./helpers";

const ROUTES = [
  "overview",
  "setup",
  "connect",
  "messages",
  "peers",
  "peers-requests",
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

test.describe("accessibility", () => {
  for (const route of ROUTES) {
    test(`axe audit passes on ${route}`, async ({ page }) => {
      await openApp(page, { route });
      const results = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
        .analyze();
      expect(
        results.violations.map((violation) => ({
          id: violation.id,
          impact: violation.impact,
          nodes: violation.nodes.map((node) => node.target.join(" ")),
        })),
      ).toEqual([]);
    });
  }

  for (const route of ROUTES) {
    test(`axe audit passes on ${route} in dark color scheme`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: "dark" });
      await openApp(page, { route });
      const results = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
        .analyze();
      expect(
        results.violations.map((violation) => ({
          id: violation.id,
          impact: violation.impact,
          nodes: violation.nodes.map((node) => node.target.join(" ")),
        })),
        `${route} dark color scheme`,
      ).toEqual([]);
    });
  }

  test("wizard hints are described and completed steps are announced", async ({ page }) => {
    await openApp(page, { route: "setup" });
    await expect(page.locator("#setup-display-name")).toHaveAttribute(
      "aria-describedby",
      "setup-display-name-hint",
    );
    await expect(page.locator("#setup-display-name-hint")).toBeVisible();
    await page.locator("#setup-display-name").fill("Accessible node");
    await page.locator("#setup-next-1").click();
    await expect(page.locator("#setup-nat")).toHaveAttribute("aria-describedby", "setup-nat-hint");
    const completed = page.locator(".wizard-step-item.done").first();
    await expect(completed.locator(".visually-hidden")).toContainText("Done");
  });

  test("keyboard skip link and controls have accessible names", async ({ page }) => {
    await openApp(page);
    const firstFocusable = await page.evaluate(() => {
      const elements = Array.from(
        document.querySelectorAll(
          'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      );
      return elements[0]?.className ?? "";
    });
    expect(firstFocusable).toContain("skip-link");

    const skip = page.locator(".skip-link");
    await skip.focus();
    await expect(skip).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.locator("#main-content")).toBeFocused();

    // Every interactive element exposes a name from its label, text, or aria-label.
    const unnamed = await page.evaluate(() => {
      const elements = Array.from(
        document.querySelectorAll("a[href], button, input, select, textarea"),
      );
      const missing: string[] = [];
      for (const element of elements) {
        if (!(element instanceof HTMLElement)) continue;
        const html = element;
        const formControl =
          element instanceof HTMLInputElement ||
          element instanceof HTMLSelectElement ||
          element instanceof HTMLTextAreaElement
            ? element
            : null;
        const label =
          html.getAttribute("aria-label") ??
          html.getAttribute("title") ??
          (html.id ? document.querySelector(`label[for="${html.id}"]`)?.textContent : null) ??
          formControl?.labels?.[0]?.textContent ??
          element.textContent;
        if (!label || label.trim().length === 0) {
          missing.push(`${element.tagName.toLowerCase()}#${html.id}.${html.className}`);
        }
      }
      return missing;
    });
    expect(unnamed).toEqual([]);

    // Tab from the focused skip target reaches navigation/control content.
    await page.keyboard.press("Tab");
    const nextTag = await page.evaluate(() => document.activeElement?.tagName);
    expect(nextTag).not.toBe("BODY");
    await navigate(page, "settings");
    await page.locator("#language-select").focus();
    await page.keyboard.press("Tab");
    const nextTagAfterSelect = await page.evaluate(() => document.activeElement?.tagName);
    expect(nextTagAfterSelect).not.toBe("BODY");
  });

  test("RTL, CJK, and pseudo locales keep every surface reachable and overflow-free", async ({ page }) => {
    for (const locale of ["ar", "zh-CN", "pseudo"]) {
      await openApp(page, { locale, route: "overview" });
      for (const route of ROUTES) {
        await navigate(page, route);
        const overflow = await page.evaluate(
          () => document.documentElement.scrollWidth - window.innerWidth,
        );
        expect(overflow, `${locale}/${route} horizontal overflow`).toBeLessThanOrEqual(1);
      }
    }
  });
});
