# 0047 — Client and daemon boundary for lifecycle, contacts, settings, and status

- **Status:** accepted
- **Date:** 2026-12-30
- **Deciders:** maintainers / owner

## Context

Sections 8 to 12 of the incoming workflows plan cover daemon-owned lifecycle,
contacts and messaging, configuration, status and authorization, and controls
that previously had no backing implementation. The renderer held browser-side
state and legacy RPCs bypassed daemon policy in places.

## Decision

Daemon commands own every operation and the renderer renders daemon state:

- **Lifecycle:** authorized `lifecycle.shutdown`, `clear_emergency_stop`,
  `rotate_logs`, and `set_autostart`; termination signals and web/local
  shutdown share one controller; the personal node runs as a per-user service
  (`netd service ...`) and the Tauri shell attaches to it or starts it.
- **Contacts and messaging:** contacts are keyed by authenticated endpoint,
  links are generated/parsed by the daemon, rebinding needs explicit
  confirmation and clears verification, safety numbers come from verified
  identity only, conversations are keyed by endpoint (legacy name threads are
  marked unverified), sends are idempotent with attachments and replies,
  read state is per-message, and deletion leaves tombstones.
- **Configuration:** `net-config` expands presets, publishes availability and
  privacy claims, typed single-setting changes can clear values, setup starts
  from current config and records completion, profile TOML uses a real parser,
  and each setting reports live-versus-restart applicability.
- **Status and authorization:** connection state, reachability, latency, and
  VPN capabilities are typed with `unknown`; missing events and stable codes
  are emitted; telemetry consent requires owner step-up with daemon-set expiry;
  support inbox codes derive from inbox identity and consumption needs a bound
  `support:consume` scope; update checks are scheduled in the daemon with
  apply bound to the reviewed manifest; owner overview is one read-only daemon
  response and `accessctl` is called as a library without temporary
  passphrase files.
- **Controls:** split/full tunnel route through a VPN gateway member, sync
  folders exchange documents over the peer channel, delegations are validated
  and revocation is labelled dismissal, and workload start/stop gates the
  backing service with un-stoppable workloads marked.

The workflow API is documented under [docs/workflows/](../workflows/) and is
reachable from `netctl workflow`.

## Consequences

### Positive

- Closing or replacing the renderer does not stop node behavior.
- Every feature is testable headlessly and visible to `netctl`.

### Negative / costs

- Legacy RPCs remain only as compatibility shims over the same daemon state.

### Follow-ups

- Remove remaining renderer-side drafts or self-computed safety values as the
  UI migrates to daemon state.
