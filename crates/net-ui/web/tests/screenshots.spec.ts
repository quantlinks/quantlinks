import { expect, test } from "@playwright/test";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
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
      mkdirSync(SCREENSHOT_DIR, { recursive: true });
      await page.setViewportSize({ width: 1280, height: 900 });
      await openApp(page, { locale: screenshot.locale, route: screenshot.route });
      await page.evaluate(() => document.fonts.ready);
      const target = join(SCREENSHOT_DIR, `${screenshot.name}.png`);
      expect(existsSync(target), `missing committed baseline ${target}`).toBe(true);
      const baseline = readFileSync(target);
      const bytes = await page.screenshot({ fullPage: true });
      expect(bytes.byteLength).toBeGreaterThan(10_000);
      expect(bytes.subarray(0, 8).toString("hex")).toBe("89504e470d0a1a0a");
      const width = bytes.readUInt32BE(16);
      const height = bytes.readUInt32BE(20);
      expect(width).toBeGreaterThanOrEqual(1200);
      expect(height).toBeGreaterThanOrEqual(800);
      if (process.env.UPDATE_SCREENSHOTS === "1") {
        writeFileSync(target, bytes);
      } else {
        expect(Buffer.compare(Buffer.from(bytes), baseline)).toBe(0);
      }
    });
  }
});
