// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Contact-centric workspace pieces: the contact list pane, the contact
//! identity summary, and the discovered-services/published-sites panel.
//!
//! All authoritative reads and mutations go through daemon APIs. Published
//! sites are listed and opened through the `sites.peer.*` / `sites.preview_*`
//! workflow commands so the renderer never fetches peer content directly.
import { el } from "./dom";
import type { ViewContext } from "./views";
import {
  computeIdentitySafetyNumber,
  contactLabel,
  contactsFromRecords,
  shortPeerIdentifier,
  workspaceIdempotencyKey,
  type Contact,
} from "./workspace";
import { openSitePreview } from "./workflowUi";

const SERVICE_KIND_KEYS: Record<string, string> = {
  chat: "service-kind-chat",
  "file-transfer": "service-kind-file-transfer",
  site: "service-kind-site",
  media: "service-kind-media",
  vpn: "service-kind-vpn",
  plugin: "service-kind-plugin",
  gateway: "service-kind-gateway",
  other: "service-kind-other",
};

export interface RemoteSite {
  id: string;
  address?: string;
  title?: string;
  description?: string;
  sequence?: number;
  published_ms?: number;
}

export interface PeerSitesResult {
  peer: string;
  online: boolean;
  blocked: boolean;
  loaded: boolean;
  updated_ms: number;
  sites: RemoteSite[];
}

const sitesCache = new Map<string, PeerSitesResult>();
const sitesInFlight = new Map<string, Promise<PeerSitesResult>>();

function serviceKindLabel(i18n: ViewContext["i18n"], kind: string): string {
  return i18n.t(SERVICE_KIND_KEYS[kind] ?? "service-kind-other");
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function run(ctx: ViewContext, work: () => Promise<void>): Promise<void> {
  ctx.state.notice = "";
  ctx.state.error = "";
  try {
    await work();
  } catch (error) {
    ctx.setError(errorText(error));
  }
  ctx.rerender();
}

function contactEndpoint(contact: Contact): string {
  return contact.endpoint.trim().toLowerCase() || contact.peer;
}

async function loadPeerSites(
  ctx: ViewContext,
  identifier: string,
  force: boolean,
): Promise<PeerSitesResult | null> {
  if (!force) {
    const cached = sitesCache.get(identifier);
    if (cached) return cached;
    const pending = sitesInFlight.get(identifier);
    if (pending) return pending;
  }
  const request = ctx.client
    .workflowCall<Partial<PeerSitesResult> & { sites?: Array<Record<string, unknown>> }>(
      "sites.peer.list",
      { peer: identifier },
    )
    .then(({ result }) => {
      const sites = Array.isArray(result.sites)
        ? result.sites
            .map((value) => ({
              id: typeof value["id"] === "string" ? value["id"] : "",
              address: typeof value["address"] === "string" ? value["address"] : "",
              title: typeof value["title"] === "string" ? value["title"] : "",
              description: typeof value["description"] === "string" ? value["description"] : "",
              sequence: typeof value["sequence"] === "number" ? value["sequence"] : 0,
              published_ms: typeof value["published_ms"] === "number" ? value["published_ms"] : 0,
            }))
            .filter((site) => site.id.length > 0)
        : [];
      const normalized: PeerSitesResult = {
        peer: identifier,
        online: result.online === true,
        blocked: result.blocked === true,
        loaded: result.loaded === true,
        updated_ms: typeof result.updated_ms === "number" ? result.updated_ms : 0,
        sites,
      };
      sitesCache.set(identifier, normalized);
      return normalized;
    })
    .finally(() => {
      sitesInFlight.delete(identifier);
    });
  sitesInFlight.set(identifier, request);
  return request;
}

export function invalidatePeerSites(peer: string): void {
  sitesCache.delete(peer);
  sitesInFlight.delete(peer);
}

/** Left-hand contact list used beside the contact detail pane. */
export function renderContactListPane(ctx: ViewContext, selectedPeer: string): HTMLElement {
  const { i18n, state } = ctx;
  const pane = el("aside", {
    class: "card contact-list-pane",
    id: "contact-list-pane",
    ariaLabel: i18n.t("contact-list-title"),
  });
  pane.append(
    el("h2", { class: "card-title" }, [i18n.t("contact-list-title")]),
    el("p", { class: "explainer" }, [i18n.t("contact-list-intro")]),
  );
  const searchId = "contact-list-search";
  const search = el("input", {
    id: searchId,
    type: "search",
    name: "contact_list_search",
    ariaLabel: i18n.t("contact-list-search-label"),
  });
  search.setAttribute("placeholder", i18n.t("contact-list-search-placeholder"));
  pane.append(
    el("label", { class: "field-label", for: searchId }, [i18n.t("contact-list-search-label")]),
    search,
  );
  const contacts = state.contacts
    .slice()
    .sort((left, right) => contactLabel(state.contacts, left.peer).localeCompare(contactLabel(state.contacts, right.peer)));
  if (contacts.length === 0) {
    pane.append(el("p", { class: "empty", id: "contact-list-empty" }, [i18n.t("contacts-empty")]));
  }
  const list = el("nav", {
    class: "contact-list-nav",
    id: "contact-list-nav",
    ariaLabel: i18n.t("contact-list-title"),
  });
  for (const contact of contacts) {
    const label = contactLabel(state.contacts, contact.peer);
    const selected = contact.peer === selectedPeer;
    const link = el(
      "a",
      {
        class: selected ? "contact-list-item selected" : "contact-list-item",
        href: `#/peer/${encodeURIComponent(contact.peer)}`,
        ...(selected ? { ariaCurrent: "page" as const } : {}),
        data: { contactPeer: contact.peer },
      },
      [
        el("strong", { class: "contact-list-name" }, [label]),
        el("code", { class: "contact-list-peer" }, [
          shortPeerIdentifier(contact.claimedName || contact.peer),
        ]),
      ],
    );
    const badges = el("span", { class: "contact-list-badges" });
    badges.append(
      el(
        "span",
        {
          class: contact.blocked
            ? "status-pill status-failed"
            : contact.verified
              ? "status-pill status-ok"
              : "status-pill status-pending",
        },
        [
          contact.blocked
            ? i18n.t("contact-blocked")
            : contact.verified
              ? i18n.t("contact-verified")
              : i18n.t("contact-unverified"),
        ],
      ),
    );
    for (const kind of Array.from(new Set(contact.services.map((service) => service.kind)))) {
      badges.append(
        el("span", { class: "status-pill contact-service-kind" }, [serviceKindLabel(i18n, kind)]),
      );
    }
    link.append(badges);
    list.append(link);
  }
  pane.append(list);
  if (contacts.length > 0) {
    pane.append(
      el("a", { class: "inline-link contact-list-add", href: "#/peers-requests" }, [
        i18n.t("contact-list-add-link"),
      ]),
    );
  }
  search.addEventListener("input", () => {
    const query = search.value.trim().toLowerCase();
    for (const item of Array.from(list.querySelectorAll<HTMLAnchorElement>(".contact-list-item"))) {
      const haystack = `${item.textContent} ${item.dataset["contactPeer"]}`.toLowerCase();
      item.hidden = query.length > 0 && !haystack.includes(query);
    }
  });
  return pane;
}

/** Contact identity summary, verification controls, and safety number. */
export function renderContactIdentityCard(ctx: ViewContext, peer: string): HTMLElement | null {
  const { i18n, state } = ctx;
  const contact = state.contacts.find((entry) => entry.peer === peer);
  if (!contact) return null;
  const label = contactLabel(state.contacts, contact.peer);
  const card = el("section", {
    class: contact.blocked ? "card contact-identity-card blocked" : "card contact-identity-card",
    id: "contact-identity-card",
    ariaLabel: i18n.t("contact-profile-label", { name: label }),
  });
  card.append(
    el("h2", { class: "card-title" }, [i18n.t("contact-profile-title")]),
    el("p", { class: "contact-profile-peer" }, [
      el("span", {}, [i18n.t("contact-profile-peer-label")]),
      " ",
      el("code", { title: contact.claimedName || contact.peer }, [
        shortPeerIdentifier(contact.claimedName || contact.peer),
      ]),
    ]),
  );
  const rows: Array<[string, Node | string]> = [];
  if (contact.endpoint.length > 0) {
    rows.push([i18n.t("pairing-endpoint"), contact.endpoint]);
  }
  if (contact.claimedName.length > 0) {
    rows.push([i18n.t("pairing-claimed-name"), contact.claimedName]);
  }
  if (contact.note.length > 0) {
    rows.push([i18n.t("contact-note-label"), contact.note]);
  }
  if (rows.length > 0) {
    const list = el("dl", { class: "contact-identity-list" });
    for (const [key, value] of rows) {
      list.append(el("dt", {}, [key]), el("dd", {}, [value]));
    }
    card.append(list);
  }
  if (contact.blocked) {
    card.append(el("p", { class: "blocked-note" }, [i18n.t("contact-blocked")]));
  }
  const identifier = contactEndpoint(contact);
  const safety = el(
    "code",
    {
      class: "safety-number",
      id: "peer-safety-number",
      data: { safetyPeer: identifier },
    },
    [i18n.t("safety-calculating")],
  );
  void (async () => {
    try {
      safety.textContent = await computeIdentitySafetyNumber(identifier);
    } catch {
      safety.textContent = i18n.t("safety-unavailable");
    }
  })();
  card.append(
    el("p", { class: "safety-label" }, [i18n.t("safety-number-label")]),
    safety,
    el("p", { class: "explainer" }, [i18n.t("safety-number-explainer")]),
  );
  const verify = el(
    "button",
    {
      type: "button",
      id: "peer-verify-toggle",
      class: "secondary-button",
      ariaLabel: contact.verified
        ? i18n.t("contact-unverify-action", { name: label })
        : i18n.t("contact-verify-action", { name: label }),
    },
    [contact.verified ? i18n.t("contact-unverify") : i18n.t("contact-verify")],
  );
  verify.addEventListener("click", () => {
    const nextVerified = !contact.verified;
    void run(ctx, async () => {
      const response = await ctx.client.mutateContact(
        nextVerified ? "verify" : "unverify",
        contact.peer,
        "",
        "",
        workspaceIdempotencyKey("contact-verify"),
      );
      state.contacts = contactsFromRecords(response.contacts);
      ctx.setNotice(
        nextVerified ? i18n.t("contact-marked-verified") : i18n.t("contact-marked-unverified"),
      );
    });
  });
  const block = el(
    "button",
    {
      type: "button",
      id: "peer-block-toggle",
      class: contact.blocked ? "secondary-button" : "danger-button",
      ariaLabel: contact.blocked
        ? i18n.t("contact-unblock-action", { name: label })
        : i18n.t("contact-block-action", { name: label }),
    },
    [contact.blocked ? i18n.t("contact-unblock") : i18n.t("contact-block")],
  );
  block.addEventListener("click", () => {
    const nextBlocked = !contact.blocked;
    void run(ctx, async () => {
      const response = await ctx.client.mutateContact(
        nextBlocked ? "block" : "unblock",
        contact.peer,
        "",
        "",
        workspaceIdempotencyKey("contact-block"),
      );
      state.contacts = contactsFromRecords(response.contacts);
      ctx.setNotice(
        nextBlocked ? i18n.t("contact-blocked-notice") : i18n.t("contact-unblocked-notice"),
      );
    });
  });
  card.append(el("div", { class: "action-row" }, [verify, block]));
  return card;
}

function renderSiteRows(
  ctx: ViewContext,
  contact: Contact,
  result: PeerSitesResult | null,
): Node[] {
  const { i18n } = ctx;
  const nodes: Node[] = [];
  const descriptorSites = contact.services.filter((service) => service.kind === "site");
  if (result && result.sites.length > 0) {
    const list = el("ul", { class: "contact-sites-list", id: "contact-hub-site-list" });
    for (const site of result.sites) {
      const title = site.title || site.address || site.id;
      const item = el("li", { class: "contact-site-row", data: { siteId: site.id } }, [
        el("strong", {}, [title]),
        el("code", { class: "contact-service-locator" }, [site.address || site.id]),
      ]);
      if (site.description) {
        item.append(el("p", { class: "explainer" }, [site.description]));
      }
      const open = el(
        "button",
        {
          type: "button",
          class: "contact-hub-site-open",
          ariaLabel: i18n.t("contact-site-open-action", { name: title }),
        },
        [i18n.t("contact-site-open")],
      );
      open.addEventListener("click", () => {
        openSitePreview(ctx, site.id, title);
      });
      item.append(el("div", { class: "action-row" }, [open]));
      list.append(item);
    }
    nodes.push(list);
    return nodes;
  }
  if (descriptorSites.length === 0) {
    nodes.push(
      el("p", { class: "empty", id: "contact-hub-sites-empty" }, [i18n.t("contact-sites-empty")]),
    );
    return nodes;
  }
  const list = el("ul", { class: "contact-sites-list", id: "contact-hub-site-descriptors" });
  for (const site of descriptorSites) {
    const item = el("li", { class: "contact-site-row", data: { serviceId: site.id } }, [
      el("strong", {}, [site.label]),
      el("code", {}, [site.locator]),
    ]);
    const copy = el("button", { type: "button", class: "secondary-button" }, [i18n.t("share-copy")]);
    copy.addEventListener("click", () => {
      void navigator.clipboard.writeText(site.locator);
      ctx.setNotice(i18n.t("share-copied"));
    });
    item.append(copy);
    list.append(item);
  }
  nodes.push(list);
  return nodes;
}

/** Discovered services for a contact, with daemon-backed published sites. */
export function renderContactServicesPanel(ctx: ViewContext, peer: string): HTMLElement {
  const { i18n, state } = ctx;
  const contact = state.contacts.find((entry) => entry.peer === peer);
  const label = contact ? contactLabel(state.contacts, contact.peer) : shortPeerIdentifier(peer);
  const panel = el("section", {
    class: "card contact-services-panel",
    id: "contact-hub-services",
    ariaLabel: i18n.t("contact-services-title"),
  });
  panel.append(
    el("h2", { class: "card-title" }, [i18n.t("contact-services-title")]),
    el("p", { class: "explainer" }, [i18n.t("contact-services-intro")]),
  );
  if (!contact) {
    panel.append(el("p", { class: "explainer" }, [i18n.t("peer-detail-unknown")]));
    return panel;
  }
  const refresh = el(
    "button",
    {
      type: "button",
      id: "contact-hub-refresh-services",
      class: "secondary-button",
      ariaLabel: i18n.t("contact-services-refresh-action", { name: label }),
    },
    [i18n.t("contact-services-refresh")],
  );
  refresh.addEventListener("click", () => {
    void run(ctx, async () => {
      const response = await ctx.client.mutateContact(
        "refresh_services",
        contact.peer,
        "",
        "",
        workspaceIdempotencyKey("contact-services"),
      );
      state.contacts = contactsFromRecords(response.contacts);
      const updated = state.contacts.find((entry) => entry.peer === contact.peer);
      ctx.setNotice(
        updated && updated.services.length > 0
          ? i18n.t("contact-services-refreshed", { name: label })
          : i18n.t("contact-services-none", { name: label }),
      );
    });
  });
  panel.append(el("div", { class: "action-row" }, [refresh]));
  if (contact.blocked) {
    panel.append(
      el("p", { class: "explainer" }, [
        i18n.t("contact-services-blocked"),
      ]),
    );
  }
  if (contact.services.length === 0) {
    panel.append(
      el("p", { class: "empty", id: "contact-hub-services-empty" }, [
        i18n.t("contact-services-empty"),
      ]),
    );
  } else {
    const list = el("ul", { class: "contact-service-list", id: "contact-hub-service-list" });
    for (const service of contact.services) {
      const meta: Node[] = [
        el(
          "span",
          {
            class: "status-pill status-ok contact-service-signed",
            title: service.ownerDid,
          },
          [
            i18n.t("contact-service-signed", {
              sequence: i18n.richNumber(service.sequence),
            }),
          ],
        ),
      ];
      if (service.expiresAtMs > 0) {
        meta.push(
          el("span", { class: "contact-service-expiry" }, [
            i18n.t("contact-service-expires", { date: i18n.dateOnly(service.expiresAtMs) }),
          ]),
        );
      }
      list.append(
        el(
          "li",
          { class: "contact-service", data: { serviceId: service.id, serviceKind: service.kind } },
          [
            el("div", { class: "contact-service-head" }, [
              el("span", { class: "status-pill contact-service-kind" }, [
                serviceKindLabel(i18n, service.kind),
              ]),
              el("strong", { class: "contact-service-label" }, [service.label]),
            ]),
            el("code", { class: "contact-service-locator", title: service.locator }, [
              service.locator,
            ]),
            el("div", { class: "contact-service-meta" }, meta),
          ],
        ),
      );
    }
    panel.append(list);
  }
  const sitesTitle = el("h3", { class: "contact-hub-sites-title" }, [
    i18n.t("contact-sites-title"),
  ]);
  const sitesBody = el("div", { class: "contact-hub-sites", id: "contact-hub-sites" });
  const identifier = contactEndpoint(contact);
  const refreshSites = el(
    "button",
    {
      type: "button",
      id: "contact-hub-refresh-sites",
      class: "secondary-button",
      ariaLabel: i18n.t("contact-sites-refresh-action", { name: label }),
    },
    [i18n.t("contact-sites-refresh")],
  );
  refreshSites.addEventListener("click", () => {
    void run(ctx, async () => {
      invalidatePeerSites(identifier);
      try {
        const refreshed = await ctx.client.workflowCall<{ sites?: unknown[] }>(
          "sites.peer.refresh",
          { peer: identifier },
        );
        const count = Array.isArray(refreshed.result.sites) ? refreshed.result.sites.length : 0;
        ctx.setNotice(
          count > 0
            ? i18n.t("contact-sites-refreshed", { name: label, count })
            : i18n.t("contact-sites-none", { name: label }),
        );
      } catch (error) {
        throw new Error(
          i18n.t("contact-sites-refresh-failed", { error: errorText(error) }),
          { cause: error },
        );
      }
    });
  });
  panel.append(
    el("div", { class: "contact-hub-sites-head" }, [
      sitesTitle,
      el("div", { class: "action-row" }, [refreshSites]),
    ]),
    sitesBody,
  );
  const paint = (result: PeerSitesResult | null): void => {
    while (sitesBody.firstChild) sitesBody.removeChild(sitesBody.firstChild);
    for (const node of renderSiteRows(ctx, contact, result)) sitesBody.append(node);
  };
  paint(sitesCache.get(identifier) ?? null);
  if (!contact.blocked) {
    void (async () => {
      try {
        const result = await loadPeerSites(ctx, identifier, false);
        if (result) paint(result);
      } catch {
        // The daemon may not expose published sites on this role; keep the
        // signed service descriptors already rendered from the contact record.
      }
    })();
  }
  return panel;
}
