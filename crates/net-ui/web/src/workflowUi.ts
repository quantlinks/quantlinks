// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { el } from "./dom";
import type { ViewContext } from "./views";
import { contactLabel, shortPeerIdentifier } from "./workspace";
import {
  LOCAL_ACTOR,
  acceptMediaSession,
  acceptRequest,
  declineMediaSession,
  declineRequest,
  dismissRequest,
  endMediaSession,
  loadWorkflowState,
  markRequestsRead,
  mediaAction,
  requestMediaSession,
  setPeerBlocked,
  vpnAction,
  workflowAction,
  workflowCall,
  type MediaMode,
  type VpnNetwork,
} from "./workflows";

let notificationsOpen = false;
let sitePreviewOpen = "";
let activeSitePreviewId = "";

function selfId(): string {
  return loadWorkflowState().self || LOCAL_ACTOR;
}

function peerLabel(ctx: ViewContext, peer: string): string {
  if (peer === selfId() || peer === LOCAL_ACTOR) return ctx.i18n.t("workflow-you");
  const label = contactLabel(ctx.state.contacts, peer);
  return label || shortPeerIdentifier(peer) || peer;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function transferIsIncoming(direction: string): boolean {
  return direction === "incoming" || direction === "inbound";
}

function transferIsActive(state: string): boolean {
  return state === "receiving" || state === "sending" || state === "transferring" || state === "pending" || state === "accepted";
}

function transferLabel(state: string, i18n: ViewContext["i18n"]): string {
  if (state === "pending") return i18n.t("workflow-awaiting-acceptance");
  if (state === "accepted") return i18n.t("workflow-accepted");
  if (state === "declined") return i18n.t("workflow-declined");
  if (state === "cancelled") return i18n.t("workflow-cancelled");
  if (transferIsActive(state)) return i18n.t("workflow-transfer-active");
  if (state === "complete") return i18n.t("workflow-transfer-complete");
  return i18n.t("workflow-transfer-failed");
}

import { actionAnchorId, applyActionFeedback, beginAction, endAction, setActionError, setActionNotice } from "./actionFeedback";
async function runWorkflow(
  ctx: ViewContext,
  work: () => Promise<void>,
  noticeKey?: string,
  errorPrefix = "",
): Promise<void> {
  const anchor = actionAnchorId();
  ctx.state.notice = "";
  ctx.state.error = "";
  beginAction(anchor);
  try {
    await work();
    endAction();
    if (noticeKey) {
      const message = ctx.i18n.t(noticeKey);
      if (anchor) setActionNotice(anchor, message);
      else ctx.setNotice(message);
    } else if (!anchor) {
      ctx.setNotice("");
    }
  } catch (error) {
    endAction();
    const text = `${errorPrefix}${errorText(error)}`;
    if (anchor) setActionError(anchor, text);
    else ctx.setError(text);
  }
  ctx.rerender();
}

export function renderIncomingTransfersCard(ctx: ViewContext, peerFilter = ""): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const transfers = workflow.transfers.filter(
    (entry) =>
      entry.state !== "cancelled" &&
      entry.state !== "declined" &&
      (peerFilter.length === 0 || entry.peer === peerFilter),
  );
  const card = el("section", {
    class: "card active-transfers-card",
    id: peerFilter.length > 0 ? "contact-transfers-card" : "workflow-transfers-card",
  }, [
    el("h2", { class: "card-title" }, [i18n.t("transfer-current-title")]),
  ]);
  if (transfers.length === 0) {
    card.append(el("p", { class: "empty" }, [i18n.t("transfer-current-empty")]));
    return card;
  }
  const clear = el("button", { type: "button", class: "secondary-button", id: "transfer-clear-finished" }, [
    i18n.t("workflow-clear-finished"),
  ]);
  clear.addEventListener("click", () => {
    void runWorkflow(
      ctx,
      async () => {
        const inactive = transfers.filter((transfer) => !transferIsActive(transfer.state));
        await Promise.all(
          inactive.map((transfer) => workflowAction("transfers.clear", { id: transfer.id })),
        );
      },
      "workflow-transfers-cleared",
    );
  });
  const list = el("div", { class: "workflow-list" });
  for (const transfer of transfers) {
    const active = transferIsActive(transfer.state);
    const row = el("article", { class: "workflow-item", data: { resourceId: transfer.resource_id } });
    const progress = el("progress", { ariaLabel: i18n.t("workflow-transfer-progress") });
    progress.max = Math.max(1, transfer.total_bytes);
    progress.value = Math.min(transfer.total_bytes, transfer.bytes_received);
    row.append(
      el("p", {}, [
        el("strong", {}, [i18n.t("workflow-transfer-kind")]),
        ` ${transferIsIncoming(transfer.direction) ? i18n.t("workflow-incoming") : i18n.t("workflow-outgoing")} · `,
        transferLabel(transfer.state, i18n),
      ]),
      progress,
      el("p", { class: "explainer" }, [
        `${transfer.resource_id} · ${i18n.bytes(transfer.bytes_received)} / ${i18n.bytes(transfer.total_bytes)}`,
      ]),
    );
    const actions = el("div", { class: "inline-actions" });
    if (transferIsIncoming(transfer.direction) && transfer.state === "pending" && transfer.can_accept) {
      const accept = el("button", { type: "button", id: `transfer-accept-${transfer.resource_id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        void runWorkflow(
          ctx,
          () => workflowAction("transfers.accept", { id: transfer.id }),
          "workflow-transfer-accepted",
        );
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `transfer-decline-${transfer.resource_id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        void runWorkflow(
          ctx,
          () => workflowAction("transfers.decline", { id: transfer.id }),
          "workflow-transfer-declined",
        );
      });
      actions.append(accept, decline);
    }
    if (active && transfer.can_cancel) {
      const cancel = el("button", {
        type: "button",
        class: "danger-button",
        id: `transfer-cancel-${transfer.resource_id}`,
      }, [i18n.t("workflow-cancel")]);
      cancel.addEventListener("click", () => {
        void runWorkflow(
          ctx,
          () => workflowAction("transfers.cancel", { id: transfer.id }),
          "workflow-transfer-cancelled",
        );
      });
      actions.append(cancel);
    } else if (!active) {
      const dismiss = el("button", {
        type: "button",
        class: "secondary-button",
        id: `transfer-dismiss-${transfer.resource_id}`,
      }, [i18n.t("workflow-dismiss")]);
      dismiss.addEventListener("click", () => {
        void runWorkflow(
          ctx,
          () => workflowAction("transfers.clear", { id: transfer.id }),
          "workflow-transfer-dismissed",
        );
      });
      actions.append(dismiss);
    }
    const status = el("span", { class: "status-pill" }, [transferLabel(transfer.state, i18n)]);
    if (transfer.state === "pending" && transferIsIncoming(transfer.direction)) {
      status.textContent = i18n.t("workflow-awaiting-acceptance");
    }
    row.append(status, actions);
    list.append(row);
  }
  card.append(el("div", { class: "inline-actions" }, [clear]), list);
  return card;
}

function renderNotificationCenterPanel(ctx: ViewContext): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const panel = el("section", {
    class: "workflow-notification-panel",
    id: "notification-center-panel",
    ariaLabel: i18n.t("workflow-notifications-title"),
  });
  const head = el("div", { class: "inline-actions" }, [
    el("h2", { class: "card-title" }, [i18n.t("workflow-notifications-title")]),
  ]);
  const markRead = el("button", { type: "button", class: "secondary-button", id: "notifications-mark-read" }, [
    i18n.t("workflow-mark-all-read"),
  ]);
  markRead.addEventListener("click", () => {
    void runWorkflow(ctx, () => markRequestsRead());
  });
  head.append(markRead);
  panel.append(head);

  if (workflow.notifications.length === 0 && workflow.transfers.length === 0) {
    panel.append(el("p", { class: "empty" }, [i18n.t("workflow-notifications-empty")]));
    return panel;
  }
  const list = el("div", { class: "workflow-notification-list" });
  for (const transfer of workflow.transfers) {
    if (
      !transferIsIncoming(transfer.direction) ||
      transfer.state !== "pending" ||
      !transfer.can_accept
    ) {
      continue;
    }
    list.append(
      el("article", { class: "workflow-notification unread", data: { resourceId: transfer.resource_id } }, [
        el("strong", {}, [i18n.t("workflow-incoming-transfer")]),
        el("p", { class: "explainer" }, [
          i18n.t("workflow-transfer-size", { size: i18n.bytes(transfer.total_bytes) }),
        ]),
        el("div", { class: "inline-actions" }, [
          (() => {
            const button = el("button", { type: "button", id: `notification-transfer-accept-${transfer.resource_id}` }, [
              i18n.t("workflow-accept"),
            ]);
            button.addEventListener("click", () => {
              void runWorkflow(
                ctx,
                () => workflowAction("transfers.accept", { id: transfer.id }),
                "workflow-transfer-accepted",
              );
            });
            return button;
          })(),
          (() => {
            const button = el("button", {
              type: "button",
              class: "secondary-button",
              id: `notification-transfer-decline-${transfer.resource_id}`,
            }, [i18n.t("workflow-decline")]);
            button.addEventListener("click", () => {
              void runWorkflow(
                ctx,
                () => workflowAction("transfers.decline", { id: transfer.id }),
                "workflow-transfer-declined",
              );
            });
            return button;
          })(),
        ]),
      ]),
    );
  }
  for (const notification of workflow.notifications) {
    const row = el("article", {
      class: notification.read ? "workflow-notification" : "workflow-notification unread",
      data: { notificationId: notification.id, notificationKind: notification.kind },
    });
    row.append(
      el("strong", {}, [notification.summary]),
      el("p", { class: "explainer" }, [i18n.dateTime(notification.createdAtMs)]),
    );
    const actions = el("div", { class: "inline-actions" });
    if (notification.state === "pending") {
      const accept = el("button", { type: "button", id: `notification-accept-${notification.id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        void runWorkflow(ctx, () => acceptRequest(notification.requestId));
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `notification-decline-${notification.id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        void runWorkflow(ctx, () => declineRequest(notification.requestId));
      });
      actions.append(accept, decline);
    }
    const read = el("button", { type: "button", class: "secondary-button", id: `notification-read-${notification.id}` }, [
      i18n.t("workflow-mark-read"),
    ]);
    read.addEventListener("click", () => {
      void runWorkflow(ctx, () => markRequestsRead(notification.requestId));
    });
    const remove = el("button", {
      type: "button",
      class: "secondary-button",
      id: `notification-dismiss-${notification.id}`,
    }, [i18n.t("workflow-dismiss")]);
    remove.addEventListener("click", () => {
      if (notification.state === "pending") {
        void runWorkflow(ctx, () => declineRequest(notification.requestId));
      } else {
        void runWorkflow(ctx, () => dismissRequest(notification.requestId));
      }
    });
    actions.append(read, remove);
    row.append(actions);
    list.append(row);
  }
  panel.append(list);
  return panel;
}

export function renderNotificationBell(ctx: ViewContext): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const unread = workflow.notifications.filter((entry) => !entry.read).length;
  const wrap = el("div", { class: "workflow-notification-wrap" });
  const button = el("button", {
    type: "button",
    class: "secondary-button notification-button",
    id: "workflow-notifications-button",
    ariaExpanded: notificationsOpen,
  }, [i18n.t("workflow-notifications-button")]);
  button.append(el("span", { class: "nav-unread", id: "workflow-notifications-count", ariaHidden: true }, [String(unread)]));
  button.addEventListener("click", () => {
    notificationsOpen = !notificationsOpen;
    if (notificationsOpen) {
      void markRequestsRead().then(() => ctx.rerender());
    }
    ctx.rerender();
  });
  wrap.append(button);
  if (notificationsOpen) wrap.append(renderNotificationCenterPanel(ctx));
  return wrap;
}

function vpnActionButton(
  ctx: ViewContext,
  id: string,
  labelKey: string,
  work: () => Promise<void>,
  className = "",
): HTMLButtonElement {
  const button = el("button", {
    type: "button",
    class: className,
    id,
  }, [ctx.i18n.t(labelKey)]);
  button.addEventListener("click", () => {
    void runWorkflow(ctx, work);
  });
  return button;
}

function isVpnOwner(network: VpnNetwork): boolean {
  return network.owner === selfId();
}

function isVpnAdmin(network: VpnNetwork): boolean {
  const me = selfId();
  return network.owner === me || network.members.some((m) => m.peer === me && m.role === "admin");
}

function canVpnConnect(network: VpnNetwork): boolean {
  const member = network.members.find((entry) => entry.peer === selfId());
  return member !== undefined && member.connect;
}

function renderVpnNetworkCard(ctx: ViewContext, network: VpnNetwork): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const card = el("article", { class: "vpn-network-card", data: { vpnId: network.id } });
  const stateLine = el("p", { class: "explainer", id: `vpn-state-${network.id}` }, [
    `${network.serviceRunning ? i18n.t("workflow-vpn-running") : i18n.t("workflow-vpn-stopped")} · ${
      network.localConnected ? i18n.t("workflow-vpn-connected") : i18n.t("workflow-vpn-disconnected")
    } · ${i18n.t("workflow-vpn-epoch", { epoch: network.epoch })}`,
  ]);
  card.append(el("h3", {}, [network.name]));
  if (network.deviceError.length > 0) {
    card.append(
      el("p", { class: "explainer", id: `vpn-device-error-${network.id}`, role: "status" }, [
        i18n.t("workflow-vpn-device-error", { error: network.deviceError }),
      ]),
    );
  }
  const autoConnect = el("input", {
    type: "checkbox",
    id: `vpn-auto-connect-${network.id}`,
    ariaLabel: i18n.t("workflow-vpn-auto-connect"),
  });
  autoConnect.checked = network.autoConnect;
  autoConnect.addEventListener("change", () => {
    void runWorkflow(ctx, () =>
      vpnAction("set_auto_connect", { network: network.id, enabled: autoConnect.checked }),
    );
  });
  card.append(
    el("div", { class: "form-row" }, [
      autoConnect,
      el("label", { class: "field-label", for: `vpn-auto-connect-${network.id}` }, [
        i18n.t("workflow-vpn-auto-connect"),
      ]),
    ]),
  );
  const actions = el("div", { class: "inline-actions" });
  if (isVpnAdmin(network)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-service-toggle-${network.id}`,
        network.serviceRunning ? "workflow-vpn-stop-service" : "workflow-vpn-start-service",
        async () => {
          await vpnAction("set_service", { network: network.id, running: !network.serviceRunning });
        },
      ),
    );
  }
  if (canVpnConnect(network)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-connect-${network.id}`,
        network.localConnected ? "workflow-vpn-disconnect" : "workflow-vpn-connect",
        async () => {
          if (network.localConnected) {
            await vpnAction("disconnect", { network: network.id });
          } else {
            await vpnAction("connect", { network: network.id });
          }
        },
        network.localConnected ? "secondary-button" : "",
      ),
    );
  }
  if (isVpnOwner(network)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-delete-${network.id}`,
        "workflow-vpn-delete",
        async () => {
          if (window.confirm(i18n.t("workflow-vpn-delete-confirm", { name: network.name }))) {
            await vpnAction("delete", { network: network.id });
          }
        },
        "danger-button",
      ),
    );
  } else {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-leave-${network.id}`,
        "workflow-vpn-leave",
        async () => vpnAction("leave", { network: network.id }),
        "secondary-button",
      ),
    );
  }
  card.append(actions, stateLine);

  const members = el("div", { class: "vpn-member-list" });
  for (const member of network.members) {
    const name = peerLabel(ctx, member.peer);
    const row = el("div", { class: "vpn-member-row", data: { memberPeer: member.peer } });
    const roles =
      member.role === "owner"
        ? i18n.t("workflow-vpn-owner")
        : member.role === "admin"
          ? i18n.t("workflow-vpn-admin")
          : i18n.t("workflow-vpn-member");
    row.append(
      el("p", {}, [
        el("strong", {}, [name]),
        ` · ${roles} · ${
          member.connect ? i18n.t("workflow-vpn-connect-allowed") : i18n.t("workflow-vpn-connect-denied")
        }`,
      ]),
    );
    const rowActions = el("div", { class: "inline-actions" });
    if (isVpnAdmin(network)) {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-connect-grant-${network.id}-${member.peer}`,
          member.connect ? "workflow-vpn-revoke-connect" : "workflow-vpn-grant-connect",
          async () => {
            await vpnAction("set_grant", { network: network.id, peer: member.peer, granted: !member.connect });
          },
          "secondary-button",
        ),
      );
    }
    if (isVpnOwner(network) && member.peer !== network.owner) {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-admin-toggle-${network.id}-${member.peer}`,
          member.role === "admin" ? "workflow-vpn-remove-admin" : "workflow-vpn-make-admin",
          async () => {
            await vpnAction("set_admin", { network: network.id, peer: member.peer, admin: member.role !== "admin" });
          },
          "secondary-button",
        ),
      );
    }
    if (
      isVpnAdmin(network) &&
      member.peer !== network.owner &&
      (member.role !== "admin" || isVpnOwner(network))
    ) {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-remove-${network.id}-${member.peer}`,
          "workflow-vpn-remove-member",
          async () => {
            await vpnAction("remove_member", { network: network.id, peer: member.peer });
          },
          "secondary-button",
        ),
      );
    }
    row.append(rowActions);
    members.append(row);
  }
  card.append(members);

  if (!network.acceptedPolicy && network.mayConnect) {
    card.append(
      vpnActionButton(
        ctx,
        `vpn-accept-policy-${network.id}`,
        "workflow-accept",
        async () => {
          await vpnAction("accept_policy", { network: network.id });
        },
        "secondary-button",
      ),
    );
  }
  if (isVpnOwner(network)) {
    const target = el("select", { ariaLabel: i18n.t("workflow-vpn-transfer-target"), id: `vpn-transfer-target-${network.id}` });
    for (const member of network.members.filter((entry) => entry.peer !== network.owner)) {
      target.append(el("option", { value: member.peer }, [peerLabel(ctx, member.peer)]));
    }
    if (target.children.length > 0) {
      target.value = network.ownershipTransferTo;
      card.append(
        el("div", { class: "inline-actions" }, [
          target,
          vpnActionButton(
            ctx,
            `vpn-transfer-${network.id}`,
            "workflow-vpn-transfer-ownership",
            async () => {
              await vpnAction("propose_transfer", { network: network.id, successor: target.value });
            },
            "secondary-button",
          ),
        ]),
      );
    }
  }
  if (network.ownershipTransferTo.length > 0) {
    card.append(
      el("p", { class: "explainer", id: `vpn-transfer-pending-${network.id}` }, [
        i18n.t("workflow-vpn-transfer-pending", { peer: peerLabel(ctx, network.ownershipTransferTo) }),
      ]),
    );
  }
  const invites = workflow.vpnInvites.filter(
    (invite) => invite.networkId === network.id && invite.state === "pending",
  );
  if (invites.length > 0) {
    card.append(
      el("p", { class: "explainer" }, [
        i18n.t("workflow-vpn-invites-pending", {
          peers: invites.map((invite) => peerLabel(ctx, invite.to)).join(", "),
        }),
      ]),
    );
  }
  return card;
}

export function renderVpnNetworksCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
  const card = el("section", { class: "card vpn-networks-card", id: "vpn-networks-card" }, [
    el("h2", { class: "card-title" }, [i18n.t("workflow-vpn-title")]),
    el("p", { class: "intro" }, [i18n.t("workflow-vpn-intro")]),
  ]);
  if (!workflow.gates.vpn.open && workflow.gates.vpn.reason.length > 0) {
    card.append(
      el("p", { class: "explainer", id: "vpn-platform-gate", role: "status" }, [
        workflow.gates.vpn.reason,
      ]),
    );
  }

  const name = el("input", {
    id: "vpn-network-name",
    type: "text",
    ariaLabel: i18n.t("workflow-vpn-name-label"),
  });
  name.placeholder = i18n.t("workflow-vpn-name-placeholder");
  const contact = el("select", {
    id: "vpn-network-contact",
    ariaLabel: i18n.t("workflow-vpn-contact-label"),
  });
  contact.append(el("option", { value: "" }, [i18n.t("workflow-vpn-no-contact")]));
  for (const entry of state.contacts) {
    if (entry.blocked) continue;
    contact.append(el("option", { value: entry.peer }, [peerLabel(ctx, entry.peer)]));
  }
  const create = el("button", { type: "button", id: "vpn-network-create" }, [i18n.t("workflow-vpn-create")]);
  create.addEventListener("click", () => {
    void runWorkflow(ctx, async () => {
      await workflowAction("vpn.create", {
        name: name.value,
        service_running: false,
        ...(contact.value ? { peer: contact.value, grant: false } : {}),
      });
    }, "workflow-vpn-created");
  });
  card.append(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "vpn-network-name" }, [i18n.t("workflow-vpn-name-label")]),
      name,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "vpn-network-contact" }, [i18n.t("workflow-vpn-contact-label")]),
      contact,
    ]),
    el("div", { class: "action-row" }, [create]),
  );

  const list = el("div", { class: "vpn-network-list", id: "vpn-network-list" });
  if (workflow.vpnNetworks.length === 0) {
    list.append(el("p", { class: "empty" }, [i18n.t("workflow-vpn-empty")]));
  } else {
    for (const network of workflow.vpnNetworks) list.append(renderVpnNetworkCard(ctx, network));
  }
  card.append(list);

  const incoming = workflow.vpnInvites.filter(
    (invite) => invite.to === selfId() && invite.state === "pending",
  );
  for (const invite of incoming) {
    const row = el("article", { class: "workflow-item", id: `vpn-incoming-invite-${invite.id}` }, [
      el("p", {}, [i18n.t("workflow-vpn-invite-received", { name: invite.networkName, peer: peerLabel(ctx, invite.from) })]),
      (() => {
        const accept = el("button", { type: "button", id: `vpn-incoming-accept-${invite.id}` }, [
          i18n.t("workflow-accept"),
        ]);
        accept.addEventListener("click", () => {
          void runWorkflow(ctx, async () => {
            const request = workflow.notifications.find((entry) => entry.targetId === invite.networkId);
            if (!request) throw new Error("vpn-invite-not-found");
            await acceptRequest(request.requestId);
          }, "workflow-vpn-joined");
        });
        return accept;
      })(),
    ]);
    list.append(row);
  }

  for (const network of workflow.vpnNetworks) {
    if (!isVpnAdmin(network)) continue;
    const addPeer = el("select", { ariaLabel: i18n.t("workflow-vpn-add-member"), id: `vpn-add-peer-${network.id}` });
    for (const entry of state.contacts) {
      if (entry.blocked || network.members.some((member) => member.peer === entry.peer)) continue;
      if (
        workflow.vpnInvites.some(
          (invite) =>
            invite.networkId === network.id &&
            invite.to === entry.peer &&
            invite.state === "pending",
        )
      ) {
        continue;
      }
      addPeer.append(el("option", { value: entry.peer }, [peerLabel(ctx, entry.peer)]));
    }
    if (addPeer.children.length === 0) continue;
    addPeer.value = addPeer.children[0]?.getAttribute("value") ?? "";
    const add = el("button", { type: "button", id: `vpn-add-member-${network.id}` }, [
      i18n.t("workflow-vpn-add-member"),
    ]);
    add.addEventListener("click", () => {
      void runWorkflow(
        ctx,
        () => vpnAction("invite", { network: network.id, peer: addPeer.value, grant: false }),
        "workflow-vpn-invite-sent",
      );
    });
    card.append(el("div", { class: "inline-actions" }, [addPeer, add]));
  }
  return card;
}

const MEDIA_MODES: MediaMode[] = ["voice-note", "video-note", "ptt", "live-video"];

export function renderMediaSessionsCard(ctx: ViewContext, peerFilter = "", includeEnded = false): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
  const card = el("section", { class: "card media-sessions-card", id: "media-sessions-console" }, [
    el("h2", { class: "card-title" }, [i18n.t("workflow-media-title")]),
    el("p", { class: "intro" }, [i18n.t("workflow-media-intro")]),
  ]);
  if (!workflow.gates.media.open && workflow.gates.media.reason.length > 0) {
    card.append(
      el("p", { class: "explainer", id: "media-platform-gate", role: "status" }, [
        workflow.gates.media.reason,
      ]),
    );
  }
  const mediaStatus = el("p", { class: "explainer", id: "media-process-status" }, [
    i18n.t("workflow-media-boundary"),
  ]);
  card.append(mediaStatus);
  const mediaAvailable = workflow.mediaAvailable;
  const someUnavailable = MEDIA_MODES.some((mode) => !mediaAvailable[mode]);
  if (workflow.gates.media.open && someUnavailable) {
    const details = MEDIA_MODES.filter((mode) => !mediaAvailable[mode])
      .map((mode) => {
        const reason = workflow.mediaReasons[mode] || i18n.t("media-control-desc");
        return `${i18n.t(`workflow-media-mode-${mode}`)}: ${reason}`;
      })
      .join(" ");
    card.append(
      el("p", { class: "explainer", id: "media-modes-unavailable", role: "status" }, [details]),
    );
  }
  const peer = el("select", { id: "media-session-peer", ariaLabel: i18n.t("workflow-media-peer") });
  for (const entry of state.contacts) {
    if (!entry.blocked) peer.append(el("option", { value: entry.peer }, [peerLabel(ctx, entry.peer)]));
  }
  const peerValues = Array.from(peer.options).map((option) => option.value);
  if (peerFilter && peerValues.includes(peerFilter)) {
    peer.value = peerFilter;
    state.formDrafts.mediaSessionPeer = peerFilter;
  } else if (peerValues.includes(state.formDrafts.mediaSessionPeer)) {
    peer.value = state.formDrafts.mediaSessionPeer;
  } else if (peerValues.length > 0) {
    peer.value = peerValues[0] ?? "";
  }
  peer.addEventListener("change", () => {
    state.formDrafts.mediaSessionPeer = peer.value;
  });
  const modes = el("select", { id: "media-session-mode", ariaLabel: i18n.t("workflow-media-mode") });
  const selectedMode: MediaMode =
    MEDIA_MODES.find(
      (mode) => mode === state.formDrafts.mediaSessionMode && mediaAvailable[mode],
    ) ??
    MEDIA_MODES.find((mode) => mediaAvailable[mode]) ??
    "voice-note";
  for (const mode of MEDIA_MODES) {
    const reason = workflow.mediaReasons[mode];
    const label = i18n.t(`workflow-media-mode-${mode}`);
    const text = mediaAvailable[mode] || reason.length === 0 ? label : `${label} — ${reason}`;
    const option = el("option", { value: mode }, [text]);
    option.disabled = !mediaAvailable[mode];
    if (reason.length > 0) option.title = reason;
    if (mode === selectedMode) option.selected = true;
    modes.append(option);
  }
  modes.value = selectedMode;
  const modeReason = el("p", { class: "explainer", id: "media-session-mode-reason", role: "status" });
  const updateModeReason = (): void => {
    const selected = MEDIA_MODES.find((entry) => entry === modes.value);
    const reason = selected ? workflow.mediaReasons[selected] : "";
    modeReason.textContent = reason;
    modeReason.hidden = reason.length === 0;
  };
  updateModeReason();
  modes.addEventListener("change", () => {
    state.formDrafts.mediaSessionMode = modes.value;
    updateModeReason();
    updateModeControls();
  });
  const request = el("button", { type: "button", id: "media-session-request" }, [i18n.t("workflow-media-request")]);
  request.disabled = !mediaAvailable[selectedMode];
  request.addEventListener("click", () => {
    void runWorkflow(ctx, async () => {
      if (!peer.value) throw new Error("media-peer-required");
      const mode = MEDIA_MODES.find((entry) => entry === modes.value) ?? "voice-note";
      state.formDrafts.mediaSessionPeer = peer.value;
      state.formDrafts.mediaSessionMode = mode;
      await requestMediaSession(peer.value, [mode]);
    }, "workflow-media-requested");
  });
  let recordingId = "";
  let recordingStart: Promise<void> | null = null;
  const record = el("button", { type: "button", id: "media-note-record-button" }, [
    i18n.t("workflow-media-record-hold"),
  ]);
  const noteMode = (): boolean => modes.value === "voice-note" || modes.value === "video-note";
  const updateModeControls = (): void => {
    const isNote = noteMode();
    request.hidden = isNote;
    record.hidden = !isNote;
    const selected = MEDIA_MODES.find((entry) => entry === modes.value);
    record.disabled = selected === undefined || !mediaAvailable[selected];
  };
  const startRecording = async (): Promise<void> => {
    if (!peer.value || !noteMode()) return;
    const anchor = "media-note-record-button";
    beginAction(anchor);
    try {
      const view = await workflowCall<{ id?: string }>("media.note.record.start", {
        peer: peer.value,
        mode: modes.value,
      });
      recordingId = view.id ?? "";
      setActionNotice(anchor, i18n.t("workflow-media-recording"));
      endAction();
      applyActionFeedback();
    } catch (error) {
      endAction();
      setActionError(anchor, errorText(error));
      applyActionFeedback();
    }
  };
  const stopRecording = async (): Promise<void> => {
    const id = recordingId;
    recordingId = "";
    if (!id) return;
    await runWorkflow(
      ctx,
      () => mediaAction("note.record.stop", { session: id }),
      "workflow-media-note-sent",
    );
  };
  record.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    if (record.disabled) return;
    recordingStart = startRecording();
    const release = (): void => {
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", release);
      void (async () => {
        await recordingStart;
        await stopRecording();
      })();
    };
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
  });
  record.addEventListener("keydown", (event) => {
    if ((event.key === " " || event.key === "Enter") && !event.repeat) {
      event.preventDefault();
      recordingStart = startRecording();
    }
  });
  record.addEventListener("keyup", (event) => {
    if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      void (async () => {
        await recordingStart;
        await stopRecording();
      })();
    }
  });
  updateModeControls();
  card.append(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "media-session-peer" }, [i18n.t("workflow-media-peer")]),
      peer,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "media-session-mode" }, [i18n.t("workflow-media-mode")]),
      modes,
    ]),
    modeReason,
    el("div", { class: "action-row" }, [request, record]),
  );

  const sessions = workflow.mediaSessions.filter((session) => {
    if (peerFilter && session.peer !== peerFilter) return false;
    return includeEnded || (session.state !== "ended" && session.state !== "declined");
  });
  const endedCount = sessions.filter(
    (session) => session.state === "ended" || session.state === "declined",
  ).length;
  if (includeEnded && endedCount > 0) {
    const clear = el("button", {
      type: "button",
      class: "secondary-button",
      id: "media-history-clear",
    }, [i18n.t("workflow-media-clear-history")]);
    clear.addEventListener("click", () => {
      void runWorkflow(ctx, () => mediaAction("clear", {}), "workflow-media-history-cleared");
    });
    card.append(el("div", { class: "action-row" }, [clear]));
  }
  const list = el("div", { class: "workflow-list", id: "media-session-list" });
  if (sessions.length === 0) {
    list.append(el("p", { class: "empty" }, [i18n.t("workflow-media-empty")]));
  }
  for (const session of sessions) {
    const row = el("article", { class: "workflow-item", data: { mediaSessionId: session.id } });
    const outgoing = session.from === selfId() || session.from === LOCAL_ACTOR;
    const direction = outgoing ? i18n.t("workflow-outgoing") : i18n.t("workflow-incoming");
    row.append(
      el("p", {}, [
        el("strong", {}, [peerLabel(ctx, session.peer)]),
        ` · ${session.modes.map((mode) => i18n.t(`workflow-media-mode-${mode}`)).join(", ")} · ${direction}`,
      ]),
      el("span", {
        class: session.state === "active" ? "status-pill status-ok" : "status-pill",
        id: `media-session-state-${session.id}`,
      }, [i18n.t(`workflow-media-state-${session.state}`)]),
    );
    if (session.state === "active" && session.preview) {
      const preview = el("img", {
        class: "media-capture-preview",
        alt: i18n.t("workflow-media-capture-preview"),
      });
      preview.src = session.preview;
      row.append(preview);
    }
    if (session.reason) {
      row.append(el("p", { class: "explainer" }, [session.reason]));
    }
    const actions = el("div", { class: "inline-actions" });
    if (session.state === "pending" && !outgoing) {
      const accept = el("button", { type: "button", id: `media-session-accept-${session.id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        void runWorkflow(ctx, () => acceptMediaSession(session.id), "workflow-media-accepted");
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `media-session-decline-${session.id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        void runWorkflow(ctx, () => declineMediaSession(session.id), "workflow-media-declined");
      });
      actions.append(accept, decline);
    }
    if (session.state === "active") {
      const capture = el("button", {
        type: "button",
        id: `media-session-capture-${session.id}`,
      }, [i18n.t("workflow-media-capture")]);
      capture.addEventListener("click", () => {
        void runWorkflow(ctx, async () => {
          await mediaAction("start", { session: session.id });
        }, "workflow-media-capture-started");
      });
      actions.append(capture);
      if (session.mode === "ptt") {
        const press = el("button", { type: "button", id: `media-session-ptt-press-${session.id}` }, [
          i18n.t("workflow-media-ptt-press"),
        ]);
        press.addEventListener("click", () => {
          void runWorkflow(ctx, () => mediaAction("ptt_press", { session: session.id }));
        });
        const release = el("button", { type: "button", class: "secondary-button", id: `media-session-ptt-release-${session.id}` }, [
          i18n.t("workflow-media-ptt-release"),
        ]);
        release.addEventListener("click", () => {
          void runWorkflow(ctx, () => mediaAction("ptt_release", { session: session.id }));
        });
        actions.append(press, release);
      }
    }
    if (session.state === "pending" || session.state === "active") {
      const stop = el("button", {
        type: "button",
        class: "danger-button",
        id: `media-session-stop-${session.id}`,
      }, [i18n.t("workflow-media-stop")]);
      stop.addEventListener("click", () => {
        void runWorkflow(ctx, () => endMediaSession(session.id), "workflow-media-stopped");
      });
      actions.append(stop);
    }
    row.append(actions);
    list.append(row);
  }
  card.append(list);
  return card;
}

export function renderContactSites(ctx: ViewContext, peer: string): HTMLElement {
  const { i18n, state } = ctx;
  const contact = state.contacts.find((entry) => entry.peer === peer);
  const sites = (contact?.services ?? []).filter((service) => service.kind === "site");
  const card = el("section", { class: "contact-sites-card", id: `contact-sites-${peer}` }, [
    el("h4", {}, [i18n.t("workflow-contact-sites-title")]),
  ]);
  if (contact?.blocked) {
    card.append(el("p", { class: "explainer" }, [i18n.t("workflow-contact-sites-blocked")]));
    return card;
  }
  if (sites.length === 0) {
    card.append(el("p", { class: "empty" }, [i18n.t("workflow-contact-sites-empty")]));
    return card;
  }
  const list = el("ul", { class: "contact-sites-list" });
  for (const site of sites) {
    const item = el("li", { class: "contact-site-row", data: { siteId: site.id } }, [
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
  card.append(list);
  return card;
}

export function renderHostedSiteControls(ctx: ViewContext, siteId: string, name: string): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const site = workflow.sites.find((entry) => entry.id === siteId);
  const audience = site?.visibility ?? workflow.siteAudience[siteId] ?? "contacts";
  const wrap = el("div", { class: "site-audience-controls" });
  const select = el("select", { ariaLabel: i18n.t("workflow-site-audience") });
  for (const value of ["public", "contacts", "selected"] as const) {
    const option = el("option", { value }, [i18n.t(`workflow-site-audience-${value}`)]);
    if (value === audience) option.selected = true;
    select.append(option);
  }
  select.addEventListener("change", () => {
    const selected = (["public", "contacts", "selected"] as const).find(
      (value) => value === select.value,
    ) ?? "contacts";
    void runWorkflow(ctx, async () => {
      await workflowAction("sites.set_visibility", {
        id: siteId,
        visibility: selected,
        selected: site?.selected ?? [],
      });
    });
  });
  wrap.append(el("span", { class: "explainer" }, [i18n.t("workflow-site-audience-for", { name })]), select);
  return wrap;
}

function escapeHtml(value: string): string {
  return value.replace(/[&<>"']/g, (char) => {
    switch (char) {
      case "&": return "&amp;";
      case "<": return "&lt;";
      case ">": return "&gt;";
      case '"': return "&quot;";
      default: return "&#39;";
    }
  });
}

export function openSitePreview(ctx: ViewContext, siteId: string, title: string): void {
  sitePreviewOpen = siteId;
  const { i18n } = ctx;
  const modal = el("div", {
    class: "site-preview-backdrop",
    id: "site-preview-dialog",
    role: "dialog",
    ariaLabel: i18n.t("workflow-site-preview-title", { name: title }),
  });
  modal.setAttribute("aria-modal", "true");
  const close = el("button", { type: "button", class: "secondary-button", id: "site-preview-close" }, [
    i18n.t("workflow-close"),
  ]);
  const frame = el("iframe", {
    class: "site-preview-frame",
    id: "site-preview-frame",
    title: i18n.t("workflow-site-preview-title", { name: title }),
  });
  frame.setAttribute("sandbox", "");
  frame.setAttribute("referrerpolicy", "no-referrer");
  frame.setAttribute("srcdoc", `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><p>${escapeHtml(i18n.t("workflow-site-preview-loading"))}</p>`);
  close.addEventListener("click", () => {
    void (async () => {
      if (activeSitePreviewId) {
        try {
          await workflowAction("sites.preview_close", { preview_id: activeSitePreviewId });
        } catch {
          // The preview may already have expired.
        }
      }
      activeSitePreviewId = "";
      sitePreviewOpen = "";
      modal.remove();
      ctx.rerender();
    })();
  });
  modal.append(
    el("div", { class: "site-preview-card" }, [
      el("div", { class: "inline-actions" }, [el("h2", {}, [title]), close]),
      frame,
      el("p", { class: "explainer" }, [i18n.t("workflow-site-preview-note")]),
    ]),
  );
  document.body.append(modal);
  void (async () => {
    try {
      const preview = await ctx.client.workflowCall<{
        preview_id?: string;
        url?: string;
        sandbox?: string;
        error?: string;
      }>("sites.preview_open", { id: siteId });
      const result = preview.result;
      if (!result.url) throw new Error(result.error || i18n.t("workflow-site-preview-unavailable"));
      activeSitePreviewId = result.preview_id ?? "";
      frame.setAttribute("sandbox", result.sandbox ?? "");
      frame.removeAttribute("srcdoc");
      frame.setAttribute("src", result.url);
    } catch (error) {
      const message = escapeHtml(
        `${i18n.t("workflow-site-preview-unavailable")}: ${errorText(error)}`,
      );
      frame.setAttribute(
        "srcdoc",
        `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><p>${message}</p>`,
      );
    }
  })();
}

export function isSitePreviewOpen(): boolean {
  return sitePreviewOpen.length > 0;
}

export function closeSitePreview(): void {
  sitePreviewOpen = "";
}

export { setPeerBlocked };
