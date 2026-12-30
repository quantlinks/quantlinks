// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { openAllPageSections, openApp, openSection } from "./helpers";

const STORAGE_KEY = "quantlinks.ui.workflows.v1";

function seedWorkflow() {
  return {
    version: 1,
    notifications: [],
    vpnNetworks: [
      {
        id: "vpn-owned",
        name: "Owned network",
        owner: "self",
        members: [
          { peer: "self", role: "owner", connect: false, state: "active" },
          { peer: "peer-admin", role: "admin", connect: false, state: "active" },
          { peer: "peer-member", role: "member", connect: true, state: "active" },
        ],
        routes: [],
        gateways: [],
        exitNode: "",
        epoch: 1,
        serviceRunning: false,
        localConnected: false,
        ownershipTransferTo: "",
        createdAtMs: 1,
      },
      {
        id: "vpn-administered",
        name: "Administered network",
        owner: "peer-owner",
        members: [
          { peer: "peer-owner", role: "owner", connect: true, state: "active" },
          { peer: "self", role: "admin", connect: false, state: "active" },
          { peer: "peer-member", role: "member", connect: false, state: "active" },
        ],
        routes: [],
        gateways: [],
        exitNode: "",
        epoch: 1,
        serviceRunning: false,
        localConnected: false,
        ownershipTransferTo: "",
        createdAtMs: 2,
      },
    ],
    vpnInvites: [],
    mediaSessions: [
      {
        id: "media-incoming",
        peer: "self",
        from: "peer-member",
        to: "self",
        modes: ["ptt", "live-video"],
        state: "pending",
        createdAtMs: 1,
        startedAtMs: 0,
        endedAtMs: 0,
      },
    ],
    siteVisibility: [],
    siteAudience: {},
    transferDecisions: {},
    autoAcceptPeers: [],
    blockedPeers: [],
  };
}

test.describe("incoming workflows", () => {
  test("incoming transfers notify, route to the transfers page, and can be cancelled", async ({ page }) => {
    await openApp(page, { route: "workloads" });
    await expect(page.locator("#workflow-notifications-button")).toBeVisible();
    await page.locator("#workflow-notifications-button").click();
    await expect(page.locator("#notification-center-panel")).toContainText("Incoming transfer");
    await page.locator("#notification-transfer-accept-res-001").click();
    await openSection(page, "workloads-transfers");
    const row = page.locator('#workflow-transfers-card [data-resource-id="res-001"]');
    await expect(row).toContainText("Accepted");
    await page.locator("#transfer-cancel-res-001").click();
    await expect(row).toHaveCount(0);
    await expect(page.locator("#notice-region")).toContainText("Transfer cancelled");
  });

  test("VPN owners and administrators grant access explicitly and cannot exceed their authority", async ({ page }) => {
    await page.addInitScript(
      ([key, value]) => window.localStorage.setItem(key, value),
      [STORAGE_KEY, JSON.stringify(seedWorkflow())] as const,
    );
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
        response.url().includes("/api/mutate_workspace_extras") &&
        response.ok() &&
        response.request().postData()?.includes("workflow_save") === true,
    );
    await page.locator("#vpn-network-create").click();
    await expect(page.locator("#vpn-network-list")).toContainText("Persistent mesh");
    await persisted;
    await page.reload();
    await openSection(page, "network-vpn-groups");
    await expect(page.locator("#vpn-network-list")).toContainText("Persistent mesh");
  });

  test("media requests show all modes and can be accepted, started, and stopped", async ({ page }) => {
    await page.addInitScript(
      ([key, value]) => window.localStorage.setItem(key, value),
      [STORAGE_KEY, JSON.stringify(seedWorkflow())] as const,
    );
    await openApp(page, { route: "media" });
    const options = await page.locator("#media-session-mode option").allTextContents();
    expect(options).toEqual(["Voice note", "Video note", "Push-to-talk", "One-way live video"]);
    const session = page.locator('[data-media-session-id="media-incoming"]');
    await expect(session).toContainText("awaiting acceptance");
    await session.locator("#media-session-accept-media-incoming").click();
    await expect(session).toContainText("active");
    await session.locator("#media-session-stop-media-incoming").click();
    await expect(session).toContainText("ended");
  });

  test("an inbound sender can be added as a contact and blocked directly from the message", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator("#message-add-contact-msg-001")).toBeVisible();
    await page.locator("#message-add-contact-msg-001").click();
    await expect(page.locator("#notice-region")).toContainText("Contact added");
    await page.locator("#message-block-msg-001").click();
    await expect(page.locator("#notice-region")).toContainText("Sender blocked locally");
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
    await expect(page.locator("#notice-region")).toContainText("Contact added");
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-peer-files")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#chat-file-input-peer-files").setInputFiles({
      name: "plan.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("file lifecycle"),
    });
    await expect(page.locator("#section-messages-contact-peer-files .chat-attachment")).toContainText("plan.txt");
    await page.locator("#messages-body-peer-files").fill("with the file");
    await page.locator("#messages-send-peer-files").click();
    await expect(page.locator("#notice-region")).toContainText("Message queued");
    await page.locator('.app-nav a[data-route="files"]').click();
    await expect(page.locator(".shared-file-row")).toContainText("plan.txt");
    await page.locator(".shared-file-row input[type=checkbox]").first().check();
    page.once("dialog", (dialog) => dialog.accept());
    await page.getByRole("button", { name: "Delete selected" }).click();
    await expect(page.locator(".shared-file-row")).toHaveCount(0);
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-peer-files")).toHaveCount(1);
    await openAllPageSections(page);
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
    await expect(page.locator("#notice-region")).toContainText("Contact added");
    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-peer-delete")).toHaveCount(1);
    await openAllPageSections(page);
    await page.locator("#chat-file-input-peer-delete").setInputFiles({
      name: "drop.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("delete me"),
    });
    await expect(page.locator("#section-messages-contact-peer-delete .chat-attachment")).toContainText("drop.txt");
    await page.locator("#messages-body-peer-delete").fill("delete with file");
    await page.locator("#messages-send-peer-delete").click();
    await expect(page.locator("#notice-region")).toContainText("Message queued");
    const prompts: string[] = [];
    page.on("dialog", async (dialog) => {
      prompts.push(dialog.message());
      await dialog.accept();
    });
    await page.locator(".chat-outbound [id^=message-delete-]").last().click();
    await expect(page.locator("#notice-region")).toContainText("Message deleted");
    expect(prompts.length).toBe(2);
    expect(prompts[1]).toContain("Also remove its");
    expect(prompts[1]).toContain("attached file(s) from Shared Files");
    await page.locator('.app-nav a[data-route="files"]').click();
    await expect(page.locator(".shared-file-row")).toHaveCount(0);
  });

  test("site hosting produces a site address and an isolated preview", async ({ page }) => {
    await openApp(page, { route: "workloads" });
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
    await expect(page.locator("#site-preview-frame")).toHaveAttribute("srcdoc", "hello");
  });
});
