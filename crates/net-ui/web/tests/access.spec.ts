// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test, type Page } from "@playwright/test";
import { E2E_TOKEN, openApp } from "./helpers";

interface Call {
  method: string;
  params: Record<string, unknown>;
}

function make(device_id: string, this_device: boolean, node = false) {
  return {
    device_id,
    node,
    fingerprint: this_device ? "1111-2222-3333-4444" : "aaaa-bbbb-cccc-dddd",
    this_device,
  };
}

/** Text output of the older owner commands. */
class Plain {
  constructor(readonly text: string) {}
}

/** Stands in for the desktop shell. Control API calls reach the test server. */
async function shell(page: Page, owner: (call: Call) => unknown): Promise<Call[]> {
  const calls: Call[] = [];
  await page.exposeFunction("fakeOwner", (method: string, params: Record<string, unknown>) => {
    const call = { method, params };
    calls.push(call);
    try {
      const reply = owner(call);
      return { ok: true, text: reply instanceof Plain ? reply.text : JSON.stringify(reply) };
    } catch (error) {
      return { ok: false, text: error instanceof Error ? error.message : String(error) };
    }
  });
  await page.addInitScript((token) => {
    // oxlint-disable-next-line unicorn/consistent-function-scoping -- init scripts cannot import helpers
    const record = (value: unknown): Record<string, unknown> => (typeof value === "object" && value !== null ? Object.fromEntries(Object.entries(value)) : {});
    Reflect.set(window, "__TAURI_INTERNALS__", {
      invoke: async (command: string, args: { method?: string; params?: unknown } = {}) => {
        if (command === "owner_access_call") {
          const fake: unknown = Reflect.get(window, "fakeOwner");
          if (typeof fake !== "function") throw new Error("missing fake");
          const replied: unknown = await Reflect.apply(fake, window, [args.method, args.params]);
          const reply = record(replied);
          if (reply["ok"] !== true) throw new Error(String(reply["text"]));
          return reply["text"];
        }
        if (command !== "net_api_call") return null;
        const response = await fetch(`/api/${args.method ?? ""}`, {
          method: "POST",
          headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
          body: JSON.stringify(args.params),
        });
        const envelope = record(await response.json());
        if (envelope["ok"] !== true) throw new Error(String(envelope["error"]));
        return envelope["result"];
      },
    });
  }, E2E_TOKEN);
  return calls;
}

function desktop(page: Page): Promise<Call[]> {
  const id = "ab".repeat(48);
  let version = 0;
  let devices: Array<ReturnType<typeof make>> = [];
  let mine: unknown = null;
  const view = (extra: Record<string, unknown> = {}): unknown =>
    version === 0
      ? { identity: null, this_device: mine }
      : {
          identity: id,
          version,
          expires_at: 1_900_000_000,
          stale: false,
          host: { endpoint: "00ff", mailbox: `id-${id.slice(0, 24)}` },
          devices,
          notice: null,
          ...extra,
        };
  return shell(page, ({ method, params }) => {
    const name = typeof params["request"] === "string" ? params["request"] : "";
    const node = name === "cabin";
    switch (method) {
      case "pending-operations":
        return [];
      case "identity-show":
        return view();
      case "identity-init":
        if (params["passphrase"] !== "long passphrase") throw new Error("passphrase must be at least 8 bytes");
        version = 1;
        devices = [make(String(params["deviceId"]), true)];
        return view();
      case "device-request":
        mine = { ...make(String(params["deviceId"]), false), request: { joining: true } };
        return mine;
      case "device-inspect":
        return make(name, false, node);
      case "device-enroll":
        version += 1;
        devices.push(make(name, false, node));
        return view();
      case "device-remove":
        version += 1;
        devices = devices.filter((entry) => entry.device_id !== params["deviceId"]);
        return view({ notice: "removed" });
      case "device-recover":
        version += 1;
        devices = [make("laptop", true)];
        return view({ notice: "recovered" });
      case "identity-publish":
        return view({ published: "published" });
      default:
        throw new Error("unknown owner access method");
    }
  });
}

test("browser sessions have no identity controls", async ({ page }) => {
  await openApp(page, { route: "settings" });
  await expect(page.locator("#owner-access-panel")).toContainText("desktop app");
  await expect(page.locator("#owner-access-passphrase")).toHaveCount(0);
  await expect(page.locator("#identity-panel")).toHaveCount(0);
});

test("owner creates, extends, trims, recovers, and publishes an identity", async ({ page }) => {
  const calls = await desktop(page);
  await openApp(page, { route: "settings" });
  const panel = page.locator("#identity-panel");
  const status = panel.locator("#identity-status");
  const devices = panel.locator("#identity-devices li");

  await panel.getByLabel("Name for this device").fill("laptop");
  await panel.getByRole("button", { name: "Create identity" }).click();
  await expect(status).toContainText("at least 8 bytes");
  await panel.getByLabel("Identity passphrase").fill("long passphrase");
  await panel.getByRole("button", { name: "Create identity" }).click();
  await expect(panel).toContainText("ab".repeat(48));
  await expect(devices).toHaveCount(1);
  await expect(devices.getByRole("button")).toBeDisabled();

  const add = panel.getByRole("button", { name: "Add device" });
  await panel.locator("#identity-new-request").fill("phone");
  await panel.getByRole("button", { name: "Review request" }).click();
  await expect(panel.locator("#identity-review-result")).toContainText("aaaa-bbbb-cccc-dddd");
  await expect(add).toBeDisabled();
  await panel.getByLabel(/fingerprint matches/).check();
  await add.click();
  await expect(devices).toHaveCount(2);
  await expect(status).toContainText("local until you publish");
  expect(calls.at(-1)?.params).toMatchObject({ fingerprint: "aaaa-bbbb-cccc-dddd", allowNode: false });

  await panel.locator("#identity-new-request").fill("cabin");
  await panel.getByRole("button", { name: "Review request" }).click();
  await panel.getByLabel(/fingerprint matches/).check();
  await expect(add).toBeDisabled();
  await panel.getByLabel(/Allow this node/).check();
  await add.click();
  await expect(devices.nth(2)).toContainText("Node");

  await panel.getByRole("button", { name: "Remove device: phone" }).click();
  await expect(devices).toHaveCount(2);
  await expect(status).toContainText("can still read");

  await panel.getByText("Recover access").click();
  const recover = panel.getByRole("button", { name: "Replace all devices" });
  await expect(recover).toBeDisabled();
  await panel.getByLabel("I understand these consequences").check();
  await recover.click();
  await expect(devices).toHaveCount(1);
  await expect(panel.locator("dl")).toContainText("5");

  await panel.getByLabel(/Owner passphrase/).fill("owner passphrase");
  await panel.getByRole("button", { name: "Publish directory" }).click();
  await expect(status).toHaveText("Directory published.");
  expect(calls.at(-1)).toEqual({
    method: "identity-publish",
    params: { passphrase: "long passphrase", ownerPassphrase: "owner passphrase" },
  });
});

test("a second device shows its join request and fingerprint", async ({ page }) => {
  await desktop(page);
  await openApp(page, { route: "settings" });
  const panel = page.locator("#identity-panel");
  await panel.getByLabel("Identity passphrase").fill("long passphrase");
  await panel.getByLabel("Name for this device").fill("phone");
  await panel.getByRole("button", { name: "Create a join request" }).click();
  await expect(panel.locator("#identity-my-request")).toHaveValue('{"joining":true}');
  await expect(panel).toContainText("aaaa-bbbb-cccc-dddd");
});

function request(index: number, operation = "change") {
  return {
    id: String(index).repeat(48),
    operation,
    resource: "radio",
    revision: 40 + index,
    requested_by: "cd".repeat(48),
    grant_id: `grant-${index}`,
    expires_at: 1_900_000_000,
    digest: `feed${index}${"0".repeat(91)}`,
    approved: true,
    lines: [
      { field: "tx_power_dbm", before: 14, after: 20 },
      { field: "device", before: null, after: "/dev/tty\u202eUSB" },
    ],
  };
}

test("owner reviews exact values and signs or denies a request", async ({ page }) => {
  let open = [request(1), request(2), request(3), request(4, "mystery")];
  const calls = await shell(page, ({ method, params }) => {
    if (method === "pending-operations") return open;
    if (method === "identity-show") return { identity: null, this_device: null };
    if (!method.endsWith("-operation")) throw new Error("unknown owner access method");
    if (params["passphrase"] !== "owner passphrase") throw new Error("wrong passphrase");
    open = open.filter((entry) => entry.id !== params["id"]);
    if (method === "deny-operation") return { stage: "denied" };
    return params["id"] === request(3).id ? { stage: "failed", code: "conflict" } : { stage: "applied" };
  });
  await openApp(page, { route: "settings" });
  const panel = page.locator("#approvals-panel");
  const status = panel.locator("#approvals-status");
  const items = panel.locator(".access-review");
  await expect(items).toHaveCount(4);
  const first = items.first();
  await expect(first.getByRole("heading", { name: "Change to a resource" })).toBeVisible();
  await expect(first).toContainText("41");
  await expect(first).toContainText("cd".repeat(48));
  await expect(first.getByRole("row", { name: "tx_power_dbm 14 20" })).toBeVisible();
  await expect(first).toContainText('"/dev/tty\\u202eUSB"');
  await expect(items.nth(3).getByRole("button", { name: "Sign and approve" })).toBeDisabled();

  const passphrase = panel.getByLabel("Owner passphrase to sign");
  await first.getByRole("button", { name: "Sign and approve" }).click();
  await expect(status).toHaveText("wrong passphrase");
  await passphrase.fill("owner passphrase");
  await first.getByRole("button", { name: "Sign and approve" }).click();
  await expect(status).toHaveText("Approved and applied.");
  await expect(passphrase).toHaveValue("");
  expect(calls.find((entry) => entry.method === "approve-operation" && entry.params["passphrase"] === "owner passphrase")?.params).toEqual({
    id: request(1).id,
    digest: request(1).digest,
    passphrase: "owner passphrase",
  });

  await passphrase.fill("owner passphrase");
  await items.first().getByRole("button", { name: "Deny request" }).click();
  await expect(status).toHaveText("Request denied.");
  await passphrase.fill("owner passphrase");
  await items.first().getByRole("button", { name: "Sign and approve" }).click();
  await expect(status).toContainText("nothing was applied");
  await passphrase.fill("owner passphrase");
  await items.first().getByRole("button", { name: "Deny request" }).click();
  await expect(panel).toContainText("No requests are waiting.");
  await expect(passphrase).toBeHidden();

  open = [request(5, "grant")];
  await panel.getByRole("button", { name: "Refresh requests" }).click();
  await expect(panel.getByRole("heading", { name: "New access grant" })).toBeVisible();
});

const client = "cd".repeat(48);

test("owner turns on access, pairs an app with several rules, and revokes it", async ({ page }) => {
  let ready = false;
  let listen = "";
  let presence: Record<string, boolean> = { enrollment: false, grant_requests: false, invitation_requests: false };
  let pending = [{ id: "p1", label: "mesh-client", sas: "123456", client }, { id: "p2", label: "intruder\u202e", sas: "654321", client }];
  const grants: Array<Record<string, unknown>> = [];
  const calls = await shell(page, ({ method, params }) => {
    if (method === "identity-show") return { identity: null, this_device: null };
    if (method === "overview") {
      return ready ? { ready, stateDir: "/data/node", endpoint: "00ff", listen, pending, grants, presence } : { ready };
    }
    if (method === "pending-operations") {
      if (!ready) throw new Error("access is off");
      return [];
    }
    if (method === "deny") pending = pending.filter((entry) => entry.id !== params["pendingId"]);
    else if (params["passphrase"] !== "owner passphrase") throw new Error("wrong passphrase");
    switch (method) {
      case "init": ready = true; break;
      case "approve":
        grants.push({ id: "ab".repeat(24), client, state: "active", issued_at: 1_800_000_000, expires_at: 1_900_000_000, rules: params["grants"] });
        pending = [];
        break;
      case "revoke": grants[0] = { ...grants[0], state: "revoked" }; break;
      case "remote-enable": listen = String(params["listen"]); break;
      case "remote-disable": listen = ""; break;
      case "presence-set": presence = { enrollment: false, grant_requests: params["grant_requests"] === true, invitation_requests: false }; break;
      case "invite": return { saved: "/home/me/Downloads/invitation.json" };
      case "enroll-service": return { saved: "/home/me/Downloads/service.json" };
    }
    return new Plain("done");
  });
  await openApp(page, { route: "settings" });
  const panel = page.locator("#owner-access-panel");
  const status = panel.locator("#owner-access-status");
  const button = (name: string) => panel.getByRole("button", { name });
  await expect(page.locator("#approvals-status")).toHaveText("access is off");

  await panel.getByLabel("Owner key passphrase").fill("owner passphrase");
  await panel.getByLabel("Repeat the passphrase").fill("something else");
  await button("Turn on app access").click();
  await expect(status).toHaveText("The passphrases do not match.");
  await panel.getByLabel("Repeat the passphrase").fill("owner passphrase");
  await button("Turn on app access").click();
  await expect(status).toContainText("App access is on.");
  await expect(page.locator("#approvals-panel")).toContainText("No requests are waiting.");
  await expect(panel).toContainText("/data/node");

  const waiting = panel.locator("#owner-access-pending > li");
  await expect(waiting.nth(1)).toContainText("intruder\\u202e");
  await waiting.nth(1).getByRole("button", { name: "Deny" }).click();
  await expect(waiting).toHaveCount(1);
  await expect(button("Approve pairing")).toBeDisabled();
  await panel.getByLabel(/^Grant \(/).fill("");
  await panel.getByLabel("The app shows the same code").check();
  await button("Approve pairing").click();
  await expect(status).toHaveText("Enter at least one grant rule.");
  await panel.getByLabel(/^Grant \(/).fill("--grant object-list:mailbox:home --grant object-send:mailbox\npath-read:path");
  await panel.getByLabel("Grant lifetime in days").fill("7");
  await button("Approve pairing").click();
  await expect(status).toHaveText("Pairing approved.");
  expect(calls.find((entry) => entry.method === "approve")?.params).toMatchObject({
    pendingId: "p1", days: 7, grants: ["object-list:mailbox:home", "object-send:mailbox", "path-read:path"],
  });
  const granted = panel.locator("#owner-access-grants > li");
  await expect(granted).toContainText("Active");
  await expect(granted).toContainText("object-send:mailbox");
  await button("Revoke grant").click();
  await expect(granted).toContainText("Revoked");
  await expect(button("Revoke grant")).toHaveCount(0);

  await panel.getByText("Apps on other computers").click();
  await panel.getByLabel(/^Listen address/).fill("192.0.2.4:7443");
  await button("Enable remote listener").click();
  await expect(panel.getByLabel("Address in the invitation")).toHaveValue("192.0.2.4:7443");
  await button("Create remote invitation").click();
  await expect(status).toContainText("/home/me/Downloads/invitation.json");
  await button("Disable remote listener").click();
  await expect(button("Enable remote listener")).toBeVisible();

  await panel.getByText("What apps may request").click();
  await panel.getByLabel("Apps may ask for new access").check();
  await button("Sign and save").click();
  await expect(status).toHaveText("Setting saved.");
  await expect(panel.getByLabel("Apps may ask for new access")).toBeChecked();
  expect(calls.at(-1)?.method).toBe("overview");
  await panel.getByText("Service mailboxes", { exact: true }).click();
  await button("Enroll service key").click();
  await expect(status).toContainText("service.json");
});
