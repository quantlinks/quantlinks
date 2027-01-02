// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { navigate, openApp } from "./helpers";

test.describe("discoverability overhaul", () => {
  test("sidebar exposes seven task destinations and Home opens its overview first", async ({ page }) => {
    await openApp(page, { route: "overview", openSections: false });
    const nav = page.locator(".app-nav a[data-route]");
    await expect(nav).toHaveCount(7);
    const destinations: Array<[string, string]> = [
      ["overview", "Home"],
      ["messages", "Messages"],
      ["peers", "Contacts"],
      ["network", "Network"],
      ["workloads", "Services"],
      ["diagnostics", "Diagnostics"],
      ["settings", "Settings"],
    ];
    for (const [route, label] of destinations) {
      const link = page.locator(`.app-nav a[data-route="${route}"]`);
      await expect(link).toContainText(label);
      await expect(link).toHaveAttribute("title", label);
    }
    await expect(page.locator("#section-overview-summary")).toHaveAttribute("open", "");
    await expect(page.locator("#section-overview-setup-check")).not.toHaveAttribute("open", "");
  });

  test("peers lists known peers and opens peer actions from a message link", async ({ page }) => {
    await openApp(page, { route: "peers" });
    await expect(page.locator("#contact-directory-list")).not.toContainText("hello from the moon");
    const rows = page.locator("#contact-directory-list .contact-dir-row");
    await expect(rows.first()).toBeVisible();
    const peer = await rows.first().getAttribute("data-peer");
    expect(peer).toBeTruthy();
    await rows.first().click();
    await expect(page.locator("#contact-detail")).toBeVisible();
    await expect(page.locator("#peer-focus-transfer")).toBeVisible();
    await expect(page.locator("#peer-focus-media")).toBeVisible();
    await page.locator("#peer-open-message").click();
    await expect(page).toHaveURL(/#\/messages$/);
    await expect(page.locator('.app-nav a[data-route="messages"]')).toHaveAttribute("aria-current", "page");
  });

  test("contact detail closes with escape and returns focus to the originating row", async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 720 });
    await openApp(page, { route: "peers" });
    const row = page.locator("#contact-directory-list .contact-dir-row").first();
    await expect(row).toBeVisible();
    const rowId = await row.getAttribute("id");
    await row.click();
    await expect(page.locator("#contact-detail")).toBeVisible();
    await expect(page.locator("#contact-detail")).toHaveAttribute("aria-modal", "true");
    await page.keyboard.press("Escape");
    await expect(page.locator("#contact-detail")).toHaveCount(0);
    if (rowId) await expect(page.locator(`#${rowId}`)).toBeFocused();
  });

  test("command palette supports search, keyboard selection, escape, and focus return", async ({ page }) => {
    await openApp(page, { route: "overview" });
    const opener = page.locator("#command-palette-open");
    await page.locator("#main-content").click();
    await page.keyboard.press("Control+K");
    await expect(page.locator("#palette-input")).toBeFocused();
    await page.keyboard.press("Escape");
    await opener.click();
    const input = page.locator("#palette-input");
    await expect(input).toBeFocused();
    await input.fill("settings");
    await expect(page.locator(".palette-option").first()).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/#\/settings$/);

    await opener.click();
    await expect(page.locator("#palette-input")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator("#command-palette")).toHaveCount(0);
    await expect(opener).toBeFocused();
  });

  test("question mark opens the generated shortcut sheet and escape closes it", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.locator("#main-content").click();
    await page.keyboard.press("?");
    await expect(page.locator("#shortcut-sheet")).toBeVisible();
    await expect(page.locator("#shortcut-sheet")).toContainText(/Open command palette/i);
    await page.keyboard.press("Escape");
    await expect(page.locator("#shortcut-sheet")).toHaveCount(0);
  });

  test("settings filter hides non-matching fields and keeps staged changes available", async ({ page }) => {
    await openApp(page, { route: "settings" });
    await page.locator("#settings-filter").fill("network.max_peers");
    await expect(page.locator("#setting-field-network-max_peers")).toBeVisible();
    await expect(page.locator("#setting-field-node-display_name")).toBeHidden();
    await expect(page.locator("#settings-filter-status")).toContainText(/1\D+setting shown/i);
    await page.locator("#setting-network-max_peers").fill("32");
    await expect(page.locator("#settings-review-apply")).toBeVisible();
    await expect(page.locator("#settings-staged-changes")).toContainText(/network\.max_peers/);
    await page.locator("#settings-filter").fill("no-such-setting");
    await expect(page.locator("#settings-filter-status")).toContainText(/No settings match/i);
    await page.locator("#settings-filter").fill("");
    await expect(page.locator("#setting-field-node-display_name")).toBeVisible();
  });

  test("contact, network, and services tabs keep the same workspace heading", async ({ page }) => {
    await openApp(page, { route: "peers" });
    await expect(page.locator("#surface-heading")).toContainText("Contacts");
    await expect(page.locator("#main-content .surface")).toHaveClass(/workspace-surface/);
    await page.locator('.surface-tab[data-surface-tab="peers-requests"]').click();
    await expect(page.locator("#surface-heading")).toContainText("Contacts");
    await expect(page.locator("#main-content .surface")).toHaveClass(/workspace-surface/);
    await expect(page.locator('.surface-tab[data-surface-tab="peers"]')).toBeVisible();
    await page.locator('.surface-tab[data-surface-tab="activity"]').click();
    await expect(page.locator("#surface-heading")).toContainText("Contacts");
    await expect(page.locator("#main-content .surface")).toHaveClass(/workspace-surface/);
    await expect(page.locator('.surface-tab[data-surface-tab="peers-requests"]')).toBeVisible();
    await navigate(page, "network");
    await expect(page.locator("#surface-heading")).toContainText("Network");
    await page.locator('.surface-tab[data-surface-tab="connect"]').click();
    await expect(page.locator("#surface-heading")).toContainText("Network");
    await page.locator('.surface-tab[data-surface-tab="resilience"]').click();
    await expect(page.locator("#surface-heading")).toContainText("Network");
    await navigate(page, "workloads");
    await expect(page.locator("#surface-heading")).toContainText("Services");
    await page.locator('.surface-tab[data-surface-tab="plugins"]').click();
    await expect(page.locator("#surface-heading")).toContainText("Services");
  });

  test("services and network use humanized in-destination tabs", async ({ page }) => {
    await openApp(page, { route: "workloads" });
    for (const label of ["Running services", "Sites", "Plugins"]) {
      await expect(page.locator(".surface-tabs")).toContainText(label);
    }
    await page.locator('.surface-tab[data-surface-tab="plugins"]').click();
    await expect(page).toHaveURL(/#\/plugins$/);
    await expect(page.locator("#section-workloads-plugins")).toBeVisible();
    await navigate(page, "network");
    for (const label of ["Connection", "Routing", "Access rules", "Recovery"]) {
      await expect(page.locator(".surface-tabs")).toContainText(label);
    }
    await page.locator('.surface-tab[data-surface-tab="resilience"]').click();
    await expect(page).toHaveURL(/#\/resilience$/);
  });
});
