// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { BASE_URL, E2E_TOKEN, navigate, openAllPageSections, openApp, openSection, stripIsolation } from "./helpers";

async function regionText(page: Page, selector: string): Promise<string> {
  return stripIsolation((await page.locator(selector).allInnerTexts()).join(" "));
}

test.describe("guided onboarding, dashboard, and modern chat", () => {
  test("first-run wizard applies smart defaults directly and shares a QR pairing link", async ({ page }) => {
    await openApp(page, { route: "setup" });
    await expect(page.locator("#surface-heading")).toContainText("Guided setup");
    await expect(page.locator("#setup-local-id")).toContainText("lunar-ops");
    await page.locator("#setup-display-name").fill("Studio node");
    await expect(page.locator("#setup-identity-advanced")).toBeVisible();
    expect(await page.locator("#setup-identity-advanced").evaluate((node) => (node instanceof HTMLDetailsElement ? node.open : null))).toBe(false);
    await page.locator("#setup-identity-advanced-summary").click();
    await expect(page.locator("#setup-node-key-handle")).toHaveText("keystore:node");
    await expect(page.locator("#setup-user-key-handle")).toHaveText("keystore:user");

    await page.locator("#setup-next-1").click();
    await expect(page.locator("#setup-step-network")).toBeVisible();
    await expect(page.locator("#setup-network-mode")).toHaveValue("internet");
    await expect(page.locator("#setup-step-vpn")).toBeVisible();
    await expect(page.locator("#setup-nat")).toBeVisible();
    await expect(page.locator("#setup-nat")).toBeChecked();
    await expect(page.locator("#setup-discovery")).toBeVisible();
    await expect(page.locator("#setup-discovery")).toBeChecked();
    await expect(page.locator("#setup-network-advanced")).toBeVisible();
    expect(await page.locator("#setup-network-advanced").evaluate((node) => (node instanceof HTMLDetailsElement ? node.open : null))).toBe(false);
    await page.locator("#setup-network-advanced-summary").click();
    await expect(page.locator("#setup-storage-location")).toHaveValue(/store-forward$/);
    await expect(page.locator("#setup-preset")).toHaveValue("fast-transfer");
    await page.locator("#setup-vpn-enabled").check();
    await expect(page.locator("#setup-dns-mode")).toHaveValue("remote");
    await page.locator("#setup-routing-mode").selectOption("full");
    await page.locator("#setup-dns-mode").selectOption("remote");
    await page.locator("#setup-next-2").click();

    await expect(page.locator("#setup-step-review")).toBeVisible();
    await expect(page.locator("#setup-review-network-mode")).toContainText("Online");
    expect(await page.locator("#setup-advanced").evaluate((node) => (node instanceof HTMLDetailsElement ? node.open : null))).toBe(false);
    await page.locator("#setup-advanced-summary").click();
    await expect(page.locator("#setup-toml-preview")).toBeVisible();
    await expect(page.locator("#setup-toml-preview")).toContainText('display_name = "Studio node"');
    await expect(page.locator("#setup-toml-preview")).toContainText('split_tunnel = false');
    await expect(page.locator("#setup-toml-preview")).toContainText('dns_mode = "remote"');
    await expect(page.locator("#setup-toml-preview")).toContainText("enable_dht = true");
    await expect(page.locator("#setup-toml-preview")).toContainText(
      'allowed_routing_profiles = ["direct-multipath", "compact-spanning-mesh", "garlic-mixnet"]',
    );
    await expect(page.locator("#setup-toml-preview")).toContainText("allow_garlic = true");
    await expect(page.locator("#setup-toml-preview")).not.toContainText("0.0.0.0/0");
    await expect(page.locator("#setup-toml-preview")).not.toContainText("::/0");
    await expect(page.locator("#setup-toml-preview")).not.toContainText("routes =");
    await expect(page.locator("#setup-apply")).toBeEnabled();
    await page.locator("#setup-apply").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Setup applied at generation");
    await expect(page.locator("#setup-step-body")).toContainText("Your identity, storage, network, and VPN preferences are saved");
    await expect(page.locator("#setup-invite-link")).toHaveValue(/^p2p:\/\/contact\?peer=lunar-ops/);
    await expect(page.locator("#setup-invite-link")).toHaveValue(/endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8/);
    await expect(page.locator("#setup-invite-qr")).toBeVisible();
    await expect(page.locator("#setup-invite-qr")).toHaveAttribute("role", "img");
    await expect(page.locator("#setup-open-chat")).toHaveAttribute("href", "#/messages");
    expect(await page.evaluate(() => localStorage.getItem("quantlinks.ui.setup.dismissed.v1"))).toBe("true");

    await navigate(page, "settings");
    await expect(page.locator("#setting-node-display_name")).toHaveValue("Studio node");
    const fieldHelp = page
      .locator(".setting-field")
      .filter({ has: page.locator("#setting-node-display_name") })
      .locator(".help-link");
    await expect(fieldHelp).toHaveAttribute("title", /Optional display name/i);
  });

  test("wizard validates display name and reports clear loading/error states", async ({ page }) => {
    await page.route("**/api/apply_config", async (route) => {
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({ ok: false, error: "apply rejected by policy" }),
      });
    });
    await openApp(page, { route: "setup" });
    await page.locator("#setup-display-name").fill("");
    await page.locator("#setup-next-1").click();
    await expect(page.locator("#error-region")).toContainText(/display name/i);

    await page.locator("#setup-display-name").fill("Valid node");
    await page.locator("#setup-next-1").click();
    await page.locator("#setup-next-2").click();
    await page.locator("#setup-apply").click();
    await expect(page.locator("#error-region")).toContainText("apply rejected by policy");
    await expect(page.locator("#setup-apply")).toBeEnabled();
  });

  test("network mode choices update preset and smart defaults without blocking edits", async ({ page }) => {
    await openApp(page, { route: "setup" });
    await page.locator("#setup-display-name").fill("Mode node");
    await page.locator("#setup-next-1").click();
    await page.locator("#setup-network-advanced-summary").click();
    await page.locator("#setup-network-mode").selectOption("lan");
    await expect(page.locator("#setup-preset")).toHaveValue("lan-mesh");
    await expect(page.locator("#setup-nat")).not.toBeChecked();
    await expect(page.locator("#setup-discovery")).not.toBeChecked();
    await page.locator("#setup-network-mode").selectOption("constrained");
    await expect(page.locator("#setup-preset")).toHaveValue("field");
    await page.locator("#setup-network-mode").selectOption("internet");
    await expect(page.locator("#setup-preset")).toHaveValue("fast-transfer");
    await expect(page.locator("#setup-nat")).toBeChecked();
    await expect(page.locator("#setup-discovery")).toBeChecked();
    await page.locator("#setup-preset").selectOption("lan-mesh");
    await expect(page.locator("#setup-nat")).not.toBeChecked();
    await expect(page.locator("#setup-discovery")).not.toBeChecked();
    await expect(page.locator("#setup-network-mode")).toHaveValue("lan");
    await page.locator("#setup-preset").selectOption("fast-transfer");
    await expect(page.locator("#setup-nat")).toBeChecked();
    await expect(page.locator("#setup-discovery")).toBeChecked();
  });

  test("dashboard shows connection metrics, port/NAT diagnostics, and direct VPN apply", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await expect(page.locator("#dashboard-connection")).toContainText("Direct");
    await expect(page.locator("#connection-explainer")).toContainText("Derived from active peers");
    await expect(page.locator("#dashboard-peers")).toContainText("3");
    await expect(page.locator("#dashboard-latency")).toContainText(/ms/);
    await expect(page.locator("#dashboard-tx")).not.toBeEmpty();
    await expect(page.locator("#dashboard-rx")).not.toBeEmpty();
    await expect(page.locator("#dashboard-crypto-health")).toContainText("Post-quantum");
    await expect(page.locator("#port-status")).toContainText("0.0.0.0:9443");
    await expect(page.locator("#port-status-hint")).toContainText("UDP messaging transport");
    await expect(page.locator("#nat-status")).toContainText("directly");
    await expect(page.locator("#reachability-status")).toContainText("No contacts yet");
    await expect(page.locator(".vpn-status-strip")).toBeVisible();
    await expect(page.locator("#vpn-pending-state")).toContainText("No pending VPN changes");

    await expect(page.locator("#dashboard-throughput")).toContainText("Measuring");
    await page.waitForTimeout(50);
    await page.locator("#refresh-status").click();
    await expect.poll(() => regionText(page, "#dashboard-throughput")).toContain("Sampled from daemon byte counters");
    await expect(page.locator("#dashboard-tx")).toContainText(/Mb\/s/);
    await expect(page.locator("#dashboard-rx")).toContainText(/Mb\/s/);

    await page.locator("#vpn-toggle").check();
    await expect(page.locator("#vpn-dns-mode")).toHaveValue("remote");
    await page.locator("#vpn-dns-mode").selectOption("disabled");
    await expect(page.locator("#vpn-dns-warning")).toContainText("DNS queries can bypass the VPN");
    await page.locator("#vpn-dns-mode").selectOption("remote");
    await expect(page.locator("#vpn-dns-warning")).toHaveCount(0);
    await page.locator("#vpn-routing-mode").selectOption("full");
    await expect(page.locator("#vpn-pending-state")).toContainText("Pending changes");
    await expect(page.locator("#vpn-routes")).toBeVisible();
    await expect(page.locator(".vpn-controls")).toContainText("Default routes like 0.0.0.0/0");
    await page.locator("#vpn-routes").fill("0.0.0.0/0");
    await page.locator("#vpn-apply-button").click();
    await expect.poll(() => regionText(page, "#error-region")).toContain("Default route 0.0.0.0/0 is not allowed");
    await page.locator("#vpn-routes").fill("");
    await page.locator("#vpn-apply-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("VPN settings applied at generation");
    await expect(page.locator("#dashboard-vpn-state")).toContainText("VPN on");
    await expect(page.locator("#vpn-pending-state")).toContainText("No pending VPN changes");
    await expect(page.locator("#vpn-applied-state")).toContainText("VPN on");
    await expect(page.locator("#vpn-applied-state")).toContainText("Full tunnel");
  });

  test("active tunnel sessions show connected even when status peer count is zero", async ({ page }) => {
    await page.route("**/api/status", async (route) => {
      const response = await route.fetch();
      const payload: unknown = await response.json();
      if (typeof payload === "object" && payload !== null && "result" in payload) {
        const result = payload.result;
        if (typeof result === "object" && result !== null && "active_peers" in result) {
          result.active_peers = 0;
        }
      }
      await route.fulfill({ response, json: payload });
    });
    await openApp(page, { route: "overview" });
    await expect(page.locator(".connection-badge")).toContainText("Direct");
    await expect(page.locator("#dashboard-connection")).toContainText("Direct");
    await expect(page.locator("#dashboard-peers")).not.toContainText("0");
  });

  test("enabling the VPN tunnel leaves the blocked state when no peer path exists", async ({ page }) => {
    await page.route("**/api/status", async (route) => {
      const response = await route.fetch();
      const payload: unknown = await response.json();
      if (typeof payload === "object" && payload !== null && "result" in payload) {
        const result = payload.result;
        if (typeof result === "object" && result !== null && "active_peers" in result) {
          result.active_peers = 0;
        }
      }
      await route.fulfill({ response, json: payload });
    });
    await page.route("**/api/diagnostics", async (route) => {
      const response = await route.fetch();
      const payload: unknown = await response.json();
      if (typeof payload === "object" && payload !== null && "result" in payload) {
        const result = payload.result;
        if (typeof result === "object" && result !== null) {
          if ("fast_path_sessions" in result) result.fast_path_sessions = [];
          if ("mesh_paths" in result) result.mesh_paths = [];
        }
      }
      await route.fulfill({ response, json: payload });
    });
    await openApp(page, { route: "overview" });
    await expect(page.locator(".connection-badge")).toContainText("Blocked");
    await page.locator("#vpn-toggle").check();
    await page.locator("#vpn-apply-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("VPN settings applied");
    await expect(page.locator(".connection-badge")).toContainText("Relay");
    await expect(page.locator(".connection-badge")).not.toContainText("Blocked");
  });

  test("dashboard applies a selected contact endpoint as VPN exit node", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=exit-peer&name=Exit%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await expect(page.locator("#section-contacts-pairing")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await page.evaluate(() => {
      window.location.hash = "#/overview";
    });
    await expect(page.locator("#section-overview-vpn")).toHaveCount(1);
    await openAllPageSections(page);
    await expect(page.locator("#vpn-exit-node")).toBeVisible();
    await page.locator("#vpn-toggle").check();
    await page.locator("#vpn-exit-node").selectOption("2e7c9a1b4d5e6f708192a3b4c5d6e7f8");
    await page.locator("#vpn-apply-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("VPN settings applied");
  });

  test("chat sections group messages, search history, reply, and share files inline", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=peer-file&name=File%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await expect(page.locator("#section-contacts-pairing")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-moon")).toHaveCount(1);
    await openAllPageSections(page);

    const moonSection = page.locator("#section-messages-contact-moon");
    await expect(moonSection).toContainText("hello from the moon");
    await expect(page.locator("#chat-connection")).toHaveCount(0);
    await expect(page.locator("#chat-radio-status")).toHaveCount(0);

    await page.locator("#messages-search").fill("no-such-text");
    await expect(page.locator("#chat-empty-moon")).toContainText("No messages match");
    await page.locator("#messages-search-clear").click();

    await page.locator("#section-messages-contact-moon > summary").click();
    await page.locator("#section-messages-contact-moon > summary").click();
    await page.locator("#message-reply-msg-001").click();
    await expect(page.locator("#messages-reply-banner-moon")).toContainText("hello from the moon");
    await page.locator("#messages-body-moon").fill("reply body");
    await expect(page.locator("#chat-typing-moon")).toContainText("Drafting a message");
    await page.locator("#messages-send-moon").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Message queued. It will send when you are connected.");
    await expect(page.locator("#messages-body-moon")).toHaveValue("");
    await expect(moonSection.locator(".chat-message").last()).toContainText("You → moon");
    const replyText = await moonSection.locator(".chat-message").last().innerText();
    expect(replyText.split("hello from the moon").length - 1).toBe(1);

    const fileSection = page.locator("#section-messages-contact-peer-file");
    await expect(fileSection).toHaveCount(1);
    await page.locator("#chat-file-input-peer-file").setInputFiles({
      name: "notes.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("hello shared file"),
    });
    await expect(fileSection.locator(".chat-attachment")).toContainText("notes.txt");
    await expect(fileSection.locator(".chat-attachment")).toContainText("Ready to send");
    await expect(fileSection.locator(".chat-attachment-preview")).toContainText("hello shared file");
    await page.locator("#messages-body-peer-file").fill("file attached");
    await page.locator("#messages-send-peer-file").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Message queued. It will send when you are connected.");
    await expect(fileSection.locator(".chat-shared-files")).toHaveCount(0);
    await expect(page.locator("#chat-attachment-tray-peer-file")).toHaveCount(0);
    await expect.poll(async () => regionText(page, ".chat-file-link")).toContain("notes.txt");
    await expect.poll(async () => regionText(page, ".chat-file-link")).toContain("hello shared file");
    await expect(page.locator(".chat-file-download")).toHaveAttribute("download", "notes.txt");
    await expect(page.locator(".chat-file-download")).toHaveAttribute(
      "href",
      /^data:application\/octet-stream;base64,/,
    );
    await navigate(page, "files");
    await expect(page.locator(".shared-file-row")).toContainText("notes.txt");
  });

  test("failed file transfer keeps the attachment retryable", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=peer-retry&name=Retry%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await expect(page.locator("#section-contacts-pairing")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    let failTransfer = true;
    await page.route("**/api/start_resource_transfer", async (route) => {
      if (failTransfer) {
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({ ok: false, error: "transfer rejected" }),
        });
        return;
      }
      await route.continue();
    });
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-peer-retry")).toHaveCount(1);
    await openAllPageSections(page);
    const section = page.locator("#section-messages-contact-peer-retry");
    await page.locator("#chat-file-input-peer-retry").setInputFiles({
      name: "retry.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("retry me"),
    });
    await expect(section.locator(".chat-attachment")).toContainText("retry.txt");
    await page.locator("#messages-body-peer-retry").fill("with attachment");
    await page.locator("#messages-send-peer-retry").click();
    await expect.poll(() => regionText(page, "#error-region")).toContain("transfer rejected");
    await expect(section.locator(".chat-attachment.error")).toContainText("retry.txt");
    await expect(page.locator("[id^=chat-attachment-retry-]")).toBeVisible();
    // A live refresh must not overwrite the local retryable failure state
    // with the persisted queued record.
    await page.waitForTimeout(5_500);
    await expect(section.locator(".chat-attachment.error")).toContainText("retry.txt");
    await expect(page.locator("[id^=chat-attachment-retry-]")).toBeVisible();
    await page.locator("[id^=chat-attachment-retry-]").click();
    await expect(section.locator(".chat-attachment")).toContainText("Ready to send");
    failTransfer = false;
    await page.locator("#messages-send-peer-retry").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Message queued. It will send when you are connected.");
    await expect(section.locator(".chat-shared-files")).toHaveCount(0);
    await expect(page.locator("#chat-attachment-tray-peer-retry")).toHaveCount(0);
    await navigate(page, "files");
    await expect(page.locator(".shared-file-row")).toContainText("retry.txt");
  });

  test("contact sharing includes a scannable QR code", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await expect(page.locator("#contact-link-qr")).toBeVisible();
    await expect(page.locator("#contact-link-qr")).toHaveAttribute("role", "img");
    const modules = await page.locator("#contact-link-qr path").getAttribute("d");
    expect(modules?.length ?? 0).toBeGreaterThan(100);
  });
});

test.describe("first-run gate and pairing deep links", () => {
  test("fresh launch without an explicit route opens the guided setup wizard", async ({ page }) => {
    await page.goto(`${BASE_URL}/?locale=en#token=${E2E_TOKEN}`, { waitUntil: "networkidle" });
    await expect(page.locator("#surface-heading")).toContainText("Guided setup");
    await expect(page).toHaveURL(/#\/setup$/);
  });

  test("opening a pairing link prefills the contact form in one step", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.("p2p://contact?peer=deep-peer&name=Deep%20Peer");
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await expect(page.locator("#section-contacts-pairing")).toHaveCount(1);
    await openAllPageSections(page);
    await expect(page.locator("#contact-add-input")).toHaveValue("p2p://contact?peer=deep-peer&name=Deep%20Peer");
    await expect(page.locator("#contact-add-petname")).toHaveValue("Deep Peer");
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Pairing link loaded");
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await expect(page.locator("#contact-list")).toContainText("Deep Peer");
  });

  test("malformed pairing links show a clear error", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.("p2p://contact?peer=bad%20peer");
    });
    await expect(page.locator("#error-region")).toContainText("invalid or malformed");
  });

  test("hiding the overview checklist does not skip guided setup", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.locator("#setup-dismiss").click();
    await expect(page.locator(".setup-card")).toHaveCount(0);
    expect(await page.evaluate(() => localStorage.getItem("quantlinks.ui.setup.guide.hidden.v1"))).toBe("true");
    expect(await page.evaluate(() => localStorage.getItem("quantlinks.ui.setup.dismissed.v1"))).not.toBe("true");
    await page.goto(`${BASE_URL}/?locale=en&fresh=1#token=${E2E_TOKEN}`, { waitUntil: "networkidle" });
    await expect(page).toHaveURL(/#\/setup$/);
    await expect(page.locator("#surface-heading")).toContainText("Guided setup");
  });

  test("upgraded users who dismissed onboarding stay dismissed", async ({ page }) => {
    await page.addInitScript(() => {
      try {
        localStorage.setItem("quantlinks.ui.setup.dismissed.v1", "true");
        localStorage.removeItem("quantlinks.ui.setup.wizard.v1");
      } catch {
        // Storage is optional in hardened browser profiles.
      }
    });
    await openApp(page, { route: "overview" });
    await expect(page).not.toHaveURL(/#\/setup$/);
    await expect(page.locator(".setup-card")).toHaveCount(0);
    await expect(page.locator("#setup-show")).toBeVisible();
  });

  test("share deep links keep a pending share preview", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.("p2p://share/share-1");
    });
    await expect(page).toHaveURL(/#\/messages$/);
    await openSection(page, "messages-pending-share");
    await expect(page.locator("#pending-share-id")).toHaveText("p2p://share/share-1");
    await expect(page.locator("#pending-share-preview")).toBeVisible();
  });

  test("messages hides the pending share card until a share deep link arrives", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator(".pending-share-card")).toHaveCount(0);
    await expect(page.locator("#pending-share-id")).toHaveCount(0);
  });
});

test.describe("pairing accept banner", () => {
  test("opening a pairing link shows a review banner with one-click add and dismiss", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=banner-peer&name=Banner%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await openSection(page, "contacts-pairing");
    await expect(page.locator("#pairing-accept")).toBeVisible();
    await expect(page.locator("#pairing-accept")).toContainText("Banner Peer");
    await expect(page.locator("#pairing-accept")).toContainText("Included");
    await expect(page.locator("#contact-accept-button")).toBeVisible();
    await page.locator("#contact-dismiss-button").click();
    await expect(page.locator("#pairing-accept")).toHaveCount(0);
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("dismissed");

    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=banner-peer&name=Banner%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await openSection(page, "contacts-pairing");
    await expect(page.locator("#contact-accept-button")).toBeVisible();
    await page.locator("#contact-accept-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await expect(page.locator("#pairing-accept")).toHaveCount(0);
    await expect(page.locator("#contact-list")).toContainText("Banner Peer");
  });
});
