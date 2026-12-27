// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { openAllPageSections, openApp, stripIsolation } from "./helpers";

async function regionText(page: Page, selector: string): Promise<string> {
  return stripIsolation(await page.locator(selector).innerText());
}

function readMessageIds(value: unknown): string[] {
  if (typeof value !== "object" || value === null || !("message_ids" in value)) return [];
  const ids = value.message_ids;
  if (!Array.isArray(ids)) return [];
  return ids.filter((id): id is string => typeof id === "string");
}

test.describe("messages conversations", () => {
  test("lists unknown peers, filters the thread, and keeps All as the mixed inbox", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await expect(page.locator("#chat-conversations")).toBeVisible();
    await expect(page.locator("#conversation-moon")).toBeVisible();
    await expect(page.locator("#conversation-moon")).toContainText("hello from the moon");
    await expect(page.locator(".chat-message")).toHaveCount(1);

    await page.locator("#conversation-moon").click();
    await expect(page.locator("#chat-thread-title")).toContainText("moon");
    await expect(page.locator("#messages-destination")).toHaveValue("moon");
    await expect(page.locator("#messages-destination")).toHaveAttribute("readonly", "");
    await expect(page.locator(".chat-message")).toHaveCount(1);
    await expect(page.locator(".chat-message")).toContainText("hello from the moon");
    await expect(page.locator("#chat-details")).toContainText("moon");
    await expect(page.locator("#chat-details")).not.toContainText(/RTT|Mesh path|Radio|Airtime|Queue|Store-and-forward/);
    await expect(page.locator("#chat-connection")).toHaveCount(0);
    await expect(page.locator("#chat-presence")).toHaveCount(0);
    await expect(page.locator(".chat-envelope")).toHaveCount(0);

    await page.locator("#messages-search").fill("no-such-text");
    await expect(page.locator("#chat-empty")).toContainText("No messages match");
    await page.locator("#messages-search-clear").click();

    await page.locator("#conversation-all").click();
    await expect(page.locator("#chat-thread-title")).toContainText(/All/i);
    await expect(page.locator("#messages-destination")).not.toHaveAttribute("readonly", "");
    await expect(page.locator(".chat-message")).toHaveCount(1);
  });

  test("shows an unread badge until the inbound thread is opened and marks messages read", async ({
    page,
  }) => {
    const marked: string[][] = [];
    await page.route("**/api/mark_messages_read", async (route) => {
      marked.push(readMessageIds(route.request().postDataJSON()));
      await route.continue();
    });

    await openApp(page, { route: "overview" });
    await expect(page.locator("#nav-messages-unread")).toHaveText("1");
    await expect
      .poll(async () => stripIsolation(await page.locator("#nav-messages-unread").getAttribute("aria-label") ?? ""))
      .toMatch(/1 unread/);

    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-inbox")).toHaveCount(1);
    await openAllPageSections(page);
    await expect(page.locator("#conversation-moon .conversation-unread")).toHaveText("1");
    await expect.poll(() => regionText(page, "#message-status-msg-001")).toContain("Received");

    await page.locator("#conversation-moon").click();
    await expect(page.locator("#nav-messages-unread")).toHaveCount(0);
    await expect(page.locator("#conversation-moon .conversation-unread")).toHaveCount(0);
    await expect.poll(() => marked.some((ids) => ids.includes("msg-001"))).toBe(true);
    await expect.poll(() => regionText(page, "#message-status-msg-001")).toContain("Read");
  });

  test("Enter sends, Shift+Enter inserts a newline, and the byte counter tracks the body", async ({
    page,
  }) => {
    await openApp(page, { route: "messages" });
    await expect.poll(async () => regionText(page, "#messages-byte-count")).toContain("0 /");
    await page.locator("#messages-destination").fill("moon");
    await page.locator("#messages-body").fill("first line");
    await page.locator("#messages-body").press("Shift+Enter");
    await page.locator("#messages-body").pressSequentially("second line");
    await expect(page.locator("#messages-body")).toHaveValue("first line\nsecond line");
    await expect.poll(async () => regionText(page, "#messages-byte-count")).not.toContain("0 /");
    await expect(page.locator("#messages-send")).toBeEnabled();
    await page.locator("#messages-body").press("Enter");
    await expect
      .poll(async () => regionText(page, "#notice-region"))
      .toMatch(/Message queued\. It will send when you are connected\./);
    await expect(page.locator("#messages-body")).toHaveValue("");
    await expect(page.locator("#main-content")).toContainText("first line");
    await expect(page.locator("#main-content")).toContainText("second line");
  });

  test("per-conversation drafts survive switching threads", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await page.locator("#messages-destination").fill("moon");
    await page.locator("#messages-body").fill("draft for all");
    await page.locator("#conversation-moon").click();
    await expect(page.locator("#messages-body")).toHaveValue("");
    await page.locator("#messages-body").fill("draft for moon");
    await page.locator("#conversation-all").click();
    await expect(page.locator("#messages-body")).toHaveValue("draft for all");
    await page.locator("#conversation-moon").click();
    await expect(page.locator("#messages-body")).toHaveValue("draft for moon");
  });
});
