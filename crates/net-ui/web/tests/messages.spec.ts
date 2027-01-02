// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { openApp, stripIsolation } from "./helpers";

async function regionText(page: Page, selector: string): Promise<string> {
  return stripIsolation((await page.locator(selector).allInnerTexts()).join(" "));
}

function readMessageIds(value: unknown): string[] {
  if (typeof value !== "object" || value === null || !("message_ids" in value)) return [];
  const ids = value.message_ids;
  if (!Array.isArray(ids)) return [];
  return ids.filter((id): id is string => typeof id === "string");
}

test.describe("messages conversations", () => {
  test("shows a conversation list and opens one thread at a time", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill("peer-mira");
    await page.locator("#contact-add-petname").fill("Mira");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact added/i);

    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#messages-search")).toBeVisible();

    const moonSection = page.locator("#section-messages-contact-moon");
    await expect(page.locator("#conversation-moon")).toBeVisible();
    await expect(page.locator("#conversation-peer-mira")).toBeVisible();
    await expect(moonSection).toBeVisible();
    await expect(page.locator("#section-messages-contact-peer-mira")).toHaveCount(0);
    await expect(moonSection).toContainText("hello from the moon");
    await expect(moonSection.locator(".chat-message")).toHaveCount(1);

    await page.locator("#conversation-peer-mira").click();
    await expect(page.locator("#section-messages-contact-peer-mira")).toContainText(/No messages yet/i);
    await expect(page.locator("#section-messages-contact-moon")).toHaveCount(0);

    await page.locator("#conversation-moon").click();
    await page.locator("#messages-search").fill("no-such-text");
    await expect(page.locator("#chat-empty-moon")).toContainText("No messages match");
    await page.locator("#messages-search-clear").click();
    await expect(moonSection.locator(".chat-message")).toHaveCount(1);
  });

  test("opening Messages shows the latest thread and marks those inbound messages read", async ({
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
    await expect.poll(() => regionText(page, "#new-message-indicator")).toMatch(/1 unread/);
    await expect.poll(async () => page.title()).toMatch(/^\(1\) /);
    expect(marked).toEqual([]);

    await page.locator('.app-nav a[data-route="messages"]').click();
    await expect(page.locator("#section-messages-contact-moon")).toBeVisible();
    await expect(page.locator("#nav-messages-unread")).toHaveCount(0);
    await expect(page.locator("#new-message-indicator")).toHaveClass(/empty/);
    await expect.poll(async () => page.title()).not.toMatch(/^\(1\) /);
    await expect.poll(() => marked.some((ids) => ids.includes("msg-001"))).toBe(true);
    await expect.poll(() => regionText(page, "#message-status-msg-001")).toContain("Read");
  });

  test("Enter sends, Shift+Enter inserts a newline, and the byte counter tracks the body", async ({
    page,
  }) => {
    await openApp(page, { route: "messages" });
    await expect.poll(async () => regionText(page, "#messages-byte-count-moon")).toContain("0 /");
    await page.locator("#messages-body-moon").fill("first line");
    await page.locator("#messages-body-moon").press("Shift+Enter");
    await page.locator("#messages-body-moon").pressSequentially("second line");
    await expect(page.locator("#messages-body-moon")).toHaveValue("first line\nsecond line");
    await expect.poll(async () => regionText(page, "#messages-byte-count-moon")).not.toContain("0 /");
    await expect(page.locator("#messages-send-moon")).toBeEnabled();
    await page.locator("#messages-body-moon").press("Enter");
    await expect
      .poll(async () => regionText(page, "#notice-region:not(.empty), [data-action-notice]"))
      .toMatch(/Message queued\. It will send when you are connected\./);
    await expect(page.locator("#messages-body-moon")).toHaveValue("");
    await expect(page.locator("#main-content")).toContainText("first line");
    await expect(page.locator("#main-content")).toContainText("second line");
  });

  test("sends to a contact's mesh endpoint and groups the message under that contact", async ({
    page,
  }) => {
    const sent: Array<{ destination?: string | undefined; body?: string | undefined }> = [];
    await page.route("**/api/send_message", async (route) => {
      const body: unknown = route.request().postDataJSON();
      if (typeof body === "object" && body !== null) {
        sent.push({
          destination:
            "destination" in body && typeof body.destination === "string"
              ? body.destination
              : undefined,
          body: "body" in body && typeof body.body === "string" ? body.body : undefined,
        });
      }
      await route.continue();
    });
    await openApp(page, { route: "peers-requests" });
    await page.locator("#contact-add-input").fill(
      "p2p://contact?peer=endpoint-peer&name=Endpoint&endpoint=9a1b2c3d4e5f60718293a4b5c6d7e8f9",
    );
    await page.locator("#contact-add-petname").fill("Endpoint");
    await page.locator("#contact-add-button").click();
    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(/Contact added/i);
    await page.locator("#contact-message-0").click();
    await expect(page).toHaveURL(/#\/messages$/);
    await page.locator("#messages-body-endpoint-peer").fill("hello endpoint");
    await page.locator("#messages-send-endpoint-peer").click();
    await expect.poll(() => sent.length).toBeGreaterThan(0);
    expect(sent[0]?.destination).toBe("9a1b2c3d4e5f60718293a4b5c6d7e8f9");
    await expect(page.locator("#section-messages-contact-endpoint-peer")).toContainText(
      "hello endpoint",
    );
  });

  test("messages keeps the header and composer in view after switching tabs on a short window", async ({
    page,
  }) => {
    for (const height of [720, 458]) {
      await page.setViewportSize({ width: 1280, height });
      await openApp(page, { route: "overview" });
      await page.locator('.app-nav a[data-route="messages"]').click();
      await expect(page.locator("#messages-send-moon")).toBeVisible();
      await page.locator('.app-nav a[data-route="peers"]').click();
      await expect(page.locator("#contact-directory-list")).toBeVisible();
      await page.locator('.app-nav a[data-route="messages"]').click();
      await expect(page.locator("#section-messages-contact-moon")).toBeVisible();
      if (height >= 720) await expect(page.locator(".messages-intro")).toBeVisible();
      const layout = await page.evaluate(() => {
        const header = document.querySelector(".app-header")?.getBoundingClientRect();
        const badge = document.querySelector(".connection-badge")?.getBoundingClientRect();
        const main = document.querySelector("#main-content")?.getBoundingClientRect();
        const send = document.querySelector("#messages-send-moon")?.getBoundingClientRect();
        const log = document.querySelector(".chat-log")?.getBoundingClientRect();
        return {
          badgeInsideHeader: Boolean(
            header && badge && badge.bottom <= header.bottom + 1 && badge.top >= header.top - 1,
          ),
          sendInsideMain: Boolean(main && send && send.bottom <= main.bottom + 1 && send.top >= main.top),
          logHeight: log?.height ?? 0,
        };
      });
      expect(layout.badgeInsideHeader, `header at ${height}px`).toBe(true);
      expect(layout.sendInsideMain, `composer at ${height}px`).toBe(true);
      expect(layout.logHeight, `log at ${height}px`).toBeGreaterThan(48);
    }
  });

  test("per-contact drafts survive navigating away and back", async ({ page }) => {
    await openApp(page, { route: "messages" });
    await page.locator("#messages-body-moon").fill("draft for moon");
    await page.evaluate(() => {
      window.location.hash = "#/overview";
    });
    await expect(page.locator("#section-overview-status")).toBeVisible();
    await page.evaluate(() => {
      window.location.hash = "#/messages";
    });
    await expect(page.locator("#section-messages-contact-moon")).toHaveCount(1);
    await expect(page.locator("#messages-body-moon")).toHaveValue("draft for moon");
  });
});
