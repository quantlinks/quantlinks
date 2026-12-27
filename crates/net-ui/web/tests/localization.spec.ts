// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { openApp, stripIsolation, surfaceText } from "./helpers";

const LOCALE_EXPECTATIONS: Array<{
  locale: string;
  navText: RegExp;
  overviewTitle: string;
  setupTitle: string;
  dir: string;
  cjk: string;
  machineGenerated: boolean;
}> = [
  { locale: "en", navText: /^Overview$/, overviewTitle: "Overview", setupTitle: "Set up this node", dir: "ltr", cjk: "false", machineGenerated: false },
  { locale: "fr", navText: /^Vue d’ensemble$/, overviewTitle: "Vue d’ensemble", setupTitle: "Configurer ce nœud", dir: "ltr", cjk: "false", machineGenerated: true },
  { locale: "zh-CN", navText: /^概览$/, overviewTitle: "概览", setupTitle: "设置此节点", dir: "ltr", cjk: "true", machineGenerated: true },
  { locale: "ar", navText: /^نظرة عامة$/, overviewTitle: "نظرة عامة", setupTitle: "إعداد هذا العقدة", dir: "rtl", cjk: "false", machineGenerated: true },
  { locale: "es", navText: /^Resumen$/, overviewTitle: "Resumen", setupTitle: "Configura este nodo", dir: "ltr", cjk: "false", machineGenerated: true },
  { locale: "pseudo", navText: /^⟦.*⟧$/, overviewTitle: "⟦Öṽëŕṽïëŵ⟧", setupTitle: "⟦", dir: "ltr", cjk: "false", machineGenerated: true },
];

test.describe("localization", () => {
  for (const expected of LOCALE_EXPECTATIONS) {
    test(`launch locale ${expected.locale} sets language, direction, and catalog`, async ({ page }) => {
      await openApp(page, { locale: expected.locale });
      await expect(page.locator("html")).toHaveAttribute("lang", expected.locale);
      await expect(page.locator("html")).toHaveAttribute("dir", expected.dir);
      await expect(page.locator("html")).toHaveAttribute("data-cjk", expected.cjk);
      await expect(page.locator('.app-nav a[data-route="overview"]')).toHaveText(expected.navText);
      const body = stripIsolation(await page.locator("body").innerText());
      expect(body).not.toMatch(/\b(?:nav-overview|overview-title|help-link-aria)\b/);
      if (expected.locale !== "en") {
        expect(body).not.toContain("Node status");
        expect(body).not.toContain("Per-path throughput and RTT");
      }
      if (expected.machineGenerated && expected.locale !== "pseudo") {
        // Non-English catalogs are marked machine-generated in source; UI
        // rendering must still show complete localized copy on new surfaces.
        await expect(page.locator("#surface-heading")).toContainText(expected.overviewTitle);
        await expect(page.locator(".setup-card")).toContainText(expected.setupTitle);
      }
    });
  }

  test("locale switcher updates direction, pseudo expansion, and persists", async ({ page }) => {
    await openApp(page);
    await page.locator("#language-select").selectOption("ar");
    await expect(page.locator("html")).toHaveAttribute("lang", "ar");
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    await expect(page.locator('.connection-badge')).toHaveText(/مباشر/);

    await page.locator("#language-select").selectOption("zh-CN");
    await expect(page.locator("html")).toHaveAttribute("data-cjk", "true");
    await expect(page.locator('.app-nav a[data-route="network"]')).toHaveText("网络");

    await page.locator("#language-select").selectOption("pseudo");
    const pseudoText = await page.locator(".app-nav a").first().innerText();
    expect(pseudoText).toContain("⟦");
    expect(pseudoText).toContain("⟧");

    const stored = await page.evaluate(() => window.localStorage.getItem("quantlinks.ui.locale"));
    expect(stored).toBe("pseudo");
  });

  test("locale-aware dates, numbers, and units change with locale", async ({ page }) => {
    await openApp(page, { locale: "en" });
    const englishPeers = await surfaceText(page);
    expect(englishPeers).toContain("3 active peers");

    await page.locator("#language-select").selectOption("es");
    const spanish = await surfaceText(page);
    expect(spanish).toContain("3 pares activos");
    expect(spanish).toMatch(/ms/);

    await page.locator("#language-select").selectOption("ar");
    const arabic = await surfaceText(page);
    expect(arabic).toContain("نظرة عامة");
    expect(arabic).not.toBe(englishPeers);

    // Arabic digits are locale-formatted by Intl, not hard-coded ASCII.
    const rtt = stripIsolation(await page.locator(".data-table td").last().innerText());
    expect(rtt.length).toBeGreaterThan(0);
    expect(await page.evaluate(() => document.documentElement.dir)).toBe("rtl");
  });

  test("messages card renders translated and expanded catalog strings", async ({ page }) => {
    for (const [locale, expected] of [
      ["en", "Read and send encrypted messages"],
      ["fr", "Lisez et envoyez des messages chiffrés"],
      ["es", "Lee y envía mensajes cifrados"],
      ["ar", "اقرأ وأرسل الرسائل المشفرة"],
      ["zh-CN", "与每位联系人阅读和发送加密消息"],
      ["pseudo", "⟦Ŗëåđ åñđ şëñđ ëñçŕýƥţëđ ɱëşşåĝëş"],
    ] as const) {
      await openApp(page, { locale, route: "messages" });
      const text = stripIsolation(await page.locator("#main-content").innerText());
      expect(text).not.toContain("messages-description");
      expect(text).toContain(expected);
    }
  });

  test("bundled fonts load from same-origin assets", async ({ page }) => {
    const fontResponses: string[] = [];
    page.on("response", (response) => {
      if (response.url().includes("/fonts/")) fontResponses.push(response.url());
    });
    await openApp(page, { locale: "ar" });
    await page.evaluate(() => document.fonts.ready);
    expect(fontResponses.some((url) => url.includes("noto-sans"))).toBe(true);
    for (const url of fontResponses) {
      expect(new URL(url).origin).toBe("http://127.0.0.1:4173");
    }
  });
});
