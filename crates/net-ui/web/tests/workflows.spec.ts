// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { E2E_TOKEN, navigate, openAllPageSections, openApp, openSection } from "./helpers";

test.describe("incoming workflows", () => {
  test("incoming transfers notify, route to the transfers page, and can be cancelled", async ({ page }) => {
    await openApp(page, { route: "transfers" });
    await expect(page.locator("#workflow-notifications-button")).toBeVisible();
    await page.locator("#workflow-notifications-button").click();
    await expect(page.locator("#notification-center-panel")).toContainText("Incoming transfer");
    await page.locator("#notification-transfer-accept-res-001").click();
    await openSection(page, "activity-transfers");
    const row = page.locator('#workflow-transfers-card [data-resource-id="res-001"]');
    await expect(row).toContainText("Accepted");
    await page.locator("#transfer-cancel-res-001").click();
    await expect(row).toHaveCount(0);
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Transfer cancelled");
  });


  test("platform gate reasons are shown for VPN and media", async ({ page }) => {
    await openApp(page, { route: "network" });
    await page.evaluate(async (token) => {
      const response = await fetch("/api/workflow_call", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${token}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          operation: "_test_seed",
          args: {
            state: {
              gates: {
                vpn: { open: false, reason: "VPN tunnels need packaged verification." },
                media: { open: false, reason: "Media capture needs packaged verification." },
              },
            },
          },
        }),
      });
      if (!response.ok) throw new Error("seed failed");
    }, E2E_TOKEN);
    await page.reload();
    await openSection(page, "network-vpn-groups");
    await expect(page.locator("#vpn-platform-gate")).toContainText("VPN tunnels need packaged verification.");
    await page.evaluate(() => {
      window.location.hash = "#/media";
    });
    await openSection(page, "activity-media");
    await expect(page.locator("#media-sessions-console")).toBeVisible();
    await expect(page.locator("#media-platform-gate")).toContainText("Media capture needs packaged verification.");
  });

  test("VPN owners and administrators grant access explicitly and cannot exceed their authority", async ({ page }) => {
    await openApp(page, { route: "network" });
    await openSection(page, "network-vpn-groups");

    const owned = page.locator('[data-vpn-id="vpn-owned"]');
    await expect(owned).not.toContainText("this device connected");
    await expect(owned.locator("#vpn-connect-vpn-owned")).toHaveCount(0);
    await owned.locator("#vpn-connect-grant-vpn-owned-self").click();
    await owned.locator("#vpn-service-toggle-vpn-owned").click();
    await owned.locator("#vpn-connect-vpn-owned").click();
    await expect(owned).toContainText("this device connected");
    await owned.locator("#vpn-admin-toggle-vpn-owned-peer-member").click();
    await expect(owned.locator("#vpn-remove-vpn-owned-peer-admin")).toBeVisible();

    const administered = page.locator('[data-vpn-id="vpn-administered"]');
    await expect(administered.locator("#vpn-delete-vpn-administered")).toHaveCount(0);
    await expect(administered.locator("#vpn-admin-toggle-vpn-administered-peer-member")).toHaveCount(0);
    await expect(administered.locator("#vpn-remove-vpn-administered-peer-owner")).toHaveCount(0);
    await administered.locator("#vpn-connect-grant-vpn-administered-self").click();
    await expect(administered.locator("#vpn-connect-vpn-administered")).toBeVisible();
    await administered.locator("#vpn-remove-vpn-administered-peer-member").click();
    await expect(administered.locator('[data-member-peer="peer-member"]')).toHaveCount(0);
  });

  test("VPN workflow state persists through the daemon workspace across reloads", async ({ page }) => {
    await openApp(page, { route: "network" });
    await openSection(page, "network-vpn-groups");
    await page.locator("#vpn-network-name").fill("Persistent mesh");
    const persisted = page.waitForResponse(
      (response) =>
        response.url().includes("/api/workflow_call") &&
        response.ok() &&
        response.request().postData()?.includes("vpn.create") === true,
    );
    await page.locator("#vpn-network-create").click();
    await expect(page.locator("#vpn-network-list")).toContainText("Persistent mesh");
    await persisted;
    await page.reload();
    await openSection(page, "network-vpn-groups");
    await expect(page.locator("#vpn-network-list")).toContainText("Persistent mesh");
  });

  test("media requests show all modes and can be accepted, started, and stopped", async ({ page }) => {
    await openApp(page, { route: "media" });
    const options = await page.locator("#media-session-mode option").allTextContents();
    expect(options).toEqual(["Voice note", "Video note", "Push-to-talk", "One-way live video"]);
    const session = page.locator('[data-media-session-id="media-incoming"]');
    await expect(session).toContainText("awaiting acceptance");
    await session.locator("#media-session-accept-media-incoming").click();
    await expect(session).toContainText("active");
    await session.locator("#media-session-stop-media-incoming").click();
    await expect(session).toHaveCount(0);
    await page.evaluate(() => {
      window.location.hash = "#/activity";
    });
    await openSection(page, "activity-media");
    const ended = page.locator('[data-media-session-id="media-incoming"]');
    await expect(ended).toContainText("ended");
    await page.locator("#media-history-clear").click();
    await expect(ended).toHaveCount(0);
  });

  test("voice notes record while held and stop into a transfer", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-member&name=Member");
    await page.locator("#contact-add-petname").fill("Member");
    await page.locator("#contact-add-button").click();
    await page.evaluate(() => {
      window.location.hash = "#/media";
    });
    await openSection(page, "activity-media");
    await expect(page.locator("#media-session-request")).toBeHidden();
    const record = page.locator("#media-note-record-button");
    await expect(record).toBeVisible();
    await record.dispatchEvent("pointerdown");
    await expect(page.locator("[data-action-notice]")).toContainText("Recording");
    await record.dispatchEvent("pointerup");
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(
      "Media note sent",
    );
  });

  test("media requests keep the selected mode after sending", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("p2p://contact?peer=peer-member&name=Member");
    await page.locator("#contact-add-petname").fill("Member");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Contact added");
    await page.evaluate(() => {
      window.location.hash = "#/media";
    });
    await openSection(page, "activity-media");
    await page.locator("#media-session-mode").selectOption("ptt");
    await page.locator("#media-session-request").click();
    await expect(page.locator("#media-session-list [data-media-session-id]")).toHaveCount(2);
    await expect(page.locator("#media-session-list")).toContainText("Push-to-talk");
    await expect(page.locator("#media-session-mode")).toHaveValue("ptt");
  });

  test("action errors appear next to the action and clear on navigation", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("https://example.invalid/not-a-link");
    await page.locator("#contact-add-button").click();
    const feedback = page.locator('[data-action-error="contact-add-button"]');
    await expect(feedback).toContainText("not a p2p contact link");
    await expect(page.locator("#error-region")).not.toHaveText(/\S/);
    await page.locator('.app-nav a[data-route="network"]').click();
    await expect(page.locator("#main-content .surface")).toBeVisible();
    await expect(page.locator('[data-action-error="contact-add-button"]')).toHaveCount(0);
  });

  test("disabled media modes state the setting that turns them on", async ({ page }) => {
    await openApp(page, { route: "media" });
    await page.evaluate(async (token) => {
      const response = await fetch("/api/workflow_call", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${token}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          operation: "_test_seed",
          args: { state: { media: { flags: { ptt_enabled: false, video_enabled: false } } } },
        }),
      });
      if (!response.ok) throw new Error("seed failed");
    }, E2E_TOKEN);
    await page.reload();
    await openSection(page, "activity-media");
    const mode = page.locator("#media-session-mode");
    await expect(mode.locator('option[value="ptt"]')).toContainText("Media and call controls");
    await expect(mode.locator('option[value="video-note"]')).toContainText("Media and call controls");
    await expect(mode.locator('option[value="ptt"]')).toBeDisabled();
    await expect(mode.locator('option[value="voice-note"]')).toBeEnabled();
  });

  test("the site browser opens p2p and local file addresses inline", async ({ page }) => {
    await openApp(page, { route: "sites" });
    await openSection(page, "workloads-sites");
    const address = page.locator("#site-browser-address");
    await address.fill("p2p://site/abc/index.html");
    await page.locator("#site-browser-go").click();
    await expect(page.locator("#site-browser-frame")).toHaveAttribute(
      "src",
      "http://127.0.0.1:9443/browser-preview/index.html",
    );
    await address.fill("file:///Users/joey/repos/quantlinks-page/index.html");
    await page.locator("#site-browser-go").click();
    await expect(page.locator("#site-browser-current")).toContainText(
      "file:///Users/joey/repos/quantlinks-page/index.html",
    );
    await page.locator("#site-browser-maximize").click();
    await expect(page.locator(".site-browser-card")).toHaveClass(/site-browser-maximized/);
    await expect(page.locator("#site-browser-maximize")).toHaveText("Restore");
    await page.locator("#site-browser-maximize").click();
    await expect(page.locator(".site-browser-card")).not.toHaveClass(/site-browser-maximized/);
    await address.fill("https://example.invalid/");
    await page.locator("#site-browser-go").click();
    await expect(page.locator('[data-action-error="site-browser-go"]')).toContainText(
      "p2p://site links and local file:// paths",
    );
  });

  test("an inbound sender can be added as a contact and blocked directly from the message", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator("#message-add-contact-msg-001")).toBeVisible();
    await page.locator("#message-add-contact-msg-001").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Contact added");
    await page.locator("#message-block-msg-001").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Sender blocked locally");
    await expect(page.locator('.chat-message[data-message-id="msg-001"]')).toHaveCount(0);
  });

  test("removing a shared file replaces its message attachment with a placeholder", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=peer-files&name=File%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await openAllPageSections(page);
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Contact added");
    await page.locator('.app-nav a[data-route="messages"]').click();
    await page.locator("#conversation-peer-files").click();
    await expect(page.locator("#section-messages-contact-peer-files")).toHaveCount(1);
    await page.locator("#chat-file-input-peer-files").setInputFiles({
      name: "plan.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("file lifecycle"),
    });
    await expect(page.locator("#section-messages-contact-peer-files .chat-attachment")).toContainText("plan.txt");
    await page.locator("#messages-body-peer-files").fill("with the file");
    await page.locator("#messages-send-peer-files").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Message queued");
    await navigate(page, "files");
    await expect(page.locator(".shared-file-row")).toContainText("plan.txt");
    await page.locator(".shared-file-row input[type=checkbox]").first().check();
    page.once("dialog", (dialog) => dialog.accept());
    await page.getByRole("button", { name: "Delete selected" }).click();
    await expect(page.locator(".shared-file-row")).toHaveCount(0);
    await page.locator('.app-nav a[data-route="messages"]').click();
    await page.locator("#conversation-peer-files").click();
    await expect(page.locator("#section-messages-contact-peer-files")).toHaveCount(1);
    await expect(page.locator(".chat-file-removed")).toBeVisible();
    await expect(page.locator(".chat-file-removed")).toContainText("File deleted");
  });

  test("deleting a message prompts to remove its attached files by default", async ({ page }) => {
    await openApp(page, { route: "overview" });
    await page.evaluate(() => {
      window.quantlinksHandleDeepLink?.(
        "p2p://contact?peer=peer-delete&name=Delete%20Peer&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
      );
    });
    await expect(page).toHaveURL(/#\/peers-requests$/);
    await openAllPageSections(page);
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Contact added");
    await page.locator('.app-nav a[data-route="messages"]').click();
    await page.locator("#conversation-peer-delete").click();
    await expect(page.locator("#section-messages-contact-peer-delete")).toHaveCount(1);
    await page.locator("#chat-file-input-peer-delete").setInputFiles({
      name: "drop.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("delete me"),
    });
    await expect(page.locator("#section-messages-contact-peer-delete .chat-attachment")).toContainText("drop.txt");
    await page.locator("#messages-body-peer-delete").fill("delete with file");
    await page.locator("#messages-send-peer-delete").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Message queued");
    const prompts: string[] = [];
    page.on("dialog", async (dialog) => {
      prompts.push(dialog.message());
      await dialog.accept();
    });
    await page.locator(".chat-outbound [id^=message-delete-]").last().click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText("Message deleted");
    expect(prompts.length).toBe(2);
    expect(prompts[1]).toContain("Also remove its");
    expect(prompts[1]).toContain("attached file(s) from Shared Files");
    await navigate(page, "files");
    await expect(page.locator(".shared-file-row")).toHaveCount(0);
  });

  test("site hosting can choose a directory through the daemon picker", async ({ page }) => {
    await openApp(page, { route: "sites" });
    await openSection(page, "workloads-sites");
    await page.locator("#site-host-target").fill("");
    await page.locator("#site-host-choose").click();
    await expect(page.locator("#site-host-target")).toHaveValue("/srv/site");
    const publish = page.waitForRequest(
      (request) =>
        request.url().includes("/api/workflow_call") &&
        request.postData()?.includes("sites.publish") === true &&
        request.postData()?.includes("/srv/site") === true,
    );
    await page.locator("#site-host-button").click();
    await expect(page.locator("#site-share-link-list")).toContainText("p2p://site/");
    await publish;
    await page.locator("#site-host-target").fill("");
    await page.locator("#site-host-choose").click();
    await expect(page.locator("#site-host-target")).toHaveValue("/srv/site");
    await page.evaluate(async (token) => {
      const response = await fetch("/api/workflow_call", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${token}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          operation: "_test_seed",
          args: { state: { pickPath: null } },
        }),
      });
      if (!response.ok) throw new Error("seed failed");
    }, E2E_TOKEN);
    await page.locator("#site-host-choose").click();
    await expect(page.locator("#site-host-target")).toHaveValue("/srv/site");
  });

  test("VPN controls lead the network panel and peer actions are buttons", async ({ page }) => {
    await openApp(page, { route: "network" });
    await expect(page.locator("#main-content .page-section").first()).toHaveAttribute(
      "id",
      "section-network-vpn-groups",
    );
    await page.locator('.app-nav a[data-route="peers"]').click();
    const open = page.locator("#contact-directory-list .contact-dir-row").first();
    await expect(open).toHaveJSProperty("tagName", "BUTTON");
  });

  test("site hosting produces a site address and an isolated preview", async ({ page }) => {
    await openApp(page, { route: "sites" });
    await openSection(page, "workloads-sites");
    await page.locator("#site-host-target").fill("~/repos/quantlinks-page");
    await page.locator("#site-host-label").fill("Project page");
    await page.locator("#site-host-button").click();
    await expect(page.locator("#site-share-link-list")).toContainText("p2p://site/");
    await expect(page.locator("#site-share-link-list")).not.toContainText("p2p://share/");
    await page.locator("#site-link-preview-0").click();
    await expect(page.locator("#site-preview-dialog")).toBeVisible();
    await expect(page.locator("#site-preview-frame")).toHaveAttribute("sandbox", "allow-scripts");
    const sandbox = await page.locator("#site-preview-frame").getAttribute("sandbox");
    expect(sandbox).not.toContain("allow-same-origin");
    await expect(page.locator("#site-preview-frame")).toHaveAttribute(
      "src",
      "http://127.0.0.1:51234/view-token/",
    );
  });
});
