// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { NetApiClient, WorkloadStatus } from "./api";
import { actionAnchorId, beginAction, endAction, setActionError } from "./actionFeedback";
import { accessPanels } from "./access";
import { applyDesiredConfig } from "./configActions";
import { runConnectionCheck } from "./health";
import { renderChat, selectConversation } from "./chat";
import { renderSharedFiles } from "./files";
import { renderDashboard } from "./dashboard";
import { presetCapabilityToml, routingCapabilitiesForPreset } from "./onboarding";
import { renderQrSvg } from "./qr";
import { loadWorkflowState, workflowAction, workflowCall } from "./workflows";
import { renderSetupWizard } from "./setup";
import {
  openSitePreview,
  renderContactSites,
  renderHostedSiteControls,
  renderIncomingTransfersCard,
  renderMediaSessionsCard,
  renderVpnNetworksCard,
} from "./workflowUi";
import { friendlyErrorMessage } from "./errors";
import { renderContactIdentityCard, renderContactListPane, renderContactServicesPanel } from "./contactWorkspace";
import { clear, el } from "./dom";
import { pageRow, pageSection } from "./layout";
import type { I18n } from "./i18n";
import { parseDocSections, renderMarkdownBody } from "./markdown";
import type {
  AppState,
  DelegationRequest,
  SupportInboxDraft,
  TelemetryConsentDraft,
} from "./state";
import {
  PRESETS,
  derivedConnectionKind,
  explainEntry,
  latestPaths,
  loadState,
  revokeDelegation,
  setKillSwitch,
  workloadsOfKind,
} from "./state";
import {
  ROUTING_PROFILES,
  SETTING_FIELDS,
  renderSettingsPatch,
  setTomlKillSwitch,
  setTomlValue,
  settingDisplayValue,
} from "./settings";
import {
  computeIdentitySafetyNumber,
  contactLabel,
  type Contact,
  contactsFromRecords,
  parseContactLink,
  profilesFromRecords,
  saveSetupDismissed,
  saveSetupGuideHidden,
  shortPeerIdentifier,
  validateContactName,
  validateProfileDescription,
  validateProfileName,
  validateProfileToml,
  workspaceIdempotencyKey,
} from "./workspace";
import { DOCS_MARKDOWN, DOCS_VERSION } from "../.generated/content";

export interface ViewContext {
  i18n: I18n;
  state: AppState;
  client: NetApiClient;
  rerender: () => void;
  setNotice: (message: string) => void;
  setError: (message: string) => void;
}

export const PRIMARY_NAV_ROUTES = ["overview", "peers-requests", "messages", "connect", "network", "diagnostics"] as const;
export const SECONDARY_NAV_ROUTES = [
  "setup",
  "transfers",
  "sites",
  "media",
  "plugins",
  "policy",
  "resilience",
  "settings",
  "docs",
] as const;

export const SURFACES: Array<{ route: string; navKey: string; titleKey: string; anchor: string }> = [
  { route: "overview", navKey: "nav-home", titleKey: "overview-title", anchor: "overview" },
  { route: "setup", navKey: "nav-setup", titleKey: "setup-wizard-title", anchor: "setup" },
  { route: "connect", navKey: "nav-connect", titleKey: "connect-title", anchor: "connect" },
  { route: "peers", navKey: "nav-peers", titleKey: "peers-all-title", anchor: "delegation" },
  { route: "peer", navKey: "nav-peers", titleKey: "peer-detail-title", anchor: "delegation" },
  { route: "activity", navKey: "nav-activity", titleKey: "activity-title", anchor: "workloads" },
  {
    route: "peers-requests",
    navKey: "nav-peers-requests",
    titleKey: "peers-title",
    anchor: "delegation",
  },
  { route: "messages", navKey: "nav-messages", titleKey: "messages-title", anchor: "messages" },
  { route: "files", navKey: "nav-files", titleKey: "files-title", anchor: "messages" },
  { route: "workloads", navKey: "nav-workloads", titleKey: "workloads-title", anchor: "workloads" },
  { route: "transfers", navKey: "nav-transfers", titleKey: "transfers-title", anchor: "workloads" },
  { route: "sites", navKey: "nav-sites", titleKey: "sites-title", anchor: "workloads" },
  { route: "media", navKey: "nav-media", titleKey: "media-title", anchor: "workloads" },
  { route: "plugins", navKey: "nav-plugins", titleKey: "plugins-title", anchor: "workloads" },
  { route: "network", navKey: "nav-network", titleKey: "network-title", anchor: "network" },
  { route: "policy-resilience", navKey: "nav-policy-resilience", titleKey: "policy-resilience-title", anchor: "policy" },
  { route: "policy", navKey: "nav-policy", titleKey: "policy-title", anchor: "policy" },
  {
    route: "resilience",
    navKey: "nav-resilience",
    titleKey: "resilience-title",
    anchor: "resilience",
  },
  {
    route: "diagnostics",
    navKey: "nav-diagnostics",
    titleKey: "diagnostics-title",
    anchor: "diagnostics",
  },
  { route: "settings", navKey: "nav-settings", titleKey: "settings-title", anchor: "settings" },
  { route: "docs", navKey: "nav-docs", titleKey: "docs-title", anchor: "docs" },
];

export const DOC_ANCHORS = [
  "overview",
  "setup",
  "connect",
  "messages",
  "delegation",
  "workloads",
  "network",
  "policy",
  "resilience",
  "diagnostics",
  "settings",
  "localization",
  "security",
  "docs",
];

function helpLink(
  i18n: I18n,
  controlKey: string,
  anchor: string,
  controlText?: string,
  tooltip?: string,
): HTMLAnchorElement {
  const control = controlText ?? i18n.t(controlKey);
  return el(
    "a",
    {
      class: "help-link",
      href: `#/docs/${anchor}`,
      ariaLabel: i18n.t("help-link-aria", { control }),
      ...(tooltip && tooltip.length > 0 ? { title: tooltip } : {}),
      data: {
        helpAnchor: anchor,
        helpControl: controlKey,
        focusKey: `help:${anchor}:${controlKey}`,
      },
    },
    ["?"],
  );
}

function buttonWithHelp(control: Node, help: Node): HTMLElement {
  return el("span", { class: "button-with-help" }, [control, help]);
}

function heading(
  i18n: I18n,
  id: string,
  titleKey: string,
  anchor: string,
  level: "h1" | "h2" = "h1",
): HTMLElement {
  return el(level, { id, class: "section-title" }, [
    i18n.t(titleKey),
    " ",
    helpLink(i18n, titleKey, anchor),
  ]);
}

function card(title: string, children: Array<Node | string | null | undefined>, className = "card"): HTMLElement {
  return el("section", { class: className }, [el("h2", { class: "card-title" }, [title]), ...children]);
}

function definitionList(rows: Array<[string, string | Node]>): HTMLDListElement {
  const dl = el("dl", { class: "kv-list" });
  for (const [label, value] of rows) {
    dl.append(el("dt", {}, [label]), el("dd", {}, [value]));
  }
  return dl;
}

function table(caption: string, headers: string[], rows: Array<Array<string | Node>>): HTMLElement {
  const tableEl = el("table", { class: "data-table" });
  tableEl.append(el("caption", {}, [caption]));
  const thead = el("thead");
  const headRow = el("tr");
  for (const header of headers) headRow.append(el("th", { scope: "col" }, [header]));
  thead.append(headRow);
  const tbody = el("tbody");
  for (const row of rows) {
    const tr = el("tr");
    for (const cell of row) tr.append(el("td", {}, [cell]));
    tbody.append(tr);
  }
  tableEl.append(thead, tbody);
  return el(
    "div",
    { class: "table-scroll", role: "region", ariaLabel: caption, tabIndex: 0 },
    [tableEl],
  );
}

function emptyMessage(i18n: I18n, key = "no-data"): HTMLElement {
  return el("p", { class: "empty" }, [i18n.t(key)]);
}

function isRecordValue(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function invalidatePlan(state: AppState, source?: "network" | "connect"): void {
  if (source && state.planSource !== source) return;
  state.plan = null;
  state.plannedToml = "";
  state.planSource = null;
  if (!source || source === "network") state.confirmGates.networkApply = false;
  if (!source || source === "connect") state.confirmGates.connectApply = false;
}

function bindTextDraft(
  input: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement,
  value: string,
  write: (next: string) => void,
): void {
  input.value = value;
  const eventName = input instanceof HTMLSelectElement ? "change" : "input";
  input.addEventListener(eventName, () => {
    write(input.value);
  });
}

async function runAction(
  ctx: ViewContext,
  action: () => Promise<void> | void,
): Promise<void> {
  const anchor = actionAnchorId();
  ctx.state.notice = "";
  ctx.state.error = "";
  beginAction(anchor);
  try {
    await action();
    endAction();
    ctx.rerender();
  } catch (error) {
    endAction();
    const message = error instanceof Error ? error.message : String(error);
    const text = message.startsWith("validation-")
      ? ctx.i18n.t(message)
      : friendlyErrorMessage(message, ctx.i18n);
    if (anchor) setActionError(anchor, text);
    else ctx.setError(text);
    ctx.rerender();
  }
}

export function renderSurface(
  route: string,
  docAnchor: string | null,
  ctx: ViewContext,
  routeParam = "",
): HTMLElement {
  switch (route) {
    case "overview":
      return renderOverview(ctx);
    case "setup":
      return renderSetupWizard(ctx);
    case "connect":
      return renderConnect(ctx);
    case "messages":
      return renderMessagesSurface(ctx);
    case "peers":
      return renderPeersDirectory(ctx);
    case "peer":
      return renderPeerDetail(ctx, routeParam);
    case "activity":
      return renderPeerActivity(ctx, "all");
    case "files":
      return renderPeerActivity(ctx, "files");
    case "transfers":
      return renderPeerActivity(ctx, "transfers");
    case "media":
      return renderPeerActivity(ctx, "media");
    case "peers-requests":
      return renderPeersRequests(ctx);
    case "workloads":
    case "sites":
    case "plugins":
      return renderWorkloadsPage(ctx, route);
    case "network":
      return renderNetwork(ctx);
    case "policy-resilience":
    case "policy":
    case "resilience":
      return renderPolicyResilience(ctx, route);
    case "diagnostics":
      return renderDiagnostics(ctx);
    case "settings":
      return renderSettings(ctx);
    case "docs":
      return renderDocs(docAnchor, ctx);
    default:
      return renderOverview(ctx);
  }
}

function surfaceAnchor(i18n: I18n, route: string, labelKey: string): HTMLAnchorElement {
  return el(
    "a",
    {
      class: "inline-link",
      href: `#/${route}`,
      ariaLabel: i18n.t(labelKey),
    },
    [i18n.t(labelKey)],
  );
}

export async function performConnectionCheck(ctx: ViewContext): Promise<void> {
  const result = await runConnectionCheck(ctx.client, ctx.state);
  ctx.state.connectionCheck = result;
  ctx.setNotice(
    ctx.i18n.t("connection-check-done", {
      actions: result.actions,
      notices: result.notices,
    }),
  );
}

function renderSetupCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const hasOutbound = (state.messages?.messages ?? []).some(
    (message) => message.direction === "outbound",
  );
  const steps: Array<{ id: string; done: boolean; titleKey: string; control: Node }> = [
    {
      id: "role",
      done: state.setup.completed,
      titleKey: "setup-step-role",
      control: surfaceAnchor(i18n, "setup", "setup-open-wizard"),
    },
    {
      id: "check",
      done: state.connectionCheck !== null,
      titleKey: "setup-step-check",
      control: (() => {
        const button = el(
          "button",
          {
            type: "button",
            id: "setup-check-button",
            ariaLabel: i18n.t("setup-run-check"),
          },
          [i18n.t("setup-run-check")],
        );
        button.addEventListener("click", () => {
          void runAction(ctx, async () => {
            await performConnectionCheck(ctx);
          });
        });
        return button;
      })(),
    },
    {
      id: "contact",
      done: state.contacts.length > 0,
      titleKey: "setup-step-contact",
      control: surfaceAnchor(i18n, "peers-requests", "setup-open-people"),
    },
    {
      id: "message",
      done: hasOutbound,
      titleKey: "setup-step-message",
      control: surfaceAnchor(i18n, "messages", "setup-open-messages"),
    },
  ];
  const completed = steps.filter((step) => step.done).length;
  const list = el("ol", { class: "setup-steps", id: "setup-steps" });
  for (const step of steps) {
    const badge = el(
      "span",
      { class: step.done ? "status-pill status-ok" : "status-pill status-pending" },
      [step.done ? i18n.t("setup-done") : i18n.t("setup-todo")],
    );
    list.append(
      el("li", { class: step.done ? "setup-step done" : "setup-step", id: `setup-${step.id}` }, [
        el("span", { class: "setup-step-title" }, [i18n.t(step.titleKey)]),
        badge,
        step.control,
      ]),
    );
  }
  const dismiss = el(
    "button",
    { type: "button", id: "setup-dismiss", ariaLabel: i18n.t("setup-dismiss") },
    [i18n.t("setup-dismiss")],
  );
  dismiss.addEventListener("click", () => {
    state.setupGuideHidden = true;
    saveSetupGuideHidden(true);
    ctx.setNotice(i18n.t("setup-dismissed"));
    ctx.rerender();
  });
  const openWizard = el(
    "a",
    {
      class: "button-link",
      href: "#/setup",
      id: "setup-open-wizard",
      ariaLabel: i18n.t("setup-open-wizard"),
    },
    [i18n.t("setup-open-wizard")],
  );
  return card(
    i18n.t("setup-title"),
    [
      el("p", { class: "intro" }, [
        i18n.t("setup-progress", { completed, total: steps.length }),
      ]),
      list,
      el("div", { class: "action-row" }, [openWizard, dismiss]),
    ],
    "card setup-card",
  );
}

function renderConnectionCheckCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const button = el(
    "button",
    {
      type: "button",
      id: "connection-check-run",
      ariaLabel: i18n.t("connection-check-run"),
      data: { helpAnchor: "overview" },
    },
    [i18n.t("connection-check-run")],
  );
  button.addEventListener("click", () => {
    void runAction(ctx, async () => {
      await performConnectionCheck(ctx);
    });
  });
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("connection-check-intro")]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(button, helpLink(i18n, "connection-check-run", "control-connection-check")),
    ]),
  ];
  const result = state.connectionCheck;
  if (result) {
    const summaryKey =
      result.actions > 0
        ? "connection-check-summary-actions"
        : result.notices > 0
          ? "connection-check-summary-notices"
          : "connection-check-summary-ok";
    const resultBox = el("div", { class: "connection-check-result", id: "connection-check-result" }, [
      el("p", { class: "connection-check-summary", role: "status" }, [
        i18n.t(summaryKey, { actions: result.actions, notices: result.notices }),
      ]),
    ]);
    const list = el("ul", { class: "check-list" });
    for (const item of result.items) {
      const detail = i18n.t(item.detailKey, item.args);
      const row = el("li", { class: `check-item check-${item.severity}`, data: { checkId: item.id } }, [
        el("span", { class: "check-marker", ariaHidden: true }, [
          item.severity === "ok" ? "✓" : item.severity === "notice" ? "•" : "!",
        ]),
        el("span", { class: "check-detail" }, [detail]),
      ]);
      if (item.route) {
        row.append(surfaceAnchor(i18n, item.route, "check-open-surface"));
      }
      list.append(row);
    }
    resultBox.append(list);
    children.push(resultBox);
  }
  return card(i18n.t("connection-check-title"), children);
}

function renderPrivacySummaryCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const explainValue = (key: string): string | null =>
    state.explain?.entries.find((entry) => entry.key === key)?.value ?? null;
  const diagnostics = state.diagnostics;
  const telemetryValue =
    diagnostics === null
      ? i18n.t("privacy-unknown")
      : diagnostics.telemetry_consent?.active === true ||
          diagnostics.service?.telemetry_enabled === true
        ? i18n.t("privacy-on")
        : i18n.t("privacy-off");
  const killSwitchValue = state.killSwitch
    ? i18n.t("privacy-on")
    : i18n.t("privacy-off");
  const routingValue = explainValue("routing.default_profile") ?? state.status?.preset ?? i18n.t("privacy-unknown");
  const dhtRaw = explainValue("network.enable_dht");
  const dhtValue =
    dhtRaw === null
      ? i18n.t("privacy-unknown")
      : dhtRaw === "true"
        ? i18n.t("privacy-on")
        : i18n.t("privacy-off");
  const dnsModeRaw = explainValue("vpn.dns_mode");
  const dnsModeText =
    dnsModeRaw === "remote"
      ? i18n.t("dashboard-vpn-dns-remote")
      : dnsModeRaw === "local-split"
        ? i18n.t("dashboard-vpn-dns-local")
        : dnsModeRaw === "disabled"
          ? i18n.t("dashboard-vpn-dns-disabled")
          : null;
  const upstreamRaw = explainValue("dns.upstream");
  const upstreamText =
    upstreamRaw !== null && upstreamRaw !== "null" && upstreamRaw.length > 0
      ? `${i18n.t("dns-upstream")}: ${upstreamRaw}`
      : null;
  const resolverValue =
    [dnsModeText, upstreamText].filter((value): value is string => value !== null).join(" · ") ||
    i18n.t("privacy-unknown");
  const inbox = diagnostics?.support_inbox;
  const supportValue = inbox
    ? i18n.t("privacy-support-value", {
        pending: inbox.pending_bundles,
        readers: inbox.authorized_readers,
      })
    : i18n.t("privacy-off");

  const row = (label: string, value: string, route: string, linkKey: string): [string, Node] => [
    label,
    el("span", {}, [value, " ", surfaceAnchor(i18n, route, linkKey)]),
  ];
  return card(
    i18n.t("privacy-summary-title"),
    [
      el("p", { class: "intro" }, [i18n.t("privacy-summary-intro")]),
      definitionList([
        row(i18n.t("privacy-telemetry"), telemetryValue, "diagnostics", "privacy-open-diagnostics"),
        row(i18n.t("privacy-kill-switch"), killSwitchValue, "network", "privacy-open-network"),
        row(i18n.t("privacy-routing"), routingValue, "connect", "privacy-open-connect"),
        row(i18n.t("privacy-dht"), dhtValue, "network", "privacy-open-network"),
        row(i18n.t("privacy-resolver"), resolverValue, "settings", "privacy-open-settings"),
        row(i18n.t("privacy-support"), supportValue, "diagnostics", "privacy-open-diagnostics"),
        row(
          i18n.t("privacy-offline-pause"),
          state.connectivityPaused ? i18n.t("privacy-on") : i18n.t("privacy-off"),
          "connect",
          "privacy-open-connect",
        ),
      ]),
    ],
    "card privacy-summary-card",
  );
}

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

function serviceKindLabel(i18n: I18n, kind: string): string {
  return i18n.t(SERVICE_KIND_KEYS[kind] ?? "service-kind-other");
}

function renderPeopleCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const localId = state.messages?.local_id.trim() ?? "";
  const ownIdentifier =
    (state.status?.local_endpoint_hex ?? "").trim().toLowerCase() || localId;
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("people-intro")]),
  ];

  const link = loadWorkflowState().selfLink || null;
  if (link) {
    const linkInput = el("input", {
      id: "contact-link-value",
      type: "text",
      ariaLabel: i18n.t("people-your-link"),
      value: link,
    });
    linkInput.readOnly = true;
    const copy = el(
      "button",
      { type: "button", id: "contact-link-copy", ariaLabel: i18n.t("contact-link-copy") },
      [i18n.t("contact-link-copy")],
    );
    copy.addEventListener("click", () => {
      void runAction(ctx, async () => {
        await navigator.clipboard.writeText(link);
        ctx.setNotice(i18n.t("contact-link-copied"));
      });
    });
    children.push(
      el("div", { class: "contact-link-block" }, [
        el("label", { class: "field-label", for: "contact-link-value" }, [
          i18n.t("people-your-link"),
        ]),
        linkInput,
        el("div", { class: "action-row" }, [copy]),
        (() => {
          try {
            const qr = renderQrSvg(link, i18n.t("contact-link-qr-alt"), 148);
            qr.id = "contact-link-qr";
            return el("div", { class: "qr-frame" }, [qr]);
          } catch {
            return el("p", { class: "explainer" }, [i18n.t("contact-link-qr-unavailable")]);
          }
        })(),
        el("p", { class: "explainer" }, [i18n.t("people-link-explainer")]),
      ]),
    );
  } else {
    children.push(el("p", { class: "explainer" }, [i18n.t("people-link-unavailable")]));
  }

  const ownSafety = el("code", {
    class: "safety-number",
    id: "own-safety-number",
    data: { safetyPeer: ownIdentifier },
  }, [i18n.t("safety-calculating")]);
  if (ownIdentifier.length > 0) {
    void (async () => {
      try {
        ownSafety.textContent = await computeIdentitySafetyNumber(ownIdentifier);
      } catch {
        ownSafety.textContent = i18n.t("safety-unavailable");
      }
    })();
  } else {
    ownSafety.textContent = i18n.t("safety-local-missing");
  }
  children.push(
    el("div", { class: "contact-safety-block", id: "own-safety-block" }, [
      el("p", { class: "safety-label" }, [i18n.t("safety-your-number-label")]),
      ownSafety,
      el("p", { class: "explainer" }, [i18n.t("safety-your-number-explainer")]),
    ]),
  );

  const linkInput = el("input", {
    id: "contact-add-input",
    type: "text",
    ariaLabel: i18n.t("contact-add-link-label"),
  });
  linkInput.setAttribute("placeholder", i18n.t("contact-add-link-placeholder"));
  if (state.formDrafts.contactAddLink.length === 0 && state.pendingContactLink.length > 0) {
    state.formDrafts.contactAddLink = state.pendingContactLink;
  }
  bindTextDraft(linkInput, state.formDrafts.contactAddLink, (value) => {
    state.formDrafts.contactAddLink = value;
  });
  const nameInput = el("input", {
    id: "contact-add-petname",
    type: "text",
    ariaLabel: i18n.t("contact-add-petname-label"),
  });
  nameInput.setAttribute("placeholder", i18n.t("contact-add-petname-placeholder"));
  if (state.formDrafts.contactAddPetname.length === 0 && state.pendingContactLink.length > 0) {
    try {
      state.formDrafts.contactAddPetname = parseContactLink(state.pendingContactLink).claimedName;
    } catch {
      // Invalid pending links are reported when the operator submits the form.
    }
  }
  bindTextDraft(nameInput, state.formDrafts.contactAddPetname, (value) => {
    state.formDrafts.contactAddPetname = value;
  });
  const addContactFromRaw = async (rawLink: string, rawName: string): Promise<void> => {
    const parsed = parseContactLink(rawLink);
    const enteredName = validateContactName(rawName, false);
    const existing = state.contacts.find(
      (contact) =>
        contact.peer === parsed.peer ||
        (parsed.endpoint.length > 0 &&
          contact.endpoint.toLowerCase() === parsed.endpoint.toLowerCase()),
    );
    if (!existing && state.contacts.length >= 4096) {
      throw new Error(i18n.t("contact-limit"));
    }
    const petname = validateContactName(
      enteredName ||
        existing?.petname ||
        parsed.claimedName ||
        shortPeerIdentifier(parsed.peer),
      true,
    );
    const response = await ctx.client.mutateContact(
      "upsert",
      existing?.peer ?? parsed.peer,
      petname,
      parsed.claimedName || existing?.claimedName || "",
      workspaceIdempotencyKey("contact-upsert"),
      parsed.endpoint || existing?.endpoint || "",
    );
    state.contacts = contactsFromRecords(response.contacts);
    state.pendingContactLink = "";
    state.formDrafts.contactAddLink = "";
    state.formDrafts.contactAddPetname = "";
    ctx.setNotice(existing ? i18n.t("contact-updated") : i18n.t("contact-added"));
  };
  const addButton = el(
    "button",
    { type: "button", id: "contact-add-button", ariaLabel: i18n.t("contact-add-button") },
    [i18n.t("contact-add-button")],
  );
  addButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      await addContactFromRaw(linkInput.value, nameInput.value);
    });
  });
  if (state.pendingContactLink.length > 0) {
    try {
      const pending = parseContactLink(state.pendingContactLink);
      const accept = el(
        "button",
        { type: "button", id: "contact-accept-button", ariaLabel: i18n.t("pairing-accept-button") },
        [i18n.t("pairing-accept-button")],
      );
      accept.addEventListener("click", () => {
        void runAction(ctx, async () => {
          await addContactFromRaw(state.pendingContactLink, pending.claimedName);
        });
      });
      const dismiss = el(
        "button",
        {
          type: "button",
          id: "contact-dismiss-button",
          class: "secondary-button",
          ariaLabel: i18n.t("pairing-dismiss"),
        },
        [i18n.t("pairing-dismiss")],
      );
      dismiss.addEventListener("click", () => {
        state.pendingContactLink = "";
        ctx.setNotice(i18n.t("pairing-dismissed"));
        ctx.rerender();
      });
      children.push(
        el("section", { class: "pairing-banner", id: "pairing-accept", ariaLive: "polite" }, [
          el("h3", {}, [i18n.t("pairing-accept-title")]),
          el("p", { class: "explainer" }, [i18n.t("pairing-accept-intro")]),
          definitionList([
            [i18n.t("pairing-claimed-name"), pending.claimedName || "—"],
            [i18n.t("pairing-peer"), shortPeerIdentifier(pending.peer)],
            [
              i18n.t("pairing-endpoint"),
              pending.endpoint.length > 0
                ? i18n.t("pairing-endpoint-present")
                : i18n.t("pairing-endpoint-missing"),
            ],
          ]),
          el("div", { class: "action-row" }, [accept, dismiss]),
        ]),
      );
    } catch {
      // Invalid pending links are reported by the deep-link handler or form submit.
    }
  }
  children.push(
    el("div", { class: "contact-add-form" }, [
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "contact-add-input" }, [
          i18n.t("contact-add-link-label"),
        ]),
        linkInput,
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "contact-add-petname" }, [
          i18n.t("contact-add-petname-label"),
        ]),
        nameInput,
      ]),
      el("div", { class: "action-row" }, [addButton]),
    ]),
  );

  if (state.contacts.length === 0) {
    children.push(el("p", { class: "empty" }, [i18n.t("contacts-empty")]));
  } else {
    const list = el("div", { class: "contact-list", id: "contact-list" });
    state.contacts.forEach((contact, index) => {
      const displayName = contactLabel(state.contacts, contact.peer);
      const badge = el(
        "span",
        {
          class: contact.verified ? "status-pill status-ok" : "status-pill status-pending",
          id: `contact-verified-${index}`,
        },
        [contact.verified ? i18n.t("contact-verified") : i18n.t("contact-unverified")],
      );
      const article = el("article", {
        class: contact.blocked ? "contact-card blocked" : "contact-card",
        ariaLabel: i18n.t("contact-card-label", { name: displayName }),
        data: { contactPeer: contact.peer },
      });
      article.append(
        el("h3", { class: "contact-name" }, [displayName, " ", badge]),
      );
      if (contact.blocked) {
        article.append(el("p", { class: "blocked-note" }, [i18n.t("contact-blocked")]));
      }
      const remoteName = contact.claimedName || contact.peer;
      article.append(
        el("p", { class: "contact-peer" }, [
          el("code", { title: remoteName }, [shortPeerIdentifier(remoteName)]),
        ]),
      );
      if (contact.claimedName.length > 0 && contact.claimedName !== displayName) {
        article.append(
          el("p", { class: "explainer" }, [
            i18n.t("contact-claimed-name", { name: contact.claimedName }),
          ]),
        );
      }
      const profile = el(
        "section",
        {
          class: "contact-profile",
          id: `contact-profile-${index}`,
          ariaLabel: i18n.t("contact-profile-label", { name: displayName }),
        },
        [
          el("h4", {}, [i18n.t("contact-profile-title")]),
          el("p", { class: "contact-profile-peer" }, [
            el("span", {}, [i18n.t("contact-profile-peer-label")]),
            " ",
            el("code", { title: contact.claimedName || contact.peer }, [
              shortPeerIdentifier(contact.claimedName || contact.peer),
            ]),
          ]),
          el("h5", {}, [i18n.t("contact-services-title")]),
        ],
      );
      if (contact.services.length === 0) {
        profile.append(
          el("p", { class: "empty", id: `contact-services-empty-${index}` }, [
            i18n.t("contact-services-empty"),
          ]),
        );
      } else {
        const serviceList = el("ul", {
          class: "contact-service-list",
          id: `contact-services-${index}`,
        });
        contact.services.forEach((service) => {
          const meta: Array<Node | string> = [
            el("span", { class: "status-pill status-ok contact-service-signed", title: service.ownerDid }, [
              i18n.t("contact-service-signed", {
                sequence: i18n.richNumber(service.sequence),
              }),
            ]),
          ];
          if (service.expiresAtMs > 0) {
            meta.push(
              el("span", { class: "contact-service-expiry" }, [
                i18n.t("contact-service-expires", { date: i18n.dateOnly(service.expiresAtMs) }),
              ]),
            );
          }
          serviceList.append(
            el(
              "li",
              {
                class: "contact-service",
                data: { serviceId: service.id, serviceKind: service.kind },
              },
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
        });
        profile.append(serviceList);
      }
      profile.append(renderContactSites(ctx, contact.peer));
      const refreshServices = el(
        "button",
        {
          type: "button",
          class: "secondary-button",
          id: `contact-refresh-services-${index}`,
          ariaLabel: i18n.t("contact-services-refresh-action", { name: displayName }),
          data: { focusKey: `contact-services:${contact.peer}` },
        },
        [i18n.t("contact-services-refresh")],
      );
      refreshServices.addEventListener("click", () => {
        void runAction(ctx, async () => {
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
              ? i18n.t("contact-services-refreshed", { name: displayName })
              : i18n.t("contact-services-none", { name: displayName }),
          );
        });
      });
      profile.append(el("div", { class: "action-row" }, [refreshServices]));
      article.append(profile);
      const contactIdentifier = contact.endpoint.trim().toLowerCase() || contact.peer;
      const safety = el("code", {
        class: "safety-number",
        id: `contact-safety-${index}`,
        data: { safetyPeer: contactIdentifier },
      }, [i18n.t("safety-calculating")]);
      void (async () => {
        try {
          safety.textContent = await computeIdentitySafetyNumber(contactIdentifier);
        } catch {
          safety.textContent = i18n.t("safety-unavailable");
        }
      })();
      article.append(
        el("p", { class: "safety-label" }, [i18n.t("safety-number-label")]),
        safety,
        el("p", { class: "explainer" }, [i18n.t("safety-number-explainer")]),
      );

      const messageButton = el(
        "button",
        {
          type: "button",
          id: `contact-message-${index}`,
          ariaLabel: i18n.t("contact-message", { name: displayName }),
          disabled: contact.blocked,
        },
        [i18n.t("contact-message-action")],
      );
      messageButton.addEventListener("click", () => {
        if (contact.blocked) return;
        selectConversation(state, contact.peer);
        ctx.setNotice(i18n.t("contact-message-ready", { name: displayName }));
        window.location.hash = "#/messages";
      });
      const verifyButton = el(
        "button",
        {
          type: "button",
          id: `contact-verify-${index}`,
          ariaLabel: contact.verified
            ? i18n.t("contact-unverify-action", { name: displayName })
            : i18n.t("contact-verify-action", { name: displayName }),
        },
        [contact.verified ? i18n.t("contact-unverify") : i18n.t("contact-verify")],
      );
      verifyButton.addEventListener("click", () => {
        const nextVerified = !contact.verified;
        void runAction(ctx, async () => {
          const response = await ctx.client.mutateContact(
            nextVerified ? "verify" : "unverify",
            contact.peer,
            "",
            "",
            workspaceIdempotencyKey("contact-verify"),
          );
          state.contacts = contactsFromRecords(response.contacts);
          ctx.setNotice(
            nextVerified
              ? i18n.t("contact-marked-verified")
              : i18n.t("contact-marked-unverified"),
          );
        });
      });
      const blockButton = el(
        "button",
        {
          type: "button",
          id: contact.blocked ? `contact-unblock-${index}` : `contact-block-${index}`,
          ariaLabel: contact.blocked
            ? i18n.t("contact-unblock-action", { name: displayName })
            : i18n.t("contact-block-action", { name: displayName }),
          data: { focusKey: `contact-toggle:${contact.peer}` },
        },
        [contact.blocked ? i18n.t("contact-unblock") : i18n.t("contact-block")],
      );
      blockButton.addEventListener("click", () => {
        const nextBlocked = !contact.blocked;
        void runAction(ctx, async () => {
          const response = await ctx.client.mutateContact(
            nextBlocked ? "block" : "unblock",
            contact.peer,
            "",
            "",
            workspaceIdempotencyKey("contact-block"),
          );
          state.contacts = contactsFromRecords(response.contacts);
          ctx.setNotice(
            nextBlocked
              ? i18n.t("contact-blocked-notice")
              : i18n.t("contact-unblocked-notice"),
          );
        });
      });
      const removeButton = el(
        "button",
        {
          type: "button",
          class: "danger-button",
          id: `contact-remove-${index}`,
          ariaLabel: i18n.t("contact-remove-action", { name: displayName }),
          data: { focusKey: `contact-remove:${contact.peer}` },
        },
        [i18n.t("contact-remove")],
      );
      removeButton.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await ctx.client.mutateContact(
            "remove",
            contact.peer,
            "",
            "",
            workspaceIdempotencyKey("contact-remove"),
          );
          state.contacts = contactsFromRecords(response.contacts);
          ctx.setNotice(i18n.t("contact-removed"));
        });
      });
      const renameInput = el("input", {
        type: "text",
        id: `contact-rename-${index}`,
        value: contact.petname,
        ariaLabel: i18n.t("contact-rename-label", { name: displayName }),
        data: { focusKey: `contact-rename:${contact.peer}` },
      });
      renameInput.setAttribute("maxlength", "64");
      const renameButton = el(
        "button",
        {
          type: "button",
          class: "secondary-button",
          id: `contact-rename-save-${index}`,
          ariaLabel: i18n.t("contact-rename-action", { name: displayName }),
        },
        [i18n.t("contact-rename")],
      );
      renameButton.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const petname = validateContactName(renameInput.value, true);
          const response = await ctx.client.mutateContact(
            "upsert",
            contact.peer,
            petname,
            contact.claimedName,
            workspaceIdempotencyKey("contact-rename"),
            contact.endpoint || "",
          );
          state.contacts = contactsFromRecords(response.contacts);
          ctx.setNotice(i18n.t("contact-renamed", { name: petname }));
        });
      });
      const openButton = el(
        "button",
        {
          type: "button",
          class: "secondary-button",
          id: `contact-open-${index}`,
          ariaLabel: i18n.t("contact-open-action", { name: displayName }),
        },
        [i18n.t("peers-open")],
      );
      openButton.addEventListener("click", () => {
        window.location.hash = `#/peer/${encodeURIComponent(contact.peer)}`;
      });
      article.append(
        el("label", { class: "field-label", for: `contact-rename-${index}` }, [
          i18n.t("contact-rename-label", { name: displayName }),
        ]),
        renameInput,
        el("div", { class: "action-row" }, [
          openButton,
          renameButton,
          messageButton,
          verifyButton,
          blockButton,
          removeButton,
        ]),
      );
      list.append(article);
    });
    children.push(list);
  }
  return card(i18n.t("people-title"), children, "card people-card");
}

function renderProfilesCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("profiles-intro")]),
  ];
  if (state.profiles.length === 0) {
    children.push(el("p", { class: "empty" }, [i18n.t("profiles-empty")]));
  } else {
    const list = el("div", { class: "profile-list", id: "profile-list" });
    state.profiles.forEach((profile, index) => {
      const article = el("article", {
        class: "profile-card",
        ariaLabel: i18n.t("profile-card-label", { name: profile.name }),
      });
      article.append(el("h3", { class: "profile-name" }, [profile.name]));
      if (profile.description.length > 0) {
        article.append(el("p", { class: "explainer" }, [profile.description]));
      }
      article.append(
        el("details", { class: "profile-patch" }, [
          el("summary", {}, [i18n.t("profile-show-patch")]),
          el("pre", {}, [profile.toml]),
        ]),
      );
      const load = el(
        "button",
        {
          type: "button",
          id: `profile-load-${index}`,
          ariaLabel: i18n.t("profile-load-action", { name: profile.name }),
        },
        [i18n.t("profile-load")],
      );
      load.addEventListener("click", () => {
        state.draftToml = profile.toml;
        state.settingsDraft = {};
        invalidatePlan(state);
        state.plan = null;
        state.plannedToml = "";
        state.planSource = null;
        ctx.setNotice(i18n.t("profile-loaded", { name: profile.name }));
        ctx.rerender();
      });
      const remove = el(
        "button",
        {
          type: "button",
          class: "danger-button",
          id: `profile-delete-${index}`,
          ariaLabel: i18n.t("profile-delete-action", { name: profile.name }),
          data: { focusKey: `profile-delete:${profile.name}` },
        },
        [i18n.t("profile-delete")],
      );
      remove.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await ctx.client.deleteProfile(
            profile.name,
            workspaceIdempotencyKey("profile-delete"),
          );
          state.profiles = profilesFromRecords(response.profiles);
          ctx.setNotice(i18n.t("profile-deleted", { name: profile.name }));
        });
      });
      article.append(el("div", { class: "action-row" }, [load, remove]));
      list.append(article);
    });
    children.push(list);
  }

  const nameInput = el("input", {
    id: "profile-name",
    type: "text",
    ariaLabel: i18n.t("profile-name-label"),
  });
  nameInput.setAttribute("placeholder", i18n.t("profile-name-placeholder"));
  bindTextDraft(nameInput, state.formDrafts.profileName, (value) => {
    state.formDrafts.profileName = value;
  });
  const descriptionInput = el("input", {
    id: "profile-description",
    type: "text",
    ariaLabel: i18n.t("profile-description-label"),
  });
  bindTextDraft(descriptionInput, state.formDrafts.profileDescription, (value) => {
    state.formDrafts.profileDescription = value;
  });
  const save = el(
    "button",
    { type: "button", id: "profile-save-button", ariaLabel: i18n.t("profile-save") },
    [i18n.t("profile-save")],
  );
  save.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const name = validateProfileName(nameInput.value);
      const description = validateProfileDescription(descriptionInput.value);
      const toml = validateProfileToml(state.draftToml);
      const existingIndex = state.profiles.findIndex((profile) => profile.name === name);
      if (existingIndex < 0 && state.profiles.length >= 32) {
        throw new Error(i18n.t("profile-limit"));
      }
      const response = await ctx.client.saveProfile(
        name,
        description,
        toml,
        workspaceIdempotencyKey("profile-save"),
      );
      state.profiles = profilesFromRecords(response.profiles);
      state.formDrafts.profileName = "";
      state.formDrafts.profileDescription = "";
      ctx.setNotice(
        response.replaced
          ? i18n.t("profile-updated", { name })
          : i18n.t("profile-saved", { name }),
      );
    });
  });
  children.push(
    el("div", { class: "profile-add-form" }, [
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "profile-name" }, [
          i18n.t("profile-name-label"),
        ]),
        nameInput,
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "profile-description" }, [
          i18n.t("profile-description-label"),
        ]),
        descriptionInput,
      ]),
      el("div", { class: "action-row" }, [save]),
    ]),
  );
  return card(i18n.t("profiles-title"), children, "card profiles-card");
}

function renderOverview(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "overview-title", "overview"));
  section.append(el("p", { class: "intro" }, [i18n.t("overview-intro")]));
  section.append(pageSection({
    id: "overview-summary",
    title: i18n.t("overview-summary-title"),
    description: i18n.t("overview-summary-desc"),
    openByDefault: true,
    children: [renderDashboard(ctx)],
  }));

  const setupChildren: Array<Node | string | null | undefined> = [];
  if (!state.onboardingDismissed && !state.setupGuideHidden) {
    setupChildren.push(renderSetupCard(ctx));
  }
  setupChildren.push(renderConnectionCheckCard(ctx));
  const refreshButton = el(
    "button",
    {
      type: "button",
      id: "refresh-status",
      ariaLabel: i18n.t("refresh"),
      data: { testid: "refresh-status" },
    },
    [i18n.t("refresh")],
  );
  const actions = el("div", { class: "action-row page-toolbar" }, [
    buttonWithHelp(refreshButton, helpLink(i18n, "refresh", "control-refresh")),
  ]);
  refreshButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      await loadState(ctx.client, ctx.state);
      if (ctx.state.error) throw new Error(ctx.state.error);
      ctx.setNotice(i18n.t("refreshed"));
    });
  });
  if (state.onboardingDismissed || state.setupGuideHidden) {
    const showSetup = el(
      "button",
      { type: "button", id: "setup-show", ariaLabel: i18n.t("setup-show") },
      [i18n.t("setup-show")],
    );
    showSetup.addEventListener("click", () => {
      state.onboardingDismissed = false;
      state.setupGuideHidden = false;
      saveSetupDismissed(false);
      saveSetupGuideHidden(false);
      ctx.setNotice(i18n.t("setup-shown"));
      ctx.rerender();
    });
    actions.append(showSetup);
  }
  actions.append(
    el(
      "a",
      {
        class: "inline-link",
        href: "#/messages",
        id: "overview-open-messages",
        ariaLabel: i18n.t("setup-open-messages"),
      },
      [i18n.t("setup-open-messages")],
    ),
  );
  setupChildren.push(actions);
  section.append(pageSection({
    id: "overview-setup-check",
    title: i18n.t("setup-title"),
    description: i18n.t("connection-check-intro"),
    children: setupChildren,
  }));

  const infoChildren: Array<Node | string | null | undefined> = [];
  const status = state.status;
  if (status) {
    const connection = derivedConnectionKind(state);
    const statusCard = card(i18n.t("overview-status-card"), [
      definitionList([
        [i18n.t("overview-role"), status.role],
        [i18n.t("overview-preset"), i18n.t(`connect-preset-${status.preset}`) === `connect-preset-${status.preset}` ? status.preset : i18n.t(`connect-preset-${status.preset}`)],
        [i18n.t("overview-connection"), i18n.t(`connection-${connection}`)],
        [
          i18n.t("overview-peers"),
          i18n.t("active-peers", { count: status.active_peers }),
        ],
      ]),
    ]);
    const technical = el("details", { class: "advanced-disclosure", id: "overview-technical-details" }, [
      el("summary", { id: "overview-technical-summary" }, [i18n.t("overview-technical-details")]),
      definitionList([
        [i18n.t("overview-generation"), i18n.richNumber(status.generation)],
        [i18n.t("overview-envelope"), status.envelope],
        [i18n.t("overview-queue"), i18n.richNumber(status.queue_depth)],
        [i18n.t("overview-airtime"), i18n.percent(status.airtime_utilization_permille)],
        [
          i18n.t("overview-suite"),
          `${i18n.richNumber(status.suite_id)} · ${status.suite_state}`,
        ],
        [
          i18n.t("overview-contact-window"),
          status.contact_window_active
            ? i18n.t("contact-window-active")
            : i18n.t("contact-window-closed"),
        ],
      ]),
      el("p", { class: "provenance-note" }, [
        i18n.t("overview-duty-cycle", {
          state: status.duty_cycle_compliant
            ? i18n.t("compliant")
            : i18n.t("non-compliant"),
        }),
      ]),
    ]);
    if (status.policy_provenance.length > 0) {
      const list = el("ul", { class: "provenance-list" });
      for (const entry of status.policy_provenance) {
        list.append(
          el("li", {}, [
            `${entry.key} = ${entry.value} `,
            el("span", { class: "chain" }, [entry.layers.join(" → ")]),
          ]),
        );
      }
      technical.append(el("h3", {}, [i18n.t("policy-provenance")]), list);
    }
    statusCard.append(technical);
    infoChildren.push(statusCard);
  } else {
    infoChildren.push(emptyMessage(i18n, "loading"));
  }
  const paths = latestPaths(state);
  infoChildren.push(card(i18n.t("overview-paths"), [
    paths.length === 0
      ? emptyMessage(i18n, "overview-no-paths")
      : table(
          i18n.t("overview-paths-caption"),
          [
            i18n.t("overview-peer"),
            i18n.t("overview-path"),
            i18n.t("overview-kind"),
            i18n.t("overview-rtt"),
          ],
          paths.map((path) => [
            path.peerId,
            path.pathId,
            path.kind,
            i18n.rtt(path.rttMs),
          ]),
        ),
  ]));
  infoChildren.push(renderPrivacySummaryCard(ctx));
  section.append(pageSection({
    id: "overview-details-privacy",
    title: i18n.t("privacy-summary-title"),
    description: i18n.t("privacy-summary-intro"),
    children: infoChildren,
  }));
  return section;
}

function renderPendingShareCard(ctx: ViewContext): HTMLElement | null {
  const { i18n, state, client } = ctx;
  if (state.pendingShareId.length === 0) return null;
  const label = el("code", { class: "share-link-value", id: "pending-share-id" }, [
    `p2p://share/${state.pendingShareId}`,
  ]);
  const preview = el(
    "button",
    {
      type: "button",
      id: "pending-share-preview",
      ariaLabel: i18n.t("share-preview"),
    },
    [i18n.t("share-preview")],
  );
  preview.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const opened = await client.workflowCall<{
        ok?: boolean;
        share?: { label?: string; name?: string; size?: number; digest?: string; publisher?: string };
        error?: { code?: string; message?: string };
      }>("links.open", { link: `p2p://share/${state.pendingShareId}` });
      const result = opened.result;
      if (result.ok !== true) {
        throw new Error(
          `[${result.error?.code ?? "unavailable"}] ${result.error?.message ?? i18n.t("share-preview-unavailable")}`,
        );
      }
      const share = result.share ?? {};
      ctx.setNotice(
        i18n.t("share-preview-notice", {
          id: share.label ?? share.name ?? state.pendingShareId,
          size: i18n.richNumber(share.size ?? 0),
          digest: (share.digest ?? "").slice(0, 12),
        }),
      );
    });
  });
  return card(
    i18n.t("share-links-title"),
    [
      el("p", { class: "explainer" }, [i18n.t("deep-link-share-loaded", { id: state.pendingShareId })]),
      label,
      el("div", { class: "action-row" }, [preview]),
    ],
    "card pending-share-card",
  );
}

function renderMessagesSurface(ctx: ViewContext): HTMLElement {
  const { i18n } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "messages-title", "messages"));
  section.append(el("p", { class: "intro" }, [i18n.t("messages-description")]));
  const pending = renderPendingShareCard(ctx);
  if (pending) {
    section.append(
      pageSection({
        id: "messages-pending-share",
        title: i18n.t("share-links-title"),
        description: i18n.t("section-sharing-desc"),
        openByDefault: true,
        children: [pending],
      }),
    );
  }
  section.append(renderChat(ctx));
  return section;
}

function renderConnectivityPauseCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const paused = state.connectivityPaused;
  const status = paused
    ? i18n.t("pause-status-paused", { reason: state.connectivityReason })
    : i18n.t("pause-status-online");
  const reasonInput = el("input", {
    id: "pause-reason",
    type: "text",
    ariaLabel: i18n.t("pause-reason-label"),
  });
  reasonInput.setAttribute("placeholder", i18n.t("pause-reason-placeholder"));
  if (paused) {
    reasonInput.value = state.connectivityReason;
  } else {
    bindTextDraft(reasonInput, state.formDrafts.pauseReason, (value) => {
      state.formDrafts.pauseReason = value;
    });
  }
  const button = el(
    "button",
    {
      type: "button",
      id: paused ? "pause-resume-button" : "pause-button",
      ariaLabel: paused ? i18n.t("pause-resume-action") : i18n.t("pause-action"),
      data: { focusKey: "pause-toggle" },
    },
    [paused ? i18n.t("pause-resume-action") : i18n.t("pause-action")],
  );
  button.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (paused) {
        const response = await client.setConnectivityPaused(
          false,
          "",
          workspaceIdempotencyKey("pause-resume"),
        );
        state.connectivityPaused = response.paused;
        if (!response.paused) state.connectivityReason = "";
        ctx.setNotice(i18n.t("pause-notice-resumed"));
        return;
      }
      const reason = reasonInput.value.trim();
      if (reason.length === 0) {
        throw new Error(i18n.t("pause-reason-required"));
      }
      if (reason.length > 160) {
        throw new Error(i18n.t("pause-reason-required"));
      }
      const response = await client.setConnectivityPaused(
        true,
        reason,
        workspaceIdempotencyKey("pause"),
      );
      state.connectivityPaused = response.paused;
      state.connectivityReason = response.paused ? reason : "";
      if (response.paused) state.formDrafts.pauseReason = "";
      ctx.setNotice(i18n.t("pause-notice-paused"));
    });
  });
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("pause-intro")]),
    el("p", { class: "explainer", id: "pause-status" }, [status]),
  ];
  if (!paused) {
    children.push(
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "pause-reason" }, [
          i18n.t("pause-reason-label"),
        ]),
        reasonInput,
      ]),
    );
  }
  children.push(el("div", { class: "action-row" }, [button]));
  return card(i18n.t("pause-title"), children, "card pause-card");
}

function renderConnect(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "connect-title", "connect"));
  section.append(el("p", { class: "intro" }, [i18n.t("connect-description")]));
  section.append(networkTabs(i18n, "connect"));

  const selectId = "connect-preset";
  const select = el("select", {
    id: selectId,
    name: "preset",
    ariaLabel: i18n.t("connect-preset-label"),
    ariaRequired: true,
    data: { helpAnchor: "connect" },
  });
  for (const preset of PRESETS) {
    const option = el("option", { value: preset }, [i18n.t(`connect-preset-${preset}`)]);
    if (preset === state.selectedPreset) option.selected = true;
    select.append(option);
  }
  const explainer = el("p", { class: "explainer", id: "preset-explainer", ariaLive: "polite" }, [
    i18n.t(`connect-protection-${state.selectedPreset}`),
  ]);
  const applyPreset = (preset: string): void => {
    state.selectedPreset = preset;
    ctx.rerender();
    void runAction(ctx, async () => {
      await applyDesiredConfig(ctx, presetCapabilityToml(preset), "preset");
      state.selectedPreset = preset;
      ctx.setNotice(
        i18n.t("connect-preset-applied", {
          preset: i18n.t(`connect-preset-${preset}`),
        }),
      );
    });
  };
  select.addEventListener("change", () => {
    applyPreset(select.value);
  });
  const presetSelectRow = pageRow(
    el("span", {}, [
      i18n.t("connect-preset-label"),
      " ",
      helpLink(i18n, "connect-preset-label", "control-connect-preset"),
    ]),
    i18n.t("connect-description"),
    select,
  );

  const list = el("ul", { class: "preset-list" });
  for (const preset of PRESETS) {
    const button = el(
      "button",
      {
        type: "button",
        class: preset === state.selectedPreset ? "preset-button selected" : "preset-button",
        ariaLabel: i18n.t("connect-select-preset", {
          preset: i18n.t(`connect-preset-${preset}`),
        }),
        data: { preset, helpAnchor: "connect", focusKey: `preset:${preset}` },
      },
      [i18n.t(`connect-preset-${preset}`)],
    );
    button.addEventListener("click", () => {
      applyPreset(preset);
    });
    list.append(
      el("li", {}, [
        el("span", { class: "preset-actions" }, [
          button,
          helpLink(i18n, `connect-preset-${preset}`, "control-connect-preset"),
        ]),
        el("span", { class: "preset-explainer" }, [i18n.t(`connect-protection-${preset}`)]),
      ]),
    );
  }
  const connection = derivedConnectionKind(state);
  section.append(pageSection({
    id: "connect-intent",
    title: i18n.t("connect-intent-title"),
    description: i18n.t("connect-intent-desc"),
    children: [
      card(i18n.t("connect-intent-title"), [
        definitionList([
          [i18n.t("overview-preset"), state.status ? i18n.t(`connect-preset-${state.status.preset}`) : "—"],
          [i18n.t("overview-connection"), i18n.t(`connection-${connection}`)],
          [
            i18n.t("overview-peers"),
            i18n.t("active-peers", { count: state.status?.active_peers ?? 0 }),
          ],
          [
            i18n.t("connection-why-title"),
            `${i18n.t(`connection-${connection}-help`)} ${i18n.t(`connection-reason-${connection}`)}`,
          ],
        ]),
      ]),
    ],
  }));
  section.append(pageSection({
    id: "connect-presets",
    title: i18n.t("connect-presets-card"),
    description: i18n.t("connect-description"),
    children: [
      presetSelectRow,
      explainer,
      card(i18n.t("connect-presets-card"), [list]),
      el("p", { class: "explainer" }, [
        el("a", { class: "inline-link", href: "#/messages", ariaLabel: i18n.t("setup-open-messages") }, [
          i18n.t("setup-open-messages"),
        ]),
      ]),
    ],
  }));
  section.append(pageSection({
    id: "connect-routing-capabilities",
    title: i18n.t("connect-routing-card"),
    description: i18n.t("connect-routing-desc"),
    collapsed: true,
    children: [
      (() => {
        const routing = routingCapabilitiesForPreset(
          state.selectedPreset,
          state.selectedPreset === "anonymous",
        );
        return card(i18n.t("connect-routing-card"), [
          definitionList([
            [i18n.t("relay-profile-label"), routing.defaultProfile],
            [i18n.t("connect-routing-card"), routing.allowedProfiles.join(", ")],
            [i18n.t("relay-allow-label"), routing.allowRelay ? i18n.t("yes") : i18n.t("no")],
            [i18n.t("relay-garlic-label"), routing.allowGarlic ? i18n.t("yes") : i18n.t("no")],
          ]),
          el("p", {}, [
            el("a", { class: "inline-link", href: "#/network" }, [i18n.t("connect-routing-link")]),
          ]),
        ]);
      })(),
    ],
  }));
  section.append(pageSection({
    id: "connect-pause",
    title: i18n.t("pause-title"),
    description: i18n.t("pause-intro"),
    children: [renderConnectivityPauseCard(ctx)],
  }));
  return section;
}

function provenanceLabel(i18n: I18n, entry: DelegationRequest["provenance"][number]): string {
  return i18n.t(`provenance-${entry.role}`, { signer: entry.signer });
}

function renderDelegation(i18n: I18n, request: DelegationRequest, ctx: ViewContext): HTMLElement {
  const cardEl = el("article", {
    class: "delegation-card",
    ariaLabel: i18n.t("delegation-card-label", { requester: request.requester }),
    data: { delegationId: request.id },
  });
  const effect = i18n.t(`delegation-effect-${request.effect.action}`, {
    resource: request.effect.resource,
    expires: i18n.dateTime(request.effect.expiresAtMs),
  });
  const expiresRelative = i18n.relativeTime(request.effect.expiresAtMs, Date.now());
  cardEl.append(
    el("h3", {}, [
      i18n.t("granted-by", {
        name: request.requester,
        gender: request.gender,
      }),
    ]),
    el("p", { class: "effect-preview" }, [
      el("strong", {}, [i18n.t("delegation-effect-preview")]),
      ": ",
      effect,
    ]),
    el("p", { class: "expires" }, [
      i18n.t("expires-relative", { relative: expiresRelative }),
    ]),
    el("h4", {}, [i18n.t("delegation-provenance")]),
  );
  const chain = el("ol", { class: "provenance-chain" });
  for (const step of request.provenance) {
    chain.append(el("li", {}, [provenanceLabel(i18n, step)]));
  }
  cardEl.append(chain);

  const scopes = el("ul", { class: "scope-list" });
  for (const scope of request.scopes) {
    scopes.append(el("li", {}, [scope]));
  }
  cardEl.append(el("h4", {}, [i18n.t("delegation-scopes")]), scopes);
  cardEl.append(el("p", { class: "no-raw" }, [i18n.t("delegation-no-raw")]));

  const details = el("details", { class: "developer-disclosure" }, [
    el("summary", {}, [i18n.t("request-developer-disclosure")]),
    definitionList([
      [i18n.t("request-encoding"), request.disclosure.encoding],
      [i18n.t("request-cid"), request.disclosure.cid],
      [i18n.t("request-byte-range"), request.disclosure.byteRange],
    ]),
  ]);
  cardEl.append(details);

  const revokeButton = el(
    "button",
    {
      type: "button",
      class: "danger-button",
      ariaLabel: `${i18n.t("delegation-revoke")} — ${request.requester}`,
      data: { action: "revoke", revokeFor: request.id, focusKey: `revoke:${request.id}` },
    },
    [i18n.t("delegation-revoke")],
  );
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await ctx.client.revokeDelegation(
        request.id,
        `ui-revoke-${request.id}-${Date.now()}`,
      );
      if (!response.revoked) throw new Error(i18n.t("delegation-revoke-failed"));
      revokeDelegation(ctx.state, request.id);
      ctx.setNotice(i18n.t("delegation-revoked-status"));
    });
  });
  cardEl.append(
    el("div", { class: "action-row" }, [
      buttonWithHelp(revokeButton, helpLink(i18n, "delegation-revoke", "control-delegation-revoke")),
    ]),
  );
  return cardEl;
}

function renderWorkspaceExtrasCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("workspace-extras-intro")]),
  ];

  const shareKind = el("select", {
    id: "share-kind",
    ariaLabel: i18n.t("share-kind-label"),
  });
  shareKind.append(
    el("option", { value: "file" }, [i18n.t("share-kind-file")]),
    el("option", { value: "site" }, [i18n.t("share-kind-site")]),
  );
  bindTextDraft(shareKind, state.formDrafts.shareKind || "file", (value) => {
    state.formDrafts.shareKind = value;
  });
  const shareTarget = el("input", {
    id: "share-target",
    type: "text",
    ariaLabel: i18n.t("share-target-label"),
  });
  bindTextDraft(shareTarget, state.formDrafts.shareTarget, (value) => {
    state.formDrafts.shareTarget = value;
  });
  const shareLabel = el("input", {
    id: "share-label",
    type: "text",
    ariaLabel: i18n.t("share-label-label"),
  });
  bindTextDraft(shareLabel, state.formDrafts.shareLabel, (value) => {
    state.formDrafts.shareLabel = value;
  });
  const shareCreate = el(
    "button",
    { type: "button", id: "share-create-button", ariaLabel: i18n.t("share-create") },
    [i18n.t("share-create")],
  );
  shareCreate.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await client.mutateWorkspaceExtras({
        action: "share_create",
        kind: shareKind.value,
        target: shareTarget.value.trim(),
        label: shareLabel.value.trim(),
        idempotency_key: workspaceIdempotencyKey("share-create"),
      });
      state.shareLinks = response.share_links;
      state.formDrafts.shareTarget = "";
      state.formDrafts.shareLabel = "";
      ctx.setNotice(i18n.t("share-created"));
    });
  });
  const shareChildren: Array<Node | string | null | undefined> = [
    el("h3", {}, [i18n.t("share-links-title")]),
    el("p", { class: "explainer" }, [i18n.t("share-link-explainer")]),
  ];
  if (state.shareLinks.length === 0) {
    shareChildren.push(el("p", { class: "empty" }, [i18n.t("share-empty")]));
  } else {
    const list = el("div", { class: "share-link-list", id: "share-link-list" });
    state.shareLinks.forEach((link, index) => {
      const value = `p2p://share/${link.id}`;
      const copy = el(
        "button",
        { type: "button", id: `share-copy-${index}`, ariaLabel: i18n.t("share-copy") },
        [i18n.t("share-copy")],
      );
      copy.addEventListener("click", () => {
        void runAction(ctx, async () => {
          await navigator.clipboard.writeText(value);
          ctx.setNotice(i18n.t("share-copied"));
        });
      });
      const preview = el(
        "button",
        { type: "button", id: `share-preview-${index}`, ariaLabel: i18n.t("share-preview") },
        [i18n.t("share-preview")],
      );
      preview.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await client.readShareLink(link.id);
          ctx.setNotice(
            i18n.t("share-preview-notice", {
              id: response.id,
              size: i18n.richNumber(response.size_bytes),
              digest: response.digest_hex.slice(0, 12),
            }),
          );
        });
      });
      const remove = el(
        "button",
        {
          type: "button",
          class: "danger-button",
          id: `share-delete-${index}`,
          ariaLabel: `${i18n.t("share-delete")} ${link.id}`,
          data: { focusKey: `share-delete:${link.id}` },
        },
        [i18n.t("share-delete")],
      );
      remove.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await client.mutateWorkspaceExtras({
            action: "share_delete",
            id: link.id,
            idempotency_key: workspaceIdempotencyKey("share-delete"),
          });
          state.shareLinks = response.share_links;
          ctx.setNotice(i18n.t("share-deleted"));
        });
      });
      list.append(
        el("article", { class: "share-link-card", data: { shareId: link.id } }, [
          el("p", {}, [
            el("strong", {}, [link.label || link.target]),
            ` · ${link.kind}`,
          ]),
          el("p", { class: "explainer" }, [link.target]),
          el("code", { class: "share-link-value" }, [value]),
          el("div", { class: "action-row" }, [copy, preview, remove]),
        ]),
      );
    });
    shareChildren.push(list);
  }
  shareChildren.push(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "share-kind" }, [i18n.t("share-kind-label")]),
      shareKind,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "share-target" }, [i18n.t("share-target-label")]),
      shareTarget,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "share-label" }, [i18n.t("share-label-label")]),
      shareLabel,
    ]),
    el("div", { class: "action-row" }, [shareCreate]),
  );
  children.push(el("section", { class: "workspace-share-section" }, shareChildren));

  const syncName = el("input", {
    id: "sync-name",
    type: "text",
    ariaLabel: i18n.t("sync-name-label"),
  });
  bindTextDraft(syncName, state.formDrafts.syncName, (value) => {
    state.formDrafts.syncName = value;
  });
  const syncPath = el("input", {
    id: "sync-path",
    type: "text",
    ariaLabel: i18n.t("sync-path-label"),
  });
  bindTextDraft(syncPath, state.formDrafts.syncPath, (value) => {
    state.formDrafts.syncPath = value;
  });
  const syncPolicy = el("select", {
    id: "sync-policy",
    ariaLabel: i18n.t("sync-policy-label"),
  });
  syncPolicy.append(
    el("option", { value: "prompt" }, [i18n.t("sync-policy-prompt")]),
    el("option", { value: "prefer-local" }, [i18n.t("sync-policy-prefer-local")]),
    el("option", { value: "prefer-remote" }, [i18n.t("sync-policy-prefer-remote")]),
  );
  bindTextDraft(syncPolicy, state.formDrafts.syncPolicy || "prompt", (value) => {
    state.formDrafts.syncPolicy = value;
  });
  const syncAdd = el(
    "button",
    { type: "button", id: "sync-add-button", ariaLabel: i18n.t("sync-add") },
    [i18n.t("sync-add")],
  );
  syncAdd.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await client.mutateWorkspaceExtras({
        action: "sync_add",
        name: syncName.value.trim(),
        target: syncPath.value.trim(),
        conflict_policy: syncPolicy.value,
        idempotency_key: workspaceIdempotencyKey("sync-add"),
      });
      state.syncFolders = response.sync_folders;
      state.syncConflicts = response.sync_conflicts;
      state.formDrafts.syncName = "";
      state.formDrafts.syncPath = "";
      ctx.setNotice(i18n.t("sync-created"));
    });
  });
  const syncChildren: Array<Node | string | null | undefined> = [
    el("h3", {}, [i18n.t("sync-folders-title")]),
  ];
  if (state.syncFolders.length === 0) {
    syncChildren.push(el("p", { class: "empty" }, [i18n.t("sync-empty")]));
  } else {
    const list = el("div", { class: "sync-folder-list", id: "sync-folder-list" });
    state.syncFolders.forEach((folder, index) => {
      const invite = `p2p://sync?folder=${folder.id}&invite=${folder.invite_code}`;
      const copy = el(
        "button",
        { type: "button", id: `sync-copy-invite-${index}`, ariaLabel: i18n.t("sync-invite-copy") },
        [i18n.t("sync-invite-copy")],
      );
      copy.addEventListener("click", () => {
        void runAction(ctx, async () => {
          await navigator.clipboard.writeText(invite);
          ctx.setNotice(i18n.t("sync-invite-copied"));
        });
      });
      const rotate = el(
        "button",
        { type: "button", id: `sync-rotate-${index}`, ariaLabel: i18n.t("sync-rotate") },
        [i18n.t("sync-rotate")],
      );
      rotate.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await client.mutateWorkspaceExtras({
            action: "sync_rotate_invite",
            id: folder.id,
            idempotency_key: workspaceIdempotencyKey("sync-rotate"),
          });
          state.syncFolders = response.sync_folders;
          ctx.setNotice(i18n.t("sync-invite-rotated"));
        });
      });
      const remove = el(
        "button",
        {
          type: "button",
          class: "danger-button",
          id: `sync-delete-${index}`,
          ariaLabel: `${i18n.t("sync-delete")} ${folder.name}`,
          data: { focusKey: `sync-delete:${folder.id}` },
        },
        [i18n.t("sync-delete")],
      );
      remove.addEventListener("click", () => {
        void runAction(ctx, async () => {
          const response = await client.mutateWorkspaceExtras({
            action: "sync_delete",
            id: folder.id,
            idempotency_key: workspaceIdempotencyKey("sync-delete"),
          });
          state.syncFolders = response.sync_folders;
          state.syncConflicts = response.sync_conflicts;
          ctx.setNotice(i18n.t("sync-deleted"));
        });
      });
      list.append(
        el("article", { class: "sync-folder-card", data: { syncFolderId: folder.id } }, [
          el("p", {}, [el("strong", {}, [folder.name]), ` · ${folder.conflict_policy}`]),
          el("p", { class: "explainer" }, [folder.local_path]),
          el("code", { class: "sync-invite-value" }, [invite]),
          el("div", { class: "action-row" }, [copy, rotate, remove]),
        ]),
      );
    });
    syncChildren.push(list);
  }
  syncChildren.push(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "sync-name" }, [i18n.t("sync-name-label")]),
      syncName,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "sync-path" }, [i18n.t("sync-path-label")]),
      syncPath,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "sync-policy" }, [i18n.t("sync-policy-label")]),
      syncPolicy,
    ]),
    el("div", { class: "action-row" }, [syncAdd]),
  );
  children.push(el("section", { class: "workspace-sync-section" }, syncChildren));

  const conflictChildren: Array<Node | string | null | undefined> = [
    el("h3", {}, [i18n.t("sync-conflicts-title")]),
  ];
  if (state.syncConflicts.length === 0) {
    conflictChildren.push(el("p", { class: "empty" }, [i18n.t("sync-conflicts-empty")]));
  } else {
    const list = el("div", { class: "sync-conflict-list", id: "sync-conflict-list" });
    state.syncConflicts.forEach((conflict, index) => {
      const item = el("article", { class: "sync-conflict-card" }, [
        el("p", {}, [
          el("strong", {}, [conflict.path]),
          ` · ${conflict.resolved ? i18n.t("sync-resolved") : i18n.t("sync-unresolved")}`,
        ]),
        el("p", { class: "explainer" }, [conflict.detail]),
      ]);
      if (!conflict.resolved) {
        const resolve = el(
          "button",
          { type: "button", id: `sync-resolve-${index}`, ariaLabel: i18n.t("sync-resolve") },
          [i18n.t("sync-resolve")],
        );
        resolve.addEventListener("click", () => {
          void runAction(ctx, async () => {
            const response = await client.mutateWorkspaceExtras({
              action: "sync_conflict_resolve",
              id: conflict.id,
              resolution: i18n.t("sync-resolution-local"),
              idempotency_key: workspaceIdempotencyKey("sync-resolve"),
            });
            state.syncConflicts = response.sync_conflicts;
            ctx.setNotice(i18n.t("sync-conflict-resolved"));
          });
        });
        item.append(el("div", { class: "action-row" }, [resolve]));
      }
      list.append(item);
    });
    conflictChildren.push(list);
  }
  children.push(el("section", { class: "workspace-conflicts-section" }, conflictChildren));

  return card(i18n.t("workspace-extras-card"), children, "card workspace-extras-card");
}

export interface PeerDirectoryEntry {
  peer: string;
  label: string;
  saved: boolean;
  blocked: boolean;
  connected: boolean;
}

export function collectPeerDirectory(ctx: ViewContext): PeerDirectoryEntry[] {
  const { state } = ctx;
  const contacts = state.contacts;
  const findContact = (raw: string): Contact | undefined => {
    const lower = raw.trim().toLowerCase();
    if (lower.length === 0) return undefined;
    return (
      contacts.find((entry) => entry.endpoint.toLowerCase() === lower) ??
      contacts.find((entry) => entry.peer.toLowerCase() === lower) ??
      contacts.find((entry) => entry.claimedName.toLowerCase() === lower) ??
      contacts.find((entry) => entry.petname.toLowerCase() === lower)
    );
  };
  const canonical = (raw: string): string => {
    const trimmed = raw.trim();
    const contact = findContact(trimmed);
    return contact ? contact.endpoint || contact.peer : trimmed;
  };
  const connected = new Set(
    latestPaths(state)
      .map((path) => canonical(path.peerId).toLowerCase())
      .filter((peer) => peer.length > 0),
  );
  const peers = new Map<string, PeerDirectoryEntry>();
  const addPeer = (raw: string): void => {
    const key = canonical(raw);
    if (key.length === 0) return;
    const contact = findContact(key) ?? findContact(raw);
    const existing = peers.get(key);
    if (existing) {
      if (contact) {
        existing.saved = true;
        existing.label = contactLabel(contacts, contact.peer);
        existing.blocked = contact.blocked;
      }
      return;
    }
    peers.set(key, {
      peer: key,
      label: contact ? contactLabel(contacts, contact.peer) : shortPeerIdentifier(key),
      saved: contact !== undefined,
      blocked: contact?.blocked ?? false,
      connected: connected.has(key.toLowerCase()),
    });
  };
  for (const contact of contacts) addPeer(contact.peer);
  for (const message of state.messages?.messages ?? []) {
    const peer = message.direction === "outbound" ? message.destination : message.source;
    if (peer) addPeer(peer);
  }
  for (const attachment of state.attachments) {
    if (attachment.peer) addPeer(attachment.peer);
  }
  for (const path of latestPaths(state)) {
    if (path.peerId) addPeer(path.peerId);
  }
  return Array.from(peers.values()).sort((left, right) => {
    if (left.blocked !== right.blocked) return left.blocked ? 1 : -1;
    if (left.connected !== right.connected) return left.connected ? -1 : 1;
    return left.label.localeCompare(right.label);
  });
}

function peerStateLabel(ctx: ViewContext, peer: PeerDirectoryEntry): string {
  if (peer.blocked) return ctx.i18n.t("peers-state-blocked");
  if (peer.connected) return ctx.i18n.t("peers-state-connected");
  return ctx.i18n.t(peer.saved ? "peers-state-saved" : "peers-state-known");
}

function openPeerConversation(ctx: ViewContext, peer: string): void {
  ctx.state.selectedConversation = peer;
  ctx.state.messageDraftDestination = peer;
  if (window.location.hash === "#/messages") ctx.rerender();
  else window.location.hash = "#/messages";
}

let activePeerMenu: HTMLElement | null = null;

export function closePeerContextMenu(): void {
  activePeerMenu?.remove();
  activePeerMenu = null;
}

function openPeerContextMenu(
  ctx: ViewContext,
  peer: PeerDirectoryEntry,
  x: number,
  y: number,
): void {
  closePeerContextMenu();
  const { i18n } = ctx;
  const menu = el("div", { class: "context-menu", role: "menu", ariaLabel: peer.label });
  const entries: Array<{ label: string; run: () => void }> = [
    {
      label: i18n.t("peers-open"),
      run: () => {
        window.location.hash = `#/peer/${encodeURIComponent(peer.peer)}`;
      },
    },
    { label: i18n.t("peers-message"), run: () => openPeerConversation(ctx, peer.peer) },
    {
      label: i18n.t("peers-transfer"),
      run: () => {
        window.location.hash = `#/peer/${encodeURIComponent(peer.peer)}`;
      },
    },
  ];
  for (const entry of entries) {
    const button = el("button", { type: "button", role: "menuitem", class: "context-menu-item" }, [entry.label]);
    button.addEventListener("click", () => {
      closePeerContextMenu();
      entry.run();
    });
    menu.append(button);
  }
  const dismiss = (event: Event) => {
    if (event instanceof KeyboardEvent && event.key !== "Escape") return;
    if (event.type === "pointerdown" && event.target instanceof Node && menu.contains(event.target)) return;
    closePeerContextMenu();
    document.removeEventListener("pointerdown", dismiss);
    document.removeEventListener("keydown", dismiss);
  };
  document.addEventListener("pointerdown", dismiss);
  document.addEventListener("keydown", dismiss);
  menu.style.position = "fixed";
  menu.style.left = `${Math.min(x, window.innerWidth - 200)}px`;
  menu.style.top = `${Math.min(y, window.innerHeight - 140)}px`;
  menu.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const buttons = Array.from(menu.querySelectorAll<HTMLButtonElement>("button"));
    const active = document.activeElement;
    const index = active instanceof HTMLButtonElement ? buttons.indexOf(active) : -1;
    const next = event.key === "ArrowDown" ? index + 1 : index - 1;
    buttons[(next + buttons.length) % buttons.length]?.focus();
  });
  document.body.append(menu);
  activePeerMenu = menu;
  menu.querySelector<HTMLButtonElement>("button")?.focus();
}

function peerTabs(i18n: I18n, active: "peers" | "peers-requests" | "activity"): HTMLElement {
  return surfaceTabs(
    i18n,
    "nav-peers",
    [
      { route: "peers", labelKey: "peers-tab-all" },
      { route: "peers-requests", labelKey: "peers-tab-requests" },
      { route: "activity", labelKey: "peers-tab-activity" },
    ],
    active,
  );
}

function renderPeersDirectory(ctx: ViewContext): HTMLElement {
  const { i18n } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "peers-all-title", "delegation"));
  section.append(el("p", { class: "intro" }, [i18n.t("peers-all-intro")]));
  section.append(peerTabs(i18n, "peers"));
  const peers = collectPeerDirectory(ctx);
  if (peers.length === 0) {
    section.append(el("p", { class: "empty" }, [i18n.t("peers-empty")]));
    return section;
  }
  const rows: Array<Array<string | Node>> = peers.map((peer) => {
    const name = el("div", { class: "peer-identity" }, [
      el("strong", {}, [peer.label]),
      el("code", { class: "peer-id" }, [shortPeerIdentifier(peer.peer)]),
    ]);
    const status = el("span", {
      class: `status-pill ${peer.blocked ? "status-failed" : peer.connected ? "status-ok" : "status-pending"}`,
    }, [peerStateLabel(ctx, peer)]);
    const open = el("button", {
      type: "button",
      class: "secondary-button peer-action",
      ariaLabel: `${i18n.t("peers-open")} ${peer.label}`,
    }, [i18n.t("peers-open")]);
    open.addEventListener("click", () => {
      window.location.hash = `#/peer/${encodeURIComponent(peer.peer)}`;
    });
    const message = el("button", {
      type: "button",
      class: "peer-action",
      ariaLabel: `${i18n.t("peers-message")} ${peer.label}`,
    }, [i18n.t("peers-message")]);
    message.addEventListener("click", () => openPeerConversation(ctx, peer.peer));
    const actions = el("div", { class: "inline-actions peer-row-actions" }, [open, message]);
    return [name, status, actions];
  });
  const peerTable = table(
    i18n.t("peers-all-title"),
    [i18n.t("peers-column-peer"), i18n.t("peers-column-state"), i18n.t("peers-column-actions")],
    rows,
  );
  const bodyRows = Array.from(peerTable.querySelectorAll<HTMLTableRowElement>("tbody tr"));
  bodyRows.forEach((row, index) => {
    const peer = peers[index];
    if (!peer) return;
    row.dataset["peer"] = peer.peer;
    row.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      openPeerContextMenu(ctx, peer, event.clientX, event.clientY);
    });
  });
  section.append(peerTable);
  return section;
}

function renderPeerActivity(
  ctx: ViewContext,
  filter: "all" | "transfers" | "media" | "files",
  peer = "",
): HTMLElement {
  const { i18n } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "activity-title", "workloads"));
  section.append(el("p", { class: "intro" }, [i18n.t("activity-intro")]));
  if (peer) {
    section.append(el("p", { class: "explainer" }, [
      i18n.t("activity-peer-context", { peer: contactLabel(ctx.state.contacts, peer) }),
    ]));
  }
  section.append(
    surfaceTabs(
      i18n,
      "activity-filter-label",
      [
        { route: "activity", labelKey: "activity-filter-all" },
        { route: "transfers", labelKey: "activity-filter-transfers" },
        { route: "media", labelKey: "activity-filter-media" },
        { route: "files", labelKey: "activity-filter-files" },
      ],
      filter === "all" ? "activity" : filter,
    ),
  );
  if (filter === "all" || filter === "transfers") {
    section.append(pageSection({
      id: "activity-transfers",
      title: i18n.t("transfers-title"),
      description: i18n.t("section-workloads-desc"),
      openByDefault: true,
      children: transferActivityChildren(ctx, peer),
    }));
  }
  if (filter === "all" || filter === "media") {
    section.append(pageSection({
      id: "activity-media",
      title: i18n.t("media-title"),
      description: i18n.t("section-workloads-desc"),
      openByDefault: true,
      children: mediaActivityChildren(ctx, peer, filter === "all"),
    }));
  }
  if (filter === "all" || filter === "files") {
    section.append(pageSection({
      id: "activity-files",
      title: i18n.t("activity-filter-files"),
      description: i18n.t("files-intro"),
      openByDefault: true,
      children: [renderSharedFiles(ctx, peer)],
    }));
  }
  return section;
}

function renderPeerDetail(ctx: ViewContext, rawPeer: string): HTMLElement {
  const { i18n, state } = ctx;
  const peer = rawPeer.trim().slice(0, 128);
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  if (peer.length === 0) {
    section.append(heading(i18n, "surface-heading", "peer-detail-title", "delegation"));
    section.append(el("p", { class: "empty" }, [i18n.t("peer-detail-missing")]));
    return section;
  }
  const contact = state.contacts.find(
    (entry) =>
      entry.peer === peer || (entry.endpoint.length > 0 && entry.endpoint.toLowerCase() === peer.toLowerCase()),
  );
  const canonicalPeer = contact?.peer ?? peer;
  const label = contact ? contactLabel(state.contacts, canonicalPeer) : shortPeerIdentifier(peer);
  const destination = contact?.endpoint || peer;
  const main = el("div", { class: "contact-detail-pane" });
  main.append(
    el("p", {}, [
      el("a", { class: "inline-link", href: "#/peers" }, [i18n.t("peer-detail-back")]),
    ]),
    el("h1", { id: "surface-heading", class: "section-title" }, [
      `${label} `,
      helpLink(i18n, "peer-detail-title", "delegation"),
    ]),
    el("p", { class: "peer-id-line" }, [el("code", {}, [peer])]),
  );
  if (!contact) main.append(el("p", { class: "explainer" }, [i18n.t("peer-detail-unknown")]));
  const identity = renderContactIdentityCard(ctx, canonicalPeer);
  if (identity) main.append(identity);
  const message = el("button", { type: "button", id: "peer-open-message" }, [i18n.t("peers-message")]);
  message.addEventListener("click", () => openPeerConversation(ctx, canonicalPeer));
  const focusTransfer = el("button", {
    type: "button",
    id: "peer-focus-transfer",
    class: "secondary-button",
  }, [i18n.t("peers-transfer")]);
  focusTransfer.addEventListener("click", () => {
    const details = document.getElementById("section-peer-transfers");
    if (details instanceof HTMLDetailsElement) details.open = true;
    document.getElementById("transfer-destination")?.focus();
  });
  const focusMedia = el("button", {
    type: "button",
    id: "peer-focus-media",
    class: "secondary-button",
  }, [i18n.t("peer-start-media")]);
  focusMedia.addEventListener("click", () => {
    const details = document.getElementById("section-peer-media");
    if (details instanceof HTMLDetailsElement) details.open = true;
    const request = document.getElementById("media-session-request");
    if (request instanceof HTMLButtonElement && !request.hidden) request.focus();
    else document.getElementById("media-session-mode")?.focus();
  });
  main.append(el("div", { class: "action-row peer-actions", ariaLabel: i18n.t("peer-detail-actions") }, [
    message,
    focusTransfer,
    focusMedia,
  ]));
  const services = contact ? renderContactServicesPanel(ctx, canonicalPeer) : null;
  if (services) main.append(services);
  main.append(pageSection({
    id: "peer-transfers",
    title: i18n.t("peer-detail-transfer-title"),
    description: i18n.t("transfer-start-desc"),
    openByDefault: true,
    children: transferActivityChildren(ctx, destination),
  }));
  main.append(pageSection({
    id: "peer-files",
    title: i18n.t("peer-detail-shared-title"),
    description: i18n.t("files-intro"),
    children: [renderSharedFiles(ctx, canonicalPeer)],
  }));
  main.append(pageSection({
    id: "peer-media",
    title: i18n.t("peer-detail-media-title"),
    description: i18n.t("media-control-desc"),
    children: mediaActivityChildren(ctx, canonicalPeer),
  }));
  const workspace = el("div", { class: "contact-workspace" });
  workspace.append(renderContactListPane(ctx, canonicalPeer), main);
  section.append(workspace);
  return section;
}

function renderPeersRequests(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "peers-title", "delegation"));
  section.append(el("p", { class: "intro" }, [i18n.t("peers-intro")]));
  section.append(peerTabs(i18n, "peers-requests"));
  section.append(pageSection({
    id: "contacts-pairing",
    title: i18n.t("people-title"),
    description: i18n.t("people-intro"),
    children: [renderPeopleCard(ctx)],
  }));
  section.append(pageSection({
    id: "contacts-sharing",
    title: i18n.t("workspace-extras-card"),
    description: i18n.t("section-sharing-desc"),
    collapsed: true,
    children: [renderWorkspaceExtrasCard(ctx)],
  }));
  const pendingShare = renderPendingShareCard(ctx);
  if (pendingShare) section.append(pageSection({
    id: "contacts-pending-share",
    title: i18n.t("share-links-title"),
    description: i18n.t("section-sharing-desc"),
    openByDefault: true,
    children: [pendingShare],
  }));
  const inbox = card(i18n.t("requests-title"), []);
  inbox.append(el("p", { class: "intro" }, [i18n.t("requests-intro")]));
  const count = state.delegations.length;
  inbox.append(el("p", { class: "delegation-count" }, [i18n.t("delegation-count", { count })]));
  if (count === 0) {
    inbox.append(emptyMessage(i18n, "requests-empty"));
  } else {
    for (const request of state.delegations) {
      inbox.append(renderDelegation(i18n, request, ctx));
    }
  }
  if (state.revokedIds.length > 0) {
    inbox.append(
      el("p", { class: "revoked-summary" }, [
        i18n.t("delegation-revoked-count", { count: state.revokedIds.length }),
      ]),
    );
  }
  section.append(pageSection({
    id: "contacts-requests",
    title: i18n.t("requests-title"),
    description: i18n.t("requests-intro"),
    children: [inbox],
  }));
  if (state.status) {
    section.append(pageSection({
      id: "contacts-summary",
      title: i18n.t("peers-summary-card"),
      description: i18n.t("section-status-desc"),
      collapsed: true,
      children: [
        card(i18n.t("peers-summary-card"), [
          definitionList([
            [i18n.t("overview-peers"), i18n.t("active-peers", { count: state.status.active_peers })],
            [i18n.t("overview-connection"), i18n.t(`connection-${derivedConnectionKind(state)}`)],
          ]),
        ]),
      ],
    }));
  }
  return section;
}

function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

function readFileHex(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.addEventListener("error", () => reject(new Error("reader-failed")));
    reader.addEventListener("load", () => {
      if (reader.result instanceof ArrayBuffer) resolve(bytesToHex(new Uint8Array(reader.result)));
      else reject(new Error("reader-failed"));
    });
    reader.readAsArrayBuffer(file);
  });
}

function workloadActionControls(
  ctx: ViewContext,
  workload: WorkloadStatus,
): HTMLElement {
  const { i18n, state, client } = ctx;
  const group = el("div", { class: "action-row workload-row-actions" });
  const actions: Array<{ action: "start" | "stop" | "restart"; danger?: boolean }> = [
    { action: "start" },
    { action: "stop", danger: true },
    { action: "restart" },
  ];
  for (const spec of actions) {
    const button = el(
      "button",
      {
        type: "button",
        id: `workload-${workload.id}-${spec.action}`,
        class: spec.danger ? "secondary-button workload-action-button" : "workload-action-button",
        ariaLabel: i18n.t(`workload-action-aria-${spec.action}`, { id: workload.id }),
      },
      [i18n.t(`workload-action-${spec.action}`)],
    );
    button.addEventListener("click", () => {
      void runAction(ctx, async () => {
        const operation = await client.workloadAction(
          workload.id,
          spec.action,
          workspaceIdempotencyKey(`workload-${spec.action}`),
        );
        state.lastOperation = operation;
        state.notice = i18n.t("workload-action-done", {
          id: workload.id,
          action: i18n.t(`workload-action-${spec.action}`),
          state: operation.state,
        });
        state.error = "";
        await loadState(client, state);
      });
    });
    group.append(button);
  }
  return group;
}

function workloadRows(
  ctx: ViewContext,
  workloads: WorkloadStatus[],
): HTMLElement {
  const { i18n } = ctx;
  if (workloads.length === 0) return emptyMessage(i18n, "workloads-empty");
  return el("div", { class: "workload-table-block" }, [
    table(
      i18n.t("workloads-caption"),
      [
        i18n.t("workload-id"),
        i18n.t("workload-kind"),
        i18n.t("workload-state"),
        i18n.t("workload-cause"),
        i18n.t("workload-restarts"),
        i18n.t("workload-actions"),
      ],
      workloads.map((workload) => [
        workload.id,
        workload.kind,
        workload.state,
        workload.cause || "—",
        i18n.richNumber(workload.restart_count),
        workloadActionControls(ctx, workload),
      ]),
    ),
  ]);
}

function renderTransferStartCard(ctx: ViewContext, peer = ""): HTMLElement {
  const { i18n, state, client } = ctx;
  const destinationId = "transfer-destination";
  const destination = el("input", {
    id: destinationId,
    type: "text",
    name: "transfer_destination",
    ariaLabel: i18n.t("transfer-destination-label"),
  });
  destination.setAttribute("placeholder", i18n.t("transfer-destination-placeholder"));
  destination.setAttribute("list", "transfer-destination-options");
  bindTextDraft(destination, peer || state.formDrafts.transferDestination, (value) => {
    state.formDrafts.transferDestination = value;
  });
  const destinations = el("datalist", { id: "transfer-destination-options" });
  for (const contact of state.contacts) {
    const endpoint = contact.endpoint;
    if (!endpoint) continue;
    destinations.append(el("option", { value: endpoint }, [contactLabel(state.contacts, contact.peer)]));
  }
  const payloadId = "transfer-payload";
  const payload = el("textarea", {
    id: payloadId,
    name: "transfer_payload",
    ariaLabel: i18n.t("transfer-payload-label"),
  });
  payload.rows = 3;
  bindTextDraft(payload, state.formDrafts.transferPayload, (value) => {
    state.formDrafts.transferPayload = value;
  });
  const fileId = "transfer-file-input";
  const fileInput = el("input", {
    id: fileId,
    type: "file",
    name: "transfer_file",
    ariaLabel: i18n.t("transfer-file-label"),
  });
  fileInput.addEventListener("change", () => {
    const file = fileInput.files?.[0];
    if (!file) {
      state.transferFileHex = "";
      state.transferFileName = "";
      return;
    }
    void (async () => {
      try {
        state.transferFileHex = await readFileHex(file);
        state.transferFileName = file.name;
      } catch {
        state.transferFileHex = "";
        state.transferFileName = "";
        ctx.setError(i18n.t("transfer-start-required"));
      }
      ctx.rerender();
    })();
  });
  const startButton = el(
    "button",
    {
      type: "button",
      id: "transfer-start-button",
      ariaLabel: i18n.t("transfer-start-button"),
    },
    [i18n.t("transfer-start-button")],
  );
  startButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const dest = destination.value.trim().toLowerCase();
      if (!/^[0-9a-f]{32}$/.test(dest)) throw new Error(i18n.t("transfer-start-required"));
      let hex = state.transferFileHex;
      if (hex.length === 0) {
        const text = payload.value;
        if (text.trim().length === 0) throw new Error(i18n.t("transfer-start-required"));
        hex = bytesToHex(new TextEncoder().encode(text));
      }
      const response = await client.startResourceTransfer(dest, hex);
      state.transferStartNotice = i18n.t("transfer-started", {
        id: response.resource_id,
        bytes: i18n.richNumber(response.bytes),
      });
      state.transferFileHex = "";
      state.transferFileName = "";
      state.formDrafts.transferDestination = "";
      state.formDrafts.transferPayload = "";
      ctx.setNotice(state.transferStartNotice);
      await loadState(client, state);
    });
  });
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("transfer-start-desc")]),
    destinations,
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: destinationId }, [i18n.t("transfer-destination-label")]),
      destination,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: payloadId }, [i18n.t("transfer-payload-label")]),
      payload,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: fileId }, [i18n.t("transfer-file-label")]),
      fileInput,
    ]),
  ];
  if (state.transferFileName.length > 0) {
    children.push(el("p", { class: "explainer", id: "transfer-file-selected" }, [state.transferFileName]));
  }
  children.push(
    el("div", { class: "action-row" }, [
      buttonWithHelp(startButton, helpLink(i18n, "transfer-start-button", "control-start-transfer")),
    ]),
  );
  if (state.transferStartNotice.length > 0) {
    children.push(el("p", { class: "provenance-note", id: "transfer-start-result", role: "status" }, [state.transferStartNotice]));
  }
  const panel = card(i18n.t("transfer-start-title"), children, "card transfer-start-card");
  panel.id = "transfer-start-panel";
  return panel;
}

function renderActiveTransfersCard(ctx: ViewContext): HTMLElement {
  return renderIncomingTransfersCard(ctx);
}

let browserHistory: string[] = [];
let browserIndex = -1;
let browserViewUrl = "";
let browserAddress = "";
let browserSandbox = "allow-scripts";
let browserMaximized = false;

export function isSiteBrowserOpen(): boolean {
  return browserViewUrl.length > 0;
}

function renderSiteBrowserCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const input = el("input", {
    id: "site-browser-address",
    type: "text",
    ariaLabel: i18n.t("site-browser-address-label"),
  });
  input.setAttribute("placeholder", i18n.t("site-browser-placeholder"));
  bindTextDraft(input, state.formDrafts.browserUrl, (value) => {
    state.formDrafts.browserUrl = value;
  });
  const go = el("button", { type: "button", id: "site-browser-go" }, [i18n.t("site-browser-go")]);
  const back = el("button", {
    type: "button",
    id: "site-browser-back",
    class: "secondary-button",
    ariaLabel: i18n.t("site-browser-back"),
  }, [i18n.t("site-browser-back")]);
  back.disabled = browserIndex <= 0;
  const forward = el("button", {
    type: "button",
    id: "site-browser-forward",
    class: "secondary-button",
    ariaLabel: i18n.t("site-browser-forward"),
  }, [i18n.t("site-browser-forward")]);
  forward.disabled = browserIndex < 0 || browserIndex >= browserHistory.length - 1;
  const reload = el("button", {
    type: "button",
    id: "site-browser-reload",
    class: "secondary-button",
    ariaLabel: i18n.t("site-browser-reload"),
  }, [i18n.t("site-browser-reload")]);
  reload.disabled = browserAddress.length === 0;
  const close = el("button", {
    type: "button",
    id: "site-browser-close",
    class: "secondary-button",
    ariaLabel: i18n.t("site-browser-close"),
  }, [i18n.t("site-browser-close")]);
  close.disabled = browserAddress.length === 0;
  const maximize = el("button", {
    type: "button",
    id: "site-browser-maximize",
    class: "secondary-button",
    ariaLabel: i18n.t(browserMaximized ? "site-browser-restore" : "site-browser-maximize"),
  }, [i18n.t(browserMaximized ? "site-browser-restore" : "site-browser-maximize")]);
  maximize.disabled = browserAddress.length === 0;

  const load = async (url: string, push: boolean): Promise<void> => {
    if (!url.startsWith("p2p://") && !url.startsWith("file://")) {
      throw new Error(i18n.t("site-browser-unsupported"));
    }
    const opened = await workflowCall<{
      session?: string;
      url?: string;
      address?: string;
      origin?: string;
      sandbox?: string;
    }>("browser.open", { url });
    if (!opened.url) throw new Error(opened.address || i18n.t("site-browser-unavailable"));
    const address = opened.address || url;
    if (push) {
      browserHistory = browserHistory.slice(0, browserIndex + 1);
      if (browserHistory[browserHistory.length - 1] !== address) browserHistory.push(address);
      browserIndex = browserHistory.length - 1;
    }
    browserViewUrl = opened.url;
    browserAddress = address;
    browserSandbox = opened.sandbox || "allow-scripts";
    state.formDrafts.browserUrl = address;
  };

  go.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const url = input.value.trim();
      if (url.length === 0) throw new Error(i18n.t("site-browser-required"));
      await load(url, true);
    });
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      go.click();
    }
  });
  back.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (browserIndex <= 0) return;
      browserIndex -= 1;
      await load(browserHistory[browserIndex] ?? "", false);
    });
  });
  forward.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (browserIndex < 0 || browserIndex >= browserHistory.length - 1) return;
      browserIndex += 1;
      await load(browserHistory[browserIndex] ?? "", false);
    });
  });
  reload.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (browserAddress.length === 0) return;
      await load(browserAddress, false);
    });
  });
  close.addEventListener("click", () => {
    void runAction(ctx, async () => {
      await workflowAction("browser.close", {});
      browserViewUrl = "";
      browserAddress = "";
      browserHistory = [];
      browserIndex = -1;
      browserMaximized = false;
      document.body.classList.remove("site-browser-maximized-open");
      state.formDrafts.browserUrl = "";
    });
  });

  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("site-browser-desc")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "site-browser-address" }, [
        i18n.t("site-browser-address-label"),
      ]),
      input,
      go,
    ]),
    el("div", { class: "action-row" }, [back, forward, reload, maximize, close]),
  ];
  if (browserViewUrl.length > 0) {
    children.push(
      el("p", { class: "explainer", id: "site-browser-current", role: "status" }, [browserAddress]),
    );
    const frame = el("iframe", {
      class: "site-preview-frame site-browser-frame",
      id: "site-browser-frame",
      title: i18n.t("site-browser-frame-title"),
    });
    frame.setAttribute("sandbox", browserSandbox);
    frame.setAttribute("referrerpolicy", "no-referrer");
    frame.setAttribute("src", browserViewUrl);
    children.push(frame);
  } else {
    children.push(el("p", { class: "empty", id: "site-browser-empty" }, [i18n.t("site-browser-empty")]));
  }
  const panel = card(i18n.t("site-browser-title"), children, "card site-browser-card");
  panel.classList.toggle("site-browser-maximized", browserMaximized && browserViewUrl.length > 0);
  maximize.addEventListener("click", () => {
    browserMaximized = !browserMaximized;
    panel.classList.toggle("site-browser-maximized", browserMaximized);
    document.body.classList.toggle("site-browser-maximized-open", browserMaximized);
    const key = browserMaximized ? "site-browser-restore" : "site-browser-maximize";
    maximize.textContent = i18n.t(key);
    maximize.setAttribute("aria-label", i18n.t(key));
  });
  return panel;
}

function renderSiteHostCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const targetId = "site-host-target";
  const target = el("input", {
    id: targetId,
    type: "text",
    name: "site_host_target",
    ariaLabel: i18n.t("site-host-target-label"),
  });
  target.setAttribute("placeholder", i18n.t("site-host-target-placeholder"));
  bindTextDraft(target, state.formDrafts.siteHostTarget, (value) => {
    state.formDrafts.siteHostTarget = value;
  });
  const labelId = "site-host-label";
  const label = el("input", {
    id: labelId,
    type: "text",
    name: "site_host_label",
    ariaLabel: i18n.t("site-host-label-label"),
  });
  bindTextDraft(label, state.formDrafts.siteHostLabel, (value) => {
    state.formDrafts.siteHostLabel = value;
  });
  const expiryId = "site-host-expiry";
  const expiry = el("input", {
    id: expiryId,
    type: "number",
    name: "site_host_expiry",
    ariaLabel: i18n.t("site-host-expiry-label"),
  });
  expiry.min = "0";
  bindTextDraft(expiry, state.formDrafts.siteHostExpiry, (value) => {
    state.formDrafts.siteHostExpiry = value;
  });
  const chooseButton = el(
    "button",
    {
      type: "button",
      id: "site-host-choose",
      class: "secondary-button",
      ariaLabel: i18n.t("site-host-choose"),
    },
    [i18n.t("site-host-choose")],
  );
  chooseButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const picked = await workflowCall<{ path?: string | null }>("sites.pick_directory", {});
      const path = typeof picked.path === "string" ? picked.path.trim() : "";
      if (path.length > 0) {
        state.formDrafts.siteHostTarget = path;
        target.value = path;
      }
    });
  });
  const hostButton = el(
    "button",
    {
      type: "button",
      id: "site-host-button",
      ariaLabel: i18n.t("site-host-button"),
    },
    [i18n.t("site-host-button")],
  );
  hostButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const siteTarget = target.value.trim();
      if (siteTarget.length === 0) throw new Error(i18n.t("site-host-required"));
      const title = label.value.trim();
      const created = await workflowCall<{ address?: string; id?: string }>("sites.publish", {
        path: siteTarget,
        ...(title.length > 0 ? { title } : {}),
        visibility: "contacts",
      });
      state.formDrafts.siteHostTarget = "";
      state.formDrafts.siteHostLabel = "";
      state.formDrafts.siteHostExpiry = "0";
      ctx.setNotice(i18n.t("workflow-site-published", {
        url: created.address ?? `p2p://site/${created.id ?? ""}/`,
      }));
      await loadState(client, state);
    });
  });
  const siteLinks = loadWorkflowState().sites;
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("site-host-desc")]),
    el("p", { class: "explainer", id: "site-gateway-url" }, [
      i18n.t("site-gateway-link", {
        url: ["http:", "", "127.0.0.1:9443", "p2p", "<site>", "index.html"].join("/"),
      }),
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: targetId }, [i18n.t("site-host-target-label")]),
      target,
      chooseButton,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: labelId }, [i18n.t("site-host-label-label")]),
      label,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: expiryId }, [i18n.t("site-host-expiry-label")]),
      expiry,
    ]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(hostButton, helpLink(i18n, "site-host-button", "control-host-site")),
    ]),
  ];
  const linksBlock = el("div", { class: "site-link-list", id: "site-share-link-list" }, [
    el("h3", {}, [i18n.t("site-links-title")]),
  ]);
  if (siteLinks.length === 0) {
    linksBlock.append(el("p", { class: "empty" }, [i18n.t("site-links-empty")]));
  } else {
    siteLinks.forEach((link, index) => {
      const shareValue = link.address || `p2p://site/${link.id}/`;
      const copy = el("button", {
        type: "button",
        id: `site-link-copy-${index}`,
        class: "secondary-button",
        ariaLabel: i18n.t("share-copy"),
      }, [i18n.t("share-copy")]);
      copy.addEventListener("click", () => {
        void runAction(ctx, async () => {
          await navigator.clipboard.writeText(shareValue);
          ctx.setNotice(i18n.t("share-copied"));
        });
      });
      const preview = el("button", {
        type: "button",
        id: `site-link-preview-${index}`,
        class: "secondary-button",
        ariaLabel: i18n.t("share-preview"),
      }, [i18n.t("share-preview")]);
      preview.addEventListener("click", () => {
        openSitePreview(ctx, link.id, link.title || shareValue);
      });
      const remove = el("button", {
        type: "button",
        id: `site-link-delete-${index}`,
        class: "danger-button",
        ariaLabel: `${i18n.t("share-delete")} ${link.id}`,
      }, [i18n.t("share-delete")]);
      remove.addEventListener("click", () => {
        void runAction(ctx, async () => {
          await workflowAction("sites.unpublish", { id: link.id });
          ctx.setNotice(i18n.t("share-deleted"));
          await loadState(client, state);
        });
      });
      linksBlock.append(
        el("article", { class: "site-link-card", data: { siteId: link.id } }, [
          el("p", {}, [el("strong", {}, [link.title || link.id])]),
          el("code", { class: "share-link-value" }, [shareValue]),
          renderHostedSiteControls(ctx, link.id, link.title || shareValue),
          el("div", { class: "action-row" }, [copy, preview, remove]),
        ]),
      );
    });
  }
  children.push(linksBlock);
  const panel = card(i18n.t("site-host-title"), children, "card site-host-card");
  panel.id = "site-host-panel";
  return panel;
}

function renderMediaControlCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const valueFor = (key: string, fallback: string): string =>
    state.settingsDraft[key] ?? explainEntry(state, key)?.value ?? fallback;
  const pttId = "media-ptt-enabled";
  const ptt = el("input", {
    id: pttId,
    type: "checkbox",
    name: "media_ptt_enabled",
    ariaLabel: i18n.t("media-ptt-label"),
  });
  ptt.checked = valueFor("media.ptt_enabled", "false") === "true";
  ptt.addEventListener("change", () => {
    state.settingsDraft["media.ptt_enabled"] = ptt.checked ? "true" : "false";
  });
  const videoId = "media-video-enabled";
  const video = el("input", {
    id: videoId,
    type: "checkbox",
    name: "media_video_enabled",
    ariaLabel: i18n.t("media-video-label"),
  });
  video.checked = valueFor("media.video_enabled", "false") === "true";
  video.addEventListener("change", () => {
    state.settingsDraft["media.video_enabled"] = video.checked ? "true" : "false";
  });
  const fpsId = "media-max-fps";
  const fps = el("input", {
    id: fpsId,
    type: "number",
    name: "media_max_video_fps",
    ariaLabel: i18n.t("media-fps-label"),
  });
  fps.min = "1";
  fps.max = "5";
  fps.value = valueFor("media.max_video_fps", "2");
  fps.addEventListener("input", () => {
    state.settingsDraft["media.max_video_fps"] = fps.value;
  });
  const bitrateId = "media-max-bitrate";
  const bitrate = el("input", {
    id: bitrateId,
    type: "number",
    name: "media_max_video_bitrate_bps",
    ariaLabel: i18n.t("media-bitrate-label"),
  });
  bitrate.min = "100000";
  bitrate.max = "2000000";
  bitrate.value = valueFor("media.max_video_bitrate_bps", "500000");
  bitrate.addEventListener("input", () => {
    state.settingsDraft["media.max_video_bitrate_bps"] = bitrate.value;
  });
  const stageButton = el(
    "button",
    {
      type: "button",
      id: "media-stage-button",
      ariaLabel: i18n.t("media-stage-button"),
    },
    [i18n.t("media-stage-button")],
  );
  stageButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const fpsValue = Number.parseInt(fps.value, 10);
      const bitrateValue = Number.parseInt(bitrate.value, 10);
      if (!Number.isFinite(fpsValue) || fpsValue < 1 || fpsValue > 5) {
        throw new Error(i18n.t("media-fps-invalid"));
      }
      if (!Number.isFinite(bitrateValue) || bitrateValue < 100_000 || bitrateValue > 2_000_000) {
        throw new Error(i18n.t("media-bitrate-invalid"));
      }
      const patch = renderSettingsPatch({
        "media.ptt_enabled": ptt.checked ? "true" : "false",
        "media.video_enabled": video.checked ? "true" : "false",
        "media.max_video_fps": String(fpsValue),
        "media.max_video_bitrate_bps": String(bitrateValue),
      });
      await applyDesiredConfig(ctx, patch, "media");
      ctx.setNotice(i18n.t("media-settings-applied"));
    });
  });
  const panel = card(i18n.t("media-control-title"), [
    el("p", { class: "intro" }, [i18n.t("media-control-desc")]),
    el("div", { class: "form-row" }, [
      ptt,
      el("label", { class: "field-label", for: pttId }, [i18n.t("media-ptt-label")]),
    ]),
    el("div", { class: "form-row" }, [
      video,
      el("label", { class: "field-label", for: videoId }, [i18n.t("media-video-label")]),
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: fpsId }, [i18n.t("media-fps-label")]),
      fps,
    ]),
    el("p", { class: "explainer" }, [i18n.t("media-fps-hint")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: bitrateId }, [i18n.t("media-bitrate-label")]),
      bitrate,
    ]),
    el("p", { class: "explainer" }, [i18n.t("media-bitrate-hint")]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(stageButton, helpLink(i18n, "media-stage-button", "control-media-controls")),
    ]),
  ], "card media-control-card");
  panel.id = "media-control-panel";
  return panel;
}

function surfaceTabs(
  i18n: I18n,
  labelKey: string,
  items: Array<{ route: string; labelKey: string }>,
  activeRoute: string,
): HTMLElement {
  const nav = el("nav", { class: "surface-tabs", ariaLabel: i18n.t(labelKey) });
  for (const item of items) {
    const active = item.route === activeRoute;
    nav.append(
      el(
        "a",
        {
          href: `#/${item.route}`,
          class: active ? "surface-tab active" : "surface-tab",
          ...(active ? { ariaCurrent: "page" as const } : {}),
          data: { surfaceTab: item.route },
        },
        [i18n.t(item.labelKey)],
      ),
    );
  }
  return nav;
}

function networkTabs(i18n: I18n, active: "connect" | "network" | "policy" | "resilience"): HTMLElement {
  return surfaceTabs(
    i18n,
    "nav-network",
    [
      { route: "connect", labelKey: "network-tab-connection" },
      { route: "network", labelKey: "network-tab-routing" },
      { route: "policy", labelKey: "network-tab-policy" },
      { route: "resilience", labelKey: "network-tab-recovery" },
    ],
    active,
  );
}

function transferActivityChildren(ctx: ViewContext, peer = ""): Array<Node | string | null | undefined> {
  const { i18n, state } = ctx;
  return [
    card(i18n.t("transfers-title"), [
      workloadRows(ctx, workloadsOfKind(state.workloads, "transfer")),
    ]),
    renderTransferStartCard(ctx, peer),
    renderActiveTransfersCard(ctx),
  ];
}

function mediaActivityChildren(
  ctx: ViewContext,
  peer = "",
  includeEnded = false,
): Array<Node | string | null | undefined> {
  const { i18n, state } = ctx;
  const children: Array<Node | string | null | undefined> = [
    card(i18n.t("media-title"), [
      workloadRows(ctx, workloadsOfKind(state.workloads, "media")),
    ]),
    renderMediaSessionsCard(ctx, peer, includeEnded),
    renderMediaControlCard(ctx),
  ];
  const mediaEvents = state.events.filter((event) => event.media);
  if (mediaEvents.length > 0) {
    const rows = mediaEvents.map((event) => [
      event.media?.session_id ?? "",
      event.media?.kind ?? "",
      event.media?.state ?? "",
      event.media?.bitrate_bps ? i18n.richNumber(event.media.bitrate_bps) : "—",
    ]);
    children.push(card(i18n.t("media-sessions-card"), [
      table(
        i18n.t("media-sessions-caption"),
        [
          i18n.t("media-session"),
          i18n.t("media-kind"),
          i18n.t("media-state"),
          i18n.t("media-bitrate"),
        ],
        rows,
      ),
    ]));
  }
  return children;
}

function renderWorkloadsPage(ctx: ViewContext, route: string): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "services-title", "workloads"));
  section.append(el("p", { class: "intro" }, [i18n.t("section-workloads-desc")]));
  section.append(
    surfaceTabs(
      i18n,
      "services-title",
      [
        { route: "workloads", labelKey: "services-tab-running" },
        { route: "sites", labelKey: "services-tab-sites" },
        { route: "plugins", labelKey: "services-tab-plugins" },
      ],
      route,
    ),
  );

  if (route === "workloads") {
    const otherWorkloads = state.workloads.filter(
      (workload) => !["transfer", "site", "media", "plugin"].includes(workload.kind),
    );
    section.append(pageSection({
      id: "workloads-other",
      title: i18n.t("services-running-title"),
      description: i18n.t("services-running-desc"),
      openByDefault: true,
      children: [
        card(i18n.t("workloads-other-title"), [workloadRows(ctx, otherWorkloads)]),
      ],
    }));
    return section;
  }

  if (route === "sites") {
    const siteChildren: Array<Node | string | null | undefined> = [
      card(i18n.t("sites-title"), [
        workloadRows(ctx, workloadsOfKind(state.workloads, "site")),
      ]),
      renderSiteBrowserCard(ctx),
      renderSiteHostCard(ctx),
    ];
    const sites = explainEntry(state, "sites.aliases");
    if (sites) {
      siteChildren.push(card(i18n.t("sites-config-card"), [provenanceBlock(i18n, "sites.aliases", sites)]));
    }
    section.append(pageSection({
      id: "workloads-sites",
      title: i18n.t("sites-title"),
      description: i18n.t("section-workloads-desc"),
      openByDefault: true,
      children: siteChildren,
    }));
    return section;
  }

  section.append(pageSection({
    id: "workloads-plugins",
    title: i18n.t("plugins-title"),
    description: i18n.t("section-workloads-desc"),
    openByDefault: true,
    children: [renderPlugins(ctx, true)],
  }));
  return section;
}

function renderPlugins(ctx: ViewContext, embedded = false): HTMLElement {
  const { i18n, state } = ctx;
  const section = embedded ? el("div", { class: "plugins-embedded" }) : el("section", { class: "surface" });
  if (!embedded) {
    section.setAttribute("aria-labelledby", "surface-heading");
    section.append(heading(i18n, "surface-heading", "plugins-title", "workloads"));
  }
  section.append(
    card(i18n.t("plugins-title"), [
      workloadRows(ctx, workloadsOfKind(state.workloads, "plugin")),
    ]),
  );

  const pluginEvents = state.events.filter((event) => event.plugin);
  const rows: Array<Array<string | Node>> = pluginEvents.map((event) => [
    event.plugin?.plugin_id ?? "",
    event.plugin?.status ?? "",
    event.plugin?.fuel_used === undefined
      ? i18n.t("plugin-accounting-unavailable")
      : i18n.t("plugin-fuel", {
          fuel: i18n.richNumber(event.plugin.fuel_used),
        }),
    event.plugin?.memory_bytes === undefined
      ? i18n.t("plugin-accounting-unavailable")
      : i18n.bytes(event.plugin.memory_bytes),
    event.plugin?.disk_bytes === undefined
      ? i18n.t("plugin-accounting-unavailable")
      : i18n.bytes(event.plugin.disk_bytes),
  ]);
  const pluginCard = card(i18n.t("plugins-accounting-card"), [
    el("p", { class: "intro" }, [i18n.t("plugins-accounting-intro")]),
    rows.length === 0
      ? emptyMessage(i18n, "plugin-accounting-unavailable")
      : table(
          i18n.t("plugins-accounting-caption"),
          [
            i18n.t("workload-id"),
            i18n.t("workload-state"),
            i18n.t("plugin-fuel-header"),
            i18n.t("plugin-memory"),
            i18n.t("plugin-disk"),
          ],
          rows,
        ),
  ]);
  section.append(pluginCard);

  const pluginEntries = (state.explain?.entries ?? []).filter((entry) =>
    entry.key.startsWith("plugins."),
  );
  const enabledValue = pluginEntries.find((entry) => entry.key === "plugins.enabled")?.value;
  const enabledLabel =
    enabledValue === "true"
      ? i18n.t("plugins-permissions-enabled")
      : enabledValue === "false"
        ? i18n.t("plugins-permissions-disabled")
        : i18n.t("plugins-permissions-unreported");
  const permissionsChildren: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("plugins-permissions-intro")]),
    el("p", { class: "explainer" }, [i18n.t("plugins-install-guidance")]),
    definitionList([[i18n.t("plugins-permissions-status"), enabledLabel]]),
    el("p", { class: "explainer" }, [i18n.t("plugins-permissions-worlds")]),
    el("h3", {}, [i18n.t("plugins-permissions-limits")]),
    pluginEntries.length === 0
      ? el("p", { class: "empty" }, [i18n.t("plugins-permissions-unreported")])
      : table(
          i18n.t("plugins-permissions-limits"),
          [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
          pluginEntries.map((entry) => [
            entry.key,
            entry.value,
            entry.layers.join(" → "),
          ]),
        ),
    el("div", { class: "action-row" }, [surfaceAnchor(i18n, "settings", "plugins-permissions-open-settings")]),
  ];
  section.append(
    card(i18n.t("plugins-permissions-card"), permissionsChildren, "card plugins-permissions-card"),
  );

  const installedRows: Array<Array<string | Node>> = state.installedPlugins.map((plugin) => [
    plugin.plugin_id,
    plugin.status,
  ]);
  const manifestInput = el("input", {
    id: "plugin-manifest-path",
    type: "text",
    ariaLabel: i18n.t("plugins-install-path-manifest"),
  });
  bindTextDraft(manifestInput, state.formDrafts.pluginManifestPath, (value) => {
    state.formDrafts.pluginManifestPath = value;
  });
  const wasmInput = el("input", {
    id: "plugin-wasm-path",
    type: "text",
    ariaLabel: i18n.t("plugins-install-path-wasm"),
  });
  bindTextDraft(wasmInput, state.formDrafts.pluginWasmPath, (value) => {
    state.formDrafts.pluginWasmPath = value;
  });
  const chainInput = el("textarea", {
    id: "plugin-token-chain",
    ariaLabel: i18n.t("plugins-install-token-chain"),
  });
  chainInput.rows = 4;
  bindTextDraft(chainInput, state.formDrafts.pluginTokenChain, (value) => {
    state.formDrafts.pluginTokenChain = value;
  });
  const installButton = el(
    "button",
    {
      type: "button",
      id: "plugin-install-button",
      class: "danger-button",
      ariaLabel: i18n.t("plugins-install-button"),
    },
    [i18n.t("plugins-install-button")],
  );
  installButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const manifestPath = manifestInput.value.trim();
      const wasmPath = wasmInput.value.trim();
      const tokenChainHex = chainInput.value
        .split(String.fromCharCode(10))
        .map((line) => line.trim())
        .filter((line) => line.length > 0);
      if (!manifestPath || !wasmPath || tokenChainHex.length === 0) {
        throw new Error(i18n.t("plugins-install-required"));
      }
      const response = await ctx.client.installPlugin(
        manifestPath,
        wasmPath,
        tokenChainHex,
        workspaceIdempotencyKey("plugin-install"),
      );
      const workspace = await ctx.client.getWorkspace();
      state.installedPlugins = workspace.installed_plugins;
      state.formDrafts.pluginManifestPath = "";
      state.formDrafts.pluginWasmPath = "";
      state.formDrafts.pluginTokenChain = "";
      ctx.setNotice(i18n.t("plugins-installed-notice", { id: response.plugin_id }));
    });
  });
  section.append(
    card(
      i18n.t("plugins-installed-title"),
      [
        installedRows.length === 0
          ? el("p", { class: "empty" }, [i18n.t("plugins-installed-empty")])
          : table(
              i18n.t("plugins-installed-title"),
              [i18n.t("plugins-installed-id"), i18n.t("plugins-installed-status")],
              installedRows,
            ),
        el("div", { class: "form-row" }, [
          el("label", { class: "field-label", for: "plugin-manifest-path" }, [
            i18n.t("plugins-install-path-manifest"),
          ]),
          manifestInput,
        ]),
        el("div", { class: "form-row" }, [
          el("label", { class: "field-label", for: "plugin-wasm-path" }, [
            i18n.t("plugins-install-path-wasm"),
          ]),
          wasmInput,
        ]),
        el("div", { class: "form-row" }, [
          el("label", { class: "field-label", for: "plugin-token-chain" }, [
            i18n.t("plugins-install-token-chain"),
          ]),
          chainInput,
        ]),
        el("div", { class: "action-row" }, [installButton]),
      ],
      "card plugins-install-card",
    ),
  );
  return section;
}

function provenanceBlock(
  i18n: I18n,
  key: string,
  entry: { value: string; layers: string[] },
): HTMLElement {
  const wrapper = el("div", { class: "provenance-entry" });
  wrapper.append(
    definitionList([
      [i18n.t("settings-key"), key],
      [i18n.t("settings-value"), entry.value],
      [i18n.t("settings-provenance"), entry.layers.join(" → ")],
    ]),
  );
  return wrapper;
}

function renderDnsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const status = state.dnsStatus;
  const enabled = status?.stub_enabled === true;
  const blocklistInput = el("textarea", {
    id: "dns-blocklist",
    ariaLabel: i18n.t("dns-blocklist-label"),
  });
  blocklistInput.rows = 5;
  blocklistInput.value = state.dnsBlocklistText;
  blocklistInput.addEventListener("input", () => {
    state.dnsBlocklistText = blocklistInput.value;
    state.dnsDraftDirty = true;
  });
  const allowlistInput = el("textarea", {
    id: "dns-allowlist",
    ariaLabel: i18n.t("dns-allowlist-label"),
  });
  allowlistInput.rows = 4;
  allowlistInput.value = state.dnsAllowlistText;
  allowlistInput.addEventListener("input", () => {
    state.dnsAllowlistText = allowlistInput.value;
    state.dnsDraftDirty = true;
  });
  const updateButton = el(
    "button",
    { type: "button", id: "dns-update-button", ariaLabel: i18n.t("dns-update") },
    [i18n.t("dns-update")],
  );
  updateButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await client.updateDnsBlocklist(
        state.dnsBlocklistText,
        state.dnsAllowlistText,
        workspaceIdempotencyKey("dns-update"),
      );
      state.dnsBlocklistText = response.blocklist_text;
      state.dnsAllowlistText = response.allowlist_text;
      state.dnsStatus = response.status;
      state.dnsDraftDirty = false;
      ctx.setNotice(i18n.t("dns-updated"));
    });
  });
  const statusText = status
    ? [
        enabled ? i18n.t("dns-enabled") : i18n.t("dns-disabled"),
        `${i18n.t("dns-listen")}: ${status.listen || i18n.t("dns-stub-none")}`,
        `${i18n.t("dns-upstream")}: ${status.upstream || i18n.t("dns-stub-none")}`,
        `${i18n.t("dns-queries")}: ${i18n.richNumber(status.queries)}`,
        `${i18n.t("dns-blocked")}: ${i18n.richNumber(status.blocked)}`,
        `${i18n.t("dns-forwarded")}: ${i18n.richNumber(status.forwarded)}`,
        `${i18n.t("dns-errors")}: ${i18n.richNumber(status.errors)}`,
        `${i18n.t("dns-entries")}: ${i18n.richNumber(status.blocked_entries)} / ${i18n.richNumber(status.allowed_entries)}`,
      ].join(" · ")
    : i18n.t("dns-stub-none");
  return card(i18n.t("dns-card"), [
    el("p", { class: "intro" }, [i18n.t("dns-intro")]),
    el("p", { class: "explainer", id: "dns-status" }, [statusText]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "dns-blocklist" }, [i18n.t("dns-blocklist-label")]),
      blocklistInput,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "dns-allowlist" }, [i18n.t("dns-allowlist-label")]),
      allowlistInput,
    ]),
    el("div", { class: "action-row" }, [updateButton]),
  ], "card dns-card");
}

function renderRelayControlsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const currentProfile =
    state.settingsDraft["routing.default_profile"] ??
    explainEntry(state, "routing.default_profile")?.value ??
    "direct-multipath";
  const currentAllow =
    (state.settingsDraft["routing.allow_relay"] ?? explainEntry(state, "routing.allow_relay")?.value) ===
    "true";
  const currentGarlic =
    (state.settingsDraft["routing.allow_garlic"] ?? explainEntry(state, "routing.allow_garlic")?.value) ===
    "true";
  const conf = state.status ? derivedConnectionKind(state) : "blocked";
  const stage = (key: string, value: string, rendered: string): void => {
    const [sectionName, name] = key.split(".");
    if (!sectionName || !name) return;
    const desired = setTomlValue(state.draftToml, sectionName, name, rendered);
    state.settingsDraft[key] = value;
    ctx.rerender();
    void runAction(ctx, async () => {
      const response = await applyDesiredConfig(ctx, desired, "relay");
      state.draftToml = desired;
      ctx.setNotice(
        i18n.t("network-applied", { generation: i18n.richNumber(response.generation) }),
      );
    });
  };
  const profileId = "relay-default-profile";
  const profile = el("select", {
    id: profileId,
    name: "routing.default_profile",
    ariaLabel: i18n.t("relay-profile-label"),
    data: { helpAnchor: "control-relay" },
  });
  for (const optionValue of ROUTING_PROFILES) {
    const option = el("option", { value: optionValue }, [
      i18n.t(`routing-profile-${optionValue}`),
    ]);
    if (optionValue === currentProfile) option.selected = true;
    profile.append(option);
  }
  profile.value = currentProfile;
  profile.addEventListener("change", () => {
    stage("routing.default_profile", profile.value, JSON.stringify(profile.value));
  });
  const allowId = "relay-allow-paths";
  const allow = el("input", {
    id: allowId,
    type: "checkbox",
    name: "routing.allow_relay",
    ariaLabel: i18n.t("relay-allow-label"),
    data: { helpAnchor: "control-relay" },
  });
  allow.checked = currentAllow;
  allow.addEventListener("change", () => {
    stage("routing.allow_relay", allow.checked ? "true" : "false", allow.checked ? "true" : "false");
  });
  const garlicId = "relay-allow-garlic";
  const garlic = el("input", {
    id: garlicId,
    type: "checkbox",
    name: "routing.allow_garlic",
    ariaLabel: i18n.t("relay-garlic-label"),
    data: { helpAnchor: "control-relay" },
  });
  garlic.checked = currentGarlic;
  garlic.disabled = !allow.checked && !currentGarlic;
  garlic.addEventListener("change", () => {
    stage("routing.allow_garlic", garlic.checked ? "true" : "false", garlic.checked ? "true" : "false");
  });
  return card(i18n.t("relay-controls-title"), [
    el("p", { class: "explainer", id: "relay-current-state" }, [
      i18n.t("relay-current-state", { state: i18n.t(`connection-${conf}`) }),
      " ",
      i18n.t("relay-state-reason", {
        reason: `${i18n.t(`connection-${conf}-help`)} ${i18n.t(`connection-reason-${conf}`)}`,
      }),
    ]),
    el("p", { class: "intro" }, [i18n.t("relay-controls-desc")]),
    pageRow(
      el("span", {}, [i18n.t("relay-profile-label"), " ", helpLink(i18n, "relay-profile-label", "control-relay")]),
      i18n.t("relay-profile-hint"),
      profile,
    ),
    pageRow(
      el("span", {}, [i18n.t("relay-allow-label"), " ", helpLink(i18n, "relay-allow-label", "control-relay")]),
      i18n.t("relay-allow-hint"),
      allow,
    ),
    pageRow(
      el("span", {}, [i18n.t("relay-garlic-label"), " ", helpLink(i18n, "relay-garlic-label", "control-relay")]),
      i18n.t("relay-garlic-hint"),
      garlic,
    ),
  ]);
}

function renderNetwork(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "network-title", "network"));
  section.append(networkTabs(i18n, "network"));

  const entries = state.explain?.entries ?? [];
  const networkEntries = entries.filter(
    (entry) =>
      entry.key.startsWith("network.") ||
      entry.key.startsWith("routing.") ||
      entry.key.startsWith("resolver.") ||
      entry.key.startsWith("vpn.") ||
      entry.key.startsWith("contribution."),
  );
  const configCard = card(i18n.t("network-config-card"), [
    networkEntries.length === 0
      ? emptyMessage(i18n, "loading")
      : table(
          i18n.t("network-config-caption"),
          [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
          networkEntries.map((entry) => [
            entry.key,
            entry.value,
            entry.layers.join(" → "),
          ]),
        ),
  ]);
  const dnsCard = renderDnsCard(ctx);

  const killId = "network-kill-switch";
  const kill = el("input", {
    id: killId,
    type: "checkbox",
    name: "kill_switch",
    ariaLabel: i18n.t("network-kill-switch"),
    data: { helpAnchor: "network" },
  });
  kill.checked = state.killSwitch;
  kill.addEventListener("change", () => {
    const desired = setTomlKillSwitch(state.draftToml, kill.checked);
    setKillSwitch(state, kill.checked);
    state.settingsDraft["vpn.kill_switch"] = kill.checked ? "true" : "false";
    void runAction(ctx, async () => {
      const response = await applyDesiredConfig(ctx, desired, "kill-switch");
      state.draftToml = desired;
      state.vpnDraftDirty = false;
      ctx.setNotice(
        `${kill.checked ? i18n.t("network-kill-switch-on") : i18n.t("network-kill-switch-off")} ${i18n.t("network-applied", { generation: i18n.richNumber(response.generation) })}`,
      );
    });
  });
  const killSwitchCard = card(i18n.t("network-kill-switch-card"), [
    el("div", { class: "form-row" }, [
      kill,
      el("label", { class: "field-label", for: killId }, [i18n.t("network-kill-switch")]),
      helpLink(i18n, "network-kill-switch", "control-kill-switch"),
    ]),
    el("p", { class: "explainer" }, [i18n.t("network-kill-switch-explainer")]),
  ]);
  const profilesCard = renderProfilesCard(ctx);

  const emergencyButton = el(
    "button",
    {
      type: "button",
      id: "network-emergency-stop",
      class: "danger-button",
      ariaLabel: i18n.t("network-emergency-stop"),
    },
    [i18n.t("network-emergency-stop")],
  );
  emergencyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await ctx.client.emergencyStop(
        i18n.t("emergency-stop-reason"),
        `ui-emergency-${Date.now()}`,
      );
      ctx.setNotice(
        response.completed
          ? i18n.t("network-emergency-complete")
          : i18n.t("network-emergency-incomplete"),
      );
    });
  });
  const emergencyCard = card(i18n.t("network-emergency-card"), [
    el("div", { class: "action-row" }, [emergencyButton]),
  ]);

  const textareaId = "network-draft-toml";
  const textarea = el("textarea", {
    id: textareaId,
    name: "desired_toml",
    ariaLabel: i18n.t("network-plan-diff"),
    ariaRequired: true,
    data: { helpAnchor: "network" },
  });
  textarea.rows = 10;
  textarea.value = state.draftToml;
  textarea.addEventListener("input", () => {
    state.draftToml = textarea.value;
  });
  const applyButton = el(
    "button",
    {
      type: "button",
      id: "network-apply-button",
      ariaLabel: i18n.t("network-apply-button"),
      data: { helpAnchor: "network" },
    },
    [i18n.t("network-apply-button")],
  );
  applyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!state.status) throw new Error(i18n.t("loading"));
      const desired = state.draftToml;
      const response = await applyDesiredConfig(ctx, desired, "network");
      state.draftToml = desired;
      ctx.setNotice(
        i18n.t("network-applied", { generation: i18n.richNumber(response.generation) }),
      );
    });
  });

  const applySection = card(i18n.t("network-apply-card"), [
    el("label", { class: "field-label", for: textareaId }, [i18n.t("network-plan-diff")]),
    helpLink(i18n, "network-plan-diff", "control-network-plan"),
    textarea,
    el("div", { class: "action-row" }, [
      buttonWithHelp(applyButton, helpLink(i18n, "network-apply-button", "control-network-plan")),
    ]),
  ]);

  const planChildren: Array<Node | string | null | undefined> = [applySection];
  if (state.lastOperation) {
    planChildren.push(
      card(i18n.t("operation-latest-card"), [
        definitionList([
          [i18n.t("operation-id"), state.lastOperation.operation_id],
          [i18n.t("operation-kind"), state.lastOperation.kind],
          [i18n.t("operation-state"), state.lastOperation.state],
          [
            i18n.t("operation-progress"),
            i18n.percent(state.lastOperation.progress_permille),
          ],
        ]),
      ]),
    );
  }
  section.append(pageSection({
    id: "network-vpn-groups",
    title: i18n.t("workflow-vpn-title"),
    description: i18n.t("workflow-vpn-intro"),
    children: [renderVpnNetworksCard(ctx)],
  }));
  section.append(pageSection({
    id: "network-plan-apply",
    title: i18n.t("network-apply-card"),
    description: i18n.t("section-controls-desc"),
    children: planChildren,
  }));
  section.append(pageSection({
    id: "network-routing-relay",
    title: i18n.t("relay-section-title"),
    description: i18n.t("relay-section-desc"),
    children: [
      el("p", { class: "explainer", id: "relay-explanation" }, [
        i18n.t("relay-explanation"),
      ]),
      el("p", {}, [
        el("a", { class: "inline-link", href: "#/settings", ariaLabel: i18n.t("relay-open-settings") }, [
          i18n.t("relay-open-settings"),
        ]),
        " · ",
        el("a", { class: "inline-link", href: "#/docs/control-relay" }, [
          i18n.t("help-link-aria", { control: i18n.t("relay-section-title") }),
        ]),
      ]),
      renderRelayControlsCard(ctx),
      profilesCard,
    ],
  }));
  section.append(pageSection({
    id: "network-dns-resolver",
    title: i18n.t("dns-card"),
    description: i18n.t("dns-intro"),
    children: [dnsCard],
  }));
  section.append(pageSection({
    id: "network-status-config",
    title: i18n.t("network-config-card"),
    description: i18n.t("section-status-desc"),
    children: [configCard],
  }));
  section.append(pageSection({
    id: "network-advanced-danger",
    title: i18n.t("section-advanced-danger-title"),
    description: i18n.t("section-danger-desc"),
    collapsed: true,
    danger: true,
    children: [killSwitchCard, emergencyCard],
  }));
  return section;
}

function renderPolicyResilience(ctx: ViewContext, route: string): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "policy-resilience-title", route === "resilience" ? "resilience" : "policy"));
  section.append(el("p", { class: "intro" }, [i18n.t("policy-intro")]));
  section.append(networkTabs(i18n, route === "resilience" ? "resilience" : "policy"));

  const suiteChildren: Array<Node | string | null | undefined> = [];
  if (state.status) {
    suiteChildren.push(
      card(i18n.t("policy-suite-card"), [
        definitionList([
          [i18n.t("crypto-suite-id"), i18n.richNumber(state.status.suite_id)],
          [i18n.t("crypto-suite-state"), state.status.suite_state],
        ]),
      ]),
    );
    const provenanceCard = card(i18n.t("policy-provenance"), []);
    if (state.status.policy_provenance.length === 0) {
      provenanceCard.append(emptyMessage(i18n));
    } else {
      for (const entry of state.status.policy_provenance) {
        provenanceCard.append(provenanceBlock(i18n, entry.key, entry));
      }
    }
    suiteChildren.push(provenanceCard);
  } else {
    suiteChildren.push(emptyMessage(i18n, "loading"));
  }
  section.append(pageSection({
    id: "policy-suite-status",
    title: i18n.t("policy-suite-card"),
    description: i18n.t("policy-intro"),
    children: suiteChildren,
  }));

  const policyEntries = state.explain?.entries.filter((entry) => entry.key.startsWith("policy.")) ?? [];
  if (policyEntries.length > 0) {
    section.append(pageSection({
      id: "policy-configuration",
      title: i18n.t("policy-config-card"),
      description: i18n.t("section-config-desc"),
      collapsed: true,
      children: [
        card(i18n.t("policy-config-card"), [
          table(
            i18n.t("policy-config-caption"),
            [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
            policyEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" → ")]),
          ),
        ]),
      ],
    }));
  }

  const entries = state.explain?.entries ?? [];
  const resilienceEntries = entries.filter(
    (entry) =>
      entry.key.startsWith("resilience.") ||
      entry.key.startsWith("contact.") ||
      entry.key.startsWith("store_forward."),
  );
  const transferEvents = state.events.filter((event) => event.transfer);
  const estimates = transferEvents.length > 0
    ? table(
        i18n.t("resilience-delivery-caption"),
        [
          i18n.t("transfer-id"),
          i18n.t("transfer-state"),
          i18n.t("transfer-progress"),
          i18n.t("resilience-eta"),
        ],
        transferEvents.map((event) => {
          const transfer = event.transfer;
          return [
            transfer?.transfer_id ?? "",
            transfer?.state ?? "",
            i18n.t("network-airtime-ms", {
              value: i18n.richNumber(transfer?.time_to_complete_ms ?? 0),
            }),
            i18n.relativeTime(event.timestamp_ms + (transfer?.time_to_complete_ms ?? 0), Date.now()),
          ];
        }),
      )
    : emptyMessage(i18n, "resilience-no-estimates");
  section.append(pageSection({
    id: "resilience-contact-plan",
    title: i18n.t("resilience-title"),
    description: i18n.t("resilience-intro"),
    children: [
      card(i18n.t("resilience-config-card"), [
        resilienceEntries.length === 0
          ? emptyMessage(i18n, "loading")
          : table(
              i18n.t("resilience-config-caption"),
              [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
              resilienceEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" → ")]),
            ),
      ]),
      card(i18n.t("resilience-estimates-card"), [estimates]),
    ],
  }));

  if (state.status) {
    section.append(pageSection({
      id: "resilience-contact-window",
      title: i18n.t("resilience-contact-card"),
      description: i18n.t("section-status-desc"),
      collapsed: true,
      children: [
        card(i18n.t("resilience-contact-card"), [
          definitionList([
            [
              i18n.t("resilience-contact-window"),
              state.status.contact_window_active
                ? i18n.t("contact-window-active")
                : i18n.t("contact-window-closed"),
            ],
            [i18n.t("overview-airtime"), i18n.percent(state.status.airtime_utilization_permille)],
          ]),
        ]),
      ],
    }));
  }
  return section;
}

function renderMessageTransportCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const transportMaxId = "messages-transport-max";
  const transportMax = el("input", {
    id: transportMaxId,
    type: "number",
    name: "message_transport_max_frames",
    ariaLabel: i18n.t("chat-transport-max-label"),
  });
  transportMax.min = "1";
  transportMax.max = "1024";
  bindTextDraft(transportMax, state.formDrafts.transportMaxFrames, (value) => {
    state.formDrafts.transportMaxFrames = value;
  });
  const transmitButton = el(
    "button",
    {
      type: "button",
      id: "messages-transmit-button",
      ariaLabel: i18n.t("chat-transport-transmit"),
    },
    [i18n.t("chat-transport-transmit")],
  );
  transmitButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const maxFrames = Number.parseInt(transportMax.value || "16", 10);
      if (!Number.isFinite(maxFrames) || maxFrames < 1 || maxFrames > 1024) {
        throw new Error(i18n.t("chat-transport-invalid"));
      }
      const response = await client.transmitMessages(Date.now(), maxFrames);
      state.transportLastResult = i18n.t("chat-transport-transmitted", {
        frames: i18n.richNumber(response.frames.length),
        remaining: i18n.richNumber(response.remaining),
      });
      ctx.setNotice(state.transportLastResult);
    });
  });
  const framesId = "messages-transport-frames";
  const framesInput = el("textarea", {
    id: framesId,
    name: "message_transport_frames",
    ariaLabel: i18n.t("chat-transport-frames-label"),
  });
  framesInput.rows = 4;
  framesInput.setAttribute("placeholder", i18n.t("chat-transport-frames-placeholder"));
  bindTextDraft(framesInput, state.formDrafts.transportFramesJson, (value) => {
    state.formDrafts.transportFramesJson = value;
  });
  const ingestButton = el(
    "button",
    {
      type: "button",
      id: "messages-ingest-button",
      class: "secondary-button",
      ariaLabel: i18n.t("chat-transport-ingest"),
    },
    [i18n.t("chat-transport-ingest")],
  );
  ingestButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      let parsed: unknown;
      try {
        parsed = JSON.parse(framesInput.value);
      } catch {
        throw new Error(i18n.t("chat-transport-invalid"));
      }
      if (!Array.isArray(parsed)) throw new Error(i18n.t("chat-transport-invalid"));
      const frames = parsed.map((item) => {
        if (!isRecordValue(item)) throw new Error(i18n.t("chat-transport-invalid"));
        const messageId = typeof item["message_id"] === "string" ? item["message_id"] : "";
        const source = typeof item["source"] === "string" ? item["source"] : "";
        const destination = typeof item["destination"] === "string" ? item["destination"] : "";
        const envelope = typeof item["envelope"] === "string" ? item["envelope"] : "";
        const rawBytes = Array.isArray(item["bytes"]) ? item["bytes"] : [];
        const bytes = rawBytes.map((byte) => (typeof byte === "number" && byte >= 0 && byte <= 255 ? byte : 0));
        if (!messageId || !source || !destination || !envelope) {
          throw new Error(i18n.t("chat-transport-invalid"));
        }
        return { message_id: messageId, source, destination, envelope, bytes };
      });
      const response = await client.ingestMessageFrames(frames, Date.now());
      state.transportLastResult = i18n.t("chat-transport-ingested", {
        accepted: i18n.richNumber(response.accepted),
        received: i18n.richNumber(response.received),
        relayed: i18n.richNumber(response.relayed),
        rejected: i18n.richNumber(response.rejected),
      });
      ctx.setNotice(state.transportLastResult);
    });
  });
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("chat-transport-desc")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: transportMaxId }, [i18n.t("chat-transport-max-label")]),
      transportMax,
    ]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(transmitButton, helpLink(i18n, "chat-transport-transmit", "control-message-transport")),
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: framesId }, [i18n.t("chat-transport-frames-label")]),
      framesInput,
    ]),
    el("div", { class: "action-row" }, [ingestButton]),
  ];
  if (state.transportLastResult.length > 0) {
    children.push(
      el("p", { class: "provenance-note", id: "chat-transport-result", role: "status" }, [
        state.transportLastResult,
      ]),
    );
  }
  const panel = card(i18n.t("chat-transport-title"), children, "card message-transport-card");
  panel.id = "message-transport-panel";
  return panel;
}

function renderDiagnostics(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "diagnostics-title", "diagnostics"));
  section.append(el("p", { class: "intro" }, [i18n.t("diagnostics-intro")]));
  const healthChildren: Array<Node | string | null | undefined> = [
    renderDiagnosticsSystemCard(ctx),
  ];
  const connectivityChildren: Array<Node | string | null | undefined> = [
    renderRadioCard(ctx),
    renderDiagnosticsMeshPathsCard(ctx),
    renderDiagnosticsResourceTransfersCard(ctx),
    renderDiagnosticsFastPathsCard(ctx),
  ];
  const privacyChildren: Array<Node | string | null | undefined> = [
    renderDiagnosticsTelemetryConsentCard(ctx),
    renderDiagnosticsTelemetryIngestCard(ctx),
  ];
  const supportChildren: Array<Node | string | null | undefined> = [
    renderDiagnosticsSupportInboxCard(ctx),
  ];
  const advancedChildren: Array<Node | string | null | undefined> = [
    renderDiagnosticsMetricsCard(ctx),
    renderDiagnosticsSourcesCard(ctx),
  ];

  const logBody = state.logs.length === 0
    ? emptyMessage(i18n)
    : table(
        i18n.t("diagnostics-qlog-caption"),
        [i18n.t("diagnostics-sequence"), i18n.t("diagnostics-time"), i18n.t("diagnostics-level"), i18n.t("diagnostics-message")],
        state.logs.map((line) => [
          i18n.richNumber(line.sequence),
          i18n.dateTime(line.timestamp_ms),
          line.level,
          line.message,
        ]),
      );
  advancedChildren.push(card(i18n.t("diagnostics-qlog"), [logBody]));

  const budgetRows: Array<Array<string>> = [];
  if (state.status) {
    budgetRows.push([
      i18n.t("overview-queue"),
      i18n.richNumber(state.status.queue_depth),
      i18n.t("overview-queue"),
    ]);
    budgetRows.push([
      i18n.t("diagnostics-airtime"),
      i18n.percent(state.status.airtime_utilization_permille),
      i18n.t("diagnostics-duty-cycle"),
    ]);
  }
  for (const entry of state.explain?.entries ?? []) {
    if (
      entry.key.startsWith("resilience.") ||
      entry.key.startsWith("store_forward.") ||
      entry.key.startsWith("airtime.")
    ) {
      budgetRows.push([entry.key, entry.value, entry.layers.join(" → ")]);
    }
  }
  advancedChildren.push(
    card(i18n.t("diagnostics-link-budget"), [
      budgetRows.length === 0
        ? emptyMessage(i18n, "loading")
        : table(
            i18n.t("diagnostics-link-budget-caption"),
            [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
            budgetRows,
          ),
    ]),
  );

  const leakButton = el(
    "button",
    {
      type: "button",
      id: "leak-test-button",
      ariaLabel: i18n.t("diagnostics-run-leak-test"),
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-run-leak-test")],
  );
  leakButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const report = await ctx.client.leakTest();
      state.leakTest = report.passed ? "clean" : "leaking";
      state.leakDetail = report.checks
        .map((check) => `${check.name}: ${check.detail}`)
        .join("; ");
      ctx.setNotice(
        report.passed ? i18n.t("diagnostics-leak-clean") : i18n.t("diagnostics-leak-leaking"),
      );
    });
  });
  supportChildren.push(
    card(i18n.t("diagnostics-leak-test"), [
      el("p", {}, [
        state.leakTest === "clean"
          ? i18n.t("diagnostics-leak-clean")
          : state.leakTest === "leaking"
            ? i18n.t("diagnostics-leak-leaking")
            : i18n.t("diagnostics-leak-not-run"),
      ]),
      state.leakDetail ? el("p", { class: "leak-detail" }, [state.leakDetail]) : null,
      el("div", { class: "action-row" }, [
        buttonWithHelp(leakButton, helpLink(i18n, "diagnostics-run-leak-test", "control-leak-test")),
      ]),
    ]),
  );

  // support bundle review and write
  supportChildren.push(renderSupportBundleCard(ctx));

  const inspect = el(
    "button",
    {
      type: "button",
      id: "doctor-inspect",
      ariaLabel: i18n.t("diagnostics-doctor-inspect"),
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-doctor-inspect")],
  );
  inspect.addEventListener("click", () => {
    void runAction(ctx, async () => {
      state.doctor = await client.doctor(false);
      ctx.setNotice(i18n.t("diagnostics-doctor-ready"));
    });
  });
  const repair = el(
    "button",
    {
      type: "button",
      id: "doctor-repair",
      class: "danger-button",
      ariaLabel: i18n.t("diagnostics-doctor-repair"),
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-doctor-repair")],
  );
  repair.addEventListener("click", () => {
    void runAction(ctx, async () => {
      state.doctor = await client.doctor(true);
      ctx.setNotice(i18n.t("diagnostics-doctor-repaired"));
    });
  });
  const doctorBody = state.doctor
    ? definitionList([
        [i18n.t("diagnostics-healthy"), state.doctor.healthy ? i18n.t("yes") : i18n.t("no")],
        [
          i18n.t("diagnostics-restored"),
          state.doctor.restored_from_journal
            ? i18n.t("yes")
            : i18n.t("no"),
        ],
        [
          i18n.t("diagnostics-restored-generation"),
          i18n.richNumber(state.doctor.restored_generation),
        ],
        [
          i18n.t("diagnostics-orphan-routes"),
          state.doctor.orphan_routes_removed.join(", ") || "—",
        ],
      ])
    : el("p", {}, [i18n.t("diagnostics-doctor-not-run")]);
  supportChildren.push(
    card(i18n.t("diagnostics-doctor"), [
      doctorBody,
      el("div", { class: "action-row" }, [
        buttonWithHelp(inspect, helpLink(i18n, "diagnostics-doctor-inspect", "control-doctor")),
      ]),
      el("div", { class: "action-row" }, [
        buttonWithHelp(repair, helpLink(i18n, "diagnostics-doctor-repair", "control-doctor")),
      ]),
    ]),
  );

  advancedChildren.push(renderUpdateCard(ctx));
  advancedChildren.push(renderMessageTransportCard(ctx));
  section.append(pageSection({
    id: "diagnostics-system",
    title: i18n.t("diagnostics-system"),
    description: i18n.t("diagnostics-intro"),
    children: healthChildren,
  }));
  section.append(pageSection({
    id: "diagnostics-connectivity",
    title: i18n.t("diagnostics-connectivity-title"),
    description: i18n.t("diagnostics-connectivity-desc"),
    collapsed: true,
    children: connectivityChildren,
  }));
  section.append(pageSection({
    id: "diagnostics-privacy",
    title: i18n.t("diagnostics-privacy-title"),
    description: i18n.t("diagnostics-privacy-desc"),
    children: privacyChildren,
  }));
  section.append(pageSection({
    id: "diagnostics-support",
    title: i18n.t("diagnostics-support-title"),
    description: i18n.t("diagnostics-support-desc"),
    children: supportChildren,
  }));
  section.append(pageSection({
    id: "diagnostics-advanced",
    title: i18n.t("diagnostics-advanced-title"),
    description: i18n.t("section-advanced-desc"),
    collapsed: true,
    children: advancedChildren,
  }));
  return section;
}

function renderRadioCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const snapshot = state.diagnostics;
  const children: Array<Node | string | null | undefined> = [];
  if (!snapshot) {
    children.push(emptyMessage(i18n, "loading"));
  } else {
    const radio = snapshot.subsystems.find((subsystem) => subsystem.name === "radio");
    const metric = (name: string): string =>
      snapshot.metrics.find((entry) => entry.name === name)?.value ?? "—";
    if (radio) {
      children.push(
        definitionList([
          [i18n.t("settings-key"), radio.status],
          [i18n.t("settings-value"), radio.detail],
          [i18n.t("diagnostics-radio-attached"), metric("daemon_radio_attached")],
          [i18n.t("diagnostics-radio-tx"), metric("daemon_radio_tx_frames")],
          [i18n.t("diagnostics-radio-rx"), metric("daemon_radio_rx_frames")],
          [i18n.t("diagnostics-radio-tx-errors"), metric("daemon_radio_tx_errors")],
          [i18n.t("diagnostics-radio-rx-dropped"), metric("daemon_radio_rx_dropped")],
        ]),
        el("p", {}, [
          el("a", { class: "inline-link", href: "#/settings", ariaLabel: i18n.t("chat-settings-link") }, [
            i18n.t("chat-settings-link"),
          ]),
        ]),
      );
    } else {
      children.push(emptyMessage(i18n));
    }
    const entries = (state.explain?.entries ?? []).filter((entry) => entry.key.startsWith("radio."));
    if (entries.length > 0) {
      children.push(
        table(
          i18n.t("radio-card-caption"),
          [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
          entries.map((entry) => [entry.key, entry.value, entry.layers.join(" → ")]),
        ),
      );
    }
  }
  return card(i18n.t("radio-card"), children);
}

function renderDiagnosticsSystemCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const snapshot = state.diagnostics;
  const children: Array<Node | string | null | undefined> = [];
  if (!snapshot) {
    children.push(emptyMessage(i18n, "loading"));
  } else {
    if (snapshot.service) {
      const service = snapshot.service;
      children.push(
        el("h3", {}, [i18n.t("diagnostics-service")]),
        definitionList([
          [i18n.t("settings-key"), `${service.name} ${service.version}`],
          [i18n.t("overview-role"), service.role],
          [i18n.t("diagnostics-process"), `${i18n.richNumber(service.pid)} · ${service.target}`],
          [i18n.t("diagnostics-state-dir"), service.state_dir || "—"],
          [i18n.t("overview-generation"), i18n.richNumber(snapshot.config_generation)],
          [i18n.t("diagnostics-workloads-count"), i18n.richNumber(snapshot.workload_count)],
          [i18n.t("diagnostics-subscribers"), i18n.richNumber(snapshot.subscriber_count)],
          [i18n.t("diagnostics-telemetry"), service.telemetry_mode],
          [
            i18n.t("diagnostics-qlog-counters"),
            `${i18n.richNumber(snapshot.qlog_retained_records)} / ${i18n.bytes(snapshot.qlog_retained_bytes)} · anomalies ${i18n.richNumber(snapshot.qlog_anomaly_records)}`,
          ],
        ]),
      );
    }
    if (snapshot.update) {
      const update = snapshot.update;
      children.push(
        el("h3", {}, [i18n.t("diagnostics-update")]),
        definitionList([
          [i18n.t("diagnostics-update-channel"), update.allowed_channel || "—"],
          [i18n.t("diagnostics-update-slot"), update.active_slot || "—"],
          [i18n.t("diagnostics-update-release-id"), update.active_release_id || "—"],
          [i18n.t("diagnostics-update-stored-counter"), i18n.richNumber(update.stored_counter)],
          [i18n.t("diagnostics-update-source"), update.source_configured ? i18n.t("yes") : i18n.t("no")],
        ]),
      );
    }
    children.push(
      el("h3", {}, [i18n.t("diagnostics-subsystems")]),
      snapshot.subsystems.length === 0
        ? emptyMessage(i18n, "diagnostics-none")
        : table(
            i18n.t("diagnostics-subsystems"),
            [i18n.t("diagnostics-subsystem"), i18n.t("diagnostics-status"), i18n.t("diagnostics-detail")],
            snapshot.subsystems.map((subsystem) => [subsystem.name, subsystem.status, subsystem.detail]),
          ),
    );
  }
  return card(i18n.t("diagnostics-system"), children);
}

function renderDiagnosticsFastPathsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const sessions = state.diagnostics?.fast_path_sessions ?? [];
  if (sessions.length === 0) {
    return card(i18n.t("diagnostics-fastpath-sessions"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  return card(i18n.t("diagnostics-fastpath-sessions"), [
    table(
      i18n.t("diagnostics-fastpath-caption"),
      [
        i18n.t("diagnostics-fastpath-session"),
        i18n.t("diagnostics-fastpath-path"),
        i18n.t("diagnostics-fastpath-remote"),
        i18n.t("diagnostics-fastpath-tun"),
        i18n.t("diagnostics-fastpath-datagrams"),
      ],
      sessions.map((session) => [
        session.session_id,
        session.path,
        session.remote,
        session.tun_attached ? `${i18n.t("yes")} (${session.tun_mtu})` : i18n.t("no"),
        `${session.datagrams_to_quic}/${session.datagrams_from_quic}`,
      ]),
    ),
  ]);
}

function renderDiagnosticsMeshPathsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const paths = state.diagnostics?.mesh_paths ?? [];
  if (paths.length === 0) {
    return card(i18n.t("diagnostics-mesh-paths"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  return card(i18n.t("diagnostics-mesh-paths"), [
    table(
      i18n.t("diagnostics-mesh-paths-caption"),
      [
        i18n.t("diagnostics-mesh-destination"),
        i18n.t("diagnostics-mesh-next-hop"),
        i18n.t("diagnostics-mesh-interface"),
        i18n.t("diagnostics-mesh-hops"),
        i18n.t("diagnostics-mesh-expires"),
      ],
      paths.map((path) => [
        path.destination,
        path.next_hop,
        String(path.interface_id),
        String(path.hops),
        String(path.expires_at_ms),
      ]),
    ),
  ]);
}

function renderDiagnosticsResourceTransfersCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const transfers = state.diagnostics?.resource_transfers ?? [];
  if (transfers.length === 0) {
    return card(i18n.t("diagnostics-resource-transfers"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  return card(i18n.t("diagnostics-resource-transfers"), [
    table(
      i18n.t("diagnostics-resource-transfers-caption"),
      [
        i18n.t("diagnostics-resource-id"),
        i18n.t("diagnostics-resource-direction"),
        i18n.t("diagnostics-resource-state"),
        i18n.t("diagnostics-resource-progress"),
        i18n.t("diagnostics-resource-bytes"),
      ],
      transfers.map((transfer) => [
        transfer.resource_id,
        transfer.direction,
        transfer.state,
        `${transfer.chunks_received}/${transfer.chunks_total}`,
        `${transfer.bytes_received}/${transfer.total_bytes}`,
      ]),
    ),
  ]);
}

function renderDiagnosticsTelemetryConsentCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const consent = state.diagnostics?.telemetry_consent;
  const nowMs = Date.now();
  const defaultPublicFields =
    "protocol_version,platform_family,interface_class,uptime_bucket,peer_count_bucket,path_types,delivered_count,dropped_count";
  const existingFields = (consent?.public_fields ?? []).join(",");
  const activeExpiry =
    consent && consent.active && consent.expires_at_ms > nowMs
      ? consent.expires_at_ms
      : nowMs + 30 * 24 * 3_600_000;
  const defaultDraft: TelemetryConsentDraft = {
    privateExport: consent?.private_export ?? false,
    publicPublish: consent?.public_publish ?? false,
    publicFields: existingFields || defaultPublicFields,
    expiresAtMs: String(activeExpiry),
    passphrase: "",
  };
  const draft = state.telemetryDraft ?? defaultDraft;
  const updateDraft = (patch: Partial<TelemetryConsentDraft>): void => {
    state.telemetryDraft = { ...(state.telemetryDraft ?? draft), ...patch };
  };
  const privateId = "telemetry-private-export";
  const privateCheckbox = el("input", {
    id: privateId,
    type: "checkbox",
    name: "telemetry_private_export",
    ariaLabel: i18n.t("diagnostics-telemetry-enable-private"),
  });
  privateCheckbox.checked = draft.privateExport;
  privateCheckbox.addEventListener("change", () => {
    updateDraft({ privateExport: privateCheckbox.checked });
  });
  const publicId = "telemetry-public-publish";
  const publicCheckbox = el("input", {
    id: publicId,
    type: "checkbox",
    name: "telemetry_public_publish",
    ariaLabel: i18n.t("diagnostics-telemetry-enable-public"),
  });
  publicCheckbox.checked = draft.publicPublish;
  const fieldsInput = el("input", {
    id: "telemetry-public-fields",
    type: "text",
    name: "telemetry_public_fields",
    ariaLabel: i18n.t("diagnostics-telemetry-fields-input"),
  });
  fieldsInput.value = draft.publicFields;
  publicCheckbox.addEventListener("change", () => {
    let nextFields = state.telemetryDraft?.publicFields ?? draft.publicFields;
    if (publicCheckbox.checked && nextFields.trim().length === 0) {
      nextFields = defaultPublicFields;
      fieldsInput.value = nextFields;
      updateDraft({ publicPublish: true, publicFields: nextFields });
      return;
    }
    updateDraft({ publicPublish: publicCheckbox.checked });
  });
  fieldsInput.addEventListener("input", () => {
    updateDraft({ publicFields: fieldsInput.value });
  });
  const expiresInput = el("input", {
    id: "telemetry-expires-at",
    type: "number",
    name: "telemetry_expires_at_ms",
    ariaLabel: i18n.t("diagnostics-telemetry-expires-at"),
  });
  expiresInput.value = draft.expiresAtMs;
  expiresInput.addEventListener("input", () => {
    updateDraft({ expiresAtMs: expiresInput.value });
  });
  const passphraseInput = el("input", {
    id: "telemetry-step-up-passphrase",
    type: "password",
    name: "telemetry_step_up_passphrase",
    ariaLabel: i18n.t("diagnostics-telemetry-passphrase"),
  });
  passphraseInput.setAttribute("autocomplete", "current-password");
  passphraseInput.value = draft.passphrase;
  passphraseInput.addEventListener("input", () => {
    updateDraft({ passphrase: passphraseInput.value });
  });
  const enrollButton = el(
    "button",
    {
      type: "button",
      class: "secondary-button",
      id: "telemetry-step-up-enroll",
      ariaLabel: i18n.t("diagnostics-telemetry-enroll"),
    },
    [i18n.t("diagnostics-telemetry-enroll")],
  );
  enrollButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.telemetryDraft ?? draft;
      if (current.passphrase.length < 8) {
        throw new Error(i18n.t("diagnostics-telemetry-passphrase-required"));
      }
      await workflowCall("telemetry.enroll", { passphrase: current.passphrase });
      ctx.setNotice(i18n.t("diagnostics-telemetry-enrolled"));
    });
  });
  const grantButton = el(
    "button",
    {
      type: "button",
      id: "telemetry-consent-grant",
      ariaLabel: i18n.t("diagnostics-telemetry-grant"),
    },
    [i18n.t("diagnostics-telemetry-grant")],
  );
  const revokeButton = el(
    "button",
    {
      type: "button",
      id: "telemetry-consent-revoke",
      class: "danger-button",
      ariaLabel: i18n.t("diagnostics-telemetry-revoke"),
    },
    [i18n.t("diagnostics-telemetry-revoke")],
  );
  grantButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.telemetryDraft ?? draft;
      const expiresAtMs = Number.parseInt(current.expiresAtMs, 10);
      if (!Number.isFinite(expiresAtMs)) {
        throw new Error(i18n.t("diagnostics-telemetry-expires-at"));
      }
      const fields = current.publicFields
        .split(",")
        .map((field) => field.trim())
        .filter((field) => field.length > 0);
      if (!current.privateExport && !current.publicPublish) {
        throw new Error(i18n.t("diagnostics-telemetry-step-up-required"));
      }
      if (current.publicPublish && fields.length === 0) {
        throw new Error(i18n.t("diagnostics-telemetry-fields-required"));
      }
      if (current.passphrase.length === 0) {
        throw new Error(i18n.t("diagnostics-telemetry-passphrase-required"));
      }
      const durationSecs = Math.min(
        90 * 24 * 3600,
        Math.max(60, Math.round((expiresAtMs - Date.now()) / 1000)),
      );
      const updated = await workflowCall<{
        active: boolean;
        private_export: boolean;
        public_publish: boolean;
        public_fields: string[];
        expires_at_ms: number;
        digest_hex: string;
      }>("telemetry.grant", {
        passphrase: current.passphrase,
        private_export: current.privateExport,
        public_publish: current.publicPublish,
        public_fields: fields,
        duration_secs: durationSecs,
      });
      state.diagnostics = state.diagnostics
        ? { ...state.diagnostics, telemetry_consent: updated }
        : state.diagnostics;
      state.telemetryDraft = null;
      ctx.setNotice(i18n.t("diagnostics-telemetry-granted"));
    });
  });
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const updated = await workflowCall<{
        active: boolean;
        private_export: boolean;
        public_publish: boolean;
        public_fields: string[];
        expires_at_ms: number;
        digest_hex: string;
      }>("telemetry.revoke", {});
      state.diagnostics = state.diagnostics
        ? { ...state.diagnostics, telemetry_consent: updated }
        : state.diagnostics;
      state.telemetryDraft = null;
      ctx.setNotice(i18n.t("diagnostics-telemetry-revoked"));
    });
  });
  const consentChildren: Array<Node | string | null | undefined> = [
    definitionList([
      [i18n.t("diagnostics-telemetry-active"), consent?.active ? i18n.t("yes") : i18n.t("no")],
      [i18n.t("diagnostics-telemetry-private"), consent?.private_export ? i18n.t("yes") : i18n.t("no")],
      [i18n.t("diagnostics-telemetry-public"), consent?.public_publish ? i18n.t("yes") : i18n.t("no")],
      [i18n.t("diagnostics-telemetry-fields"), consent?.public_fields.join(", ") || "—"],
      [i18n.t("diagnostics-telemetry-expires"), String(consent?.expires_at_ms ?? 0)],
      [i18n.t("diagnostics-telemetry-digest"), consent?.digest_hex || "—"],
    ]),
    el("h3", {}, [i18n.t("diagnostics-telemetry-grant")]),
    el("div", { class: "form-row" }, [
      el("div", { class: "form-row" }, [
        privateCheckbox,
        el("label", { class: "field-label", for: privateId }, [
          i18n.t("diagnostics-telemetry-enable-private"),
        ]),
      ]),
      el("div", { class: "form-row" }, [
        publicCheckbox,
        el("label", { class: "field-label", for: publicId }, [
          i18n.t("diagnostics-telemetry-enable-public"),
        ]),
      ]),
    ]),
    el("div", { class: "form-row" }, [fieldsInput, expiresInput]),
    el("div", { class: "form-row" }, [
      passphraseInput,
      enrollButton,
    ]),
    el("p", { class: "explainer" }, [i18n.t("diagnostics-telemetry-step-up")]),
    el("div", { class: "action-row" }, [grantButton, revokeButton]),
  ];
  return el("section", { class: "card telemetry-consent-card" }, [
    el("h2", { class: "card-title" }, [
      i18n.t("diagnostics-telemetry-consent"),
      " ",
      helpLink(i18n, "diagnostics-telemetry-consent", "control-telemetry-consent"),
    ]),
    ...consentChildren,
  ]);
}

function renderDiagnosticsTelemetryIngestCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const ingest = state.diagnostics?.telemetry_ingest;
  if (!ingest) {
    return card(i18n.t("diagnostics-telemetry-ingest"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  return card(i18n.t("diagnostics-telemetry-ingest"), [
    definitionList([
      [i18n.t("diagnostics-telemetry-ingest-running"), ingest.running ? i18n.t("yes") : i18n.t("no")],
      [i18n.t("diagnostics-telemetry-ingest-listen"), ingest.listen],
      [i18n.t("diagnostics-telemetry-ingest-window"), String(ingest.window_ms)],
      [i18n.t("diagnostics-telemetry-ingest-threshold"), String(ingest.threshold)],
      [i18n.t("diagnostics-telemetry-ingest-requests"), String(ingest.requests)],
      [i18n.t("diagnostics-telemetry-ingest-accepted"), String(ingest.accepted)],
      [i18n.t("diagnostics-telemetry-ingest-rejected"), String(ingest.rejected)],
    ]),
  ]);
}

function renderDiagnosticsSupportInboxCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const inbox = state.diagnostics?.support_inbox;
  if (!inbox) {
    return card(i18n.t("diagnostics-support-inbox"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  const defaultDraft: SupportInboxDraft = {
    inviteRecipient: "",
    inviteCode: "123456",
    inviteTtlHours: "24",
    inviteMessageHex: "",
    readerId: "",
    readerScopes: "list,read",
    readerTtlHours: "24",
    bundleId: "",
  };
  const draft = state.supportInboxDraft ?? defaultDraft;
  const updateDraft = (patch: Partial<SupportInboxDraft>): void => {
    state.supportInboxDraft = { ...(state.supportInboxDraft ?? draft), ...patch };
  };
  const recipientInput = el("input", {
    id: "support-invite-recipient",
    type: "text",
    name: "support_invite_recipient",
    ariaLabel: i18n.t("diagnostics-support-recipient"),
  });
  recipientInput.value = draft.inviteRecipient;
  recipientInput.addEventListener("input", () => {
    updateDraft({ inviteRecipient: recipientInput.value });
  });
  const codeInput = el("input", {
    id: "support-invite-code",
    type: "number",
    name: "support_invite_code",
    ariaLabel: i18n.t("diagnostics-support-code"),
  });
  codeInput.value = draft.inviteCode;
  codeInput.addEventListener("input", () => {
    updateDraft({ inviteCode: codeInput.value });
  });
  const inviteTtlInput = el("input", {
    id: "support-invite-ttl",
    type: "number",
    name: "support_invite_ttl_hours",
    ariaLabel: i18n.t("diagnostics-support-ttl-hours"),
  });
  inviteTtlInput.value = draft.inviteTtlHours;
  inviteTtlInput.addEventListener("input", () => {
    updateDraft({ inviteTtlHours: inviteTtlInput.value });
  });
  const inviteButton = el(
    "button",
    { type: "button", id: "support-invite-create", ariaLabel: i18n.t("diagnostics-support-invite-create") },
    [i18n.t("diagnostics-support-invite-create")],
  );
  inviteButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.supportInboxDraft ?? draft;
      const recipient = current.inviteRecipient.trim();
      if (!recipient) throw new Error(i18n.t("diagnostics-support-recipient"));
      const code = Number.parseInt(current.inviteCode, 10) || 0;
      const hours = Math.max(1, Number.parseInt(current.inviteTtlHours, 10) || 1);
      const created = await client.createSupportInvite(recipient, code, hours * 3600);
      if (created.inbox) state.diagnostics = state.diagnostics ? { ...state.diagnostics, support_inbox: created.inbox } : state.diagnostics;
      updateDraft({ inviteMessageHex: created.invite_message_hex ?? "" });
      ctx.setNotice(`${i18n.t("diagnostics-support-invite-created")}: ${created.id}`);
    });
  });

  const readerInput = el("input", {
    id: "support-reader-id",
    type: "text",
    name: "support_reader_id",
    ariaLabel: i18n.t("diagnostics-support-reader-id"),
  });
  readerInput.value = draft.readerId;
  readerInput.addEventListener("input", () => {
    updateDraft({ readerId: readerInput.value });
  });
  const scopesInput = el("input", {
    id: "support-reader-scopes",
    type: "text",
    name: "support_reader_scopes",
    ariaLabel: i18n.t("diagnostics-support-reader-scopes"),
  });
  scopesInput.value = draft.readerScopes;
  scopesInput.addEventListener("input", () => {
    updateDraft({ readerScopes: scopesInput.value });
  });
  const readerTtlInput = el("input", {
    id: "support-reader-ttl",
    type: "number",
    name: "support_reader_ttl_hours",
    ariaLabel: i18n.t("diagnostics-support-ttl-hours"),
  });
  readerTtlInput.value = draft.readerTtlHours;
  readerTtlInput.addEventListener("input", () => {
    updateDraft({ readerTtlHours: readerTtlInput.value });
  });
  const authorizeButton = el(
    "button",
    { type: "button", id: "support-reader-authorize", ariaLabel: i18n.t("diagnostics-support-reader-authorize") },
    [i18n.t("diagnostics-support-reader-authorize")],
  );
  const revokeButton = el(
    "button",
    { type: "button", id: "support-reader-revoke", class: "danger-button", ariaLabel: i18n.t("diagnostics-support-reader-revoke") },
    [i18n.t("diagnostics-support-reader-revoke")],
  );
  authorizeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n.t("diagnostics-support-reader-id"));
      const scopes = current.readerScopes
        .split(",")
        .map((scope) => scope.trim())
        .filter((scope) => scope.length > 0);
      const hours = Math.max(1, Number.parseInt(current.readerTtlHours, 10) || 1);
      const authorized = await client.authorizeSupportReader(reader, scopes, hours * 3600);
      if (authorized.inbox) state.diagnostics = state.diagnostics ? { ...state.diagnostics, support_inbox: authorized.inbox } : state.diagnostics;
      ctx.setNotice(`${i18n.t("diagnostics-support-reader-authorized")}: ${authorized.id}`);
    });
  });
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n.t("diagnostics-support-reader-id"));
      const revoked = await client.revokeSupportReader(reader);
      if (revoked.inbox) state.diagnostics = state.diagnostics ? { ...state.diagnostics, support_inbox: revoked.inbox } : state.diagnostics;
      ctx.setNotice(`${i18n.t("diagnostics-support-reader-revoked")}: ${revoked.id}`);
    });
  });

  const bundleInput = el("input", {
    id: "support-bundle-id",
    type: "text",
    name: "support_bundle_id",
    ariaLabel: i18n.t("diagnostics-support-bundle-id"),
  });
  bundleInput.value = draft.bundleId;
  bundleInput.addEventListener("input", () => {
    updateDraft({ bundleId: bundleInput.value });
  });
  const listBundlesButton = el(
    "button",
    { type: "button", id: "support-bundle-list", ariaLabel: i18n.t("diagnostics-support-bundle-list") },
    [i18n.t("diagnostics-support-bundle-list")],
  );
  const readBundleButton = el(
    "button",
    { type: "button", id: "support-bundle-read", ariaLabel: i18n.t("diagnostics-support-bundle-read") },
    [i18n.t("diagnostics-support-bundle-read")],
  );
  listBundlesButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n.t("diagnostics-support-reader-id"));
      const response = await client.listSupportBundles(reader);
      state.supportBundles = response.bundles;
      ctx.setNotice(`${i18n.t("diagnostics-support-bundle-list")}: ${response.bundles.length}`);
    });
  });
  readBundleButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      const bundle = current.bundleId.trim();
      if (!reader) throw new Error(i18n.t("diagnostics-support-reader-id"));
      if (!bundle) throw new Error(i18n.t("diagnostics-support-bundle-id"));
      state.supportAgentBundle = await client.readSupportBundleAsAgent(reader, bundle);
      ctx.setNotice(i18n.t("diagnostics-support-bundle-read"));
    });
  });
  const bundleChildren: Array<Node | string | null | undefined> = [
    definitionList([
      [i18n.t("diagnostics-support-inbox-id"), inbox.inbox_id],
      [i18n.t("diagnostics-support-pending"), String(inbox.pending_bundles)],
      [i18n.t("diagnostics-support-invites"), String(inbox.active_invites)],
      [i18n.t("diagnostics-support-readers"), String(inbox.authorized_readers)],
    ]),
    el("h3", {}, [i18n.t("diagnostics-support-invite-create")]),
    el("div", { class: "form-row" }, [recipientInput, codeInput, inviteTtlInput, inviteButton]),
    ...(draft.inviteMessageHex
      ? [
          el("label", { class: "field-label", for: "support-invite-message" }, [
            i18n.t("diagnostics-support-invite-message"),
          ]),
          el("textarea", {
            id: "support-invite-message",
            ariaLabel: i18n.t("diagnostics-support-invite-message"),
            readOnly: true,
            value: draft.inviteMessageHex,
          }),
        ]
      : []),
    el("h3", {}, [i18n.t("diagnostics-support-reader-authorize")]),
    el("div", { class: "form-row" }, [readerInput, scopesInput, readerTtlInput, authorizeButton, revokeButton]),
    el("h3", {}, [i18n.t("diagnostics-support-bundle-list")]),
    el("div", { class: "form-row" }, [bundleInput, listBundlesButton, readBundleButton]),
  ];
  if (state.supportBundles.length > 0) {
    bundleChildren.push(
      table(
        i18n.t("diagnostics-support-bundle-list"),
        [
          i18n.t("diagnostics-support-bundle-id"),
          i18n.t("diagnostics-support-bundle-sender"),
          i18n.t("diagnostics-support-bundle-size"),
          i18n.t("diagnostics-support-bundle-read-state"),
        ],
        state.supportBundles.map((bundle) => [
          bundle.bundle_id,
          bundle.sender,
          String(bundle.package_size),
          bundle.read ? i18n.t("yes") : i18n.t("no"),
        ]),
      ),
    );
  }
  if (state.supportAgentBundle) {
    const envelope = state.supportAgentBundle;
    bundleChildren.push(
      el("div", { class: "plan-result", id: "support-agent-bundle" }, [
        el("h3", {}, [i18n.t("diagnostics-support-bundle-envelope")]),
        definitionList([
          [i18n.t("diagnostics-support-bundle-id"), envelope.bundle_id],
          [i18n.t("diagnostics-support-bundle-digest"), envelope.package_digest_hex],
          [i18n.t("diagnostics-support-bundle-untrusted"), envelope.content_untrusted ? i18n.t("yes") : i18n.t("no")],
          [i18n.t("diagnostics-support-bundle-tools"), envelope.tool_calls_allowed ? i18n.t("yes") : i18n.t("no")],
          [i18n.t("diagnostics-support-bundle-respond"), envelope.respond_allowed ? i18n.t("yes") : i18n.t("no")],
          [i18n.t("diagnostics-support-bundle-notice"), envelope.notice],
        ]),
      ]),
    );
  }
  return card(i18n.t("diagnostics-support-inbox"), bundleChildren);
}

function renderDiagnosticsMetricsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const metrics = state.diagnostics?.metrics ?? [];
  if (metrics.length === 0) {
    return card(i18n.t("diagnostics-metrics"), [emptyMessage(i18n, "diagnostics-none")]);
  }
  return card(i18n.t("diagnostics-metrics"), [
    table(
      i18n.t("diagnostics-metrics-caption"),
      [
        i18n.t("diagnostics-metric"),
        i18n.t("diagnostics-labels"),
        i18n.t("settings-kind"),
        i18n.t("settings-value"),
      ],
      metrics.map((metric) => [
        metric.name,
        metric.labels.map((label) => `${label.key}=${label.value}`).join(", ") || "—",
        metric.kind,
        metric.value,
      ]),
    ),
  ]);
}

function renderDiagnosticsSourcesCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "explainer" }, [i18n.t("diagnostics-sources-intro")]),
  ];
  if (state.shellDiagnostics) {
    const shell = state.shellDiagnostics;
    children.push(
      el("h3", {}, [i18n.t("diagnostics-shell")]),
      definitionList([
        [i18n.t("settings-key"), `${shell.name} ${shell.version}`],
        [i18n.t("diagnostics-process"), shell.target],
        [i18n.t("overview-role"), shell.role],
        [i18n.t("diagnostics-state-dir"), shell.state_dir],
        [i18n.t("diagnostics-session-file"), shell.session_file],
        [i18n.t("diagnostics-probes-count"), i18n.richNumber(shell.diagnostic_probe_count)],
      ]),
    );
  }
  children.push(el("h3", {}, [i18n.t("diagnostics-probes")]));
  if (state.diagnosticProbes.length === 0) {
    children.push(el("p", { class: "empty" }, [i18n.t("diagnostics-no-probes")]));
  } else {
    children.push(
      table(
        i18n.t("diagnostics-probes"),
        [
          i18n.t("diagnostics-probe"),
          i18n.t("diagnostics-status"),
          i18n.t("diagnostics-detail"),
        ],
        state.diagnosticProbes.map((probe) => [
          probe.name,
          probe.ok ? `${i18n.t("yes")} (${i18n.richNumber(probe.status)})` : probe.error || `${i18n.t("no")} (${i18n.richNumber(probe.status)})`,
          probe.payload.slice(0, 160) || probe.url,
        ]),
      ),
    );
  }
  return card(i18n.t("diagnostics-sources"), children);
}

function renderSupportBundleCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const reviewerId = "support-bundle-reviewer";
  const reviewerInput = el("input", {
    id: reviewerId,
    type: "text",
    name: "support_bundle_reviewer",
    ariaLabel: i18n.t("diagnostics-support-reviewer"),
  });
  reviewerInput.value = state.supportReviewer;
  const prepareButton = el(
    "button",
    {
      type: "button",
      id: "support-bundle-prepare",
      ariaLabel: i18n.t("diagnostics-support-prepare"),
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-support-prepare")],
  );
  const writeButton = el(
    "button",
    {
      type: "button",
      id: "support-bundle-write",
      class: "danger-button",
      ariaLabel: i18n.t("diagnostics-support-write"),
      disabled: true,
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-support-write")],
  );
  const refreshWriteDisabled = (): void => {
    writeButton.disabled = !(
      state.supportPreview &&
      reviewerInput.value.trim().length > 0
    );
  };
  reviewerInput.addEventListener("input", () => {
    state.supportReviewer = reviewerInput.value;
    refreshWriteDisabled();
  });
  prepareButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const preview = await client.prepareSupportBundle();
      state.supportPreview = preview;
      state.supportWrite = null;
      ctx.setNotice(i18n.t("diagnostics-support-preview-ready"));
    });
  });
  writeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!state.supportPreview) throw new Error(i18n.t("diagnostics-support-preview-required"));
      const reviewer = reviewerInput.value.trim();
      if (!reviewer) throw new Error(i18n.t("diagnostics-support-reviewer-required"));
      const written = await client.writeSupportBundle(
        reviewer,
        state.supportPreview.digest_hex,
        `ui-support-bundle-${state.supportPreview.digest_hex}`,
      );
      state.supportWrite = written;
      state.supportReviewer = reviewer;
      ctx.setNotice(i18n.t("diagnostics-support-written-ready"));
    });
  });
  refreshWriteDisabled();
  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "explainer" }, [i18n.t("diagnostics-redacted")]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(prepareButton, helpLink(i18n, "diagnostics-support-prepare", "control-support-bundle")),
    ]),
  ];
  if (state.supportPreview) {
    const preview = state.supportPreview;
    const redactionCount = preview.redactions?.total_occurrences ?? 0;
    children.push(
      el("div", { class: "plan-result", id: "support-bundle-preview" }, [
        el("h3", {}, [i18n.t("diagnostics-support-preview")]),
        definitionList([
          [i18n.t("diagnostics-support-digest"), preview.digest_hex],
          [i18n.t("diagnostics-support-artifacts"), preview.artifact_names.join(", ")],
          [i18n.t("diagnostics-support-redactions"), i18n.richNumber(redactionCount)],
          [i18n.t("diagnostics-support-ready"), preview.ready_for_approval ? i18n.t("yes") : i18n.t("no")],
        ]),
      ]),
    );
  }
  children.push(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: reviewerId }, [i18n.t("diagnostics-support-reviewer")]),
      reviewerInput,
      helpLink(i18n, "diagnostics-support-reviewer", "control-support-bundle"),
    ]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(writeButton, helpLink(i18n, "diagnostics-support-write", "control-support-bundle")),
    ]),
  );
  if (state.supportWrite) {
    const written = state.supportWrite;
    children.push(
      el("div", { class: "plan-result", id: "support-bundle-written" }, [
        el("h3", {}, [i18n.t("diagnostics-support-written")]),
        definitionList([
          [i18n.t("diagnostics-support-output"), written.output_dir],
          [i18n.t("diagnostics-support-manifest"), written.manifest_path],
          [i18n.t("diagnostics-support-digest"), written.digest_hex],
          [i18n.t("diagnostics-support-reviewer"), written.reviewer],
        ]),
      ]),
    );
  }
  return card(i18n.t("diagnostics-support-bundle"), children);
}

function renderUpdateCard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const manifestId = "update-manifest-json";
  const manifestInput = el("textarea", {
    id: manifestId,
    name: "signed_manifest_json",
    ariaLabel: i18n.t("diagnostics-update-manifest"),
    ariaRequired: true,
    data: { helpAnchor: "diagnostics" },
  });
  manifestInput.rows = 8;
  manifestInput.value = state.updateManifest;

  const manifestUrlId = "update-manifest-url";
  const manifestUrlInput = el("input", {
    id: manifestUrlId,
    type: "text",
    name: "manifest_url",
    ariaLabel: i18n.t("diagnostics-update-manifest-url"),
    data: { helpAnchor: "diagnostics" },
  });
  manifestUrlInput.value = state.updateManifestUrl;

  const artifactId = "update-artifact-path";
  const artifactInput = el("input", {
    id: artifactId,
    type: "text",
    name: "artifact_path",
    ariaLabel: i18n.t("diagnostics-update-artifact"),
    data: { helpAnchor: "diagnostics" },
  });
  artifactInput.value = state.updateArtifactPath;

  const artifactUrlId = "update-artifact-url";
  const artifactUrlInput = el("input", {
    id: artifactUrlId,
    type: "text",
    name: "artifact_url",
    ariaLabel: i18n.t("diagnostics-update-artifact-url"),
    data: { helpAnchor: "diagnostics" },
  });
  artifactUrlInput.value = state.updateArtifactUrl;

  manifestInput.addEventListener("input", () => {
    state.updateManifest = manifestInput.value;
  });
  manifestUrlInput.addEventListener("input", () => {
    state.updateManifestUrl = manifestUrlInput.value;
  });
  artifactInput.addEventListener("input", () => {
    state.updateArtifactPath = artifactInput.value;
  });
  artifactUrlInput.addEventListener("input", () => {
    state.updateArtifactUrl = artifactUrlInput.value;
  });

  const applyButton = el(
    "button",
    {
      type: "button",
      id: "update-apply-button",
      class: "danger-button",
      ariaLabel: i18n.t("diagnostics-update-apply-button"),
      data: { helpAnchor: "diagnostics" },
    },
    [i18n.t("diagnostics-update-apply-button")],
  );
  applyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const manifest = manifestInput.value.trim();
      const manifestUrl = manifestUrlInput.value.trim();
      if (manifest && manifestUrl) {
        throw new Error(i18n.t("diagnostics-update-source-exclusive"));
      }
      if (!manifest && !manifestUrl) {
        throw new Error(i18n.t("diagnostics-update-manifest-required"));
      }
      const artifactPath = artifactInput.value.trim();
      const artifactUrl = artifactUrlInput.value.trim();
      if (artifactPath && artifactUrl) {
        throw new Error(i18n.t("diagnostics-update-artifact-exclusive"));
      }
      if (!artifactPath && !artifactUrl) {
        throw new Error(i18n.t("diagnostics-update-artifact-required"));
      }
      state.updateManifest = manifest;
      state.updateManifestUrl = manifestUrl;
      state.updateArtifactPath = artifactPath;
      state.updateArtifactUrl = artifactUrl;
      const plan = await client.planUpdate(manifest, manifestUrl);
      state.updateResult = null;
      const result = await client.applyUpdate(
        manifest,
        artifactPath,
        `ui-update-${plan.proposed_counter}-${Date.now()}`,
        manifestUrl,
        artifactUrl,
      );
      state.updateResult = result;
      if (result.activated) {
        ctx.setNotice(
          i18n.t("diagnostics-update-applied", {
            release: result.release?.release_id ?? i18n.t("diagnostics-update-none"),
            slot: result.slot,
            counter: i18n.richNumber(result.stored_counter),
          }),
        );
      } else {
        ctx.setNotice(
          i18n.t("diagnostics-update-rolled-back", {
            slot: result.slot,
            cause: result.cause || i18n.t("diagnostics-update-unknown-cause"),
          }),
        );
      }
    });
  });

  const children: Array<Node | string | null | undefined> = [
    el("p", { class: "explainer" }, [i18n.t("diagnostics-update-intro")]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: manifestId }, [i18n.t("diagnostics-update-manifest")]),
      helpLink(i18n, "diagnostics-update-manifest", "control-release-update"),
      manifestInput,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: manifestUrlId }, [i18n.t("diagnostics-update-manifest-url")]),
      helpLink(i18n, "diagnostics-update-manifest-url", "control-release-update"),
      manifestUrlInput,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: artifactId }, [i18n.t("diagnostics-update-artifact")]),
      helpLink(i18n, "diagnostics-update-artifact", "control-release-update"),
      artifactInput,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: artifactUrlId }, [i18n.t("diagnostics-update-artifact-url")]),
      helpLink(i18n, "diagnostics-update-artifact-url", "control-release-update"),
      artifactUrlInput,
    ]),
    el("div", { class: "action-row" }, [
      buttonWithHelp(applyButton, helpLink(i18n, "diagnostics-update-apply-button", "control-release-update")),
    ]),
  ];

  if (state.updateResult) {
    const result = state.updateResult;
    const resultBody = el("div", { class: "plan-result", id: "update-result", ariaLive: "polite" });
    resultBody.append(
      el("h3", {}, [i18n.t("diagnostics-update-result")]),
      definitionList([
        [
          i18n.t("diagnostics-update-activated"),
          result.activated ? i18n.t("yes") : i18n.t("no"),
        ],
        [i18n.t("diagnostics-update-slot"), result.slot],
        [
          i18n.t("diagnostics-update-release-id"),
          result.release ? result.release.release_id : i18n.t("diagnostics-update-none"),
        ],
        [
          i18n.t("diagnostics-update-counter"),
          result.release ? i18n.richNumber(result.release.counter) : "—",
        ],
        [
          i18n.t("diagnostics-update-stored-counter"),
          i18n.richNumber(result.stored_counter),
        ],
        [
          i18n.t("diagnostics-update-previous-release"),
          result.previous
            ? `${result.previous.release_id} (${result.previous.slot})`
            : i18n.t("diagnostics-update-none"),
        ],
        [i18n.t("diagnostics-update-cause"), result.cause || i18n.t("diagnostics-update-none")],
      ]),
    );
    children.push(resultBody);
  }

  return card(i18n.t("diagnostics-update"), children);
}

type SettingsGroupKey = "identity" | "network" | "dns" | "routing" | "advanced";

const SETTINGS_RESTART_SECTIONS = new Set([
  "messaging",
  "store_forward",
  "radio",
  "plugins",
  "telemetry",
]);

function settingsGroupFor(key: string): SettingsGroupKey {
  const section = key.split(".")[0] ?? "";
  if (key === "vpn.dns_mode" || section === "dns") return "dns";
  if (section === "node") return "identity";
  if (section === "network" || section === "messaging" || section === "contribution") return "network";
  if (section === "routing" || section === "vpn") return "routing";
  return "advanced";
}

function settingAnchor(key: string): string {
  return `setting-${key.replaceAll(".", "-").replaceAll("_", "-")}`;
}

function renderSettings(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "settings-title", "settings"));
  section.append(el("p", { class: "intro" }, [i18n.t("settings-intro")]));

  const filterInput = el("input", {
    id: "settings-filter",
    type: "search",
    class: "settings-filter-input",
    ariaLabel: i18n.t("settings-filter-label"),
    data: { focusKey: "settings-filter" },
  });
  filterInput.placeholder = i18n.t("settings-filter-placeholder");
  filterInput.autocomplete = "off";
  const filterStatus = el("p", { class: "explainer settings-filter-status", id: "settings-filter-status", role: "status" });
  section.append(
    el("div", { class: "settings-filter", role: "search" }, [
      el("label", { class: "field-label", for: "settings-filter" }, [i18n.t("settings-filter-label")]),
      filterInput,
      filterStatus,
    ]),
  );

  const resolverLabels: Record<string, string> = {
    "dns.stub_enabled": "resolver-stub-enabled",
    "dns.stub_listen": "resolver-stub-listen",
    "dns.upstream": "resolver-upstream",
    "vpn.dns_mode": "resolver-vpn-dns-mode",
  };
  const fieldLabels: Record<string, string> = { ...resolverLabels };

  const form = el("form", { class: "settings-form", id: "settings-form" });
  let refreshStagedBar: () => void;

  const stagedEntries = (): Array<{ field: (typeof SETTING_FIELDS)[number]; value: string }> => {
    const entries: Array<{ field: (typeof SETTING_FIELDS)[number]; value: string }> = [];
    for (const field of SETTING_FIELDS) {
      const value = state.settingsDraft[field.key];
      if (value === undefined) continue;
      if (field.nullable && value.trim() === "") continue;
      entries.push({ field, value });
    }
    return entries;
  };

  const stageSettingsPatch = (): string => {
    const staged = stagedEntries();
    if (staged.length === 0) throw new Error(i18n.t("settings-no-changes"));
    try {
      return renderSettingsPatch(state.settingsDraft);
    } catch (error) {
      const key = error instanceof Error ? error.message : String(error);
      throw new Error(i18n.t("settings-invalid-value", { key }), { cause: error });
    }
  };

  const stagedList = el("div", { class: "settings-staged-list", id: "settings-staged-changes" });
  const stagedSummary = el("p", { class: "settings-staged-summary", id: "settings-staged-summary", role: "status" });

  const discardButton = el(
    "button",
    {
      type: "button",
      id: "settings-discard-button",
      class: "secondary-button",
      ariaLabel: i18n.t("settings-staged-discard"),
    },
    [i18n.t("settings-staged-discard")],
  );
  discardButton.addEventListener("click", () => {
    state.settingsDraft = {};
    invalidatePlan(state, "network");
    state.notice = i18n.t("settings-staged-discarded");
    state.error = "";
    ctx.rerender();
  });

  const applyButton = el(
    "button",
    {
      type: "submit",
      id: "settings-apply-button",
      ariaLabel: i18n.t("settings-staged-apply"),
      data: { focusKey: "settings-apply-button", helpAnchor: "control-settings-apply" },
    },
    [i18n.t("settings-staged-apply")],
  );

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void runAction(ctx, async () => {
      const patch = stageSettingsPatch();
      state.draftToml = patch;
      if (state.settingsDraft["vpn.kill_switch"] !== undefined) {
        setKillSwitch(state, state.settingsDraft["vpn.kill_switch"] === "true");
      }
      const response = await applyDesiredConfig(ctx, patch, "settings");
      ctx.setNotice(
        i18n.t("network-applied", { generation: i18n.richNumber(response.generation) }),
      );
    });
  });

  refreshStagedBar = () => {
    const entries = stagedEntries();
    stagedSummary.textContent =
      entries.length === 0
        ? i18n.t("settings-staged-none")
        : i18n.t("settings-staged-count", { count: entries.length });
    clear(stagedList);
    for (const entry of entries) {
      const oldValue =
        state.explain?.entries.find((item) => item.key === entry.field.key)?.value ?? entry.field.defaultValue;
      stagedList.append(
        el("p", { class: "settings-staged-item", data: { stagedKey: entry.field.key } }, [
          i18n.t("settings-staged-change", {
            key: entry.field.key,
            old: oldValue || "—",
            new: entry.value || "null",
          }),
        ]),
      );
    }
    applyButton.disabled = entries.length === 0;
    discardButton.disabled = entries.length === 0;
  };

  const stagedBar = el("section", { class: "card settings-staged-bar", id: "settings-review-apply" }, [
    el("h2", { class: "card-title" }, [i18n.t("settings-staged-title")]),
    el("p", { class: "intro" }, [i18n.t("settings-staged-desc")]),
    el("p", { class: "explainer" }, [i18n.t("settings-schema-form")]),
    stagedSummary,
    stagedList,
    el("div", { class: "action-row settings-staged-actions" }, [
      buttonWithHelp(applyButton, helpLink(i18n, "settings-staged-apply", "control-settings-apply")),
      discardButton,
    ]),
  ]);
  form.append(stagedBar);

  const groups: Array<{
    key: SettingsGroupKey;
    titleKey: string;
    descriptionKey: string;
    collapsed: boolean;
    className?: string;
  }> = [
    {
      key: "identity",
      titleKey: "settings-section-identity-title",
      descriptionKey: "settings-section-identity-desc",
      collapsed: false,
    },
    {
      key: "network",
      titleKey: "settings-section-network-title",
      descriptionKey: "settings-section-network-desc",
      collapsed: false,
    },
    {
      key: "dns",
      titleKey: "resolver-card",
      descriptionKey: "settings-section-dns-desc",
      collapsed: false,
      className: "resolver-card",
    },
    {
      key: "routing",
      titleKey: "settings-section-routing-title",
      descriptionKey: "settings-section-routing-desc",
      collapsed: false,
    },
    {
      key: "advanced",
      titleKey: "settings-section-advanced-title",
      descriptionKey: "settings-section-advanced-desc",
      collapsed: true,
    },
  ];

  const fieldsByGroup = new Map<SettingsGroupKey, typeof SETTING_FIELDS>();
  for (const field of SETTING_FIELDS) {
    const group = settingsGroupFor(field.key);
    const list = fieldsByGroup.get(group) ?? [];
    list.push(field);
    fieldsByGroup.set(group, list);
  }

  for (const group of groups) {
    const fields = fieldsByGroup.get(group.key) ?? [];
    const groupChildren: Array<Node | string | null | undefined> = [];
    if (group.key === "dns") {
      groupChildren.push(el("p", { class: "intro" }, [i18n.t("resolver-intro")]));
    }
    for (const field of fields) {
      const entry = explainEntry(state, field.key);
      const slug = field.key.replaceAll(".", "-");
      const inputId = `setting-${slug}`;
      const labelText = fieldLabels[field.key] ? i18n.t(fieldLabels[field.key] ?? field.key) : field.key;
      const stagedValue = state.settingsDraft[field.key];
      let initialValue = settingDisplayValue(field, stagedValue ?? entry?.value);
      if (
        field.key === "node.display_name" &&
        stagedValue === undefined &&
        initialValue.length === 0
      ) {
        const fallbackName = state.setup.displayName.trim();
        if (fallbackName.length > 0) initialValue = fallbackName;
      }
      const stage = (value: string): void => {
        state.settingsDraft[field.key] = value;
        refreshStagedBar();
      };
      let control: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
      if (field.kind === "boolean") {
        const input = el("input", {
          id: inputId,
          type: "checkbox",
          name: field.key,
          ariaLabel: labelText,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        input.checked = initialValue === "true";
        input.addEventListener("change", () => {
          stage(input.checked ? "true" : "false");
        });
        control = input;
      } else if (field.kind === "select") {
        const select = el("select", {
          id: inputId,
          name: field.key,
          ariaLabel: labelText,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        for (const optionValue of field.options) {
          const optionText =
            field.key === "vpn.dns_mode"
              ? optionValue === "remote"
                ? i18n.t("dashboard-vpn-dns-remote")
                : optionValue === "local-split"
                  ? i18n.t("dashboard-vpn-dns-local")
                  : i18n.t("dashboard-vpn-dns-disabled")
              : optionValue;
          const option = el("option", { value: optionValue }, [optionText]);
          if (initialValue === optionValue) option.selected = true;
          select.append(option);
        }
        select.value = initialValue;
        select.addEventListener("change", () => {
          stage(select.value);
        });
        control = select;
      } else if (field.kind === "number") {
        const input = el("input", {
          id: inputId,
          type: "number",
          name: field.key,
          ariaLabel: labelText,
          value: initialValue,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        if (field.minimum !== undefined) input.min = String(field.minimum);
        if (field.maximum !== undefined) input.max = String(field.maximum);
        input.step = "1";
        input.addEventListener("input", () => {
          stage(input.value);
        });
        control = input;
      } else if (field.kind === "list") {
        const textarea = el("textarea", {
          id: inputId,
          name: field.key,
          ariaLabel: labelText,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        textarea.rows = 2;
        textarea.value = initialValue;
        textarea.addEventListener("input", () => {
          stage(textarea.value);
        });
        control = textarea;
      } else if (field.kind === "readonly") {
        const input = el("input", {
          id: inputId,
          type: "text",
          name: field.key,
          ariaLabel: labelText,
          value: field.defaultValue,
          disabled: true,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        input.readOnly = true;
        control = input;
      } else {
        const input = el("input", {
          id: inputId,
          type: "text",
          name: field.key,
          ariaLabel: labelText,
          value: initialValue,
          data: { helpAnchor: settingAnchor(field.key) },
        });
        if (field.nullable) input.placeholder = "null";
        input.addEventListener("input", () => {
          stage(input.value);
        });
        control = input;
      }
      const detailParts: string[] = [];
      if (field.description) detailParts.push(field.description);
      detailParts.push(`${i18n.t("settings-default")}: ${field.defaultValue || "—"}`);
      if (field.constraints.length > 0) detailParts.push(field.constraints.join("; "));
      const restartRequired = SETTINGS_RESTART_SECTIONS.has(field.section);
      if (restartRequired) detailParts.push(i18n.t("settings-restart-hint"));
      const shownEntryValue =
        field.key === "node.display_name" &&
        (entry?.value === undefined || entry.value === "null") &&
        initialValue.length > 0
          ? initialValue
          : entry?.value;
      const controlWrap = el("div", { class: "settings-control-wrap" }, [
        control,
        restartRequired
          ? el("span", {
              class: "status-pill status-pending settings-restart-pill",
              id: `setting-restart-${slug}`,
            }, [i18n.t("settings-restart-required")])
          : null,
      ]);
      const fieldset = el(
        "fieldset",
        {
          class: "setting-field",
          id: `setting-field-${slug}`,
          data: { settingKey: field.key, settingGroup: group.key },
        },
        [
          el("legend", {}, [
            labelText,
            " ",
            helpLink(i18n, field.key, settingAnchor(field.key), labelText, field.description),
          ]),
          pageRow(
            el("label", { class: "field-label", for: inputId }, [labelText]),
            detailParts.join(" · "),
            controlWrap,
          ),
        ],
      );
      if (stagedValue !== undefined) {
        fieldset.append(
          el("p", { class: "provenance-note", id: `setting-staged-${slug}` }, [
            i18n.t("settings-staged", { value: stagedValue || "null" }),
          ]),
        );
      }
      fieldset.append(
        el("div", { class: "provenance-entry setting-provenance" }, [
          entry
            ? table(
                i18n.t("settings-provenance-caption"),
                [i18n.t("settings-value"), i18n.t("settings-provenance")],
                [[shownEntryValue ?? entry.value, entry.layers.join(" → ")]],
              )
            : el("p", { class: "empty" }, [i18n.t("settings-no-provenance")]),
        ]),
      );
      groupChildren.push(fieldset);
    }
    if (group.key === "advanced") {
      const allEntries = state.explain?.entries ?? [];
      if (allEntries.length > 0) {
        groupChildren.push(
          card(i18n.t("settings-all-provenance"), [
            table(
              i18n.t("settings-all-caption"),
              [i18n.t("settings-key"), i18n.t("settings-value"), i18n.t("settings-provenance")],
              allEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" → ")]),
            ),
          ]),
        );
      }
    }
    form.append(
      pageSection({
        id: `settings-${group.key}`,
        title: i18n.t(group.titleKey),
        description: i18n.t(group.descriptionKey),
        collapsed: group.collapsed,
        className: group.className,
        children: groupChildren,
      }),
    );
  }

  const applySettingsFilter = (): void => {
    const query = filterInput.value.trim().toLowerCase();
    let shown = 0;
    for (const groupNode of Array.from(form.querySelectorAll<HTMLDetailsElement>("details.page-section"))) {
      const fields = Array.from(groupNode.querySelectorAll<HTMLElement>("[data-setting-key]"));
      let groupShown = 0;
      for (const field of fields) {
        const key = field.dataset["settingKey"] ?? "";
        const text = field.textContent.toLowerCase();
        const matches = query.length === 0 || key.toLowerCase().includes(query) || text.includes(query);
        field.hidden = !matches;
        if (matches) {
          groupShown += 1;
          shown += 1;
        }
      }
      groupNode.hidden = query.length > 0 && fields.length > 0 && groupShown === 0;
      if (query.length > 0 && groupShown > 0) groupNode.open = true;
    }
    filterStatus.textContent =
      query.length === 0
        ? i18n.t("settings-filter-count", { count: shown })
        : shown === 0
          ? i18n.t("settings-filter-empty", { query: filterInput.value.trim() })
          : i18n.t("settings-filter-count", { count: shown });
  };
  filterInput.addEventListener("input", applySettingsFilter);

  refreshStagedBar();
  applySettingsFilter();
  section.append(form);
  section.append(...accessPanels(ctx.i18n, ctx.client));

  const pendingFocus = state.settingsFocusKey;
  if (pendingFocus.length > 0) {
    state.settingsFocusKey = "";
    const field = Array.from(form.querySelectorAll<HTMLElement>("[data-setting-key]")).find(
      (node) => node.dataset["settingKey"] === pendingFocus,
    );
    if (field) {
      const details = field.closest("details");
      if (details) details.open = true;
      field.scrollIntoView({ block: "center" });
      const control = field.querySelector<HTMLElement>("input, select, textarea");
      queueMicrotask(() => control?.focus());
    }
  }
  return section;
}

function renderDocs(anchor: string | null, ctx: ViewContext): HTMLElement {
  const { i18n } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n, "surface-heading", "docs-title", "docs"));
  section.append(
    el("p", { class: "docs-version" }, [
      i18n.t("docs-version", { version: DOCS_VERSION }),
    ]),
    el("p", { class: "explainer", id: "docs-renderer-boundary" }, [i18n.t("footer-renderer-boundary")]),
  );
  const layout = el("div", { class: "docs-layout" });
  const toc = el("nav", { class: "docs-toc", ariaLabel: i18n.t("docs-toc-label") });
  const headings = docSections();
  const groups: Array<{ key: string; labelKey: string; anchors: string[] }> = [
    { key: "start", labelKey: "docs-group-start", anchors: ["overview", "setup", "connect"] },
    {
      key: "day-to-day",
      labelKey: "docs-group-day-to-day",
      anchors: ["messages", "delegation", "workloads", "localization"],
    },
    {
      key: "network",
      labelKey: "docs-group-network",
      anchors: ["network", "policy", "resilience", "security"],
    },
    {
      key: "operations",
      labelKey: "docs-group-operations",
      anchors: ["diagnostics", "docs"],
    },
    { key: "reference", labelKey: "docs-group-reference", anchors: [] },
  ];
  const groupForAnchor = (docAnchor: string): string => {
    if (docAnchor.startsWith("setting-") || docAnchor.startsWith("control-")) return "reference";
    const group = groups.find((candidate) => candidate.anchors.includes(docAnchor));
    return group?.key ?? "reference";
  };
  const grouped = new Map<string, typeof headings>();
  for (const docSection of headings) {
    const key = groupForAnchor(docSection.anchor);
    const list = grouped.get(key) ?? [];
    list.push(docSection);
    grouped.set(key, list);
  }
  for (const group of groups) {
    const sections = grouped.get(group.key) ?? [];
    if (sections.length === 0) continue;
    const containsCurrent = sections.some((docSection) => docSection.anchor === anchor);
    const details = el("details", {
      class: "docs-toc-group",
      id: `docs-toc-group-${group.key}`,
      data: { docGroup: group.key },
    });
    details.open = anchor === null || containsCurrent;
    details.append(el("summary", {}, [i18n.t(group.labelKey)]));
    const tocList = el("ul");
    for (const docSection of sections) {
      const current = anchor === docSection.anchor;
      const link = el(
        "a",
        {
          id: `doc-toc-${docSection.anchor}`,
          href: `#/docs/${docSection.anchor}`,
          ...(current ? { ariaCurrent: "location" as const } : {}),
          data: { docAnchor: docSection.anchor, focusKey: `docs:${docSection.anchor}` },
        },
        [docSection.title],
      );
      tocList.append(el("li", {}, [link]));
    }
    details.append(tocList);
    toc.append(details);
  }
  const pane = el("div", { class: "docs-pane", id: "docs-pane" });
  pane.append(
    el("p", { class: "intro" }, [
      anchor ? i18n.t("docs-pinned-anchor", { anchor }) : i18n.t("docs-intro"),
    ]),
  );
  for (const docSection of headings) {
    const article = el("article", {
      class: anchor === docSection.anchor ? "doc-section highlighted" : "doc-section",
      id: `doc-${docSection.anchor}`,
      data: { docAnchor: docSection.anchor },
    });
    article.append(el("h2", {}, [docSection.title]));
    const body = el("div", { class: "doc-body" });
    renderMarkdownBody(body, docSection.body);
    article.append(body);
    pane.append(article);
  }
  layout.append(toc, pane);
  section.append(layout);
  return section;
}

let cachedDocSections: ReturnType<typeof parseDocSections> | null = null;

function docSections() {
  cachedDocSections ??= parseDocSections(DOCS_MARKDOWN);
  return cachedDocSections;
}

export function ensureSurfaceHelpAnchor(anchor: string): string | null {
  if (DOC_ANCHORS.includes(anchor)) return anchor;
  return docSections().some((section) => section.anchor === anchor) ? anchor : null;
}
