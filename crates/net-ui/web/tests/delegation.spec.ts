// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { locatorText, openApp, stripIsolation } from "./helpers";

test.describe("capability delegation UX", () => {
  test("shows effect preview, provenance, and developer disclosure without raw tokens", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    const cards = page.locator(".delegation-card");
    await expect(cards).toHaveCount(2);

    const mira = page.locator('article.delegation-card[data-delegation-id="delegation-001"]');
    await expect(mira).toContainText(/Mira Chen/);
    await expect(mira).toContainText(/she\/her/);
    await expect(mira).toContainText(/Effect preview/);
    const miraText = await locatorText(mira);
    expect(miraText).toContain("May read files under sha384:4c7a…e91d until");
    expect(miraText).toContain("Expires");
    await expect(mira.locator(".provenance-chain li")).toHaveCount(3);
    const chainText = await locatorText(mira.locator(".provenance-chain"));
    expect(chainText).toContain("Root session: root session");
    expect(chainText).toContain("Device delegation: workstation-7");
    expect(chainText).toContain("Plugin request: org.quantlinks.notes");
    expect(miraText).toContain("blob/read");
    expect(miraText).toContain("Raw tokens and key material are never displayed here");

    const cid = mira.locator("dd", { hasText: "bafyreiq4c7ae91d7f2b4c8f0a1" });
    await expect(cid).not.toBeVisible();
    await mira.locator("summary").click();
    await expect(cid).toBeVisible();
    expect(await locatorText(mira)).toContain("base64url (ucan/1.0.0)");
    expect(await locatorText(mira)).toContain("0-65535 (16 KiB chunks)");

    const bodyText = await locatorText(page.locator("body"));
    expect(bodyText).not.toMatch(/Bearer\s+[A-Za-z0-9._-]{16,}/);
    expect(bodyText).not.toMatch(/eyJ[A-Za-z0-9_-]{10,}/);
    expect(bodyText).not.toContain("token=");
  });

  test("one-click scoped revoke removes only the selected delegation", async ({ page }) => {
    await openApp(page, { route: "peers-requests" });
    await expect(page.locator(".delegation-card")).toHaveCount(2);
    await expect(page.locator(".delegation-count")).toBeVisible();
    expect(stripIsolation(await page.locator(".delegation-count").innerText())).toContain("2 pending delegations");

    await page
      .getByRole("button", { name: /Revoke this delegation — Mira Chen/i })
      .click();

    await expect(page.locator("#notice-region:not(.empty), [data-action-notice]")).toContainText(
      /Delegation revoked; future use is blocked immediately/i,
    );
    await expect(page.locator(".delegation-card")).toHaveCount(1);
    await expect(page.locator('article.delegation-card[data-delegation-id="delegation-001"]')).toHaveCount(0);
    await expect(page.locator('article.delegation-card[data-delegation-id="delegation-002"]')).toContainText(/Tomas Rivera/);
    expect(stripIsolation(await page.locator(".delegation-count").innerText())).toMatch(/1 pending delegation\b/);
    expect(stripIsolation(await page.locator(".revoked-summary").innerText())).toContain("1 delegation revoked in this session");
  });

  test("shows a clean empty state when the API returns no delegations", async ({ page }) => {
    await page.route("**/api/list_delegations", async (route) => {
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({ ok: true, result: { delegations: [] } }),
      });
    });
    await openApp(page, { route: "peers-requests" });
    await expect(page.locator(".delegation-card")).toHaveCount(0);
    await expect(page.locator("#main-content")).toContainText(/No app permission requests/i);
  });

  test("gender and plural selectors render localized variants", async ({ page }) => {
    await openApp(page, { locale: "fr", route: "peers-requests" });
    const miraFr = page.locator('article.delegation-card[data-delegation-id="delegation-001"]');
    await expect(miraFr).toContainText(/\(elle\/elle\)/);
    await expect(page.locator('article.delegation-card[data-delegation-id="delegation-002"]')).toContainText(/\(il\/lui\)/);
    expect(stripIsolation(await page.locator(".delegation-count").innerText())).toContain("2 délégations en attente");
    await expect(page.locator("#main-content")).toContainText(/Aperçu de l’effet/);
  });
});
