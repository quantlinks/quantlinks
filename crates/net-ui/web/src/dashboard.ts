// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { ConfigPlanResponse, DiagnosticsMetric } from "./api";
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import { pageSection } from "./layout";
import { setTomlMessagingUdpBind } from "./settings";
import { contactLabel } from "./workspace";
import { activePeerCount, derivedConnectionKind, latestPaths, loadState, setKillSwitch, vpnDraftHasChanges } from "./state";
import type { ViewContext } from "./views";
import { parseVpnRoutes } from "./vpnRoutes";

function numberMetric(metrics: DiagnosticsMetric[], matcher: (name: string) => boolean): number | null {
  let total = 0;
  let found = false;
  for (const metric of metrics) {
    if (!matcher(metric.name.toLowerCase())) continue;
    const value = Number.parseFloat(metric.value);
    if (Number.isFinite(value)) {
      total += value;
      found = true;
    }
  }
  return found ? total : null;
}

export interface DashboardMetrics {
  connection: string;
  peers: number;
  avgRttMs: number | null;
  minRttMs: number | null;
  txBps: number | null;
  rxBps: number | null;
  suiteId: number | null;
  suiteState: string;
  tunnelsAttached: number;
  tunnelsTotal: number;
  killSwitch: boolean;
  estimatedFromTransfer: boolean;
  throughputSource: "sampled" | "reported" | "estimated" | "measuring" | "unavailable";
}

export function deriveDashboardMetrics(ctx: ViewContext): DashboardMetrics {
  const { state } = ctx;
  const paths = latestPaths(state);
  const rtts = paths.map((path) => path.rttMs);
  const avgRttMs =
    rtts.length > 0
      ? Math.round(rtts.reduce((sum, value) => sum + value, 0) / rtts.length)
      : null;
  const minRttMs = rtts.length > 0 ? Math.min(...rtts) : null;
  const metrics = state.diagnostics?.metrics ?? [];
  let txBps: number | null = null;
  let rxBps: number | null = null;
  let throughputSource: DashboardMetrics["throughputSource"] = "unavailable";
  let estimatedFromTransfer = false;
  if (state.throughputRates) {
    txBps = state.throughputRates.txBps / 1_000_000;
    rxBps = state.throughputRates.rxBps / 1_000_000;
    throughputSource = "sampled";
  } else {
    txBps = numberMetric(metrics, (name) => name.includes("throughput") && name.includes("path"));
    if (txBps === null) {
      txBps = numberMetric(metrics, (name) => name.includes("tx") && name.includes("throughput"));
    }
    rxBps = numberMetric(metrics, (name) => name.includes("rx") && name.includes("throughput"));
    if (txBps !== null || rxBps !== null) {
      throughputSource = "reported";
    } else if (state.throughputSample) {
      throughputSource = "measuring";
    } else {
      const latest = state.events
        .slice()
        .reverse()
        .find((event) => event.transfer !== undefined && event.transfer !== null)?.transfer;
      if (latest && latest.total_bytes > 0 && latest.time_to_complete_ms > 0) {
        const remaining = Math.max(0, latest.total_bytes - latest.bytes_done);
        const bits = remaining > 0 ? remaining : latest.total_bytes;
        txBps = (bits * 8 * 1000) / latest.time_to_complete_ms / 1_000_000;
        estimatedFromTransfer = true;
        throughputSource = "estimated";
      }
    }
  }
  const transactions = state.diagnostics?.fast_path_sessions ?? [];
  const tunnelsAttached = transactions.filter((session) => session.tun_attached).length;
  return {
    connection: derivedConnectionKind(state),
    peers: activePeerCount(state),
    avgRttMs,
    minRttMs,
    txBps,
    rxBps,
    suiteId: state.status?.suite_id ?? null,
    suiteState: state.status?.suite_state ?? "unknown",
    tunnelsAttached,
    tunnelsTotal: transactions.length,
    killSwitch: state.killSwitch,
    estimatedFromTransfer,
    throughputSource,
  };
}

function metricTile(
  id: string,
  label: string,
  value: string,
  detail: string,
  tone = "",
): HTMLElement {
  const className = tone.length > 0 ? `metric-tile metric-${tone}` : "metric-tile";
  return el("div", { class: className, id, role: "group", ariaLabel: `${label}: ${value}` }, [
    el("span", { class: "metric-label" }, [label]),
    el("strong", { class: "metric-value" }, [value]),
    el("span", { class: "metric-detail" }, [detail]),
  ]);
}

function subsystemDetail(state: ViewContext["state"], name: string): string | null {
  const subsystem = state.diagnostics?.subsystems.find((item) => item.name === name);
  return subsystem?.detail ?? null;
}

function parseDetail(detail: string | null): Map<string, string> {
  const values = new Map<string, string>();
  if (!detail) return values;
  for (const token of detail.split(/\s+/)) {
    const index = token.indexOf("=");
    if (index <= 0) continue;
    values.set(token.slice(0, index), token.slice(index + 1));
  }
  return values;
}

export function buildVpnToml(state: ViewContext["state"]): string {
  const lines = [
    "[vpn]",
    `enabled = ${state.vpnEnabled ? "true" : "false"}`,
    `split_tunnel = ${state.vpnSplitTunnel ? "true" : "false"}`,
    `dns_mode = "${state.vpnDnsMode}"`,
    `kill_switch = ${state.killSwitch ? "true" : "false"}`,
  ];
  const { routes } = parseVpnRoutes(state.vpnRoutesText);
  if (state.vpnExitNode.length > 0 && /^[0-9a-f]{32}$/.test(state.vpnExitNode)) {
    lines.push(`exit_node = ${JSON.stringify(state.vpnExitNode)}`);
  }
  if (routes.length > 0) {
    lines.push(`routes = [${routes.map((route) => JSON.stringify(route)).join(", ")}]`);
  }
  return `${lines.join("\n")}\n`;
}

function applyPlanResult(
  ctx: ViewContext,
  plan: ConfigPlanResponse,
  elementId: string,
): HTMLElement {
  const { i18n } = ctx;
  const container = el("div", { class: "plan-result", id: elementId, ariaLive: "polite" });
  container.append(
    el("p", { class: "plan-summary" }, [
      i18n.t("dashboard-plan-summary", {
        from: i18n.richNumber(plan.expected_generation),
        to: i18n.richNumber(plan.next_generation),
      }),
    ]),
  );
  if (plan.changes.length === 0) {
    container.append(el("p", { class: "empty" }, [i18n.t("dashboard-plan-empty")]));
    return container;
  }
  const list = el("ul", { class: "plan-change-list" });
  for (const change of plan.changes) {
    list.append(
      el("li", {}, [
        el("code", {}, [change.key]),
        `: ${change.old_value || "—"} → ${change.new_value || "—"}`,
      ]),
    );
  }
  container.append(list);
  if (plan.torn_down_tunnels.length > 0) {
    container.append(
      el("p", { class: "explainer" }, [
        i18n.t("dashboard-plan-tunnels", { tunnels: plan.torn_down_tunnels.join(", ") }),
      ]),
    );
  }
  return container;
}

export function renderDashboard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const wrapper = el("div", { class: "dashboard-stack" });
  if (!state.status) {
    wrapper.append(
      el("section", { class: "card dashboard-card" }, [
        el("h2", { class: "card-title" }, [i18n.t("dashboard-title")]),
        el("p", { class: "loading", role: "status" }, [i18n.t("loading")]),
      ]),
    );
    return wrapper;
  }
  const metrics = deriveDashboardMetrics(ctx);
  const latencyValue =
    metrics.avgRttMs === null
      ? i18n.t("dashboard-idle")
      : i18n.rtt(metrics.avgRttMs);
  const latencyDetail =
    metrics.minRttMs === null
      ? i18n.t("dashboard-no-paths")
      : i18n.t("dashboard-best-rtt", { value: i18n.rtt(metrics.minRttMs) });
  const throughputPendingLabel =
    metrics.throughputSource === "measuring"
      ? i18n.t("dashboard-throughput-measuring")
      : i18n.t("dashboard-idle");
  const txValue = metrics.txBps === null ? throughputPendingLabel : i18n.throughput(metrics.txBps);
  const rxValue = metrics.rxBps === null ? throughputPendingLabel : i18n.throughput(metrics.rxBps);
  const throughputDetailKey =
    metrics.throughputSource === "sampled"
      ? "dashboard-throughput-sampled"
      : metrics.throughputSource === "estimated"
        ? "dashboard-throughput-estimated"
        : metrics.throughputSource === "reported"
          ? "dashboard-throughput-live"
          : metrics.throughputSource === "measuring"
            ? "dashboard-throughput-measuring-detail"
            : "dashboard-throughput-unavailable";
  const encryptionOk =
    metrics.suiteState.toLowerCase() === "active" || metrics.suiteState.toLowerCase() === "ok";
  const tunnelValue =
    metrics.tunnelsTotal === 0
      ? i18n.t("dashboard-tunnel-none")
      : i18n.t("dashboard-tunnel-value", {
          attached: metrics.tunnelsAttached,
          total: metrics.tunnelsTotal,
        });
  const tunnelOk = metrics.tunnelsAttached > 0;
  const dashboardCard = pageSection({
    id: "overview-status",
    title: i18n.t("dashboard-title"),
    description: i18n.t("dashboard-intro"),
    className: "dashboard-card",
    children: [
    el("div", { class: "dashboard-grid" }, [
      metricTile(
        "dashboard-connection",
        i18n.t("dashboard-connection"),
        i18n.t(`connection-${metrics.connection}`),
        `${state.status.role} · ${state.status.preset}`,
        metrics.connection === "direct" ? "ok" : metrics.connection === "blocked" ? "warn" : "",
      ),
      metricTile(
        "dashboard-peers",
        i18n.t("dashboard-peers"),
        i18n.richNumber(metrics.peers),
        i18n.t("active-peers", { count: metrics.peers }),
      ),
      metricTile(
        "dashboard-latency",
        i18n.t("dashboard-latency"),
        latencyValue,
        latencyDetail,
      ),
      el("div", { class: "metric-tile", id: "dashboard-throughput", role: "group", ariaLabel: i18n.t("dashboard-throughput") }, [
        el("span", { class: "metric-label" }, [i18n.t("dashboard-throughput")]),
        el("div", { class: "throughput-pair" }, [
          el("span", { class: "throughput-item" }, [
            el("span", { class: "throughput-axis" }, ["Tx"]),
            el("strong", { class: "metric-value", id: "dashboard-tx" }, [txValue]),
          ]),
          el("span", { class: "throughput-item" }, [
            el("span", { class: "throughput-axis" }, ["Rx"]),
            el("strong", { class: "metric-value", id: "dashboard-rx" }, [rxValue]),
          ]),
        ]),
        el("span", { class: "metric-detail" }, [i18n.t(throughputDetailKey)]),
      ]),
      metricTile(
        "dashboard-encryption",
        i18n.t("dashboard-encryption"),
        encryptionOk ? i18n.t("dashboard-healthy") : i18n.t("dashboard-attention"),
        i18n.t("dashboard-suite-detail", {
          suite: metrics.suiteId === null ? "—" : i18n.richNumber(metrics.suiteId),
          state: metrics.suiteState,
        }),
        encryptionOk ? "ok" : "warn",
      ),
      metricTile(
        "dashboard-tunnel",
        i18n.t("dashboard-tunnel"),
        tunnelValue,
        metrics.killSwitch ? i18n.t("dashboard-kill-switch-on") : i18n.t("dashboard-kill-switch-off"),
        tunnelOk ? "ok" : "",
      ),
    ]),
    el("div", { class: "connection-explainer-block", id: "connection-explainer" }, [
      el("p", { class: "explainer connection-explainer" }, [
        `${i18n.t("connection-state-explain")}: ${i18n.t(`connection-${metrics.connection}-help`)} ${i18n.t("connection-state-source")}`,
      ]),
      el("p", { class: "explainer connection-why", id: "connection-why" }, [
        el("strong", {}, [i18n.t("connection-why-title")]),
        `: ${i18n.t(`connection-${metrics.connection}-help`)} ${i18n.t(`connection-reason-${metrics.connection}`)}`,
      ]),
      el("p", { class: "explainer" }, [
        el("a", { class: "inline-link", href: "#/network" }, [i18n.t("relay-open-settings")]),
        " · ",
        el("a", { class: "inline-link", href: "#/settings" }, [i18n.t("privacy-open-settings")]),
      ]),
    ]),
    el("div", { class: "health-strip" }, [
      el("span", { class: tunnelOk ? "status-pill status-ok" : "status-pill status-pending", id: "dashboard-tunnel-health" }, [
        tunnelOk ? i18n.t("dashboard-tunnel-healthy") : i18n.t("dashboard-tunnel-idle"),
      ]),
      el("span", { class: encryptionOk ? "status-pill status-ok" : "status-pill status-pending", id: "dashboard-crypto-health" }, [
        i18n.t("dashboard-post-quantum"),
      ]),
      el("span", { class: state.vpnEnabled ? "status-pill status-ok" : "status-pill status-pending", id: "dashboard-vpn-state" }, [
        state.vpnEnabled ? i18n.t("dashboard-vpn-on") : i18n.t("dashboard-vpn-off"),
      ]),
    ]),
    ],
  });
  wrapper.append(dashboardCard);

  // Quick VPN / overlay controls. All changes are staged as a plan and require
  // explicit confirmation before apply, matching the rest of the control plane.
  const toggle = el("input", {
    id: "vpn-toggle",
    type: "checkbox",
    name: "vpn_enabled",
    ariaLabel: i18n.t("dashboard-vpn-enable"),
  });
  toggle.checked = state.vpnEnabled;
  const routingSelect = el("select", {
    id: "vpn-routing-mode",
    name: "vpn_routing_mode",
    ariaLabel: i18n.t("dashboard-vpn-routing-mode"),
  });
  routingSelect.append(
    el("option", { value: "split" }, [i18n.t("dashboard-vpn-split")]),
    el("option", { value: "full" }, [i18n.t("dashboard-vpn-full")]),
  );
  routingSelect.value = state.vpnSplitTunnel ? "split" : "full";
  const exitSelect = el("select", {
    id: "vpn-exit-node",
    name: "vpn_exit_node",
    ariaLabel: i18n.t("dashboard-vpn-exit-node"),
  });
  exitSelect.append(el("option", { value: "" }, [i18n.t("dashboard-vpn-exit-auto")]));
  let hasConfiguredExit = state.vpnExitNode.length === 0;
  for (const contact of state.contacts) {
    if (contact.blocked) continue;
    const endpoint = state.contactEndpoints[contact.peer];
    if (!endpoint) continue;
    if (endpoint === state.vpnExitNode) hasConfiguredExit = true;
    exitSelect.append(
      el("option", { value: endpoint }, [contactLabel(state.contacts, contact.peer)]),
    );
  }
  if (!hasConfiguredExit) {
    exitSelect.append(el("option", { value: state.vpnExitNode }, [state.vpnExitNode]));
  }
  exitSelect.value = state.vpnExitNode;
  const dnsSelect = el("select", {
    id: "vpn-dns-mode",
    name: "vpn_dns_mode",
    ariaLabel: i18n.t("dashboard-vpn-dns-mode"),
  });
  dnsSelect.append(
    el("option", { value: "disabled" }, [i18n.t("dashboard-vpn-dns-disabled")]),
    el("option", { value: "local-split" }, [i18n.t("dashboard-vpn-dns-local")]),
    el("option", { value: "remote" }, [i18n.t("dashboard-vpn-dns-remote")]),
  );
  dnsSelect.value = state.vpnDnsMode;
  const killSwitchInput = el("input", {
    id: "vpn-kill-switch",
    type: "checkbox",
    name: "vpn_kill_switch",
    ariaLabel: i18n.t("dashboard-vpn-kill-switch"),
  });
  killSwitchInput.checked = state.killSwitch;
  const routesInput = el("input", {
    id: "vpn-routes",
    type: "text",
    name: "vpn_routes",
    ariaLabel: i18n.t("dashboard-vpn-routes"),
  });
  routesInput.value = state.vpnRoutesText;
  routesInput.setAttribute("placeholder", i18n.t("dashboard-vpn-routes-placeholder"));

  const stageDraft = (): void => {
    state.vpnEnabled = toggle.checked;
    state.vpnSplitTunnel = routingSelect.value === "split";
    state.vpnExitNode = exitSelect.value;
    state.vpnDnsMode =
      dnsSelect.value === "remote"
        ? "remote"
        : dnsSelect.value === "local-split"
          ? "local-split"
          : "disabled";
    setKillSwitch(state, killSwitchInput.checked);
    state.settingsDraft["vpn.kill_switch"] = killSwitchInput.checked ? "true" : "false";
    state.vpnRoutesText = routesInput.value;
    state.vpnDraftDirty = true;
    if (state.dashboardPlan) {
      state.dashboardPlan = null;
      state.dashboardPlannedToml = "";
      state.dashboardConfirmed = false;
    }
  };
  toggle.addEventListener("change", () => {
    if (toggle.checked && dnsSelect.value === "disabled") {
      dnsSelect.value = "remote";
    }
    stageDraft();
    ctx.rerender();
  });
  for (const control of [routingSelect, exitSelect, dnsSelect, killSwitchInput]) {
    control.addEventListener("change", () => {
      stageDraft();
      ctx.rerender();
    });
  }
  routesInput.addEventListener("input", () => {
    stageDraft();
  });
  const planButton = el(
    "button",
    {
      type: "button",
      id: "vpn-plan-button",
      ariaLabel: i18n.t("dashboard-vpn-plan"),
      disabled: state.dashboardBusy,
    },
    [state.dashboardBusy ? i18n.t("dashboard-planning") : i18n.t("dashboard-vpn-plan")],
  );
  planButton.addEventListener("click", () => {
    void (async () => {
      if (!state.status) {
        ctx.setError(i18n.t("loading"));
        ctx.rerender();
        return;
      }
      stageDraft();
      const { defaultRoute } = parseVpnRoutes(state.vpnRoutesText);
      if (defaultRoute !== null) {
        state.dashboardPlan = null;
        state.dashboardPlannedToml = "";
        state.dashboardConfirmed = false;
        ctx.setError(i18n.t("dashboard-vpn-routes-default-route", { route: defaultRoute }));
        ctx.rerender();
        return;
      }
      state.dashboardBusy = true;
      state.dashboardPlan = null;
      state.dashboardPlannedToml = "";
      state.dashboardConfirmed = false;
      ctx.setError("");
      ctx.rerender();
      try {
        const desired = buildVpnToml(state);
        const plan = await client.planConfig(state.status.generation, desired);
        state.dashboardPlan = plan;
        state.dashboardPlannedToml = desired;
        ctx.setNotice(i18n.t("dashboard-plan-ready"));
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        ctx.setError(friendlyErrorMessage(message, i18n));
      } finally {
        state.dashboardBusy = false;
        ctx.rerender();
      }
    })();
  });

  const vpnPending = vpnDraftHasChanges(state);
  const dnsLeakWarning =
    state.vpnEnabled && state.vpnDnsMode === "disabled"
      ? el("p", { class: "explainer vpn-dns-warning", id: "vpn-dns-warning", role: "note" }, [
          i18n.t("dashboard-vpn-dns-disabled-note"),
        ])
      : null;
  const appliedVpn = state.appliedVpn;
  const appliedSummary = appliedVpn
    ? [
        appliedVpn.enabled ? i18n.t("dashboard-vpn-on") : i18n.t("dashboard-vpn-off"),
        appliedVpn.splitTunnel ? i18n.t("dashboard-vpn-split") : i18n.t("dashboard-vpn-full"),
        i18n.t(
          appliedVpn.dnsMode === "remote"
            ? "dashboard-vpn-dns-remote"
            : appliedVpn.dnsMode === "local-split"
              ? "dashboard-vpn-dns-local"
              : "dashboard-vpn-dns-disabled",
        ),
      ].join(" · ")
    : i18n.t("dashboard-vpn-unknown");
  const vpnChildren: Array<Node | string | null | undefined> = [
    el("p", { class: "intro" }, [i18n.t("dashboard-vpn-intro")]),
    el("div", { class: "vpn-status-strip" }, [
      el("p", { class: "vpn-applied-summary", id: "vpn-applied-state" }, [
        el("strong", {}, [i18n.t("dashboard-vpn-applied-state")]),
        `: ${appliedSummary}`,
      ]),
      el(
        "p",
        {
          class: vpnPending ? "vpn-pending-note pending" : "vpn-pending-note",
          id: "vpn-pending-state",
          role: "status",
        },
        [vpnPending ? i18n.t("dashboard-vpn-pending-state") : i18n.t("dashboard-vpn-clean-state")],
      ),
    ]),
    el("div", { class: "vpn-controls" }, [
      el("div", { class: "form-row switch-row" }, [
        toggle,
        el("label", { class: "field-label", for: "vpn-toggle" }, [i18n.t("dashboard-vpn-enable")]),
        el("span", { class: "explainer" }, [i18n.t("dashboard-vpn-enable-hint")]),
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "vpn-routing-mode" }, [i18n.t("dashboard-vpn-routing-mode")]),
        routingSelect,
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "vpn-exit-node" }, [i18n.t("dashboard-vpn-exit-node")]),
        exitSelect,
        el("span", { class: "explainer" }, [i18n.t("dashboard-vpn-exit-note")]),
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "vpn-dns-mode" }, [i18n.t("dashboard-vpn-dns-mode")]),
        dnsSelect,
      ]),
      dnsLeakWarning,
      el("div", { class: "form-row switch-row" }, [
        killSwitchInput,
        el("label", { class: "field-label", for: "vpn-kill-switch" }, [i18n.t("dashboard-vpn-kill-switch")]),
        el("span", { class: "explainer" }, [i18n.t("dashboard-vpn-firewall-note")]),
      ]),
      el("div", { class: "form-row" }, [
        el("label", { class: "field-label", for: "vpn-routes" }, [i18n.t("dashboard-vpn-routes")]),
        routesInput,
        el("span", { class: "explainer" }, [i18n.t("dashboard-vpn-routes-note")]),
      ]),
    ]),
    el("div", { class: "action-row" }, [
      planButton,
      el("a", { class: "inline-link", href: "#/network" }, [i18n.t("dashboard-open-network")]),
    ]),
  ];

  if (state.dashboardPlan) {
    const planBody = applyPlanResult(ctx, state.dashboardPlan, "vpn-plan-result");
    const confirm = el("input", {
      id: "vpn-confirm",
      type: "checkbox",
      name: "confirm_vpn_apply",
      ariaLabel: i18n.t("network-confirm-apply"),
    });
    confirm.checked = state.dashboardConfirmed;
    const applyButton = el(
      "button",
      {
        type: "button",
        id: "vpn-apply-button",
        class: "danger-button",
        ariaLabel: i18n.t("dashboard-vpn-apply"),
        disabled: !state.dashboardConfirmed || state.dashboardBusy,
      },
      [state.dashboardBusy ? i18n.t("dashboard-applying") : i18n.t("dashboard-vpn-apply")],
    );
    confirm.addEventListener("change", () => {
      state.dashboardConfirmed = confirm.checked;
      applyButton.disabled = !confirm.checked || state.dashboardBusy;
    });
    applyButton.addEventListener("click", () => {
      void (async () => {
        if (!state.status || !state.dashboardPlan || !state.dashboardConfirmed) {
          ctx.setError(i18n.t("confirm-required"));
          ctx.rerender();
          return;
        }
        state.dashboardBusy = true;
        applyButton.disabled = true;
        applyButton.textContent = i18n.t("dashboard-applying");
        ctx.setError("");
        try {
          const response = await client.applyConfig(
            state.dashboardPlan.expected_generation,
            state.dashboardPlannedToml,
            `ui-vpn-${state.dashboardPlan.expected_generation}-${Date.now()}`,
          );
          state.lastOperation = response.operation;
          state.dashboardPlan = null;
          state.dashboardPlannedToml = "";
          state.dashboardConfirmed = false;
          state.vpnDraftDirty = false;
          state.appliedVpn = {
            enabled: state.vpnEnabled,
            splitTunnel: state.vpnSplitTunnel,
            exitNode: state.vpnExitNode,
            dnsMode: state.vpnDnsMode,
            killSwitch: state.killSwitch,
            routesText: state.vpnRoutesText,
          };
          state.settingsDraft = {};
          await loadState(client, state);
          state.status.generation = response.generation;
          ctx.setNotice(
            i18n.t("dashboard-vpn-applied", { generation: i18n.richNumber(response.generation) }),
          );
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          ctx.setError(friendlyErrorMessage(message, i18n));
        } finally {
          state.dashboardBusy = false;
          ctx.rerender();
        }
      })();
    });
    planBody.append(
      el("div", { class: "form-row" }, [
        confirm,
        el("label", { class: "field-label", for: "vpn-confirm" }, [i18n.t("network-confirm-apply")]),
      ]),
      el("div", { class: "action-row" }, [applyButton]),
    );
    vpnChildren.push(planBody);
  }
  wrapper.append(
    pageSection({
      id: "overview-vpn",
      title: i18n.t("dashboard-vpn-title"),
      description: i18n.t("dashboard-vpn-intro"),
      className: "vpn-card",
      children: vpnChildren,
    }),
  );

  // Human-readable network diagnostics (port/NAT/reachability).
  const frame = parseDetail(subsystemDetail(state, "frame-transport"));
  const boundRaw = frame.get("udp_bound");
  const bound = boundRaw && boundRaw !== "disabled" ? boundRaw : undefined;
  const udpPeers = frame.get("udp_peers");
  const paths = latestPaths(state);
  const directPaths = paths.filter((path) => path.kind === "added" || path.kind === "migrated");
  const natText =
    !state.diagnostics
      ? i18n.t("dashboard-diagnostics-unavailable")
      : directPaths.length > 0
        ? i18n.t("dashboard-nat-direct", { count: directPaths.length })
        : metrics.peers > 0
          ? i18n.t("dashboard-nat-relay", { count: metrics.peers })
          : i18n.t("dashboard-nat-waiting");
  const portText = bound
    ? i18n.t("dashboard-port-listening", { address: bound })
    : state.diagnostics
      ? i18n.t("dashboard-port-unbound")
      : i18n.t("dashboard-diagnostics-unavailable");
  const reachabilityText =
    state.contacts.length === 0
      ? i18n.t("dashboard-reachability-no-contacts")
      : metrics.peers > 0
        ? i18n.t("dashboard-reachability-peers", {
            peers: metrics.peers,
            paths: paths.length,
          })
        : i18n.t("dashboard-reachability-empty");
  const defaultUdpBind = "0.0.0.0:9443";
  const bindDefaultButton =
    !bound && state.diagnostics
      ? el(
          "button",
          {
            type: "button",
            id: "port-bind-default",
            class: "secondary-button",
            ariaLabel: i18n.t("dashboard-port-bind-default"),
          },
          [i18n.t("dashboard-port-bind-default")],
        )
      : null;
  if (bindDefaultButton) {
    bindDefaultButton.addEventListener("click", () => {
      state.draftToml = setTomlMessagingUdpBind(state.draftToml, defaultUdpBind);
      state.settingsDraft["messaging.udp_bind"] = defaultUdpBind;
      if (state.planSource === "network") {
        state.plan = null;
        state.plannedToml = "";
        state.planSource = null;
        state.confirmGates.networkApply = false;
      }
      state.error = "";
      state.notice = i18n.t("dashboard-port-bind-staged");
      window.location.hash = "#/network";
    });
  }
  wrapper.append(
    pageSection({
      id: "overview-network-diagnostics",
      title: i18n.t("dashboard-diagnostics-title"),
      description: i18n.t("dashboard-nat-hint"),
      className: "network-diagnostics-card",
      children: [
      el("dl", { class: "kv-list" }, [
        el("dt", {}, [i18n.t("dashboard-port-status")]),
        el("dd", { id: "port-status" }, [
          el("span", { class: "diagnostic-value" }, [
            portText,
            udpPeers ? ` · ${i18n.t("dashboard-udp-peers", { count: udpPeers })}` : "",
          ]),
          el("span", { class: "diagnostic-hint", id: "port-status-hint" }, [
            bound ? i18n.t("dashboard-port-hint") : i18n.t("dashboard-port-unbound-hint"),
          ]),
          bindDefaultButton,
        ]),
        el("dt", {}, [i18n.t("dashboard-nat-status")]),
        el("dd", { id: "nat-status" }, [
          el("span", { class: "diagnostic-value" }, [natText]),
          el("span", { class: "diagnostic-hint", id: "nat-status-hint" }, [
            i18n.t("dashboard-nat-hint"),
          ]),
        ]),
        el("dt", {}, [i18n.t("dashboard-reachability")]),
        el("dd", { id: "reachability-status" }, [
          el("span", { class: "diagnostic-value" }, [reachabilityText]),
          el("span", { class: "diagnostic-hint", id: "reachability-status-hint" }, [
            i18n.t("dashboard-reachability-hint"),
          ]),
        ]),
      ]),
      el("div", { class: "action-row" }, [
        el("a", { class: "inline-link", href: "#/diagnostics" }, [i18n.t("dashboard-open-diagnostics")]),
        el("a", { class: "inline-link", href: "#/setup" }, [i18n.t("dashboard-open-setup")]),
      ]),
      ],
    }),
  );
  return wrapper;
}

