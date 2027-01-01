// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { E2E_TOKEN, canonicalNavRoute, clickNav, navigate, openApp, openSection, stripIsolation, surfaceText } from "./helpers";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

const SURFACES: Array<{ route: string; marker: RegExp }> = [
  { route: "overview", marker: /headless-relay/i },
  { route: "setup", marker: /Guided setup/i },
  { route: "connect", marker: /Fast transfer/i },
  { route: "messages", marker: /hello from the moon/i },
  { route: "peers-requests", marker: /Pending delegation inbox/i },
  { route: "transfers", marker: /transfer-001/i },
  { route: "sites", marker: /site-001/i },
  { route: "media", marker: /media-001/i },
  { route: "plugins", marker: /plugin-notes/i },
  { route: "network", marker: /Apply configuration/i },
  { route: "policy", marker: /Suite status/i },
  { route: "resilience", marker: /lunar-ops/i },
  { route: "diagnostics", marker: /qlog viewer/i },
  { route: "settings", marker: /Schema-driven settings form/i },
  { route: "docs", marker: /Pinned documentation for build/i },
];

test.describe("control-plane surfaces", () => {
  for (const surface of SURFACES) {
    test(`renders ${surface.route} with accessible heading and active navigation`, async ({ page }) => {
      await openApp(page, { route: surface.route });
      await expect(page.locator("#main-content .surface")).toContainText(surface.marker);
      await expect(page.locator("h1")).toBeVisible();
      const active = page.locator('.app-nav a[aria-current="page"]');
      if (surface.route === "docs") {
        await expect(active).toHaveCount(0);
      } else {
        await expect(active).toHaveCount(1);
        await expect(active).toHaveAttribute("data-route", canonicalNavRoute(surface.route));
      }
      await expect(page.locator("#error-region")).not.toHaveText(/\S/);
    });
  }

  test("header controls stay in view and navigation exposes top-level destinations", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    await openApp(page, { route: "overview" });
    const selectBox = await page.locator("#language-select").boundingBox();
    const helpBox = await page.locator(".locale-wrap .help-link").boundingBox();
    const shutdownBox = await page.locator("#shutdown-all-button").boundingBox();
    if (!selectBox || !helpBox || !shutdownBox) throw new Error("header controls missing");
    expect(selectBox.x).toBeGreaterThanOrEqual(0);
    expect(selectBox.x + selectBox.width).toBeLessThanOrEqual(1280);
    expect(helpBox.x + helpBox.width).toBeLessThanOrEqual(1280);
    expect(shutdownBox.x).toBeGreaterThanOrEqual(helpBox.x);
    expect(shutdownBox.x + shutdownBox.width).toBeLessThanOrEqual(1280);
    await expect(page.locator(".nav-tabs-primary")).toBeVisible();
    await expect(page.locator(".nav-tabs-secondary")).toHaveCount(0);
    for (const route of ["overview", "messages", "peers", "network", "workloads", "diagnostics", "settings"]) {
      await expect(page.locator(`.app-nav a[data-route="${route}"]`)).toBeVisible();
    }
  });

  test("navigates between surfaces with hash routing and contextual help links", async ({ page }) => {
    await openApp(page);
    for (const surface of SURFACES) {
      await clickNav(page, surface.route);
      await expect(page.locator("#main-content .surface")).toContainText(surface.marker);
      if (surface.route !== "docs") {
        await expect(page.locator(`.app-nav a[data-route="${canonicalNavRoute(surface.route)}"]`)).toHaveAttribute(
          "aria-current",
          "page",
        );
      }
    }

    await clickNav(page, "network");
    await expect(page.locator("#main-content .surface")).toContainText(/Apply configuration/i);
    await page.locator('#main-content .help-link[data-help-anchor="network"]').first().click();
    await expect(page.locator("#main-content .surface")).toContainText(/Showing pinned anchor:/i);
    await expect(page.locator("#doc-network")).toHaveClass(/highlighted/);
    await expect(page.locator('.docs-toc a[aria-current="location"]')).toHaveAttribute(
      "data-doc-anchor",
      "network",
    );
  });

  test("connect preset explainers update and apply directly", async ({ page }) => {
    await openApp(page, { route: "connect" });
    await expect(page.locator("#preset-explainer")).toContainText(/Maximizes throughput/i);
    await page.locator('button[data-preset="anonymous"]').click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Preset applied:/i);
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Anonymous/);
    await expect(page.getByRole("checkbox", { name: /I reviewed|I confirm/i })).toHaveCount(0);
  });

  test("connect preset reports apply failures without stale plan UI", async ({ page }) => {
    let applyCalls = 0;
    await page.route("**/api/apply_config", async (route) => {
      applyCalls += 1;
      if (applyCalls === 2) {
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({ ok: false, error: "apply request failed" }),
        });
        return;
      }
      await route.continue();
    });
    await openApp(page, { route: "connect" });
    await page.locator('button[data-preset="anonymous"]').click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Preset applied:/i);
    await page.locator('button[data-preset="private-browse"]').click();
    await expect(page.locator("#error-region")).toContainText(/apply request failed/i);
    await expect(page.getByRole("checkbox", { name: /I reviewed|I confirm/i })).toHaveCount(0);
  });

  test("network applies configuration directly without plan or confirm steps", async ({ page }) => {
    await openApp(page, { route: "network" });
    await expect(page.locator("#network-apply-button")).toBeVisible();
    await expect(page.locator("#network-draft-toml")).toHaveValue(/routing/);
    await expect(page.getByRole("checkbox", { name: /I reviewed|I confirm/i })).toHaveCount(0);
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Configuration applied at generation/i);
    expect(stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText())).toMatch(
      /Configuration applied at generation [1-9]\d*/,
    );
    await expect(page.getByRole("heading", { name: /Latest operation/i })).toBeVisible();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).not.toContainText(/Bearer|e2e-launch-token/);
  });

  test("diagnostics leak test, support review, and doctor repair", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await expect(page.locator("#main-content")).toContainText(/daemon started/);
    await page.getByRole("button", { name: /Run leak test/i }).click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Leak test passed/i);
    await expect(page.locator(".leak-detail")).toContainText(/kill_switch_firewall/);

    await page.locator("#doctor-inspect").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Doctor result updated/i);
    await expect(page.locator("#main-content")).toContainText(/Healthy/);

    const repair = page.locator("#doctor-repair");
    await repair.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Network repair completed/i);
    await expect(page.locator("#main-content")).toContainText(/Restored generation/i);
    await expect(page.locator("#main-content")).toContainText(/fd00::\/8 via tun0/);
  });

  test("diagnostics public telemetry grant works from defaults", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(/protocol_version/);
    await expect(page.locator("#telemetry-expires-at")).not.toHaveValue("0");
    await page.locator("#telemetry-step-up-passphrase").fill("test passphrase 123");
    await page.locator("#telemetry-step-up-enroll").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/passphrase enrolled/i);
    const grantButton = page.locator("#telemetry-consent-grant");
    await expect(grantButton).toBeEnabled();
    await grantButton.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
  });

  test("diagnostics telemetry consent supports direct grant/revoke", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-expires-at").fill("1800000000000");
    await page.locator("#telemetry-step-up-passphrase").fill("test passphrase 123");
    await page.locator("#telemetry-step-up-enroll").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/passphrase enrolled/i);
    const grantButton = page.getByRole("button", { name: /Grant consent/i });
    await expect(grantButton).toBeEnabled();
    await grantButton.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
    await expect(page.locator("#main-content")).toContainText(/protocol_version,\s*platform_family/i);
    await page.getByRole("button", { name: /Revoke consent/i }).click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent revoked/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*No/i);
  });

  test("diagnostics update applies and rolls back directly", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await openSection(page, "diagnostics-advanced");
    await page.locator("#update-manifest-json").fill('{"manifest":{"release_id":"v2.0.0"}}');
    await page.locator("#update-artifact-path").fill("/var/lib/quantlinks/update.tar.gz");
    await expect(page.getByRole("button", { name: /Plan update/i })).toHaveCount(0);
    await expect(page.getByRole("checkbox", { name: /I reviewed|I confirm/i })).toHaveCount(0);
    const apply = page.locator("#update-apply-button");
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#update-result")).toContainText(/Update result/i);
    await expect(page.locator("#update-result")).toContainText(/v1\.0\.0 \(a\)/);
    expect(stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText())).toContain(
      "Update activated in slot b as v2.0.0 counter 2.",
    );
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).not.toContainText(/Bearer|e2e-launch-token/);

    // Applying an artifact that fails health checks shows rollback.
    await page.locator("#update-artifact-path").fill("/var/lib/quantlinks/rollback.bin");
    await apply.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Update rolled back/i);
    await expect(page.locator("#update-result")).toContainText(
      /post-update health probe returned unhealthy/,
    );
  });

  test("diagnostics aggregate metrics, probes, and support-bundle workflow", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await expect(page.locator("#main-content")).toContainText(/Service diagnostics/i);
    await expect(page.locator("#main-content")).toContainText(/host_cpu_usage_permille/);
    await expect(page.locator("#main-content")).toContainText(/Applications and sources/i);
    await expect(page.locator("#main-content")).toContainText(/update-server/);
    await expect(page.locator("#main-content")).toContainText(/telemetry-collector/);

    await page.locator("#support-bundle-prepare").click();
    await expect(page.locator("#support-bundle-preview")).toContainText(/abcd1234ef567890/);
    await expect(page.locator("#support-bundle-preview")).toContainText(/service\.json/);
    const write = page.locator("#support-bundle-write");
    await expect(write).toBeDisabled();
    await page.locator("#support-bundle-reviewer").fill("alice");
    await expect(write).toBeEnabled();
    await write.click();
    await expect(page.locator("#support-bundle-written")).toContainText(
      /support-bundles\/bundle-abcd1234ef56/,
    );
    expect(stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText())).toContain(
      "Approved support bundle written to the state directory.",
    );
  });

  test("diagnostics update applies from URL sources directly", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await openSection(page, "diagnostics-advanced");
    await page.locator("#update-manifest-url").fill("http://127.0.0.1:8080/manifest.json");
    await page.locator("#update-artifact-url").fill("http://127.0.0.1:8080/quantlinks.tar.gz");
    const apply = page.locator("#update-apply-button");
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#update-result")).toContainText(/Update result/i);
    expect(stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText())).toContain(
      "Update activated in slot b as v2.0.0 counter 2.",
    );
  });

  test("settings are schema-driven, apply directly, and show provenance", async ({ page }) => {
    await openApp(page, { route: "settings" });
    await expect(page.locator(".resolver-card")).toContainText(/Resolver and DNS/i);
    await expect(page.locator("#setting-vpn-dns_mode")).toBeVisible();
    await expect(page.locator("#setting-dns-stub_enabled")).toBeVisible();
    await expect(page.locator("#setting-dns-stub_listen")).toBeVisible();
    await expect(page.locator("#setting-dns-upstream")).toBeVisible();
    await expect(page.locator("#setting-vpn-kill_switch")).toBeChecked();
    await expect(page.locator("#setting-routing-default_profile")).toHaveValue("direct-multipath");
    await expect(page.locator("#setting-node-role")).toHaveValue("desktop");
    await expect(page.locator("#setting-network-max_peers")).toHaveValue("64");
    await openSection(page, "settings-advanced");
    await expect(page.locator("#setting-radio-enabled")).toBeVisible();
    await expect(page.locator("#setting-radio-kind")).toHaveValue("rnode");
    await expect(page.locator("#setting-secrets-node_key_handle")).toBeVisible();
    await expect(page.locator("#main-content")).toContainText(/compiled defaults → signed policy bundle/);
    await page.locator("#setting-network-max_peers").fill("32");
    const apply = page.locator("#settings-apply-button");
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Configuration applied at generation/i);
    await expect(page.locator("#settings-staged-summary")).toContainText(/No staged settings changes/i);
    await expect(page.getByRole("button", { name: /Plan staged changes|Stage settings preview/i })).toHaveCount(0);
  });

  test("messages composer sends through the local API and shows history", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator("#section-messages-contact-moon")).toContainText(/hello from the moon/i);
    await page.locator("#messages-body-moon").fill("reply from desktop");
    await page.locator("#messages-send-moon").click();
    await expect
      .poll(async () => stripIsolation(await page.locator("#notice-region:not(.empty), [data-action-notice]").innerText()))
      .toMatch(/Message queued\. It will send when you are connected\./);
    await expect(page.locator("#messages-body-moon")).toHaveValue("");
  });

  test("connect keeps presets and pause without hosting the inbox", async ({ page }) => {
    await openApp(page, { route: "connect" });
    await expect(page.locator("#messages-send")).toHaveCount(0);
    await expect(page.locator("#chat-log")).toHaveCount(0);
    await expect(page.locator("#main-content")).not.toContainText(/hello from the moon/);
    await expect(page.getByRole("link", { name: "Open messages" })).toBeVisible();
  });

  test("unknown docs hash falls back to the docs surface", async ({ page }) => {
    await openApp(page);
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await navigate(page, "docs/not-a-real-anchor");
    await expect(page.locator("#main-content .surface")).toContainText(/Versioned in-app documentation/i);
    await expect(page.locator('.app-nav a[aria-current="page"]')).toHaveCount(0);
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
    expect(errors, `page errors: ${errors.join("\n")}`).toEqual([]);
  });

  test("docs TOC anchors and settings submit retain keyboard focus after rerender", async ({ page }) => {
    await openApp(page, { route: "docs" });
    const anchor = page.locator('.docs-toc a[data-doc-anchor="connect"]');
    await anchor.focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#doc-connect")).toHaveClass(/highlighted/);
    await expect(page.locator("#doc-toc-connect")).toBeFocused();

    await navigate(page, "settings");
    await expect(page.locator("#settings-apply-button")).toBeDisabled();
    await page.locator("#setting-network-max_peers").fill("16");
    await expect(page.locator("#settings-apply-button")).toBeEnabled();
  });

  test("diagnostics support inbox preserves drafts and labels the read-state column", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#support-invite-recipient").fill("reader-abc");
    await page.locator("#support-reader-id").fill("reader-1");
    await page.locator("#support-bundle-id").fill("bundle-1");
    await page.locator("#support-bundle-list").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/List bundles: 1/i);
    await expect(page.locator("#support-invite-recipient")).toHaveValue("reader-abc");
    await expect(page.locator("#support-reader-id")).toHaveValue("reader-1");
    await expect(page.locator("#support-bundle-id")).toHaveValue("bundle-1");
    const table = page.locator("table.data-table").filter({ hasText: "bundle-1" });
    await expect(table.locator("th").last()).toHaveText("Read");
    await expect(page.locator("#support-bundle-read")).toHaveText("Read bundle");

    await page.locator("#support-invite-recipient").fill("reader-abc");
    await page.locator("#support-invite-code").fill("123456");
    await page.locator("#support-invite-ttl").fill("24");
    await page.locator("#support-invite-create").click();
    await expect(page.locator("#support-invite-message")).toHaveValue(/a{64,}/);
  });

  test("telemetry consent drafts survive an action error and grant directly", async ({ page }) => {
    let grantCalls = 0;
    await page.route("**/api/workflow_call", async (route) => {
      if (route.request().postData()?.includes('"telemetry.grant"') === true) {
        grantCalls += 1;
        if (grantCalls === 1) {
          await route.fulfill({
            status: 200,
            contentType: "application/json",
            body: JSON.stringify({ ok: false, error: "consent rejected" }),
          });
          return;
        }
      }
      await route.continue();
    });
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-expires-at").fill("1800000000000");
    await page.locator("#telemetry-step-up-passphrase").fill("test passphrase 123");
    await page.locator("#telemetry-step-up-enroll").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/passphrase enrolled/i);
    await page.locator("#telemetry-consent-grant").click();
    await expect(page.locator('[data-action-error="telemetry-consent-grant"]')).toContainText(
      /consent rejected/i,
    );
    await expect(page.locator("#telemetry-public-publish")).toBeChecked();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(
      "protocol_version,platform_family",
    );
    await expect(page.locator("#telemetry-step-up-passphrase")).toHaveValue("test passphrase 123");
    await page.locator("#telemetry-consent-grant").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Telemetry consent granted/i);
  });

  test("staged kill switch survives a status refresh", async ({ page }) => {
    await openApp(page, { route: "network" });
    await openSection(page, "network-advanced-danger");
    const killSwitch = page.locator("#network-kill-switch");
    await expect(killSwitch).toBeChecked();
    await killSwitch.uncheck();
    await expect(page.locator("#network-draft-toml")).toHaveValue(/kill_switch = false/);
    await navigate(page, "overview");
    await page.locator("#refresh-status").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Status refreshed/i);
    await navigate(page, "network");
    await openSection(page, "network-advanced-danger");
    await expect(page.locator("#network-kill-switch")).not.toBeChecked();
    await expect(page.locator("#network-draft-toml")).toHaveValue(/kill_switch = false/);
    await navigate(page, "overview");
    await expect(page.locator("#vpn-kill-switch")).not.toBeChecked();
  });

  test("live refresh keeps uncontrolled drafts", async ({ page }) => {
    test.setTimeout(45_000);
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=draft-peer&name=Draft");
    await page.locator("#contact-add-petname").fill("Draft Peer");
    await openSection(page, "contacts-sharing");
    await page.locator("#share-target").fill("/tmp/draft.pdf");
    await page.locator("h1").click();
    await page.waitForTimeout(6_000);
    await expect(page.locator("#contact-add-input")).toHaveValue("p2p://contact?peer=draft-peer&name=Draft");
    await expect(page.locator("#contact-add-petname")).toHaveValue("Draft Peer");
    await expect(page.locator("#share-target")).toHaveValue("/tmp/draft.pdf");

    await navigate(page, "network");
    await page.locator("#profile-name").fill("Draft profile");
    await page.locator("h1").click();
    await page.waitForTimeout(6_000);
    await expect(page.locator("#profile-name")).toHaveValue("Draft profile");

    await navigate(page, "network");
    await page.locator("#network-draft-toml").fill("[network]\nmax_peers = 48\n");
    await page.locator("h1").click();
    await page.waitForTimeout(6_000);
    await expect(page.locator("#network-draft-toml")).toHaveValue(/max_peers = 48/);
    await expect(page.locator("#network-apply-button")).toBeEnabled();
  });

  test("overview resolver summary links to resolver settings", async ({ page }) => {
    await openApp(page, { route: "overview" });
    const privacy = page.locator(".privacy-summary-card");
    await expect(privacy).toContainText(/Resolver/i);
    await expect(privacy.locator('a[href="#/settings"]')).toBeVisible();
  });

  test("unbound transport helper stages the default UDP bind", async ({ page }) => {
    await page.route("**/api/diagnostics", async (route) => {
      const response = await route.fetch();
      const payload: unknown = await response.json();
      if (isRecord(payload) && isRecord(payload["result"])) {
        const subsystems = payload["result"]["subsystems"];
        if (Array.isArray(subsystems)) {
          for (const subsystem of subsystems) {
            if (isRecord(subsystem) && subsystem["name"] === "frame-transport") {
              subsystem["detail"] = "udp_bound=disabled udp_peers=0 radio_bridge=false";
            }
          }
        }
      }
      await route.fulfill({ response, json: payload });
    });
    await openApp(page, { route: "overview" });
    await expect(page.locator("#port-status")).toContainText(/No UDP transport is bound/i);
    await page.locator("#port-bind-default").click();
    await expect(page).toHaveURL(/#\/network$/);
    await expect(page.locator("#network-draft-toml")).toHaveValue(/\[messaging\]\s+udp_bind = "0\.0\.0\.0:9443"/);
  });

  test("info notices can be dismissed and time out automatically", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.locator("#language-select").selectOption("fr");
    await expect(page.locator("#notice-dismiss")).toBeVisible();
    await page.locator("#notice-dismiss").click();
    await expect(page.locator("#notice-region")).toHaveClass(/empty/);
    await page.locator("#language-select").selectOption("en");
    await expect(page.locator("#notice-region")).not.toHaveClass(/empty/);
    await expect(page.locator("#notice-region")).toHaveClass(/empty/, { timeout: 9_000 });
  });

  test("error banners can be dismissed", async ({ page }) => {
    await page.route("**/api/status", async (route) => {
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({ ok: false, error: "banner failure" }),
      });
    });
    await openApp(page, { route: "overview" });
    await expect(page.locator("#error-region")).toContainText("banner failure");
    await expect(page.locator("#error-dismiss")).toBeVisible();
    await page.locator("#error-dismiss").click();
    await expect(page.locator("#error-region")).toHaveClass(/empty/);
  });

  test("overview refreshes status", async ({ page }) => {
    await openApp(page);
    expect(await surfaceText(page)).toContain("3 active peers");
    await page.locator("#refresh-status").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Status refreshed/i);
    await navigate(page, "overview");
  });

  test("live refresh preserves the page scroll position while reading", async ({ page }) => {
    test.setTimeout(45_000);
    await page.setViewportSize({ width: 1280, height: 720 });
    await openApp(page, { route: "diagnostics" });
    await page.evaluate(() => window.scrollTo(0, 900));
    const before = await page.evaluate(() => window.scrollY);
    expect(before).toBeGreaterThan(500);
    await page.waitForTimeout(6_000);
    const after = await page.evaluate(() => window.scrollY);
    expect(after).toBeGreaterThan(500);
    expect(Math.abs(after - before)).toBeLessThan(5);
  });

  test("refreshing keeps the authenticated session and active route", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await clickNav(page, "settings");
    await expect(page.locator("#main-content .surface")).toContainText(/Schema-driven settings form/i);
    await page.reload();
    await expect(page.locator("#main-content .surface")).toContainText(/Schema-driven settings form/i);
    await expect(page.locator("#setting-node-display_name")).toHaveValue("lunar-ops");
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
    const exposed = await page.evaluate(() => ({
      local: JSON.stringify(window.localStorage),
      session: JSON.stringify(window.sessionStorage),
      hash: window.location.hash,
    }));
    expect(exposed.local).not.toContain(E2E_TOKEN);
    expect(exposed.session).not.toContain(E2E_TOKEN);
    expect(exposed.hash).not.toContain(E2E_TOKEN);
  });

  test("shutdown button works after refresh and shows completion before closing the tab", async ({ page }) => {
    test.setTimeout(45_000);
    await openApp(page, { route: "overview" });
    await page.reload();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    const shutdownCalls: string[] = [];
    page.on("request", (request) => {
      if (request.url().endsWith("/api/shutdown")) shutdownCalls.push(request.url());
    });
    await page.locator("#shutdown-all-button").click();
    await expect(page.locator("#shutdown-complete")).toContainText(
      /All Quantlinks apps are shut down/i,
    );
    expect(shutdownCalls).toHaveLength(1);
  });
});
