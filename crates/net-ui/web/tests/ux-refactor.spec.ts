// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { navigate, openApp, openSection, stripIsolation } from "./helpers";

test.describe("task-oriented desktop layout", () => {
  test("telemetry consent persists across refresh until revoked", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-owner-step-up").check();
    await page.locator("#telemetry-consent-grant").click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);

    await page.reload();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
    await expect(page.locator("#telemetry-public-publish")).toBeChecked();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(
      "protocol_version,platform_family",
    );

    await page.locator("#telemetry-consent-revoke").click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent revoked/i);
    await page.reload();
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*No/i);
    await expect(page.locator("#telemetry-public-publish")).not.toBeChecked();
  });

  test("settings staged changes plan and apply without leaving Settings", async ({ page }) => {
    await openApp(page, { route: "settings" });
    await expect(page.locator("#settings-review-apply")).toContainText(/Review and apply staged changes/i);
    await expect(page.locator("#settings-plan-button")).toBeDisabled();
    await page.locator("#setting-network-max_peers").fill("32");
    await expect(page.locator("#settings-staged-changes")).toContainText(/network\.max_peers/);
    await expect(page.locator("#settings-plan-button")).toBeEnabled();
    await page.locator("#settings-plan-button").click();
    await expect(page.locator("#settings-plan-result")).toContainText(/network\.max_peers/);
    const apply = page.locator("#settings-apply-button");
    await expect(apply).toBeDisabled();
    await page.locator("#settings-confirm-apply").check();
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#notice-region")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#settings-plan-result")).toHaveCount(0);
    await expect(page.locator("#settings-staged-summary")).toContainText(/No staged settings changes/i);
  });

  test("advanced and destructive sections are collapsed by default with restart flags", async ({ page }) => {
    await openApp(page, { route: "settings" });
    for (const id of ["settings-identity", "settings-network", "settings-dns", "settings-routing"]) {
      await expect(page.locator(`#section-${id}`)).toHaveAttribute("open", "");
    }
    await expect(page.locator("#setting-restart-messaging-udp_bind")).toContainText(/Requires a daemon restart/i);
    await expect(page.locator("#section-settings-advanced")).not.toHaveAttribute("open", "");
    await openSection(page, "settings-advanced");
    await expect(page.locator("#setting-restart-radio-enabled")).toContainText(/Requires a daemon restart/i);

    await navigate(page, "network");
    await expect(page.locator("#section-network-advanced-danger")).not.toHaveAttribute("open", "");
    await navigate(page, "diagnostics");
    await expect(page.locator("#section-diagnostics-connectivity")).not.toHaveAttribute("open", "");
    await expect(page.locator("#section-diagnostics-advanced")).not.toHaveAttribute("open", "");
    await navigate(page, "workloads");
    await expect(page.locator("#section-workloads-plugins")).not.toHaveAttribute("open", "");
    await openSection(page, "workloads-plugins");
    await expect(page.locator("#main-content .surface")).toBeVisible();
  });

  test("relay mode has a plain-language reason and working routing controls", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await expect(page.locator("#connection-why")).toContainText(/direct/i);
    await navigate(page, "network");
    await expect(page.locator("#relay-explanation")).toContainText(/Relay mode/i);
    await expect(page.locator("#relay-current-state")).toContainText(/Current connection/i);
    const allow = page.locator("#relay-allow-paths");
    await expect(allow).not.toBeChecked();
    await allow.check();
    await expect(page.locator("#notice-region")).toContainText(/Relay routing staged/i);
    await expect(page.locator("#network-draft-toml")).toHaveValue(/\[routing\][\s\S]*allow_relay = true/);
  });

  test("contextual help opens the exact control documentation", async ({ page }) => {
    await openApp(page, { route: "settings" });
    await openSection(page, "settings-advanced");
    const link = page.locator("#setting-field-radio-kind .help-link");
    await expect(link).toHaveAttribute("data-help-anchor", "setting-radio-kind");
    await link.click();
    await expect(page.locator("#doc-setting-radio-kind")).toHaveClass(/highlighted/);
    await expect(page.locator("#doc-setting-radio-kind")).toContainText(/radio\.kind/);
    await expect(page.locator("#doc-setting-radio-kind")).toContainText(/rnode/);
    await expect(page.locator('.docs-toc a[aria-current="location"]')).toHaveAttribute(
      "data-doc-anchor",
      "setting-radio-kind",
    );
    await expect(page.locator("#docs-toc-group-reference")).toHaveAttribute("open", "");

    const routes = [
      "overview",
      "setup",
      "connect",
      "messages",
      "peers-requests",
      "workloads",
      "network",
      "policy-resilience",
      "diagnostics",
      "settings",
      "docs",
    ];
    const usedAnchors = new Set<string>();
    for (const route of routes) {
      await navigate(page, route);
      const links = await page.locator(".help-link").evaluateAll((nodes) =>
        nodes.map((node) => ({
          anchor: node.getAttribute("data-help-anchor") ?? "",
          href: node.getAttribute("href") ?? "",
          label: node.getAttribute("aria-label") || node.textContent || "",
        })),
      );
      for (const item of links) {
        expect(item.anchor).not.toBe("");
        expect(item.href).toBe(`#/docs/${item.anchor}`);
        expect(item.label.trim().length).toBeGreaterThan(0);
        usedAnchors.add(item.anchor);
      }
    }
    await navigate(page, "docs");
    for (const anchor of usedAnchors) {
      const section = page.locator(`#doc-${anchor}`);
      expect(await section.count(), `missing documentation for ${anchor}`).toBe(1);
      expect((await section.innerText()).trim().length).toBeGreaterThan(40);
    }
    await navigate(page, "network");
    expect(stripIsolation(await page.locator("#main-content").innerText())).toContain("Routing, relay, and VPN");
  });

  test("top navigation renders as a left rail with matching Lucide icons", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    await openApp(page, { route: "overview" });
    const rail = page.locator(".app-rail");
    await expect(rail).toBeVisible();
    const expectedIcons: Array<[string, string]> = [
      ["overview", "layout-dashboard"],
      ["peers-requests", "users"],
      ["messages", "message-square"],
      ["connect", "plug"],
      ["network", "network"],
      ["workloads", "layers"],
      ["policy-resilience", "shield-check"],
      ["diagnostics", "activity"],
      ["settings", "settings"],
      ["setup", "rocket"],
      ["docs", "book-open"],
    ];
    const links = rail.locator(".app-nav a[data-route]");
    await expect(links).toHaveCount(expectedIcons.length);
    for (const [route, icon] of expectedIcons) {
      const link = rail.locator(`.app-nav a[data-route="${route}"]`);
      await expect(link).toBeVisible();
      await expect(link.locator(`svg.lucide-${icon}`)).toBeVisible();
      await expect(link.locator("svg.lucide")).toHaveAttribute("aria-hidden", "true");
    }
    const railBox = await rail.boundingBox();
    const mainBox = await page.locator("#main-content").boundingBox();
    if (!railBox || !mainBox) throw new Error("shell layout boxes missing");
    expect(railBox.x).toBe(0);
    expect(mainBox.x).toBeGreaterThan(railBox.x + railBox.width - 1);
    const first = await links.nth(0).boundingBox();
    const second = await links.nth(1).boundingBox();
    if (!first || !second) throw new Error("nav link boxes missing");
    expect(second.y).toBeGreaterThan(first.y + first.height);

    await page.setViewportSize({ width: 700, height: 800 });
    const overflow = await page.evaluate(() =>
      document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
    await expect(rail).toBeVisible();
  });
});
