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
  { route: "network", marker: /Plan configuration/i },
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
      await expect(active).toHaveCount(1);
      await expect(active).toHaveAttribute("data-route", canonicalNavRoute(surface.route));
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
    for (const route of ["overview", "peers-requests", "messages", "connect", "network", "workloads", "policy-resilience", "diagnostics", "settings", "setup", "docs"]) {
      await expect(page.locator(`.app-nav a[data-route="${route}"]`)).toBeVisible();
    }
  });

  test("navigates between surfaces with hash routing and contextual help links", async ({ page }) => {
    await openApp(page);
    for (const surface of SURFACES) {
      await clickNav(page, surface.route);
      await expect(page.locator("#main-content .surface")).toContainText(surface.marker);
      await expect(page.locator(`.app-nav a[data-route="${canonicalNavRoute(surface.route)}"]`)).toHaveAttribute(
        "aria-current",
        "page",
      );
    }

    await clickNav(page, "network");
    await expect(page.locator("#main-content .surface")).toContainText(/Plan configuration/i);
    await page.locator('#main-content .help-link[data-help-anchor="network"]').first().click();
    await expect(page.locator("#main-content .surface")).toContainText(/Showing pinned anchor:/i);
    await expect(page.locator("#doc-network")).toHaveClass(/highlighted/);
    await expect(page.locator('.docs-toc a[aria-current="location"]')).toHaveAttribute(
      "data-doc-anchor",
      "network",
    );
  });

  test("connect preset explainers update and require plan confirmation before applying", async ({ page }) => {
    await openApp(page, { route: "connect" });
    await expect(page.locator("#preset-explainer")).toContainText(/Maximizes throughput/i);
    await page.locator('button[data-preset="anonymous"]').click();
    await expect(page.locator("#notice-region")).toContainText(/plan ready for review/i);
    await expect(page.locator("#connect-plan-result")).toBeVisible();
    await expect(page.locator("#connect-apply-button")).toBeDisabled();
    await page.getByRole("checkbox", { name: /I reviewed the plan/i }).check();
    await expect(page.locator("#connect-apply-button")).toBeEnabled();
    await page.locator("#connect-apply-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Preset applied:/i);
    await expect(page.locator("#notice-region")).toContainText(/Anonymous/);
  });

  test("connect preset button invalidates stale plan when replanning fails", async ({ page }) => {
    let planCalls = 0;
    await page.route("**/api/plan_config", async (route) => {
      planCalls += 1;
      if (planCalls === 2) {
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({ ok: false, error: "plan request failed" }),
        });
        return;
      }
      await route.continue();
    });
    await openApp(page, { route: "connect" });
    await page.locator('button[data-preset="anonymous"]').click();
    await expect(page.locator("#connect-plan-result")).toBeVisible();
    await page.locator('button[data-preset="private-browse"]').click();
    await expect(page.locator("#error-region")).toContainText(/plan request failed/i);
    await expect(page.locator("#connect-plan-result")).toHaveCount(0);
    await expect(page.locator("#connect-apply-button")).toHaveCount(0);
  });

  test("network plan, confirmation gate, and apply workflow", async ({ page }) => {
    await openApp(page, { route: "network" });
    await expect(page.locator("#network-apply-button")).toHaveCount(0);
    await page.getByRole("button", { name: /Plan configuration/i }).click();
    await expect(page.locator("#network-plan-result")).toContainText(/Typed config changes/i);
    await expect(page.locator("#network-plan-result")).toContainText(/routing\.default_profile/);
    const apply = page.locator("#network-apply-button");
    await expect(apply).toBeDisabled();
    await page.getByRole("checkbox", { name: /I reviewed the plan/i }).check();
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#notice-region")).toContainText(/Configuration applied at generation/i);
    expect(stripIsolation(await page.locator("#notice-region").innerText())).toMatch(
      /Configuration applied at generation [1-9]\d*/,
    );
    await expect(page.getByRole("heading", { name: /Latest operation/i })).toBeVisible();
    await expect(page.locator("#notice-region")).not.toContainText(/Bearer|e2e-launch-token/);
  });

  test("diagnostics leak test, support review, and doctor repair", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await expect(page.locator("#main-content")).toContainText(/daemon started/);
    await page.getByRole("button", { name: /Run leak test/i }).click();
    await expect(page.locator("#notice-region")).toContainText(/Leak test passed/i);
    await expect(page.locator(".leak-detail")).toContainText(/kill_switch_firewall/);

    await page.locator("#doctor-inspect").click();
    await expect(page.locator("#notice-region")).toContainText(/Doctor result updated/i);
    await expect(page.locator("#main-content")).toContainText(/Healthy/);

    const repair = page.locator("#doctor-repair");
    await repair.click();
    await expect(page.locator("#error-region")).toContainText(/confirm doctor repair/i);
    await page.getByRole("checkbox", { name: /I confirm doctor repair/i }).check();
    await repair.click();
    await expect(page.locator("#notice-region")).toContainText(/Network repair completed/i);
    await expect(page.locator("#main-content")).toContainText(/Restored generation/i);
    await expect(page.locator("#main-content")).toContainText(/fd00::\/8 via tun0/);
  });

  test("diagnostics public telemetry grant works from defaults", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(/protocol_version/);
    await expect(page.locator("#telemetry-expires-at")).not.toHaveValue("0");
    await expect(page.locator("#telemetry-authorization-expires-at")).not.toHaveValue("0");
    const grantButton = page.locator("#telemetry-consent-grant");
    await expect(grantButton).toBeDisabled();
    await page.locator("#telemetry-owner-step-up").check();
    await expect(grantButton).toBeEnabled();
    await grantButton.click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
  });

  test("diagnostics telemetry consent requires step-up and supports grant/revoke", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-expires-at").fill("1800000000000");
    await page.locator("#telemetry-authorization-expires-at").fill("1800000000000");
    const grantButton = page.getByRole("button", { name: /Grant consent/i });
    await expect(grantButton).toBeDisabled();
    await page.locator("#telemetry-owner-step-up").check();
    await expect(grantButton).toBeEnabled();
    await grantButton.click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*Yes/i);
    await expect(page.locator("#main-content")).toContainText(/protocol_version,\s*platform_family/i);
    await page.getByRole("button", { name: /Revoke consent/i }).click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent revoked/i);
    await expect(page.locator("#main-content")).toContainText(/Public publication\s*No/i);
  });

  test("diagnostics update plan, confirmation, apply, and rollback", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await openSection(page, "diagnostics-advanced");
    await page.locator("#update-manifest-json").fill('{"manifest":{"release_id":"v2.0.0"}}');
    await page.locator("#update-artifact-path").fill("/var/lib/quantlinks/update.tar.gz");
    await page.getByRole("button", { name: /Plan update/i }).click();
    await expect(page.locator("#update-plan-result")).toContainText(/Verified update plan/i);
    await expect(page.locator("#update-plan-result")).toContainText(/v2\.0\.0/);
    await expect(page.locator("#update-plan-result")).toContainText(/release_id/);
    expect(stripIsolation(await page.locator("#notice-region").innerText())).toContain(
      "Update plan ready for v2.0.0.",
    );

    const apply = page.locator("#update-apply-button");
    await expect(apply).toBeDisabled();
    await page
      .getByRole("checkbox", { name: /I reviewed the plan and confirm slot activation or rollback/i })
      .check();
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#update-result")).toContainText(/Update result/i);
    await expect(page.locator("#update-result")).toContainText(/v1\.0\.0 \(a\)/);
    expect(stripIsolation(await page.locator("#notice-region").innerText())).toContain(
      "Update activated in slot b as v2.0.0 counter 2.",
    );
    await expect(page.locator("#notice-region")).not.toContainText(/Bearer|e2e-launch-token/);

    // Planning again with an artifact that fails health checks shows rollback.
    await page.locator("#update-artifact-path").fill("/var/lib/quantlinks/rollback.bin");
    await page.getByRole("button", { name: /Plan update/i }).click();
    await expect(page.locator("#update-plan-result")).toBeVisible();
    await page
      .getByRole("checkbox", { name: /I reviewed the plan and confirm slot activation or rollback/i })
      .check();
    await apply.click();
    await expect(page.locator("#notice-region")).toContainText(/Update rolled back/i);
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
    await page
      .getByRole("checkbox", { name: /I reviewed the redacted support bundle/i })
      .check();
    await expect(write).toBeEnabled();
    await write.click();
    await expect(page.locator("#support-bundle-written")).toContainText(
      /support-bundles\/bundle-abcd1234ef56/,
    );
    expect(stripIsolation(await page.locator("#notice-region").innerText())).toContain(
      "Approved support bundle written to the state directory.",
    );
  });

  test("diagnostics update plan from URL sources", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await openSection(page, "diagnostics-advanced");
    await page.locator("#update-manifest-url").fill("http://127.0.0.1:8080/manifest.json");
    await page.locator("#update-artifact-url").fill("http://127.0.0.1:8080/quantlinks.tar.gz");
    await page.getByRole("button", { name: /Plan update/i }).click();
    await expect(page.locator("#update-plan-result")).toContainText(/Verified update plan/i);
    await expect(page.locator("#update-plan-result")).toContainText(/v2\.0\.0/);
    const apply = page.locator("#update-apply-button");
    await page
      .getByRole("checkbox", { name: /I reviewed the plan and confirm slot activation or rollback/i })
      .check();
    await expect(apply).toBeEnabled();
    await apply.click();
    await expect(page.locator("#update-result")).toContainText(/Update result/i);
    expect(stripIsolation(await page.locator("#notice-region").innerText())).toContain(
      "Update activated in slot b as v2.0.0 counter 2.",
    );
  });

  test("settings are schema-driven, stage proposals, and show provenance", async ({ page }) => {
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
    await page.getByRole("button", { name: /Stage settings preview/i }).click();
    await expect(page.locator("#section-network-plan-apply")).toHaveCount(1);
    await openSection(page, "network-plan-apply");
    await expect(page.locator("#network-draft-toml")).toBeVisible();
    await expect(page.locator("#network-draft-toml")).toHaveValue(/\[network\]\s+max_peers = 32/);
    await expect(page.locator("#notice-region")).toContainText(/Settings preview staged/i);
    await page.locator("#network-plan-button").click();
    await expect(page.locator("#network-plan-result")).toBeVisible();
    await page.getByRole("checkbox", { name: /I reviewed the plan/i }).check();
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region")).toContainText(/Configuration applied at generation/i);
  });

  test("messages composer sends through the local API and shows history", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator("#messages-destination")).toBeVisible();
    await expect(page.locator("#main-content")).toContainText(/hello from the moon/);
    await page.locator("#messages-destination").fill("moon");
    await page.locator("#messages-body").fill("reply from desktop");
    await page.locator("#messages-send").click();
    await expect
      .poll(async () => stripIsolation(await page.locator("#notice-region").innerText()))
      .toMatch(/Message queued\. It will send when you are connected\./);
    await expect(page.locator("#messages-body")).toHaveValue("");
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
    await expect(page.locator('.app-nav a[data-route="docs"]')).toHaveAttribute("aria-current", "page");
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
    const submit = page.locator("#settings-save-preview");
    await submit.focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#error-region")).toContainText(/Change at least one setting/i);
    await expect(submit).toBeFocused();
  });

  test("diagnostics support inbox preserves drafts and labels the read-state column", async ({ page }) => {
    await openApp(page, { route: "diagnostics" });
    await page.locator("#support-invite-recipient").fill("reader-abc");
    await page.locator("#support-reader-id").fill("reader-1");
    await page.locator("#support-bundle-id").fill("bundle-1");
    await page.locator("#support-bundle-list").click();
    await expect(page.locator("#notice-region")).toContainText(/List bundles: 1/i);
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

  test("telemetry consent drafts and step-up survive an action error", async ({ page }) => {
    let grantCalls = 0;
    await page.route("**/api/telemetry_consent_grant", async (route) => {
      grantCalls += 1;
      if (grantCalls === 1) {
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({ ok: false, error: "consent rejected" }),
        });
        return;
      }
      await route.continue();
    });
    await openApp(page, { route: "diagnostics" });
    await page.locator("#telemetry-public-publish").check();
    await page.locator("#telemetry-public-fields").fill("protocol_version,platform_family");
    await page.locator("#telemetry-expires-at").fill("1800000000000");
    await page.locator("#telemetry-authorization-expires-at").fill("1800000000000");
    await page.locator("#telemetry-owner-step-up").check();
    await page.locator("#telemetry-consent-grant").click();
    await expect(page.locator("#error-region")).toContainText(/consent rejected/i);
    await expect(page.locator("#telemetry-public-publish")).toBeChecked();
    await expect(page.locator("#telemetry-public-fields")).toHaveValue(
      "protocol_version,platform_family",
    );
    await expect(page.locator("#telemetry-expires-at")).toHaveValue("1800000000000");
    await expect(page.locator("#telemetry-owner-step-up")).toBeChecked();
    await expect(page.locator("#telemetry-consent-grant")).toBeEnabled();
    await page.locator("#telemetry-consent-grant").click();
    await expect(page.locator("#notice-region")).toContainText(/Telemetry consent granted/i);
    await expect(page.locator("#telemetry-owner-step-up")).not.toBeChecked();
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
    await expect(page.locator("#notice-region")).toContainText(/Status refreshed/i);
    await navigate(page, "network");
    await openSection(page, "network-advanced-danger");
    await expect(page.locator("#network-kill-switch")).not.toBeChecked();
    await expect(page.locator("#network-draft-toml")).toHaveValue(/kill_switch = false/);
    await navigate(page, "overview");
    await expect(page.locator("#vpn-kill-switch")).not.toBeChecked();
  });

  test("live refresh keeps uncontrolled drafts and confirm gates", async ({ page }) => {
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
    await page.locator("#network-plan-button").click();
    await expect(page.locator("#network-plan-result")).toBeVisible();
    await page.locator("#network-confirm-apply").check();
    await page.locator("h1").click();
    await page.waitForTimeout(6_000);
    await expect(page.locator("#network-confirm-apply")).toBeChecked();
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

  test("overview refreshes status", async ({ page }) => {
    await openApp(page);
    expect(await surfaceText(page)).toContain("3 active peers");
    await page.locator("#refresh-status").click();
    await expect(page.locator("#notice-region")).toContainText(/Status refreshed/i);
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
