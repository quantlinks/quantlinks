// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { NetApiClient } from "./api";
import { el } from "./dom";
import type { I18n } from "./i18n";
import { pageRow } from "./layout";

type Fields = Record<string, unknown>;

interface Device {
  id: string;
  node: boolean;
  fingerprint: string;
  mine: boolean;
  request: string;
}

interface Identity {
  id: string;
  version: number;
  expiresAt: number;
  stale: boolean;
  host: string;
  devices: Device[];
  mine: Device | null;
}

export function isDesktopShell(): boolean {
  return window.__TAURI_INTERNALS__ !== undefined;
}

function isFields(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function fields(value: unknown): Fields | null {
  return isFields(value) ? value : null;
}

const noop = (): void => undefined;

function str(source: Fields, key: string): string {
  const value = source[key];
  return typeof value === "string" ? value : "";
}

function num(source: Fields, key: string): number {
  const value = source[key];
  return typeof value === "number" ? value : 0;
}

function flag(source: Fields, key: string): boolean {
  return source[key] === true;
}

function list(value: unknown): Fields[] {
  return Array.isArray(value) ? value.map(fields).filter((entry): entry is Fields => entry !== null) : [];
}

async function call(client: NetApiClient, method: string, params: Fields = {}): Promise<unknown> {
  const result = await client.ownerAccess(method, params);
  const parsed: unknown = typeof result === "string" ? JSON.parse(result) : result;
  return parsed;
}

async function callFields(client: NetApiClient, method: string, params: Fields = {}): Promise<Fields> {
  const result = fields(await call(client, method, params));
  if (!result) throw new Error(`${method} returned an invalid payload`);
  return result;
}

function device(value: unknown): Device | null {
  const source = fields(value);
  if (!source) return null;
  return {
    id: str(source, "device_id"),
    node: flag(source, "node"),
    fingerprint: str(source, "fingerprint"),
    mine: flag(source, "this_device"),
    request: source["request"] === undefined ? "" : JSON.stringify(source["request"]),
  };
}

function identity(source: Fields): Identity {
  const host = fields(source["host"]);
  return {
    id: str(source, "identity"),
    version: num(source, "version"),
    expiresAt: num(source, "expires_at"),
    stale: flag(source, "stale"),
    host: host ? `${str(host, "mailbox")} @ ${str(host, "endpoint")}` : "",
    devices: list(source["devices"]).map(device).filter((entry): entry is Device => entry !== null),
    mine: device(source["this_device"]),
  };
}

/** Small form kit shared by the owner panels. Actions run one at a time. */
class Panel {
  readonly body = el("div", { class: "access-panel-body" });
  readonly status = el("p", { class: "provenance-note", role: "status" });
  readonly root: HTMLElement;
  busy = false;

  constructor(
    readonly i18n: I18n,
    readonly client: NetApiClient,
    prefix: string,
    intro: string,
  ) {
    this.status.id = `${prefix}-status`;
    this.root = el("section", { class: "card access-panel", id: `${prefix}-panel` }, [
      el("h2", { class: "card-title" }, [i18n.t(`${prefix}-title`)]),
      el("p", { class: "explainer" }, [i18n.t(intro)]),
      this.status,
      this.body,
    ]);
  }

  row(key: string, control: HTMLElement, hint = ""): HTMLElement {
    return pageRow(el("label", { class: "field-label", for: control.id }, [this.i18n.t(key)]), hint, control);
  }

  input(id: string, type = "text"): HTMLInputElement {
    const input = el("input", { id, type });
    input.autocomplete = "off";
    return input;
  }

  area(id: string): HTMLTextAreaElement {
    const area = el("textarea", { id, dir: "ltr" });
    area.rows = 4;
    area.spellcheck = false;
    return area;
  }

  check(id: string, key: string): { box: HTMLInputElement; row: HTMLElement } {
    const box = this.input(id, "checkbox");
    return { box, row: el("label", { class: "access-check", for: id }, [box, this.i18n.t(key)]) };
  }

  button(id: string, key: string, action: () => Promise<string>): HTMLButtonElement {
    const control = el("button", { type: "button", class: "secondary-button", id }, [this.i18n.t(key)]);
    control.addEventListener("click", () => {
      void this.run(action);
    });
    return control;
  }

  async run(action: () => Promise<string>, quiet = false): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.root.setAttribute("aria-busy", "true");
    this.status.dataset["tone"] = "";
    if (!quiet) this.status.textContent = this.i18n.t("identity-working");
    try {
      this.status.textContent = await action();
    } catch (error) {
      this.status.dataset["tone"] = "error";
      this.status.textContent = error instanceof Error ? error.message : String(error);
    } finally {
      this.busy = false;
      this.root.removeAttribute("aria-busy");
    }
  }

  facts(rows: Array<[string, string]>): HTMLElement {
    return el("dl", { class: "kv-list" }, rows.flatMap(([key, value]) => [
      el("dt", {}, [this.i18n.t(key)]),
      el("dd", {}, [value]),
    ]));
  }
}

function renderIdentity(i18n: I18n, client: NetApiClient): HTMLElement {
  const panel = new Panel(i18n, client, "identity", "identity-intro");
  const t = (key: string): string => i18n.t(key);
  const passphrase = panel.input("identity-passphrase", "password");
  const ownerPassphrase = panel.input("identity-owner-passphrase", "password");
  const name = panel.input("identity-device-name");
  const request = panel.area("identity-new-request");
  const review = el("div", { id: "identity-review-result" });
  let reviewed: (Device & { source: string; confirmed: HTMLInputElement; allowNode: HTMLInputElement }) | null = null;

  const resetReview = (): void => {
    reviewed = null;
    review.replaceChildren();
  };
  let syncRecovery = noop;
  const ready = (): boolean => reviewed !== null && reviewed.confirmed.checked && (!reviewed.node || reviewed.allowNode.checked);
  request.addEventListener("input", () => {
    resetReview();
    syncRecovery();
  });

  const consent = (): Fields => {
    if (!reviewed) return {};
    return {
      request: reviewed.source,
      fingerprint: reviewed.confirmed.checked ? reviewed.fingerprint : "unconfirmed",
      allowNode: reviewed.allowNode.checked,
    };
  };

  const mutate = async (method: string, params: Fields = {}): Promise<string> => {
    const result = await callFields(client, method, { ...params, passphrase: passphrase.value });
    request.value = "";
    ownerPassphrase.value = "";
    resetReview();
    show(identity(result));
    const said: string[] = [];
    if (str(result, "notice")) said.push(t("identity-prior"));
    if (str(result, "published")) said.push(t("identity-published"));
    else if (str(result, "identity")) said.push(t("identity-pending"));
    return said.join(" ");
  };

  const deviceLine = (entry: Device): HTMLElement => el("div", { class: "access-device" }, [
    el("strong", {}, [entry.id]),
    entry.mine ? el("span", {}, [` · ${t("identity-this-device")}`]) : null,
    entry.node ? el("span", {}, [` · ${t("identity-node")}`]) : null,
    el("div", { class: "provenance-note" }, [t("identity-fingerprint"), " ", el("code", { dir: "ltr" }, [entry.fingerprint])]),
  ]);

  const show = (current: Identity): void => {
    const secretRow = panel.row("identity-passphrase", passphrase);
    if (!current.id) {
      const parts: Array<Node | null> = [el("p", {}, [t("identity-none")]), secretRow, panel.row("identity-device-name", name)];
      parts.push(el("div", { class: "inline-actions" }, [
        panel.button("identity-create", "identity-create", () => mutate("identity-init", { deviceId: name.value.trim() })),
        panel.button("identity-request", "identity-request", async () => {
          await callFields(client, "device-request", { deviceId: name.value.trim(), passphrase: passphrase.value });
          show(identity(await callFields(client, "identity-show")));
          return "";
        }),
      ]));
      if (current.mine) {
        const out = panel.area("identity-my-request");
        out.value = current.mine.request;
        out.readOnly = true;
        parts.push(deviceLine(current.mine), panel.row("identity-my-request", out));
      }
      panel.body.replaceChildren(...parts.filter((part): part is Node => part !== null));
      return;
    }
    const ack = panel.check("identity-ack", "identity-ack");
    const recover = panel.button("identity-recover", "identity-recover", () =>
      mutate("device-recover", { ...consent(), acknowledged: ack.box.checked }));
    syncRecovery = () => {
      recover.disabled = !ack.box.checked || (request.value.trim() !== "" && !ready());
    };
    ack.box.addEventListener("change", syncRecovery);
    syncRecovery();
    const devices = current.devices.map((entry, index) => {
      const remove = panel.button(`identity-remove-${index}`, "identity-remove", () => mutate("device-remove", { deviceId: entry.id }));
      remove.setAttribute("aria-label", `${t("identity-remove")}: ${entry.id}`);
      remove.disabled = current.devices.length < 2;
      return el("li", { class: "access-row", data: { device: entry.id } }, [deviceLine(entry), remove]);
    });
    const facts: Array<[string, string]> = [
      ["identity-id", current.id],
      ["identity-version", i18n.richNumber(current.version)],
      ["identity-expires", i18n.dateTime(current.expiresAt * 1000)],
    ];
    if (current.host) facts.push(["identity-host", current.host]);
    panel.body.replaceChildren(
      panel.facts(facts),
      current.stale ? el("p", { role: "note" }, [t("identity-stale")]) : "",
      secretRow,
      el("ul", { class: "access-list", id: "identity-devices" }, devices),
      el("p", { class: "provenance-note" }, [t("identity-prior")]),
      panel.row("identity-new-request", request),
      panel.button("identity-review", "identity-review", async () => {
        const source = request.value.trim();
        const found = device(await callFields(client, "device-inspect", { request: source }));
        if (!found) throw new Error("device-inspect returned an invalid payload");
        const confirmed = panel.check("identity-confirm", "identity-compare");
        const allowNode = panel.check("identity-allow-node", "identity-allow-node");
        reviewed = { ...found, source, confirmed: confirmed.box, allowNode: allowNode.box };
        const add = panel.button("identity-enroll", "identity-enroll", () => mutate("device-enroll", consent()));
        const sync = (): void => {
          add.disabled = !ready();
          syncRecovery();
        };
        confirmed.box.addEventListener("change", sync);
        allowNode.box.addEventListener("change", sync);
        sync();
        review.replaceChildren(deviceLine(found), confirmed.row, found.node ? allowNode.row : "", add);
        return "";
      }),
      review,
      panel.row("identity-owner-passphrase", ownerPassphrase),
      el("div", { class: "inline-actions" }, [
        panel.button("identity-publish", "identity-publish", () => mutate("identity-publish", { ownerPassphrase: ownerPassphrase.value })),
        panel.button("identity-refresh", "identity-refresh", load),
      ]),
      el("details", { id: "identity-recovery" }, [
        el("summary", {}, [t("identity-recover-title")]),
        el("p", {}, [t("identity-recover-intro")]),
        ack.row,
        recover,
      ]),
    );
  };

  const load = async (): Promise<string> => {
    show(identity(await callFields(client, "identity-show")));
    return "";
  };
  void panel.run(load, true);
  return panel.root;
}

/** Shows the exact JSON value with invisible and direction-changing characters escaped. */
function exact(value: unknown): string {
  return JSON.stringify(value ?? null).replace(
    /[\u007f-\u009f\u00ad\u061c\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g,
    (hidden) => `\\u${(hidden.codePointAt(0) ?? 0).toString(16).padStart(4, "0")}`,
  );
}

function plain(value: string): string {
  return exact(value).slice(1, -1);
}

const code = (text: string): HTMLElement => el("code", { dir: "ltr" }, [text]);

const OPERATIONS = new Set(["change", "enrollment", "grant", "invitation"]);

function renderApprovals(i18n: I18n, client: NetApiClient): HTMLElement {
  const panel = new Panel(i18n, client, "approvals", "approvals-intro");
  const t = (key: string): string => i18n.t(key);
  const passphrase = panel.input("approvals-passphrase", "password");
  const items = el("ul", { class: "access-list", id: "approvals-list" });
  const secretRow = panel.row("approvals-passphrase", passphrase);
  panel.body.replaceChildren(secretRow, items, el("div", { class: "inline-actions" }, [panel.button("approvals-refresh", "approvals-refresh", () => load())]));

  const decide = async (method: string, id: string, digest: string): Promise<string> => {
    let result: Fields;
    try {
      result = await callFields(client, method, { id, digest, passphrase: passphrase.value });
    } catch (error) {
      await load();
      throw error;
    }
    passphrase.value = "";
    await load();
    const stage = str(result, "stage");
    if (stage === "applied") return t("approvals-applied");
    if (stage === "denied") return t("approvals-denied");
    throw new Error(t(str(result, "code") === "conflict" ? "approvals-stale" : "approvals-failed"));
  };

  const item = (review: Fields, index: number): HTMLElement => {
    const id = str(review, "id");
    const digest = str(review, "digest");
    const kind = str(review, "operation");
    const heading = `approvals-heading-${index}`;
    const facts: Array<[string, string]> = [
      ["approvals-resource", plain(str(review, "resource"))],
      ["approvals-revision", String(num(review, "revision"))],
      ["approvals-requester", plain(str(review, "requested_by"))],
      ["approvals-grant", plain(str(review, "grant_id"))],
      ["identity-expires", i18n.dateTime(num(review, "expires_at") * 1000)],
      ["approvals-digest", digest.slice(0, 16)],
    ];
    const rows = list(review["lines"]).map((line) => el("tr", {}, [
      el("th", { scope: "row" }, [code(plain(str(line, "field")))]),
      el("td", {}, [code(exact(line["before"]))]),
      el("td", {}, [code(exact(line["after"]))]),
    ]));
    const approve = panel.button(`approvals-approve-${index}`, "approvals-approve", () => decide("approve-operation", id, digest));
    const deny = panel.button(`approvals-deny-${index}`, "approvals-deny", () => decide("deny-operation", id, digest));
    // An operation this build cannot name is never offered for approval.
    approve.disabled = !OPERATIONS.has(kind) || rows.length === 0;
    approve.setAttribute("aria-describedby", heading);
    deny.setAttribute("aria-describedby", heading);
    return el("li", { class: "access-review", data: { operation: id } }, [
      el("h3", { id: heading }, [OPERATIONS.has(kind) ? t(`approvals-op-${kind}`) : plain(kind)]),
      panel.facts(facts),
      el("table", { class: "data-table", ariaLabelledBy: heading }, [
        el("thead", {}, [el("tr", {}, ["approvals-field", "approvals-before", "approvals-after"].map((key) => el("th", { scope: "col" }, [t(key)])))]),
        el("tbody", {}, rows),
      ]),
      el("div", { class: "inline-actions" }, [approve, deny]),
    ]);
  };

  const load = async (): Promise<string> => {
    const reviews = list(await call(client, "pending-operations"));
    secretRow.hidden = reviews.length === 0;
    items.replaceChildren(...(reviews.length > 0 ? reviews.map(item) : [el("li", {}, [t("approvals-none")])]));
    return "";
  };
  secretRow.hidden = true;
  void panel.run(load, true);
  return panel.root;
}

/** Reads rules separated by spaces or lines, with or without the `--grant` flags apps show. */
function grantRules(text: string): string[] {
  return [...new Set(text.split(/\s+/).filter((word) => word !== "" && word !== "--grant"))];
}

const POLICY = ["enrollment", "grant_requests", "invitation_requests"];
const GRANT_STATES = new Set(["active", "expired", "revoked"]);

const actions = (...nodes: Node[]): HTMLElement => el("div", { class: "inline-actions" }, nodes);
const stack = (...nodes: Node[]): HTMLElement => el("div", { class: "access-panel-body" }, nodes);

function renderOwner(i18n: I18n, client: NetApiClient, enabledNow: () => void): HTMLElement {
  const panel = new Panel(i18n, client, "owner-access", "owner-access-intro");
  const t = (key: string): string => i18n.t(`owner-access-${key}`);
  const row = (name: string, control: HTMLElement, hint?: string): HTMLElement =>
    panel.row(`owner-access-${name}`, control, hint ? t(hint) : "");
  const field = (name: string, type = "text", value = ""): HTMLInputElement => {
    const input = panel.input(`owner-access-${name}`, type);
    input.value = value;
    if (type === "text") input.dir = "ltr";
    return input;
  };
  const button = (name: string, key: string, action: () => Promise<string>): HTMLButtonElement =>
    panel.button(`owner-access-${name}`, `owner-access-${key}`, action);
  const section = (name: string, ...nodes: Node[]): HTMLElement => el("details", { id: `owner-access-${name}` }, [
    el("summary", {}, [t(name)]),
    stack(...nodes),
  ]);
  const refresh = (): HTMLElement => actions(button("refresh", "refresh", () => load()));

  const passphrase = field("passphrase", "password");
  const repeat = field("repeat", "password");
  const secret = row("passphrase", passphrase);
  const rules = panel.area("owner-access-grant");
  rules.value = "interface-read:interface";
  const days = field("days", "number", "30");
  days.min = "1";
  days.max = "365";
  const listen = field("listen", "text", "0.0.0.0:7443");
  const endpoint = field("endpoint");
  endpoint.placeholder = "node.example:7443";
  const mailbox = field("mailbox", "text", "service");
  const policy = POLICY.map((name) => {
    const { box, row: line } = panel.check(`owner-access-${name}`, `owner-access-${name.replace("_", "-")}`);
    return { name, box, row: line };
  });

  // These commands answer in plain text.
  const signed = async (method: string, params: Fields = {}): Promise<void> => {
    await client.ownerAccess(method, { ...params, passphrase: passphrase.value });
  };
  const act = async (method: string, done: string, params: Fields = {}): Promise<string> => {
    await signed(method, params);
    await load();
    return t(done);
  };
  const save = async (method: string, params: Fields): Promise<string> => {
    const result = await callFields(client, method, { ...params, passphrase: passphrase.value });
    return `${t("saved")} ${str(result, "saved")}`;
  };

  const enable = button("enable", "enable", async () => {
    if (passphrase.value !== repeat.value) throw new Error(t("mismatch"));
    await signed("init");
    repeat.value = "";
    await load();
    enabledNow();
    return t("enabled");
  });

  const summary = el("div", { id: "owner-access-summary" });
  const waiting = el("ul", { class: "access-list", id: "owner-access-pending" });
  const granted = el("ul", { class: "access-list", id: "owner-access-grants" });
  const listener = stack();
  rules.setAttribute("aria-describedby", "owner-access-grant-hint");
  const asking = stack(
    el("label", { class: "field-label", for: rules.id }, [t("grant")]),
    el("span", { class: "provenance-note", id: "owner-access-grant-hint" }, [t("grant-hint")]),
    rules,
    row("days", days),
  );
  const ready = [
    summary,
    refresh(),
    secret,
    el("h3", {}, [t("pending")]),
    asking,
    waiting,
    el("h3", {}, [t("grants")]),
    granted,
    section("remote", listener, row("endpoint", endpoint, "endpoint-hint"),
      actions(button("invite", "invite", () => save("invite", { endpoint: endpoint.value.trim(), seconds: 3600 })))),
    section("policy", ...policy.map((entry) => entry.row),
      actions(button("policy-save", "policy-save", () =>
        act("presence-set", "changed", Object.fromEntries(policy.map((entry) => [entry.name, entry.box.checked]))))),
      ),
    section("service", row("mailbox", mailbox, "service-hint"),
      actions(button("enroll-service", "enroll-service", () => save("enroll-service", { mailbox: mailbox.value.trim() })))),
  ];

  const request = (entry: Fields, index: number): HTMLElement => {
    const pendingId = str(entry, "id");
    const heading = `owner-access-request-${index}`;
    const match = panel.check(`owner-access-match-${index}`, "owner-access-match");
    const approve = button(`approve-${index}`, "approve", () => {
      const grants = grantRules(rules.value);
      if (grants.length === 0) return Promise.reject(new Error(t("grant-missing")));
      if (!match.box.checked) return Promise.reject(new Error(t("match")));
      return act("approve", "approved", { pendingId, grants, days: Number(days.value) || 30 });
    });
    approve.disabled = true;
    approve.setAttribute("aria-describedby", heading);
    match.box.addEventListener("change", () => {
      approve.disabled = !match.box.checked;
    });
    const deny = button(`deny-${index}`, "deny", async () => {
      await client.ownerAccess("deny", { pendingId });
      await load();
      return t("denied");
    });
    return el("li", { class: "access-review" }, [
      el("strong", { id: heading }, [plain(str(entry, "label"))]),
      panel.facts([["owner-access-code", plain(str(entry, "sas"))], ["owner-access-app", str(entry, "client")]]),
      match.row,
      actions(approve, deny),
    ]);
  };

  const grant = (entry: Fields, index: number): HTMLElement => {
    const grantId = str(entry, "id");
    const state = str(entry, "state");
    const held = entry["rules"];
    const heading = `owner-access-grant-${index}`;
    const item = el("li", { class: "access-review", data: { grant: grantId } }, [
      el("strong", { id: heading }, [`${GRANT_STATES.has(state) ? t(state) : state} · `, code(grantId.slice(0, 16))]),
      panel.facts([
        ["owner-access-app", str(entry, "client")],
        ["owner-access-issued", i18n.dateTime(num(entry, "issued_at") * 1000)],
        ["identity-expires", i18n.dateTime(num(entry, "expires_at") * 1000)],
      ]),
      el("ul", {}, (Array.isArray(held) ? held : []).map((rule) => el("li", {}, [code(plain(String(rule)))]))),
    ]);
    if (state === "active") {
      const revoke = button(`revoke-${index}`, "revoke", () => act("revoke", "revoked-done", { grantId }));
      revoke.setAttribute("aria-describedby", heading);
      item.append(actions(revoke));
    }
    return item;
  };

  const load = async (): Promise<string> => {
    const view = await callFields(client, "overview");
    if (!flag(view, "ready")) {
      panel.body.replaceChildren(el("p", {}, [t("off")]), secret, row("repeat", repeat), actions(enable));
      return "";
    }
    const address = str(view, "listen");
    const node = str(view, "endpoint");
    const facts: Array<[string, string]> = [["owner-access-folder", str(view, "stateDir")]];
    if (node) facts.push(["owner-access-node", node]);
    facts.push(["owner-access-remote-status", address || t("remote-off")]);
    summary.replaceChildren(panel.facts(facts));

    const pending = list(view["pending"]);
    waiting.replaceChildren(...(pending.length > 0 ? pending.map(request) : [el("li", {}, [t("none-pending")])]));
    asking.hidden = pending.length === 0;
    const grants = list(view["grants"]);
    granted.replaceChildren(...(grants.length > 0 ? grants.map(grant) : [el("li", {}, [t("none-granted")])]));

    listener.replaceChildren(...(address
      ? [actions(button("disable-remote", "disable-remote", () => act("remote-disable", "changed")))]
      : [row("listen", listen), actions(button("enable-remote", "enable-remote", () => act("remote-enable", "changed", { listen: listen.value.trim() })))]));
    if (address && endpoint.value === "" && !/^(0\.0\.0\.0|\[::\]):/.test(address)) endpoint.value = address;

    const current = fields(view["presence"]) ?? {};
    for (const entry of policy) entry.box.checked = flag(current, entry.name);
    if (summary.parentElement !== panel.body) panel.body.replaceChildren(...ready);
    return "";
  };

  panel.body.replaceChildren(refresh());
  void panel.run(load, true);
  return panel.root;
}

let kept: { i18n: I18n; locale: string; nodes: HTMLElement[] } | null = null;

/** Desktop owner panels. They survive rerenders so typed input is kept. */
export function accessPanels(i18n: I18n, client: NetApiClient): HTMLElement[] {
  if (!isDesktopShell()) {
    return [el("section", { class: "card", id: "owner-access-panel" }, [
      el("h2", { class: "card-title" }, [i18n.t("owner-access-title")]),
      el("p", { class: "explainer" }, [i18n.t("owner-access-desktop-only")]),
    ])];
  }
  const locale = document.documentElement.lang + i18n.intlLocale();
  if (kept?.i18n !== i18n || kept.locale !== locale) {
    const nodes = [renderApprovals(i18n, client), renderIdentity(i18n, client)];
    const owner = renderOwner(i18n, client, () => {
      // The other panels loaded while access was still off.
      const fresh = [owner, renderApprovals(i18n, client), renderIdentity(i18n, client)];
      nodes.forEach((old, index) => old.replaceWith(fresh[index + 1] ?? old));
      kept = { i18n, locale, nodes: fresh };
    });
    kept = { i18n, locale, nodes: [owner, ...nodes] };
  }
  return kept.nodes;
}
