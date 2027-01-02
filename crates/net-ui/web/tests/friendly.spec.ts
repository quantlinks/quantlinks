// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { E2E_TOKEN, openAllPageSections, openApp, openSection, stripIsolation } from "./helpers";

async function regionText(page: Page, selector: string): Promise<string> {
  return stripIsolation((await page.locator(selector).allInnerTexts()).join(" "));
}

test.describe("friendly control-plane workspace", () => {
  test("setup guide tracks first steps, runs connection check, and can be hidden", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await expect(page.locator("#setup-steps")).toBeVisible();
    await expect(page.locator("#setup-role")).toContainText("To do");
    await expect(page.locator("#setup-role")).toContainText("Finish guided setup");
    await expect(page.locator("#setup-check-button")).toBeVisible();

    await page.locator("#connection-check-run").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Connection check complete");
    await expect(page.locator("#connection-check-result")).toBeVisible();
    await expect.poll(() => regionText(page, "#connection-check-result")).toMatch(/Crypto suite 1 is active/);
    await expect.poll(() => regionText(page, "#connection-check-result")).toContain("Leak test passed all 3 checks");
    await expect.poll(() => regionText(page, "#connection-check-result")).toContain("Telemetry is off")
    await expect.poll(() => regionText(page, "#connection-check-result")).toMatch(/3 active peers with \d+ live paths/);
    await expect(page.locator("#setup-check")).toContainText("Done");

    await expect(page.locator(".privacy-summary-card")).toContainText(/Telemetry/i);
    await expect(page.locator(".privacy-summary-card")).toContainText(/VPN kill switch/i);
    await expect(page.locator(".privacy-summary-card")).toContainText(/Off/i);

    await page.locator("#setup-dismiss").click();
    await expect(page.locator(".setup-card")).toHaveCount(0);
    await expect(page.locator("#setup-show")).toBeVisible();
    await page.locator("#setup-show").click();
    await expect(page.locator(".setup-card")).toBeVisible();
  });

  test("contact links add local contacts with safety numbers, verification, blocking, and message labels", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await expect(page.locator("#contact-link-value")).toHaveValue(/^p2p:\/\/contact\?peer=lunar-ops/);
    await expect(page.locator(".people-card")).toContainText(/No contacts yet/i);

    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-mira&name=Mira%20Chen");
    await page.locator("#contact-add-petname").fill("Mira");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact added/i);
    const card = page.locator(".contact-card");
    await expect(card).toHaveCount(1);
    await expect(card).toContainText("Mira");
    await expect(card).toContainText("Unverified");
    await expect(page.locator("#contact-safety-0")).toHaveText(
      /^(?:\d{5} ){11}\d{5}$/,
      { timeout: 5000 },
    );
    await expect(page.locator("#own-safety-number")).toHaveText(
      /^(?:\d{5} ){11}\d{5}$/,
      { timeout: 5000 },
    );

    await page.locator("#contact-verify-0").click();
    await expect(card).toContainText("Verified");
    await page.locator("#contact-block-0").click();
    await expect(card).toContainText("Blocked");
    await expect(page.locator("#contact-message-0")).toBeDisabled();

    await page.locator("#contact-unblock-0").click();
    await page.locator("#contact-message-0").click();
    await expect(page).toHaveURL(/#\/messages$/);
    const miraSection = page.locator("#section-messages-contact-peer-mira");
    await expect(miraSection).toBeVisible();
    await page.locator("#messages-body-peer-mira").fill("hello Mira");
    await page.locator("#messages-send-peer-mira").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toMatch(/Message queued\. It will send when you are connected\./i);

    // Duplicate adds update the existing contact rather than creating a second one.
    await page.locator('.app-nav a[data-route="peers"]').click();
    await page.locator('.surface-tab[data-surface-tab="peers-requests"]').click();
    await expect(page.locator("#section-contacts-pairing")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#contact-add-input").fill("peer-mira");
    await page.locator("#contact-add-petname").fill("Mira Laptop");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact updated/i);
    await expect(page.locator(".contact-card")).toHaveCount(1);
    await expect(page.locator(".contact-card")).toContainText("Mira Laptop");

    // Daemon-backed workspace persistence retains contacts across app restarts.
    await page.evaluate((token) => {
      window.location.hash = `#token=${token}&route=peers-requests`;
    }, E2E_TOKEN);
    await page.reload();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await openAllPageSections(page);
    await expect(page.locator(".contact-card")).toHaveCount(1);
    await expect(page.locator(".contact-card")).toContainText("Mira Laptop");

    await page.locator("#contact-remove-0").click();
    await expect(page.locator(".contact-card")).toHaveCount(0);
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact removed/i);
  });

  test("own safety number matches the contact card for a pairing link with our endpoint", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    const own = stripIsolation(await page.locator("#own-safety-number").innerText());
    expect(own).toMatch(/^(?:\d{5} ){11}\d{5}$/);
    await page.locator("#contact-add-input").fill(
      "p2p://contact?peer=mirror-peer&name=Mirror&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
    );
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#contact-safety-0")).toHaveText(own, { timeout: 5000 });
  });

  test("presence uses authenticated mesh-link sessions and never guesses offline", async ({ page }) => {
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
          if ("mesh_link_sessions" in result) {
            result.mesh_link_sessions = ["9a1b2c3d4e5f60718293a4b5c6d7e8f9"];
          }
        }
      }
      await route.fulfill({ response, json: payload });
    });
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill(
      "p2p://contact?peer=session-peer&name=Session&endpoint=9a1b2c3d4e5f60718293a4b5c6d7e8f9",
    );
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact added/i);
    await expect(page.locator("#contact-safety-0")).toHaveText(/^\d{5}/, { timeout: 5000 });
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#conversation-session-peer")).toContainText("Online");
    await expect(page.locator("#conversation-session-peer")).not.toContainText("Offline");
    await page.locator("#conversation-session-peer").click();
    await expect(page.locator("#section-messages-contact-session-peer")).toContainText("Online");
    await expect(page.locator("#section-messages-contact-session-peer")).not.toContainText("Offline");
  });

  test("contact profiles show signed service descriptors and refresh them", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-mira&name=Mira");
    await page.locator("#contact-add-petname").fill("Mira");
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");

    const profile = page.locator("#contact-profile-0");
    await expect(profile).toBeVisible();
    await expect(profile).toContainText("Profile");
    await expect(profile).toContainText("Signed services");
    await expect(page.locator("#contact-services-empty-0")).toContainText(
      "No signed service descriptors announced yet.",
    );

    await page.locator("#contact-refresh-services-0").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain(
      "Service descriptors refreshed for Mira",
    );
    const services = page.locator("#contact-services-0");
    await expect(services.locator(".contact-service")).toHaveCount(3);
    await expect(services).toContainText("Chat");
    await expect(services).toContainText("File transfer");
    await expect(services).toContainText("Site");
    await expect(services).toContainText("peer-mira");
    await expect(services).toContainText("p2p://share/share-1");
    expect(
      stripIsolation(await services.locator(".contact-service-signed").first().innerText()),
    ).toContain("Verified signature · seq 3");
    await expect(services.locator(".contact-service-signed").first()).toHaveAttribute(
      "title",
      /^did:key:z/,
    );
    await expect(page.locator("#contact-services-empty-0")).toHaveCount(0);
  });

  test("opens a contact workspace with message, transfer, media, services, and a published site preview", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-mira&name=Mira");
    await page.locator("#contact-add-petname").fill("Mira");
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await page.locator("#contact-refresh-services-0").click();
    await expect(page.locator("#contact-services-0")).toContainText("Site");

    await page.locator('.app-nav a[data-route="peers"]').click();
    await expect(page.locator("#contact-directory-list")).toBeVisible();
    await page.locator("#contact-directory-list .contact-dir-row", { hasText: "Mira" }).click();
    await expect(page).toHaveURL(/#\/contacts\/peer-mira$/);
    const listPane = page.locator("#contact-list-pane");
    await expect(listPane).toBeVisible();
    await expect(listPane.locator(".contact-dir-row.selected")).toContainText("Mira");
    await expect(page.locator("#peer-safety-number")).toHaveText(/^(?:\d{5} ){11}\d{5}$/, { timeout: 5000 });

    await expect(page.locator("#contact-hub-service-list .contact-service")).toHaveCount(3);
    const sites = page.locator("#contact-hub-sites");
    await expect(sites).toContainText("peer-mira notes");
    await expect(sites).toContainText("p2p://share/share-1");
    await sites.locator(".contact-hub-site-open").click();
    await expect(page.locator("#site-preview-dialog")).toBeVisible();
    await page.locator("#site-preview-close").click();
    await expect(page.locator("#site-preview-dialog")).toHaveCount(0);

    await page.locator("#contact-hub-refresh-sites").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain(
      "Published sites refreshed for Mira (1).",
    );

    await expect(page.locator("#peer-focus-transfer")).toBeVisible();
    await page.locator("#peer-focus-media").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain(
      "Media session requested",
    );
    await page.locator("#peer-open-message").click();
    await expect(page).toHaveURL(/#\/messages$/);
  });

  test("removes a saved contact from the detail pane", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-mira&name=Mira");
    await page.locator("#contact-add-petname").fill("Mira");
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await page.locator('.app-nav a[data-route="peers"]').click();
    await page.locator("#contact-directory-list .contact-dir-row", { hasText: "Mira" }).click();
    await expect(page.locator("#contact-detail-remove")).toBeVisible();
    await page.locator("#contact-detail-remove").click();
    await expect(page.locator("#contact-remove-confirm")).toBeVisible();
    await page.locator("#contact-detail-remove-confirm").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact removed");
    await expect(page.locator("#contact-directory-list .contact-dir-row", { hasText: "Mira" })).toHaveCount(0);
  });

  test("saves a discovered peer from the contact detail", async ({ page }) => {
    await openApp(page, { route: "peers" });
    await page.locator("#contact-directory-list .contact-dir-row", { hasText: "moon" }).click();
    await expect(page.locator("#contact-detail")).toBeVisible();
    await page.locator("#contact-detail-save").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Contact added");
    await expect(page.locator("#contact-detail-save")).toHaveCount(0);
  });

  test("invalid contact links and blocked recipients show clear errors", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("https://example.invalid/not-a-link");
    await page.locator("#contact-add-button").click();
    await expect.poll(() => regionText(page, '[data-action-error="contact-add-button"]')).toContain("not a p2p contact link");

    await page.locator("#contact-add-input").fill("p2p://contact?peer=blocked-peer&name=Blocked");
    await page.locator("#contact-add-button").click();
    await page.locator("#contact-block-0").click();
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#messages-search")).toBeVisible();
    await expect(page.locator("#section-messages-contact-blocked-peer")).toHaveCount(0);
    await expect(page.locator("#conversation-blocked-peer")).toHaveCount(0);
  });

  test("saved profiles validate TOML and load into the Network draft for direct apply", async ({ page }) => {
    await openApp(page, { route: "network" });
    await expect(page.locator(".profiles-card")).toContainText(/No saved profiles yet/i);

    await page.locator("#network-draft-toml").fill('[vpn]\nenabled = true\nkill_switch = true\n');
    await page.locator("#profile-name").fill("Travel private");
    await page.locator("#profile-description").fill("VPN with kill switch");
    await page.locator("#profile-save-button").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Profile Travel private saved");
    await expect(page.locator(".profile-card")).toContainText("Travel private");
    await expect(page.locator(".profile-card")).toContainText("VPN with kill switch");

    await page.locator("#network-draft-toml").fill('[routing]\ndefault_profile = "direct-multipath"\n');
    await page.locator("#profile-load-0").click();
    await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Apply configuration to use it");
    await expect(page.locator("#network-draft-toml")).toHaveValue(/kill_switch = true/);
    await page.locator("#network-apply-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Configuration applied at generation/i);

    await page.locator("#network-draft-toml").fill("[secrets]\nkey = \"nope\"\n");
    await page.locator("#profile-name").fill("Bad profile");
    await page.locator("#profile-save-button").click();
    await expect.poll(() => regionText(page, '[data-action-error="profile-save-button"]')).toContain("cannot contain secrets");

    await page.locator("#network-draft-toml").fill("[\"secrets\"]\nkey = \"nope\"\n");
    await page.locator("#profile-name").fill("Bad quoted profile");
    await page.locator("#profile-save-button").click();
    await expect.poll(() => regionText(page, '[data-action-error="profile-save-button"]')).toContain("cannot contain secrets");

    await page.locator("#network-draft-toml").fill("[\"\\u0073ecrets\"]\nkey = \"nope\"\n");
    await page.locator("#profile-name").fill("Bad escaped profile");
    await page.locator("#profile-save-button").click();
    await expect.poll(() => regionText(page, '[data-action-error="profile-save-button"]')).toContain("cannot contain secrets");

    await page.locator("#network-draft-toml").fill('default_profile = "direct-multipath"\n');
    await page.locator("#profile-delete-0").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/deleted/i);
    await expect(page.locator(".profile-card")).toHaveCount(0);
  });
});

test("offline pause persists its reason across restarts and resume clears it", async ({ page }) => {
  await openApp(page, { route: "connect" });
  await expect(page.locator("#pause-status")).toHaveText("Online");

  await page.locator("#pause-reason").fill("maintenance");
  await page.locator("#pause-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Networking paused");
  await expect.poll(() => regionText(page, "#pause-status")).toContain("Paused: maintenance");
  await expect(page.locator("#pause-resume-button")).toBeVisible();

  await page.evaluate((token) => {
    window.location.hash = `#token=${token}&route=connect`;
  }, E2E_TOKEN);
  await page.reload();
  await expect(page.locator("#main-content .surface")).toBeVisible();
  await openSection(page, "connect-pause");
  await expect.poll(() => regionText(page, "#pause-status")).toContain("Paused: maintenance");

  await page.locator("#pause-resume-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Networking resumed");
  await expect(page.locator("#pause-status")).toHaveText("Online");
  await expect(page.locator("#pause-button")).toBeVisible();
});

test("plugins page explains install permissions and resource caps", async ({ page }) => {
  await openApp(page, { route: "plugins" });
  await openSection(page, "workloads-plugins");
  const card = page.locator(".plugins-permissions-card");
  await expect(card).toBeVisible();
  await expect(card).toContainText("signed manifest");
  await expect(card).toContainText("deny-by-default");
  await expect(card).toContainText("Disabled");
  await expect(card).toContainText("plugins.max_memory_bytes");
  await expect(card).toContainText("16777216");
  await expect(card).toContainText("blob storage");
});

test("workspace extras manage share links and sync folder invites", async ({ page }) => {
  await openApp(page, { route: "peers-requests" });
  await openSection(page, "contacts-sharing");
  const extras = page.locator(".workspace-extras-card");
  await expect(extras).toBeVisible();

  await page.locator("#share-target").fill("/tmp/report.pdf");
  await page.locator("#share-label").fill("Quarterly report");
  await page.locator("#share-create-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Share link created");
  await expect(page.locator(".share-link-card")).toHaveCount(1);
  await expect(page.locator(".share-link-card")).toContainText("Quarterly report");
  await expect(page.locator(".share-link-value")).toHaveText(/^p2p:\/\/share\/share-\d+/);
  await page.locator("#share-preview-0").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("returned 5 bytes");

  await page.locator("#sync-name").fill("Notes");
  await page.locator("#sync-path").fill("/home/user/Notes");
  await page.locator("#sync-policy").selectOption("prefer-local");
  await page.locator("#sync-add-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Sync folder added");
  await expect(page.locator(".sync-folder-card")).toHaveCount(1);
  await expect(page.locator(".sync-folder-card")).toContainText("prefer-local");
  const inviteBefore = await page.locator(".sync-invite-value").innerText();
  await expect(page.locator(".sync-invite-value")).toHaveText(
    /^p2p:\/\/sync\?folder=sync-\d+&invite=[0-9a-f]{24}$/,
  );
  await page.locator("#sync-rotate-0").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Sync invite rotated");
  await expect.poll(async () => page.locator(".sync-invite-value").innerText()).not.toBe(
    inviteBefore,
  );
  await expect(page.locator(".workspace-conflicts-section")).toContainText("No sync conflicts recorded");

  await page.locator("#sync-delete-0").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Sync folder deleted");
  await expect(page.locator(".sync-folder-card")).toHaveCount(0);
  await page.locator("#share-delete-0").click();
  await expect(page.locator(".share-link-card")).toHaveCount(0);
});

test("dns card saves blocklists and shows stub status", async ({ page }) => {
  await openApp(page, { route: "network" });
  const card = page.locator(".dns-card");
  await expect(card).toBeVisible();
  await expect(page.locator("#dns-status")).toContainText("Enabled");
  await expect(page.locator("#dns-status")).toContainText("127.0.0.1:5353");
  await expect(page.locator("#dns-status")).toContainText("9.9.9.9:53");

  await page.locator("#dns-blocklist").fill("ads.example\n0.0.0.0 tracker.example\n");
  await page.locator("#dns-allowlist").fill("good.ads.example\n");
  await page.locator("#dns-update-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("DNS rules saved");
  await expect.poll(() => regionText(page, "#dns-status")).toContain("2 / 1");

  await page.locator("#dns-blocklist").fill("not a domain!!\n");
  await page.locator("#dns-update-button").click();
  await expect.poll(() => regionText(page, '[data-action-error="dns-update-button"]')).toContain("invalid DNS blocklist");
});

test("plugin install flow installs directly and lists installed plugins", async ({ page }) => {
  await openApp(page, { route: "plugins" });
  await openSection(page, "workloads-plugins");
  const card = page.locator(".plugins-install-card");
  await expect(card).toBeVisible();
  await expect(card).toContainText("No plugins installed yet");
  await page.locator("#plugin-install-button").click();
  await expect(page.locator('[data-action-error="plugin-install-button"]')).toContainText(/Fill in the manifest path/i);
  await page.locator("#plugin-manifest-path").fill("/tmp/plugin/manifest.json");
  await page.locator("#plugin-wasm-path").fill("/tmp/plugin/plugin.wasm");
  await page.locator("#plugin-token-chain").fill("00");
  await page.locator("#plugin-install-button").click();
  await expect.poll(() => regionText(page, "#notice-region:not(.empty), [data-action-notice]")).toContain("Plugin file-bot installed");
  await expect(card).toContainText("file-bot");
  await expect(card).toContainText("running");
});

test("startup load failures show friendly localized errors", async ({ page }) => {
  await page.route("**/api/status", async (route) => {
    await route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({ ok: false, error: "TypeError: Failed to fetch" }),
    });
  });
  await openApp(page, { route: "overview" });
  await expect(page.locator("#error-region")).toContainText("Cannot reach the local quantlinks daemon");
});

test("DNS policy still loads when node status fails", async ({ page }) => {
  await page.route("**/api/status", async (route) => {
    await route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({ ok: false, error: "status unavailable" }),
    });
  });
  await openApp(page, { route: "network" });
  await expect(page.locator("#dns-status")).toContainText("Enabled");
  await expect(page.locator("#dns-status")).toContainText("127.0.0.1:5353");
});

test("validation errors follow the selected locale", async ({ page }) => {
  await openApp(page, { locale: "fr", route: "peers-requests" });
  await page.locator("#contact-add-input").fill("https://example.invalid/not-a-link");
  await page.locator("#contact-add-button").click();
  await expect.poll(() => regionText(page, '[data-action-error="contact-add-button"]')).toContain("n'est pas un lien de contact p2p");
});
