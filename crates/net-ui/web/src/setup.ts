// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { el } from "./dom";
import { friendlyErrorMessage } from "./errors";
import { runConnectionCheck } from "./health";
import {
  DEFAULT_NODE_KEY_HANDLE,
  DEFAULT_USER_KEY_HANDLE,
  SETUP_STEPS,
  applySetupNetworkMode,
  applySetupPreset,
  buildSetupToml,
  profileTomlFromSetup,
  resetSetupDraft,
  saveSetupDraft,
  setupNetworkMode,
  validateSetupDraft,
  type SetupDefaults,
  type SetupNetworkMode,
} from "./onboarding";
import { renderQrSvg } from "./qr";
import { PRESETS, derivedConnectionKind, loadState } from "./state";
import { buildContactLink, saveSetupDismissed, workspaceIdempotencyKey } from "./workspace";
import type { ViewContext } from "./views";

let identityAdvancedOpen = false;
let networkAdvancedOpen = false;

function setupDefaults(ctx: ViewContext): SetupDefaults {
  const state = ctx.state;
  const stateDir = state.diagnostics?.service?.state_dir ?? state.shellDiagnostics?.state_dir ?? "";
  const allowRelay = state.explain?.entries.find((entry) => entry.key === "routing.allow_relay")?.value;
  const dht = state.explain?.entries.find((entry) => entry.key === "network.enable_dht")?.value;
  return {
    displayName: state.messages?.local_id.trim() ?? "",
    stateDir,
    storageLocation: stateDir.length > 0 ? `${stateDir.replace(/\/+$/, "")}/store-forward` : "store-forward",
    preset: state.status?.preset ?? "fast-transfer",
    vpnEnabled: state.vpnEnabled,
    routingMode: state.vpnSplitTunnel ? "split" : "full",
    exitNode: state.vpnExitNode,
    dnsMode: state.vpnDnsMode,
    killSwitch: state.killSwitch,
    natTraversal: allowRelay === undefined ? state.setup.natTraversal : allowRelay === "true",
    peerDiscovery: dht === undefined ? state.setup.peerDiscovery : dht === "true",
  };
}

function statusPill(i18n: ViewContext["i18n"], ok: boolean, okKey: string, pendingKey: string): HTMLElement {
  return el("span", { class: ok ? "status-pill status-ok" : "status-pill status-pending" }, [
    i18n.t(ok ? okKey : pendingKey),
  ]);
}

function wizardSteps(i18n: ViewContext["i18n"], current: number, completed: boolean): HTMLOListElement {
  const titles = ["setup-step-identity", "setup-step-network", "setup-step-review"];
  const list = el("ol", { class: "wizard-step-list" });
  titles.forEach((key, index) => {
    const number = index + 1;
    const isCurrent = !completed && number === current;
    const isDone = completed || number < current;
    const children: Array<Node | string> = [
      el("span", { class: "wizard-step-number", ariaHidden: true }, [isDone ? "✓" : String(number)]),
      el("span", { class: "wizard-step-label" }, [i18n.t(key)]),
    ];
    if (isDone) {
      children.push(el("span", { class: "visually-hidden" }, [` (${i18n.t("setup-done")})`]));
    }
    const item = el(
      "li",
      {
        class: isCurrent ? "wizard-step-item current" : isDone ? "wizard-step-item done" : "wizard-step-item",
        ...(isCurrent ? { ariaCurrent: "step" as const } : {}),
      },
      children,
    );
    list.append(item);
  });
  return list;
}

function field(
  i18n: ViewContext["i18n"],
  id: string,
  labelKey: string,
  control: HTMLElement,
  hintKey?: string,
): HTMLElement {
  const children: Array<Node | string> = [
    el("label", { class: "field-label", for: id }, [i18n.t(labelKey)]),
    control,
  ];
  if (hintKey) {
    const hintId = `${id}-hint`;
    control.setAttribute("aria-describedby", hintId);
    children.push(el("p", { class: "explainer", id: hintId }, [i18n.t(hintKey)]));
  }
  return el("div", { class: "form-row setup-field" }, children);
}

export function renderSetupWizard(ctx: ViewContext): HTMLElement {
  const { i18n, state, client } = ctx;
  const draft = state.setup;
  const section = el("section", { class: "surface setup-wizard" });
  section.append(
    el("h1", { id: "surface-heading", class: "section-title" }, [
      i18n.t("setup-wizard-title"),
      " ",
      el("a", { class: "help-link", href: "#/docs/setup", ariaLabel: i18n.t("help-link-aria", { control: i18n.t("setup-wizard-title") }) }, ["?"]),
    ]),
    el("p", { class: "intro" }, [i18n.t("setup-wizard-intro")]),
  );

  const persist = (rerender: boolean): void => {
    saveSetupDraft(draft);
    if (rerender) ctx.rerender();
  };

  if (!draft.completed) {
    section.append(
      el("div", { class: "wizard-progress" }, [
        el("p", { class: "wizard-progress-label" }, [
          i18n.t("setup-progress-step", { step: i18n.richNumber(draft.step), total: i18n.richNumber(SETUP_STEPS) }),
        ]),
        wizardSteps(i18n, draft.step, draft.completed),
      ]),
    );
  } else {
    section.append(wizardSteps(i18n, draft.step, true));
  }

  const stepBody = el("div", { class: "card wizard-card", id: "setup-step-body", ariaLive: "polite" });

  if (draft.step === 1 && !draft.completed) {
    const localId = state.messages?.local_id.trim() ?? "";
    const nameInput = el("input", {
      id: "setup-display-name",
      type: "text",
      name: "display_name",
      ariaLabel: i18n.t("setup-display-name"),
      value: draft.displayName,
    });
    nameInput.maxLength = 64;
    nameInput.addEventListener("input", () => {
      draft.displayName = nameInput.value;
      saveSetupDraft(draft);
    });
    const nodeKeyDisplay = el("code", { id: "setup-node-key-handle" }, [draft.nodeKeyHandle]);
    const userKeyDisplay = el("code", { id: "setup-user-key-handle" }, [draft.userKeyHandle]);
    const suiteOk =
      state.status !== null &&
      (state.status.suite_state.toLowerCase() === "active" || state.status.suite_state.toLowerCase() === "ok");
    stepBody.append(
      el("h2", { class: "card-title", id: "setup-step-identity" }, [i18n.t("setup-step-identity")]),
      el("p", { class: "intro" }, [i18n.t("setup-identity-intro")]),
      el("dl", { class: "kv-list" }, [
        el("dt", {}, [i18n.t("messages-local-id")]),
        el("dd", { id: "setup-local-id" }, [localId || i18n.t("setup-identity-pending")]),
        el("dt", {}, [i18n.t("setup-key-status")]),
        el("dd", {}, [
          statusPill(i18n, suiteOk, "setup-key-ready", "setup-key-pending"),
          " ",
          state.status
            ? i18n.t("dashboard-suite-detail", {
                suite: i18n.richNumber(state.status.suite_id),
                state: state.status.suite_state,
              })
            : i18n.t("loading"),
        ]),
      ]),
      field(i18n, "setup-display-name", "setup-display-name", nameInput, "setup-display-name-hint"),
      el("p", { class: "explainer" }, [i18n.t("setup-key-custody-note")]),
      (() => {
        const advanced = el("details", { class: "advanced-disclosure", id: "setup-identity-advanced" }, [
          el("summary", { id: "setup-identity-advanced-summary" }, [i18n.t("setup-advanced")]),
          el("div", { class: "form-row setup-field" }, [
            el("span", { class: "field-label" }, [i18n.t("setup-node-key-handle")]),
            nodeKeyDisplay,
          ]),
          el("div", { class: "form-row setup-field" }, [
            el("span", { class: "field-label" }, [i18n.t("setup-user-key-handle")]),
            userKeyDisplay,
          ]),
        ]);
        advanced.open = identityAdvancedOpen;
        advanced.addEventListener("toggle", () => {
          identityAdvancedOpen = advanced.open;
        });
        return advanced;
      })(),
      el("div", { class: "action-row wizard-actions" }, [
        (() => {
          const button = el("button", {
            type: "button",
            id: "setup-next-1",
            ariaLabel: i18n.t("setup-next"),
          }, [i18n.t("setup-next")]);
          button.addEventListener("click", () => {
            draft.displayName = nameInput.value.trim();
            draft.nodeKeyHandle = DEFAULT_NODE_KEY_HANDLE;
            draft.userKeyHandle = DEFAULT_USER_KEY_HANDLE;
            const problem = validateSetupDraft(draft);
            if (problem) {
              ctx.setError(i18n.t(problem));
              ctx.rerender();
              return;
            }
            draft.step = 2;
            ctx.setError("");
            persist(true);
          });
          return button;
        })(),
      ]),
    );
  } else if (draft.step === 2 && !draft.completed) {
    const stateDir = state.diagnostics?.service?.state_dir ?? state.shellDiagnostics?.state_dir ?? "";
    const storageInput = el("input", {
      id: "setup-storage-location",
      type: "text",
      name: "store_forward_location",
      ariaLabel: i18n.t("setup-storage-location"),
      value: draft.storageLocation,
    });
    storageInput.addEventListener("input", () => {
      draft.storageLocation = storageInput.value;
      saveSetupDraft(draft);
    });
    const networkModeSelect = el("select", {
      id: "setup-network-mode",
      name: "network_mode",
      ariaLabel: i18n.t("setup-network-mode"),
    });
    networkModeSelect.append(
      el("option", { value: "internet" }, [i18n.t("setup-network-mode-internet")]),
      el("option", { value: "lan" }, [i18n.t("setup-network-mode-lan")]),
      el("option", { value: "constrained" }, [i18n.t("setup-network-mode-constrained")]),
    );
    networkModeSelect.value = setupNetworkMode(draft);
    networkModeSelect.addEventListener("change", () => {
      const mode: SetupNetworkMode =
        networkModeSelect.value === "lan"
          ? "lan"
          : networkModeSelect.value === "constrained"
            ? "constrained"
            : "internet";
      applySetupNetworkMode(draft, mode);
      persist(true);
    });
    const presetSelect = el("select", {
      id: "setup-preset",
      name: "preset",
      ariaLabel: i18n.t("connect-preset-label"),
    });
    for (const preset of PRESETS) {
      presetSelect.append(el("option", { value: preset }, [i18n.t(`connect-preset-${preset}`)]));
    }
    presetSelect.value = draft.preset;
    presetSelect.addEventListener("change", () => {
      applySetupPreset(draft, presetSelect.value);
      persist(true);
    });
    const natToggle = el("input", {
      id: "setup-nat",
      type: "checkbox",
      name: "nat_traversal",
      ariaLabel: i18n.t("setup-nat"),
      ariaDescribedBy: "setup-nat-hint",
    });
    natToggle.checked = draft.natTraversal;
    natToggle.addEventListener("change", () => {
      draft.natTraversal = natToggle.checked;
      saveSetupDraft(draft);
    });
    const discoveryToggle = el("input", {
      id: "setup-discovery",
      type: "checkbox",
      name: "peer_discovery",
      ariaLabel: i18n.t("setup-discovery"),
      ariaDescribedBy: "setup-discovery-hint",
    });
    discoveryToggle.checked = draft.peerDiscovery;
    discoveryToggle.addEventListener("change", () => {
      draft.peerDiscovery = discoveryToggle.checked;
      saveSetupDraft(draft);
    });
    const vpnToggle = el("input", {
      id: "setup-vpn-enabled",
      type: "checkbox",
      name: "vpn_enabled",
      ariaLabel: i18n.t("dashboard-vpn-enable"),
      ariaDescribedBy: "setup-vpn-enabled-hint",
    });
    vpnToggle.checked = draft.vpnEnabled;
    const routingSelect = el("select", {
      id: "setup-routing-mode",
      name: "vpn_routing_mode",
      ariaLabel: i18n.t("dashboard-vpn-routing-mode"),
    });
    routingSelect.append(
      el("option", { value: "split" }, [i18n.t("dashboard-vpn-split")]),
      el("option", { value: "full" }, [i18n.t("dashboard-vpn-full")]),
    );
    routingSelect.value = draft.routingMode;
    routingSelect.addEventListener("change", () => {
      draft.routingMode = routingSelect.value === "full" ? "full" : "split";
      saveSetupDraft(draft);
    });
    const exitSelect = el("select", {
      id: "setup-exit-node",
      name: "vpn_exit_node",
      ariaLabel: i18n.t("dashboard-vpn-exit-node"),
    });
    exitSelect.append(el("option", { value: "" }, [i18n.t("dashboard-vpn-exit-auto")]));
    let hasConfiguredExit = draft.exitNode.length === 0;
    for (const contact of state.contacts) {
      if (contact.blocked) continue;
      const endpoint = state.contactEndpoints[contact.peer];
      if (!endpoint) continue;
      if (endpoint === draft.exitNode) hasConfiguredExit = true;
      exitSelect.append(el("option", { value: endpoint }, [contact.petname || contact.peer]));
    }
    if (!hasConfiguredExit) {
      exitSelect.append(el("option", { value: draft.exitNode }, [draft.exitNode]));
    }
    exitSelect.value = draft.exitNode;
    exitSelect.addEventListener("change", () => {
      draft.exitNode = exitSelect.value;
      saveSetupDraft(draft);
    });
    const dnsSelect = el("select", {
      id: "setup-dns-mode",
      name: "vpn_dns_mode",
      ariaLabel: i18n.t("dashboard-vpn-dns-mode"),
    });
    dnsSelect.append(
      el("option", { value: "disabled" }, [i18n.t("dashboard-vpn-dns-disabled")]),
      el("option", { value: "local-split" }, [i18n.t("dashboard-vpn-dns-local")]),
      el("option", { value: "remote" }, [i18n.t("dashboard-vpn-dns-remote")]),
    );
    dnsSelect.value = draft.dnsMode;
    dnsSelect.addEventListener("change", () => {
      draft.dnsMode = dnsSelect.value === "remote" ? "remote" : dnsSelect.value === "local-split" ? "local-split" : "disabled";
      saveSetupDraft(draft);
    });
    vpnToggle.addEventListener("change", () => {
      draft.vpnEnabled = vpnToggle.checked;
      if (draft.vpnEnabled && draft.dnsMode === "disabled") {
        draft.dnsMode = "remote";
        dnsSelect.value = "remote";
      }
      persist(true);
    });
    const killSwitch = el("input", {
      id: "setup-kill-switch",
      type: "checkbox",
      name: "vpn_kill_switch",
      ariaLabel: i18n.t("dashboard-vpn-kill-switch"),
      ariaDescribedBy: "setup-kill-switch-hint",
    });
    killSwitch.checked = draft.killSwitch;
    killSwitch.addEventListener("change", () => {
      draft.killSwitch = killSwitch.checked;
      saveSetupDraft(draft);
    });
    const networkAdvanced = el("details", { class: "advanced-disclosure", id: "setup-network-advanced" }, [
      el("summary", { id: "setup-network-advanced-summary" }, [i18n.t("setup-advanced")]),
      el("dl", { class: "kv-list" }, [
        el("dt", {}, [i18n.t("setup-state-dir")]),
        el("dd", { id: "setup-state-dir" }, [stateDir || i18n.t("setup-state-dir-unknown")]),
      ]),
      field(i18n, "setup-storage-location", "setup-storage-location", storageInput, "setup-storage-hint"),
      field(i18n, "setup-preset", "connect-preset-label", presetSelect, "setup-preset-hint"),
      el("div", { class: "form-row switch-row" }, [
        natToggle,
        el("label", { class: "field-label", for: "setup-nat" }, [i18n.t("setup-nat")]),
        el("span", { class: "explainer", id: "setup-nat-hint" }, [i18n.t("setup-nat-hint")]),
      ]),
      el("div", { class: "form-row switch-row" }, [
        discoveryToggle,
        el("label", { class: "field-label", for: "setup-discovery" }, [i18n.t("setup-discovery")]),
        el("span", { class: "explainer", id: "setup-discovery-hint" }, [i18n.t("setup-discovery-hint")]),
      ]),
      field(i18n, "setup-routing-mode", "dashboard-vpn-routing-mode", routingSelect, "setup-routing-hint"),
      field(i18n, "setup-exit-node", "dashboard-vpn-exit-node", exitSelect, "dashboard-vpn-exit-note"),
      field(i18n, "setup-dns-mode", "dashboard-vpn-dns-mode", dnsSelect),
      el("div", { class: "form-row switch-row" }, [
        killSwitch,
        el("label", { class: "field-label", for: "setup-kill-switch" }, [i18n.t("dashboard-vpn-kill-switch")]),
        el("span", { class: "explainer", id: "setup-kill-switch-hint" }, [i18n.t("dashboard-vpn-firewall-note")]),
      ]),
    ]);
    networkAdvanced.open = networkAdvancedOpen;
    networkAdvanced.addEventListener("toggle", () => {
      networkAdvancedOpen = networkAdvanced.open;
    });
    stepBody.append(
      el("h2", { class: "card-title", id: "setup-step-network" }, [i18n.t("setup-step-network")]),
      el("p", { class: "intro" }, [i18n.t("setup-network-simple-intro")]),
      el("dl", { class: "kv-list" }, [
        el("dt", {}, [i18n.t("setup-smart-defaults")]),
        el("dd", {}, [i18n.t("setup-smart-defaults-value")]),
      ]),
      field(i18n, "setup-network-mode", "setup-network-mode", networkModeSelect, "setup-network-mode-hint"),
      el("h3", { class: "wizard-subheading", id: "setup-step-vpn" }, [i18n.t("setup-step-vpn")]),
      el("p", { class: "intro" }, [i18n.t("setup-vpn-intro")]),
      el("div", { class: "form-row switch-row" }, [
        vpnToggle,
        el("label", { class: "field-label", for: "setup-vpn-enabled" }, [i18n.t("dashboard-vpn-enable")]),
        el("span", { class: "explainer", id: "setup-vpn-enabled-hint" }, [i18n.t("dashboard-vpn-enable-hint")]),
      ]),
      networkAdvanced,
      el("div", { class: "action-row wizard-actions" }, [
        (() => {
          const button = el("button", { type: "button", id: "setup-back-2", class: "secondary-button", ariaLabel: i18n.t("setup-back") }, [i18n.t("setup-back")]);
          button.addEventListener("click", () => {
            draft.storageLocation = storageInput.value;
            draft.step = 1;
            persist(true);
          });
          return button;
        })(),
        (() => {
          const button = el("button", { type: "button", id: "setup-next-2", ariaLabel: i18n.t("setup-next") }, [i18n.t("setup-next")]);
          button.addEventListener("click", () => {
            draft.storageLocation = storageInput.value.trim();
            const problem = validateSetupDraft(draft);
            if (problem) {
              ctx.setError(i18n.t(problem));
              ctx.rerender();
              return;
            }
            draft.step = 3;
            state.setupPlan = null;
            state.setupPlannedToml = "";
            state.setupAutoPlanStarted = false;
            ctx.setError("");
            persist(true);
          });
          return button;
        })(),
      ]),
    );
  } else if (draft.step === 3 && !draft.completed) {
    const toml = buildSetupToml(draft);
    const preview = el("pre", { class: "toml-preview", id: "setup-toml-preview", tabIndex: 0 }, [toml]);
    const advanced = el("details", { class: "advanced-disclosure", id: "setup-advanced" }, [
      el("summary", { id: "setup-advanced-summary" }, [i18n.t("setup-review-toml")]),
      el("p", { class: "explainer" }, [i18n.t("setup-review-toml-hint")]),
      preview,
    ]);
    const planButton = el(
      "button",
      {
        type: "button",
        id: "setup-plan-button",
        ariaLabel: i18n.t("setup-plan"),
        disabled: state.setupBusy,
      },
      [state.setupBusy ? i18n.t("dashboard-planning") : i18n.t("setup-plan")],
    );
    const requestSetupPlan = (): void => {
      void (async () => {
        if (!state.status) {
          ctx.setError(i18n.t("loading"));
          ctx.rerender();
          return;
        }
        state.setupBusy = true;
        state.setupPlan = null;
        state.setupPlannedToml = "";
        ctx.setError("");
        ctx.rerender();
        try {
          const desired = buildSetupToml(state.setup);
          const plan = await client.planConfig(state.status.generation, desired);
          state.setupPlan = plan;
          state.setupPlannedToml = desired;
          ctx.setNotice(i18n.t("setup-plan-ready"));
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          ctx.setError(friendlyErrorMessage(message, i18n));
        } finally {
          state.setupBusy = false;
          ctx.rerender();
        }
      })();
    };
    planButton.addEventListener("click", () => {
      requestSetupPlan();
    });
    if (!state.setupPlan && !state.setupBusy && !state.setupAutoPlanStarted) {
      state.setupAutoPlanStarted = true;
      queueMicrotask(() => {
        requestSetupPlan();
      });
    }
    const planChildren: HTMLElement[] = [];
    if (state.setupPlan) {
      const plan = state.setupPlan;
      const planBox = el("div", { class: "plan-result", id: "setup-plan-result", ariaLive: "polite" }, [
        el("p", { class: "plan-summary" }, [
          i18n.t("dashboard-plan-summary", {
            from: i18n.richNumber(plan.expected_generation),
            to: i18n.richNumber(plan.next_generation),
          }),
        ]),
      ]);
      if (plan.changes.length > 0) {
        const list = el("ul", { class: "plan-change-list" });
        for (const change of plan.changes) {
          list.append(
            el("li", {}, [el("code", {}, [change.key]), `: ${change.old_value || "—"} → ${change.new_value || "—"}`]),
          );
        }
        planBox.append(list);
      } else {
        planBox.append(el("p", { class: "empty" }, [i18n.t("dashboard-plan-empty")]));
      }
      const confirm = el("input", {
        id: "setup-confirm",
        type: "checkbox",
        name: "confirm_setup",
        ariaLabel: i18n.t("setup-confirm"),
      });
      const applyButton = el(
        "button",
        {
          type: "button",
          id: "setup-apply",
          ariaLabel: i18n.t("setup-apply"),
          disabled: true,
        },
        [i18n.t("setup-apply")],
      );
      confirm.checked = state.confirmGates.setupApply;
      applyButton.disabled = !confirm.checked || state.setupBusy;
      confirm.addEventListener("change", () => {
        state.confirmGates.setupApply = confirm.checked;
        applyButton.disabled = !confirm.checked || state.setupBusy;
      });
      applyButton.addEventListener("click", () => {
        void (async () => {
          if (!state.status || !state.setupPlan || !confirm.checked) {
            ctx.setError(i18n.t("confirm-required"));
            ctx.rerender();
            return;
          }
          state.setupBusy = true;
          applyButton.disabled = true;
          ctx.setError("");
          try {
            const response = await client.applyConfig(
              state.setupPlan.expected_generation,
              state.setupPlannedToml,
              workspaceIdempotencyKey("setup-apply"),
            );
            state.lastOperation = response.operation;
            state.setupPlan = null;
            state.setupPlannedToml = "";
            state.confirmGates.setupApply = false;
            state.settingsDraft = {};
            state.vpnDraftDirty = false;
            await loadState(client, state);
            state.status.generation = response.generation;
            try {
              const existing = state.profiles.find((profile) => profile.name === "Guided setup");
              if (!existing) {
                const saved = await client.saveProfile(
                  "Guided setup",
                  "Created by the guided first-run wizard",
                  profileTomlFromSetup(state.setup),
                  workspaceIdempotencyKey("setup-profile"),
                );
                state.profiles = saved.profiles.map((record) => ({
                  name: record.name,
                  description: record.description,
                  toml: record.toml,
                  updatedAtMs: record.updated_at_ms,
                }));
              }
            } catch {
              // Profile saving is a convenience; the applied configuration is authoritative.
            }
            try {
              state.connectionCheck = await runConnectionCheck(client, state);
            } catch {
              // Connection check is informational and can be rerun from Overview.
            }
            state.setup.completed = true;
            state.setup.step = SETUP_STEPS;
            state.onboardingDismissed = true;
            saveSetupDismissed(true);
            saveSetupDraft(state.setup);
            ctx.setNotice(i18n.t("setup-applied", { generation: i18n.richNumber(response.generation) }));
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error);
            ctx.setError(friendlyErrorMessage(message, i18n));
          } finally {
            state.setupBusy = false;
            ctx.rerender();
          }
        })();
      });
      planBox.append(
        el("div", { class: "form-row" }, [
          confirm,
          el("label", { class: "field-label", for: "setup-confirm" }, [i18n.t("setup-confirm")]),
        ]),
        el("div", { class: "action-row" }, [applyButton]),
      );
      planChildren.push(planBox);
    }
    const networkMode = setupNetworkMode(draft);
    const routingSummary =
      draft.routingMode === "full" ? i18n.t("dashboard-vpn-full") : i18n.t("dashboard-vpn-split");
    stepBody.append(
      el("h2", { class: "card-title", id: "setup-step-review" }, [i18n.t("setup-step-review")]),
      el("p", { class: "intro" }, [i18n.t("setup-review-intro")]),
      el("h3", {}, [i18n.t("setup-review-summary")]),
      el("dl", { class: "kv-list" }, [
        el("dt", {}, [i18n.t("setup-display-name")]),
        el("dd", { id: "setup-review-name" }, [draft.displayName]),
        el("dt", {}, [i18n.t("setup-network-mode")]),
        el("dd", { id: "setup-review-network-mode" }, [i18n.t(`setup-network-mode-${networkMode}`)]),
        el("dt", {}, [i18n.t("connect-preset-label")]),
        el("dd", {}, [i18n.t(`connect-preset-${draft.preset}`)]),
        el("dt", {}, [i18n.t("setup-storage-location")]),
        el("dd", {}, [draft.storageLocation]),
        el("dt", {}, [i18n.t("dashboard-vpn-title")]),
        el("dd", {}, [draft.vpnEnabled ? i18n.t("yes") : i18n.t("no")]),
        el("dt", {}, [i18n.t("dashboard-vpn-routing-mode")]),
        el("dd", {}, [routingSummary]),
      ]),
      advanced,
      el("div", { class: "action-row" }, [planButton]),
      ...planChildren,
      el("div", { class: "action-row wizard-actions" }, [
        (() => {
          const button = el("button", { type: "button", id: "setup-back-3", class: "secondary-button", ariaLabel: i18n.t("setup-back") }, [i18n.t("setup-back")]);
          button.addEventListener("click", () => {
            draft.step = 2;
            state.setupPlan = null;
            state.setupAutoPlanStarted = false;
            state.confirmGates.setupApply = false;
            persist(true);
          });
          return button;
        })(),
      ]),
    );
  } else {
    const localId = state.messages?.local_id.trim() ?? "";
    const invite =
      localId.length > 0
        ? buildContactLink(localId, localId, state.status?.local_endpoint_hex ?? "")
        : null;
    const inviteWrap = el("div", { class: "setup-invite" });
    if (invite) {
      const input = el("input", {
        id: "setup-invite-link",
        type: "text",
        ariaLabel: i18n.t("setup-invite-link"),
        value: invite,
      });
      input.readOnly = true;
      const copy = el("button", { type: "button", id: "setup-invite-copy", ariaLabel: i18n.t("contact-link-copy") }, [
        i18n.t("contact-link-copy"),
      ]);
      copy.addEventListener("click", () => {
        void (async () => {
          try {
            await navigator.clipboard.writeText(invite);
            ctx.setNotice(i18n.t("contact-link-copied"));
            ctx.rerender();
          } catch {
            ctx.setError(i18n.t("setup-copy-failed"));
            ctx.rerender();
          }
        })();
      });
      inviteWrap.append(
        el("label", { class: "field-label", for: "setup-invite-link" }, [i18n.t("setup-invite-link")]),
        input,
        el("div", { class: "action-row" }, [copy]),
      );
      try {
        const qr = renderQrSvg(invite, i18n.t("setup-invite-qr-alt"), 176);
        qr.id = "setup-invite-qr";
        inviteWrap.append(el("div", { class: "qr-frame" }, [qr]));
      } catch {
        inviteWrap.append(el("p", { class: "explainer" }, [i18n.t("setup-invite-qr-unavailable")]));
      }
    } else {
      inviteWrap.append(el("p", { class: "empty" }, [i18n.t("people-link-unavailable")]));
    }
    const connection = derivedConnectionKind(state);
    const metrics = state.status
      ? [
          [i18n.t("overview-connection"), i18n.t(`connection-${connection}`)],
          [i18n.t("overview-peers"), i18n.t("active-peers", { count: state.status.active_peers })],
          [i18n.t("messages-local-id"), localId || "—"],
        ]
      : [];
    const rerun = el(
      "button",
      { type: "button", id: "setup-restart", class: "secondary-button", ariaLabel: i18n.t("setup-restart") },
      [i18n.t("setup-restart")],
    );
    rerun.addEventListener("click", () => {
      state.setup = resetSetupDraft(setupDefaults(ctx));
      state.setupPlan = null;
      state.setupPlannedToml = "";
      state.onboardingDismissed = false;
      ctx.setNotice(i18n.t("setup-restarted"));
      ctx.rerender();
    });
    stepBody.append(
      el("h2", { class: "card-title", id: "setup-step-done-title" }, [i18n.t("setup-step-done")]),
      el("p", { class: "intro" }, [i18n.t("setup-done-intro")]),
      el("dl", { class: "kv-list" }, metrics.flatMap(([label, value]) => [el("dt", {}, [label ?? ""]), el("dd", {}, [value ?? ""])])),
      el("h3", {}, [i18n.t("setup-invite-title")]),
      el("p", { class: "explainer" }, [i18n.t("setup-invite-intro")]),
      inviteWrap,
      el("div", { class: "action-row" }, [
        el("a", { class: "button-link", href: "#/messages", id: "setup-open-chat" }, [i18n.t("setup-open-chat")]),
        el("a", { class: "button-link secondary-button", href: "#/overview", id: "setup-open-dashboard" }, [i18n.t("setup-open-dashboard")]),
        el("a", { class: "button-link secondary-button", href: "#/peers-requests" }, [i18n.t("setup-open-people")]),
      ]),
      el("div", { class: "action-row" }, [rerun]),
    );
  }

  section.append(stepBody);
  return section;
}
