# 0043 — Peer workflow channel and daemon identity policy

- **Status:** accepted
- **Date:** 2026-12-30
- **Deciders:** maintainers / owner

## Context

Incoming transfers, VPN invitations, media requests, site listings, and
notifications were kept in an opaque `workflows_json` document in the
renderer. The renderer made trust decisions from claimed names and browser
storage, and peers had no authenticated, durable way to exchange workflow
messages when no access owner was attached.

## Decision

The daemon is the authority for workflow state. A dedicated worker in
`crates/node-daemon/src/workflows/` attaches to the sealed mesh-link port,
runs an independent `DeliveryEngine`, and carries versioned `WORKFLOW_MAGIC`
frames with a hello handshake, keepalive, per-peer rate limits, and a durable
bounded idempotent outbox. Every message is bound to the authenticated
`EndpointId` of the link; claimed display names never grant trust.

Requests live in one daemon store with actor, recipient, kind, state, expiry,
and idempotency key. Notifications are views of requests. Blocks and
per-contact auto-accept are keyed on endpoints in `ContactStore`; legacy
name blocks are migrated once and hidden as unverified identities.
`WorkflowCall` exposes feature operations to local, Tauri, web, and `netctl`
clients with read-only operations bypassing the idempotency cache.

## Consequences

### Positive

- Renderer restarts, reloads, or replacement do not lose workflow state.
- Blocking applies before storage to messages, offers, invitations, media,
  and site listings.
- Peers without an access owner still have a reliable authenticated channel
  and a clear error for older peers.

### Negative / costs

- The daemon carries additional durable state, background work, and migration
  code.

### Follow-ups

- Keep new workflow features as daemon features reachable from `netctl`.
