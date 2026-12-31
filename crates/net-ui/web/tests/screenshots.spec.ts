// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { openApp } from "./helpers";

const SCREENSHOT_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "screenshots");

const CASES = [
  { name: "pseudo-locale", locale: "pseudo", route: "overview" },
  { name: "rtl-arabic", locale: "ar", route: "overview" },
  { name: "cjk-chinese", locale: "zh-CN", route: "overview" },
  { name: "pseudo-peers-requests", locale: "pseudo", route: "peers-requests" },
] as const;

test.describe("pseudo-locale, RTL, and CJK screenshots", () => {
  test.skip(({ browserName }) => browserName !== "chromium", "baseline screenshots are captured on the Blink/WebView2 engine");
  for (const screenshot of CASES) {
    test(`captures ${screenshot.name}`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 900 });
      await openApp(page, { locale: screenshot.locale, route: screenshot.route, openSections: false });
      await page.evaluate(() => document.fonts.ready);
      const target = join(SCREENSHOT_DIR, `${screenshot.name}.png`);
      expect(existsSync(target), `missing committed baseline ${target}`).toBe(true);
      await expect(page).toHaveScreenshot(`${screenshot.name}.png`, {
        // Pseudo-localized text wraps to different document heights across host
        // fallback fonts; compare the stable viewport region for those cases.
        fullPage: screenshot.locale !== "pseudo",
        animations: "disabled",
        // Pseudo-localized Latin text uses the host fallback font, which
        // differs slightly between local macOS and Linux CI Chromium.
        maxDiffPixelRatio: screenshot.locale === "pseudo" ? 0.05 : 0.02,
      });
    });
  }
});
