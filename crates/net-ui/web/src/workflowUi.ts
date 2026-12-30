// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { el } from "./dom";
import type { ViewContext } from "./views";
import { contactLabel, shortPeerIdentifier } from "./workspace";
import {
  LOCAL_ACTOR,
  acceptMediaSession,
  acceptVpnInvite,
  acceptVpnOwnership,
  addVpnMember,
  canVpnConnect,
  connectVpn,
  createVpnNetwork,
  decideFileOffer,
  decideTransfer,
  declineMediaSession,
  deleteVpnNetwork,
  disconnectVpn,
  dismissNotification,
  endMediaSession,
  isVpnAdmin,
  isVpnOwner,
  leaveVpnNetwork,
  loadWorkflowState,
  markAllNotificationsRead,
  markNotificationRead,
  proposeVpnOwnership,
  removeVpnMember,
  requestMediaSession,
  saveWorkflowState,
  setSiteAudience,
  setVpnAdmin,
  setVpnConnect,
  setVpnService,
  unreadNotificationCount,
  vpnMember,
  type MediaMode,
  type VpnNetwork,
} from "./workflows";

let notificationsOpen = false;
let sitePreviewOpen = "";
const activeMediaStreams = new Map<string, MediaStream>();

function stopLocalCapture(sessionId: string): void {
  const stream = activeMediaStreams.get(sessionId);
  if (!stream) return;
  for (const track of stream.getTracks()) track.stop();
  activeMediaStreams.delete(sessionId);
}

function peerLabel(ctx: ViewContext, peer: string): string {
  if (peer === LOCAL_ACTOR) return ctx.i18n.t("workflow-you");
  const label = contactLabel(ctx.state.contacts, peer);
  return label || shortPeerIdentifier(peer) || peer;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function setNoticeAndRender(ctx: ViewContext, key: string, args: Record<string, string | number> = {}): void {
  ctx.setNotice(ctx.i18n.t(key, args));
  ctx.rerender();
}

function transferIsIncoming(direction: string): boolean {
  return direction === "incoming" || direction === "inbound";
}

function transferIsActive(state: string): boolean {
  return state === "receiving" || state === "sending" || state === "transferring";
}

function transferLabel(state: string, i18n: ViewContext["i18n"]): string {
  if (transferIsActive(state)) return i18n.t("workflow-transfer-active");
  if (state === "complete") return i18n.t("workflow-transfer-complete");
  return i18n.t("workflow-transfer-failed");
}

export function renderIncomingTransfersCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
  const transfers = (state.diagnostics?.resource_transfers ?? []).filter(
    (transfer) => workflow.transferDecisions[transfer.resource_id] !== "cancelled",
  );
  const card = el("section", { class: "card active-transfers-card", id: "workflow-transfers-card" }, [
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
    for (const transfer of transfers) {
      if (!transferIsActive(transfer.state)) {
        decideTransfer(transfer.resource_id, "cancelled");
      }
    }
    setNoticeAndRender(ctx, "workflow-transfers-cleared");
  });
  const list = el("div", { class: "workflow-list" });
  for (const transfer of transfers) {
    const decision = workflow.transferDecisions[transfer.resource_id];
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
    if (transferIsIncoming(transfer.direction) && active && decision === undefined) {
      const accept = el("button", { type: "button", id: `transfer-accept-${transfer.resource_id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        decideTransfer(transfer.resource_id, "accepted");
        setNoticeAndRender(ctx, "workflow-transfer-accepted");
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `transfer-decline-${transfer.resource_id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        decideTransfer(transfer.resource_id, "declined");
        setNoticeAndRender(ctx, "workflow-transfer-declined");
      });
      actions.append(accept, decline);
    }
    if (active) {
      const cancel = el("button", {
        type: "button",
        class: "danger-button",
        id: `transfer-cancel-${transfer.resource_id}`,
      }, [i18n.t("workflow-cancel")]);
      cancel.addEventListener("click", () => {
        decideTransfer(transfer.resource_id, "cancelled");
        setNoticeAndRender(ctx, "workflow-transfer-cancelled");
      });
      actions.append(cancel);
    } else {
      const dismiss = el("button", {
        type: "button",
        class: "secondary-button",
        id: `transfer-dismiss-${transfer.resource_id}`,
      }, [i18n.t("workflow-dismiss")]);
      dismiss.addEventListener("click", () => {
        decideTransfer(transfer.resource_id, "cancelled");
        setNoticeAndRender(ctx, "workflow-transfer-dismissed");
      });
      actions.append(dismiss);
    }
    if (decision !== undefined) {
      row.append(
        el("span", { class: "status-pill" }, [
          i18n.t(
            decision === "accepted"
              ? "workflow-accepted"
              : decision === "declined"
                ? "workflow-declined"
                : "workflow-cancelled",
          ),
        ]),
      );
    }
    row.append(actions);
    list.append(row);
  }
  card.append(el("div", { class: "inline-actions" }, [clear]), list);
  return card;
}

function renderNotificationCenterPanel(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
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
    markAllNotificationsRead(workflow);
    saveWorkflowState(workflow);
    ctx.rerender();
  });
  head.append(markRead);
  panel.append(head);

  const incoming = (state.diagnostics?.resource_transfers ?? []).filter(
    (transfer) =>
      transferIsIncoming(transfer.direction) &&
      transferIsActive(transfer.state) &&
      workflow.transferDecisions[transfer.resource_id] === undefined,
  );
  if (incoming.length === 0 && workflow.notifications.length === 0) {
    panel.append(el("p", { class: "empty" }, [i18n.t("workflow-notifications-empty")]));
    return panel;
  }
  const list = el("div", { class: "workflow-notification-list" });
  for (const transfer of incoming) {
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
              decideTransfer(transfer.resource_id, "accepted");
              ctx.setNotice(i18n.t("workflow-transfer-accepted"));
              ctx.rerender();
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
              decideTransfer(transfer.resource_id, "declined");
              ctx.setNotice(i18n.t("workflow-transfer-declined"));
              ctx.rerender();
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
    if (notification.kind === "file-offer" && notification.state === "pending") {
      const accept = el("button", { type: "button", id: `file-offer-accept-${notification.id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        decideFileOffer(notification.targetId, "accepted");
        ctx.setNotice(i18n.t("workflow-transfer-accepted"));
        ctx.rerender();
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `file-offer-decline-${notification.id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        decideFileOffer(notification.targetId, "declined");
        ctx.setNotice(i18n.t("workflow-transfer-declined"));
        ctx.rerender();
      });
      actions.append(accept, decline);
    }
    const invite = workflow.vpnInvites.find((entry) => entry.id === notification.targetId);
    if (notification.kind === "vpn-invite" && invite?.state === "pending" && invite.to === LOCAL_ACTOR) {
      const accept = el("button", { type: "button", id: `vpn-invite-accept-${invite.id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        try {
          const network = acceptVpnInvite(invite.id);
          ctx.setNotice(i18n.t("workflow-vpn-joined", { name: network.name }));
          ctx.rerender();
        } catch (error) {
          ctx.setError(errorText(error));
          ctx.rerender();
        }
      });
      actions.append(accept);
    }
    if (notification.kind === "ownership-transfer") {
      const network = workflow.vpnNetworks.find((entry) => entry.id === notification.targetId);
      if (
        network?.ownershipTransferTo === LOCAL_ACTOR &&
        notification.state === "pending"
      ) {
        const accept = el("button", { type: "button", id: `vpn-ownership-accept-${network.id}` }, [
          i18n.t("workflow-accept-ownership"),
        ]);
        accept.addEventListener("click", () => {
          try {
            acceptVpnOwnership(network.id);
            ctx.setNotice(i18n.t("workflow-ownership-accepted"));
            ctx.rerender();
          } catch (error) {
            ctx.setError(errorText(error));
            ctx.rerender();
          }
        });
        actions.append(accept);
      }
    }
    if (notification.kind === "media-request") {
      const session = workflow.mediaSessions.find((entry) => entry.id === notification.targetId);
      if (session?.state === "pending" && session.to === LOCAL_ACTOR) {
        const accept = el("button", { type: "button", id: `media-accept-${session.id}` }, [
          i18n.t("workflow-accept"),
        ]);
        accept.addEventListener("click", () => {
          acceptMediaSession(session.id);
          markNotificationRead(workflow, notification.id);
          ctx.setNotice(i18n.t("workflow-media-accepted"));
          ctx.rerender();
        });
        const decline = el("button", {
          type: "button",
          class: "secondary-button",
          id: `media-decline-${session.id}`,
        }, [i18n.t("workflow-decline")]);
        decline.addEventListener("click", () => {
          declineMediaSession(session.id);
          markNotificationRead(workflow, notification.id);
          ctx.setNotice(i18n.t("workflow-media-declined"));
          ctx.rerender();
        });
        actions.append(accept, decline);
      }
    }
    const read = el("button", { type: "button", class: "secondary-button", id: `notification-read-${notification.id}` }, [
      i18n.t("workflow-mark-read"),
    ]);
    read.addEventListener("click", () => {
      markNotificationRead(workflow, notification.id);
      saveWorkflowState(workflow);
      ctx.rerender();
    });
    const remove = el("button", {
      type: "button",
      class: "secondary-button",
      id: `notification-dismiss-${notification.id}`,
    }, [i18n.t("workflow-dismiss")]);
    remove.addEventListener("click", () => {
      dismissNotification(workflow, notification.id);
      saveWorkflowState(workflow);
      ctx.rerender();
    });
    actions.append(read, remove);
    row.append(actions);
    list.append(row);
  }
  panel.append(list);
  return panel;
}

export function renderNotificationBell(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
  const incoming = (state.diagnostics?.resource_transfers ?? []).filter(
    (transfer) =>
      transferIsIncoming(transfer.direction) &&
      transferIsActive(transfer.state) &&
      workflow.transferDecisions[transfer.resource_id] === undefined,
  ).length;
  const unread = unreadNotificationCount(workflow) + incoming;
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
      const current = loadWorkflowState();
      markAllNotificationsRead(current);
      saveWorkflowState(current);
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
  work: () => void,
  className = "",
): HTMLButtonElement {
  const button = el("button", {
    type: "button",
    class: className,
    id,
  }, [ctx.i18n.t(labelKey)]);
  button.addEventListener("click", () => {
    try {
      work();
      ctx.rerender();
    } catch (error) {
      ctx.setError(ctx.i18n.t(errorText(error)));
      ctx.rerender();
    }
  });
  return button;
}

function renderVpnNetworkCard(ctx: ViewContext, network: VpnNetwork): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const card = el("article", { class: "vpn-network-card", data: { vpnId: network.id } });
  card.append(
    el("h3", {}, [network.name]),
    el("p", { class: "explainer", id: `vpn-state-${network.id}` }, [
      `${network.serviceRunning ? i18n.t("workflow-vpn-running") : i18n.t("workflow-vpn-stopped")} · ${
        network.localConnected ? i18n.t("workflow-vpn-connected") : i18n.t("workflow-vpn-disconnected")
      } · ${i18n.t("workflow-vpn-epoch", { epoch: network.epoch })}`,
    ]),
  );
  const actions = el("div", { class: "inline-actions" });
  if (isVpnAdmin(network, LOCAL_ACTOR)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-service-toggle-${network.id}`,
        network.serviceRunning ? "workflow-vpn-stop-service" : "workflow-vpn-start-service",
        () => {
          setVpnService(network.id, !network.serviceRunning);
          ctx.setNotice(i18n.t(network.serviceRunning ? "workflow-vpn-service-stopped" : "workflow-vpn-service-started"));
        },
      ),
    );
  }
  if (canVpnConnect(network, LOCAL_ACTOR)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-connect-${network.id}`,
        network.localConnected ? "workflow-vpn-disconnect" : "workflow-vpn-connect",
        () => {
          if (network.localConnected) {
            disconnectVpn(network.id);
          } else {
            connectVpn(network.id);
          }
        },
        network.localConnected ? "secondary-button" : "",
      ),
    );
  }
  if (isVpnOwner(network, LOCAL_ACTOR)) {
    actions.append(
      vpnActionButton(
        ctx,
        `vpn-delete-${network.id}`,
        "workflow-vpn-delete",
        () => {
          if (window.confirm(i18n.t("workflow-vpn-delete-confirm", { name: network.name }))) {
            deleteVpnNetwork(network.id);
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
        () => leaveVpnNetwork(network.id),
        "secondary-button",
      ),
    );
  }
  card.append(actions);

  const members = el("div", { class: "vpn-member-list" });
  for (const member of network.members) {
    const name = peerLabel(ctx, member.peer);
    const row = el("div", { class: "vpn-member-row", data: { memberPeer: member.peer } });
    const roles =
      member.state === "invited"
        ? i18n.t("workflow-vpn-invited")
        : member.role === "owner"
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
    if (isVpnAdmin(network, LOCAL_ACTOR) && member.state === "active") {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-connect-grant-${network.id}-${member.peer}`,
          member.connect ? "workflow-vpn-revoke-connect" : "workflow-vpn-grant-connect",
          () => {
            setVpnConnect(network.id, member.peer, !member.connect);
            ctx.setNotice(i18n.t(member.connect ? "workflow-vpn-connect-revoked" : "workflow-vpn-connect-granted"));
          },
          "secondary-button",
        ),
      );
    }
    if (isVpnOwner(network, LOCAL_ACTOR) && member.state === "active" && member.peer !== network.owner) {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-admin-toggle-${network.id}-${member.peer}`,
          member.role === "admin" ? "workflow-vpn-remove-admin" : "workflow-vpn-make-admin",
          () => {
            setVpnAdmin(network.id, member.peer, member.role !== "admin");
          },
          "secondary-button",
        ),
      );
    }
    if (
      isVpnAdmin(network, LOCAL_ACTOR) &&
      member.state === "active" &&
      member.role !== "owner" &&
      (member.role !== "admin" || isVpnOwner(network, LOCAL_ACTOR))
    ) {
      rowActions.append(
        vpnActionButton(
          ctx,
          `vpn-remove-${network.id}-${member.peer}`,
          "workflow-vpn-remove-member",
          () => {
            removeVpnMember(network.id, member.peer);
            ctx.setNotice(i18n.t("workflow-vpn-member-removed"));
          },
          "secondary-button",
        ),
      );
    }
    row.append(rowActions);
    members.append(row);
  }
  card.append(members);

  if (isVpnOwner(network, LOCAL_ACTOR)) {
    const target = el("select", { ariaLabel: i18n.t("workflow-vpn-transfer-target"), id: `vpn-transfer-target-${network.id}` });
    for (const member of network.members.filter((entry) => entry.peer !== network.owner && entry.state === "active")) {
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
            () => {
              proposeVpnOwnership(network.id, target.value);
              ctx.setNotice(i18n.t("workflow-vpn-transfer-proposed"));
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
    try {
      const invited = contact.value ? [contact.value] : [];
      const network = createVpnNetwork(name.value, invited);
      ctx.setNotice(i18n.t("workflow-vpn-created", { name: network.name }));
      ctx.rerender();
    } catch (error) {
      ctx.setError(i18n.t(errorText(error)));
      ctx.rerender();
    }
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

  const incoming = workflow.vpnInvites.filter((invite) => invite.to === LOCAL_ACTOR && invite.state === "pending");
  for (const invite of incoming) {
    const row = el("article", { class: "workflow-item", id: `vpn-incoming-invite-${invite.id}` }, [
      el("p", {}, [i18n.t("workflow-vpn-invite-received", { name: invite.networkName, peer: peerLabel(ctx, invite.from) })]),
      (() => {
        const accept = el("button", { type: "button", id: `vpn-incoming-accept-${invite.id}` }, [
          i18n.t("workflow-accept"),
        ]);
        accept.addEventListener("click", () => {
          const network = acceptVpnInvite(invite.id);
          ctx.setNotice(i18n.t("workflow-vpn-joined", { name: network.name }));
          ctx.rerender();
        });
        return accept;
      })(),
    ]);
    list.append(row);
  }

  for (const network of workflow.vpnNetworks) {
    if (!isVpnAdmin(network, LOCAL_ACTOR)) continue;
    const addPeer = el("select", { ariaLabel: i18n.t("workflow-vpn-add-member"), id: `vpn-add-peer-${network.id}` });
    for (const entry of state.contacts) {
      if (entry.blocked || vpnMember(network, entry.peer)) continue;
      addPeer.append(el("option", { value: entry.peer }, [peerLabel(ctx, entry.peer)]));
    }
    if (addPeer.children.length === 0) continue;
    addPeer.value = addPeer.children[0]?.getAttribute("value") ?? "";
    const add = el("button", { type: "button", id: `vpn-add-member-${network.id}` }, [
      i18n.t("workflow-vpn-add-member"),
    ]);
    add.addEventListener("click", () => {
      try {
        addVpnMember(network.id, addPeer.value);
        ctx.setNotice(i18n.t("workflow-vpn-invite-sent"));
        ctx.rerender();
      } catch (error) {
        ctx.setError(i18n.t(errorText(error)));
        ctx.rerender();
      }
    });
    card.append(el("div", { class: "inline-actions" }, [addPeer, add]));
  }
  return card;
}

const MEDIA_MODES: MediaMode[] = ["voice-note", "video-note", "ptt", "live-video"];

export function renderMediaSessionsCard(ctx: ViewContext): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
  const card = el("section", { class: "card media-sessions-card", id: "media-sessions-console" }, [
    el("h2", { class: "card-title" }, [i18n.t("workflow-media-title")]),
    el("p", { class: "intro" }, [i18n.t("workflow-media-intro")]),
  ]);
  const peer = el("select", { id: "media-session-peer", ariaLabel: i18n.t("workflow-media-peer") });
  for (const entry of state.contacts) {
    if (!entry.blocked) peer.append(el("option", { value: entry.peer }, [peerLabel(ctx, entry.peer)]));
  }
  const modes = el("select", { id: "media-session-mode", ariaLabel: i18n.t("workflow-media-mode") });
  for (const mode of MEDIA_MODES) {
    modes.append(el("option", { value: mode }, [i18n.t(`workflow-media-mode-${mode}`)]));
  }
  const request = el("button", { type: "button", id: "media-session-request" }, [i18n.t("workflow-media-request")]);
  request.addEventListener("click", () => {
    try {
      if (!peer.value) throw new Error("media-peer-required");
      const mode = MEDIA_MODES.find((entry) => entry === modes.value) ?? "voice-note";
      const session = requestMediaSession(peer.value, [mode]);
      ctx.setNotice(i18n.t("workflow-media-requested", { peer: peerLabel(ctx, session.to) }));
      ctx.rerender();
    } catch (error) {
      ctx.setError(i18n.t(errorText(error)));
      ctx.rerender();
    }
  });
  card.append(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "media-session-peer" }, [i18n.t("workflow-media-peer")]),
      peer,
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: "media-session-mode" }, [i18n.t("workflow-media-mode")]),
      modes,
    ]),
    el("div", { class: "action-row" }, [request]),
  );

  const list = el("div", { class: "workflow-list", id: "media-session-list" });
  if (workflow.mediaSessions.length === 0) {
    list.append(el("p", { class: "empty" }, [i18n.t("workflow-media-empty")]));
  }
  for (const session of workflow.mediaSessions) {
    const row = el("article", { class: "workflow-item", data: { mediaSessionId: session.id } });
    const direction = session.from === LOCAL_ACTOR ? i18n.t("workflow-outgoing") : i18n.t("workflow-incoming");
    row.append(
      el("p", {}, [
        el("strong", {}, [peerLabel(ctx, session.from === LOCAL_ACTOR ? session.to : session.from)]),
        ` · ${session.modes.map((mode) => i18n.t(`workflow-media-mode-${mode}`)).join(", ")} · ${direction}`,
      ]),
      el("span", {
        class: session.state === "active" ? "status-pill status-ok" : "status-pill",
        id: `media-session-state-${session.id}`,
      }, [i18n.t(`workflow-media-state-${session.state}`)]),
    );
    if (session.state !== "active") stopLocalCapture(session.id);
    const stream = activeMediaStreams.get(session.id);
    if (session.state === "active" && stream) {
      const video = el("video", {
        class: "media-capture-preview",
        ariaLabel: i18n.t("workflow-media-capture-preview"),
      });
      video.autoplay = true;
      video.muted = true;
      video.setAttribute("playsinline", "");
      video.srcObject = stream;
      row.append(video);
    }
    const actions = el("div", { class: "inline-actions" });
    if (session.state === "pending" && session.to === LOCAL_ACTOR) {
      const accept = el("button", { type: "button", id: `media-session-accept-${session.id}` }, [
        i18n.t("workflow-accept"),
      ]);
      accept.addEventListener("click", () => {
        acceptMediaSession(session.id);
        ctx.setNotice(i18n.t("workflow-media-accepted"));
        ctx.rerender();
      });
      const decline = el("button", {
        type: "button",
        class: "secondary-button",
        id: `media-session-decline-${session.id}`,
      }, [i18n.t("workflow-decline")]);
      decline.addEventListener("click", () => {
        stopLocalCapture(session.id);
        declineMediaSession(session.id);
        ctx.setNotice(i18n.t("workflow-media-declined"));
        ctx.rerender();
      });
      actions.append(accept, decline);
    }
    if (session.state === "active" && !stream) {
      const capture = el("button", {
        type: "button",
        id: `media-session-capture-${session.id}`,
      }, [i18n.t("workflow-media-capture")]);
      capture.addEventListener("click", () => {
        void (async () => {
          try {
            const wantsVideo =
              session.modes.includes("video-note") || session.modes.includes("live-video");
            let media: MediaStream;
            try {
              media = await navigator.mediaDevices.getUserMedia({
                audio: true,
                video: wantsVideo,
              });
            } catch {
              throw new Error("workflow-media-capture-unavailable");
            }
            activeMediaStreams.set(session.id, media);
            ctx.setNotice(i18n.t("workflow-media-capture-started"));
          } catch (error) {
            ctx.setError(i18n.t(errorText(error)));
          }
          ctx.rerender();
        })();
      });
      actions.append(capture);
    }
    if (session.state === "pending" || session.state === "active") {
      const stop = el("button", {
        type: "button",
        class: "danger-button",
        id: `media-session-stop-${session.id}`,
      }, [i18n.t("workflow-media-stop")]);
      stop.addEventListener("click", () => {
        stopLocalCapture(session.id);
        endMediaSession(session.id);
        ctx.setNotice(i18n.t("workflow-media-stopped"));
        ctx.rerender();
      });
      actions.append(stop);
    }
    row.append(actions);
    list.append(row);
  }
  card.append(list);
  card.append(el("p", { class: "explainer" }, [i18n.t("workflow-media-boundary")]));
  return card;
}

export function renderContactSites(ctx: ViewContext, peer: string): HTMLElement {
  const { i18n, state } = ctx;
  const workflow = loadWorkflowState();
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
    const allowedByPolicy = workflow.siteAudience[site.id] !== "selected" ||
      workflow.siteVisibility.some((entry) => entry.siteId === site.id && entry.peer === peer && entry.listed);
    if (!allowedByPolicy) continue;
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
  if (list.children.length === 0) {
    card.append(el("p", { class: "empty" }, [i18n.t("workflow-contact-sites-empty")]));
  } else {
    card.append(list);
  }
  return card;
}

export function renderHostedSiteControls(ctx: ViewContext, siteId: string, name: string): HTMLElement {
  const { i18n } = ctx;
  const workflow = loadWorkflowState();
  const audience = workflow.siteAudience[siteId] ?? "contacts";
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
    setSiteAudience(siteId, selected);
    ctx.rerender();
  });
  wrap.append(el("span", { class: "explainer" }, [i18n.t("workflow-site-audience-for", { name })]), select);
  return wrap;
}

export function openSitePreview(ctx: ViewContext, siteId: string, title: string): void {
  sitePreviewOpen = siteId;
  const { i18n, state } = ctx;
  const link = state.shareLinks.find((entry) => entry.id === siteId);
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
  close.addEventListener("click", () => {
    sitePreviewOpen = "";
    modal.remove();
    ctx.rerender();
  });
  const frame = el("iframe", {
    class: "site-preview-frame",
    id: "site-preview-frame",
    title: i18n.t("workflow-site-preview-title", { name: title }),
  });
  frame.setAttribute("sandbox", "allow-scripts");
  frame.setAttribute("referrerpolicy", "no-referrer");
  frame.setAttribute("srcdoc", `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; script-src 'unsafe-inline'"><style>body{font:14px system-ui;padding:16px;color:#111;background:#fff}h1{font-size:18px}code{overflow-wrap:anywhere}</style><h1>${escapeHtml(title)}</h1><p>Isolated site preview</p><code>${escapeHtml(link?.target ?? "")}</code><p>${escapeHtml(siteId)}</p>`);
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
      const response = await ctx.client.readShareLink(siteId);
      const binary = window.atob(response.content);
      const bytes = new Uint8Array(binary.length);
      for (let index = 0; index < binary.length; index += 1) {
        bytes[index] = binary.charCodeAt(index);
      }
      frame.setAttribute("srcdoc", new TextDecoder().decode(bytes));
    } catch {
      const message = escapeHtml(i18n.t("workflow-site-preview-unavailable"));
      frame.setAttribute(
        "srcdoc",
        `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><p>${message}</p>`,
      );
    }
  })();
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

export function isSitePreviewOpen(): boolean {
  return sitePreviewOpen.length > 0;
}

export function closeSitePreview(): void {
  sitePreviewOpen = "";
}
