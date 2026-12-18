# Runbook: orphaned-route recovery

Recover host routes, resolver state, firewall state, and TUN interfaces left
behind after an unclean `netd` shutdown.

## Detection

- `netctl doctor --json` reports unhealthy host state, missing resolver
  restoration, or orphan routes.
- `netctl status --json` / `netctl network` show unexpected route or resolver
  state after crash.
- The daemon's startup reconciliation already journals intended state before
  applying and repairs orphans automatically; `doctor --repair` is the explicit
  operator path when a crash or host reboot interrupted that process.

## Procedure

1. Inspect without mutation: `netctl doctor --json` (read-only chain).
2. Capture the journal `network-journal.json` and current host snapshot
   before repair.
3. Apply repairs: `netctl doctor --repair --confirm` or `netd --doctor --repair`.
   The daemon reconciles journaled interfaces, routes, resolver settings, and
   firewall state; it only removes orphaned routes owned by quantlinks.
4. Verify post-repair health (`doctor` healthy, kill-switch/firewall state
   matches policy, resolver points to scoped upstreams only).
5. If a route persists, stop the service, inspect the signed journal, and
   manually remove only routes identified as quantlinks-owned; never disable
   `CAP_NET_ADMIN` escalation at runtime or edit the unit to run as full root.
6. Restart the node and confirm `netctl status` and peer-path telemetry recover.

## E0/field notes

Constrained `FieldRelay` nodes do not run TUN/VPN; orphaned-route recovery is a
no-op except for radio/duty-cycle ledger journal reconciliation. Preserve the
transmit ledger for audit.
