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
    await openSection(page, "diagnostics-privacy");
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
    await expect(page.locator("#telemetry-public-publish")).toBeChecked();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(
      "protocol_version,platform_family",
    );

    await page.locator("#telemetry-consent-revoke").click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent revoked/i);
    await page.reload();
    await openSection(page, "diagnostics-privacy");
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

  test("all page sections are collapsed by default with restart flags", async ({ page }) => {
    await openApp(page, { route: "settings", openSections: false });
    for (const id of ["settings-identity", "settings-network", "settings-dns", "settings-routing", "settings-advanced"]) {
      await expect(page.locator(`#section-${id}`)).not.toHaveAttribute("open", "");
    }
    await openSection(page, "settings-network");
    await expect(page.locator("#setting-restart-messaging-udp_bind")).toContainText(/Requires a daemon restart/i);
    await openSection(page, "settings-advanced");
    await expect(page.locator("#setting-restart-radio-enabled")).toContainText(/Requires a daemon restart/i);

    await navigate(page, "network", { openSections: false });
    await expect(page.locator("#section-network-advanced-danger")).not.toHaveAttribute("open", "");
    await expect(page.locator("#section-network-status-config")).not.toHaveAttribute("open", "");
    await navigate(page, "diagnostics", { openSections: false });
    await expect(page.locator("#section-diagnostics-system")).not.toHaveAttribute("open", "");
    await expect(page.locator("#section-diagnostics-connectivity")).not.toHaveAttribute("open", "");
    await expect(page.locator("#section-diagnostics-advanced")).not.toHaveAttribute("open", "");
    await navigate(page, "workloads", { openSections: false });
    await expect(page.locator("#section-workloads-transfers")).not.toHaveAttribute("open", "");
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

    const headerBox = await page.locator(".app-header").boundingBox();
    if (!headerBox) throw new Error("header box missing");
    expect(headerBox.height).toBeLessThan(60);

    await openSection(page, "overview-setup-check");
    const refresh = await page.locator("#refresh-status").boundingBox();
    const refreshHelp = await page.locator('#section-overview-setup-check .action-row .button-with-help .help-link[data-help-control="refresh"]').boundingBox();
    if (!refresh || !refreshHelp) throw new Error("overview action controls missing");
    expect(Math.abs(refresh.y - refreshHelp.y)).toBeLessThan(18);
    expect(refreshHelp.x).toBeGreaterThan(refresh.x);
    expect(refreshHelp.x - (refresh.x + refresh.width)).toBeLessThan(24);

    await page.setViewportSize({ width: 700, height: 800 });
    const overflow = await page.evaluate(() =>
      document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
    await expect(rail).toBeVisible();
  });

  test("feature panels expose transfer, site hosting, media, and workload controls", async ({ page }) => {
    await openApp(page, { route: "workloads" });
    await openSection(page, "workloads-transfers");
    await expect(page.locator("#transfer-start-panel")).toBeVisible();
    await page.locator("#transfer-destination").fill("2e7c9a1b4d5e6f708192a3b4c5d6e7f8");
    await page.locator("#transfer-payload").fill("hello transfer");
    await page.locator("#transfer-start-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Transfer .* started/);
    await expect(page.locator("#transfer-start-result")).toContainText(/Transfer .* started/);

    const transferStop = page.locator("#workload-transfer-001-stop");
    await expect(transferStop).toBeDisabled();
    await page.locator("#transfers-workload-confirm").check();
    await expect(transferStop).toBeEnabled();
    await transferStop.click();
    await expect(page.locator("#notice-region")).toContainText(/Workload .*transfer-001.*: .*Stop.* requested/);

    await openSection(page, "workloads-sites");
    await expect(page.locator("#site-host-panel")).toBeVisible();
    await page.locator("#site-host-target").fill("notes");
    await page.locator("#site-host-label").fill("Notes site");
    await page.locator("#site-host-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Site share link created: p2p:\/\/share\/.*share-/);
    await expect(page.locator("#site-share-link-list")).toContainText("p2p://share/share-");
    await expect(page.locator("#site-gateway-url")).toContainText("/p2p/<site>/");

    await openSection(page, "workloads-media");
    await expect(page.locator("#media-control-panel")).toBeVisible();
    await page.locator("#media-ptt-enabled").check();
    await page.locator("#media-video-enabled").check();
    await page.locator("#media-stage-button").click();
    await expect(page).toHaveURL(/#\/network$/);
    await expect(page.locator("#notice-region")).toContainText(/Media settings staged/i);
    await openSection(page, "network-plan-apply");
    await expect(page.locator("#network-draft-toml")).toHaveValue(/\[media\][\s\S]*ptt_enabled = true/);
  });

  test("manual message transport and GitHub link are available", async ({ page }) => {
    await openApp(page, { route: "messages" });
    const github = page.locator("#github-link");
    await expect(github).toBeVisible();
    await expect(github).toHaveAttribute("href", "https://github.com/quantlinks/quantlinks");
    await expect(github).toHaveAttribute("target", "_blank");
    await expect(github).toHaveAttribute("rel", /noopener/);
    await openSection(page, "messages-transport");
    await expect(page.locator("#section-messages-transport")).toContainText(/Manual transport exchange/i);
    await page.locator("#messages-transmit-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Drained .* frame/);
    await page.locator("#messages-transport-frames").fill(
      JSON.stringify([
        {
          message_id: "msg-in-1",
          source: "alpha",
          destination: "lunar-ops",
          envelope: "e0",
          bytes: [1, 2, 3],
        },
      ]),
    );
    await page.locator("#messages-ingest-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Accepted .*1.*, received .*1/);
    await expect(page.locator("#chat-transport-result")).toBeVisible();
  });
});
